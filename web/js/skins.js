// Piece skins stored only in this browser, in the Origin Private File System.
//
// Layout under the OPFS root:
//   quoridor/settings.json        {"pieces": ["builtin:classic", "custom:<id>"]}
//   quoridor/skins.json           [{"id","name","ext","size","added"}]
//   quoridor/models/<id>.<ext>    the uploaded .glb / .gltf bytes

export const BUILTIN = [
  { id: 'builtin:classic', name: '經典棋兵' },
  { id: 'builtin:crystal', name: '水晶' },
  { id: 'builtin:orb', name: '金屬球' },
  { id: 'builtin:knight', name: '騎士塔' },
];
const DEFAULT_PIECES = ['builtin:classic', 'builtin:classic'];
export const MAX_MODEL_BYTES = 20 * 1024 * 1024;
const MAX_IMPORT_BYTES = 200 * 1024 * 1024;
const ID_RE = /^[a-z0-9]{1,32}$/;
const EXTS = ['glb', 'gltf'];

export class SkinStore {
  constructor() {
    this.available = false;
    this.dir = null;
    this.skins = [];
    this.pieces = [...DEFAULT_PIECES];
  }

  async init() {
    try {
      const root = await navigator.storage.getDirectory();
      this.dir = await root.getDirectoryHandle('quoridor', { create: true });
      this.available = true;
    } catch {
      this.available = false;
      return;
    }
    this.skins = sanitizeManifest(await this.#readJson('skins.json', []));
    const settings = await this.#readJson('settings.json', {});
    this.pieces = [0, 1].map((i) => (this.isValidStyle(settings?.pieces?.[i]) ? settings.pieces[i] : DEFAULT_PIECES[i]));
  }

  isValidStyle(style) {
    if (typeof style !== 'string') return false;
    if (BUILTIN.some((b) => b.id === style)) return true;
    return style.startsWith('custom:') && this.skins.some((s) => 'custom:' + s.id === style);
  }

  async setPiece(player, style) {
    if (!this.isValidStyle(style)) return;
    this.pieces[player] = style;
    await this.#writeJson('settings.json', { pieces: this.pieces });
  }

  async addModel(name, file, validate) {
    this.#requireOpfs();
    const ext = file.name.split('.').pop().toLowerCase();
    if (!EXTS.includes(ext)) throw new Error('只接受 .glb 或 .gltf');
    if (file.size > MAX_MODEL_BYTES) throw new Error('檔案超過 20 MB');
    await validate(file, ext); // throws if the model cannot be parsed
    const id = randomId();
    const models = await this.dir.getDirectoryHandle('models', { create: true });
    await writeFile(models, `${id}.${ext}`, file);
    const entry = { id, name: cleanName(name || file.name.replace(/\.[^.]+$/, '')), ext, size: file.size, added: Date.now() };
    this.skins.push(entry);
    await this.#writeJson('skins.json', this.skins);
    return entry;
  }

  async removeModel(id) {
    this.#requireOpfs();
    const entry = this.skins.find((s) => s.id === id);
    if (!entry) return;
    try {
      const models = await this.dir.getDirectoryHandle('models');
      await models.removeEntry(`${entry.id}.${entry.ext}`);
    } catch { /* already gone */ }
    this.skins = this.skins.filter((s) => s.id !== id);
    await this.#writeJson('skins.json', this.skins);
    for (const p of [0, 1]) {
      if (this.pieces[p] === 'custom:' + id) this.pieces[p] = DEFAULT_PIECES[p];
    }
    await this.#writeJson('settings.json', { pieces: this.pieces });
  }

  async modelBlob(id) {
    this.#requireOpfs();
    const entry = this.skins.find((s) => s.id === id);
    if (!entry) throw new Error('模型不存在');
    const models = await this.dir.getDirectoryHandle('models');
    const fh = await models.getFileHandle(`${entry.id}.${entry.ext}`);
    return { file: await fh.getFile(), ext: entry.ext };
  }

  /** A JSON backup of settings and every custom model (base64). */
  async exportBundle() {
    this.#requireOpfs();
    const skins = [];
    for (const s of this.skins) {
      const { file } = await this.modelBlob(s.id);
      skins.push({ ...s, data: await toBase64(file) });
    }
    const bundle = { format: 'quoridor-skins', version: 1, exported: new Date().toISOString(), pieces: this.pieces, skins };
    return new Blob([JSON.stringify(bundle)], { type: 'application/json' });
  }

  /** Merges a backup into the store; returns how many models were added. */
  async importBundle(file, validate) {
    this.#requireOpfs();
    if (file.size > MAX_IMPORT_BYTES) throw new Error('備份檔過大');
    let bundle;
    try {
      bundle = JSON.parse(await file.text());
    } catch {
      throw new Error('不是有效的 JSON');
    }
    if (bundle?.format !== 'quoridor-skins' || bundle.version !== 1 || !Array.isArray(bundle.skins)) {
      throw new Error('不是 Quoridor 樣式備份檔');
    }
    const models = await this.dir.getDirectoryHandle('models', { create: true });
    const idMap = new Map();
    let added = 0;
    for (const s of bundle.skins) {
      if (!s || !ID_RE.test(s.id) || !EXTS.includes(s.ext) || typeof s.data !== 'string') continue;
      const bytes = fromBase64(s.data);
      if (!bytes || bytes.byteLength > MAX_MODEL_BYTES) continue;
      const blob = new Blob([bytes]);
      try {
        await validate(blob, s.ext);
      } catch {
        continue;
      }
      const id = this.skins.some((x) => x.id === s.id) ? randomId() : s.id;
      idMap.set(s.id, id);
      await writeFile(models, `${id}.${s.ext}`, blob);
      this.skins.push({ id, name: cleanName(s.name), ext: s.ext, size: bytes.byteLength, added: Date.now() });
      added++;
    }
    await this.#writeJson('skins.json', this.skins);
    if (Array.isArray(bundle.pieces)) {
      for (const p of [0, 1]) {
        let style = bundle.pieces[p];
        if (typeof style === 'string' && style.startsWith('custom:')) style = 'custom:' + (idMap.get(style.slice(7)) ?? '');
        if (this.isValidStyle(style)) this.pieces[p] = style;
      }
      await this.#writeJson('settings.json', { pieces: this.pieces });
    }
    return added;
  }

  /** Deletes every file this app keeps in OPFS. */
  async clean() {
    this.#requireOpfs();
    const root = await navigator.storage.getDirectory();
    await root.removeEntry('quoridor', { recursive: true });
    this.dir = await root.getDirectoryHandle('quoridor', { create: true });
    this.skins = [];
    this.pieces = [...DEFAULT_PIECES];
  }

  #requireOpfs() {
    if (!this.available) throw new Error('此瀏覽器不支援 OPFS，無法儲存自訂樣式');
  }

  async #readJson(name, fallback) {
    try {
      const fh = await this.dir.getFileHandle(name);
      return JSON.parse(await (await fh.getFile()).text());
    } catch {
      return fallback;
    }
  }

  async #writeJson(name, value) {
    if (!this.available) return;
    await writeFile(this.dir, name, new Blob([JSON.stringify(value)], { type: 'application/json' }));
  }
}

async function writeFile(dir, name, blob) {
  const fh = await dir.getFileHandle(name, { create: true });
  const w = await fh.createWritable();
  await w.write(blob);
  await w.close();
}

function sanitizeManifest(list) {
  if (!Array.isArray(list)) return [];
  return list
    .filter((s) => s && ID_RE.test(s.id) && EXTS.includes(s.ext))
    .map((s) => ({ id: s.id, name: cleanName(s.name), ext: s.ext, size: Number(s.size) || 0, added: Number(s.added) || 0 }));
}

function cleanName(name) {
  const s = String(name ?? '').replace(/[\u0000-\u001f\u007f]/g, '').trim().slice(0, 40);
  return s || '未命名模型';
}

function randomId() {
  const b = crypto.getRandomValues(new Uint8Array(8));
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
}

function toBase64(blob) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result).split(',', 2)[1] ?? '');
    r.onerror = () => reject(r.error);
    r.readAsDataURL(blob);
  });
}

function fromBase64(s) {
  try {
    const bin = atob(s);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  } catch {
    return null;
  }
}

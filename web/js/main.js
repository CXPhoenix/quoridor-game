// Game flow: lobby → locally seeded game → play against the WASM AI →
// show the result. Everything runs in the browser (static hosting).

import init, { Game } from '/pkg/quoridor_wasm.js';
import { BoardScene } from './scene.js';
import { SkinStore, BUILTIN } from './skins.js';

const $ = (id) => document.getElementById(id);
const LEVEL_NAMES = { novice: '新手 AI', veteran: '老手 AI', hell: '地獄 AI' };
const MODES = ['move', 'h', 'v'];

let game = null;
let difficulty = null;
let busy = false;
let mode = 'move';
const wallOwners = new Map();

const store = new SkinStore();
const scene = new BoardScene($('scene'), {
  onCell: (n) => humanMove(n),
  onWall: (n) => humanMove(n),
  wallOk: (n) => !!game && !busy && game.wall_ok(n),
  cycleMode: () => setMode(MODES[(MODES.indexOf(mode) + 1) % MODES.length]),
  obstacles: () => ({
    top: [...document.querySelectorAll('.topbar > *, .viewbar')].map((e) => e.getBoundingClientRect()),
    panel: panelRect(),
  }),
  onCustomize: () => syncViewButtons(),
});
// `?debug` exposes the scene so automated browser tests can aim at board cells.
if (new URLSearchParams(location.search).has('debug')) window.__quoridor = { scene };

await init();
await store.init();
await applyPieces();
renderSkinDialog();

// ---------- lobby / result ----------

$('btn-start').addEventListener('click', startGame);
$('btn-again').addEventListener('click', () => showSection('lobby'));
$('btn-resign').addEventListener('click', () => {
  game = null;
  scene.interactive = false;
  scene.reset();
  showSection('lobby');
});
$('btn-help').addEventListener('click', () => $('help').showModal());
$('btn-skins').addEventListener('click', () => $('skins').showModal());

for (const b of document.querySelectorAll('.mode')) b.addEventListener('click', () => setMode(b.dataset.mode));
window.addEventListener('keydown', (e) => {
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
  if (e.ctrlKey || e.metaKey || e.altKey || document.querySelector('dialog[open]')) return;
  const i = ['1', '2', '3'].indexOf(e.key);
  if (i >= 0) setMode(MODES[i]);
  else if (e.key === 'l' || e.key === 'L') toggleLock();
  else if (e.key === '0') setView('default');
  else if (e.key === 't' || e.key === 'T') setView('top');
});

// ---------- camera views ----------

// The panel's box, counting the move log at its full height so the board is
// framed once per game instead of shifting as moves are logged.
function panelRect() {
  const r = $('panel').getBoundingClientRect();
  const log = $('log');
  if ($('hud').hidden || log.offsetParent === null) return r;
  const grow = Math.max(0, (parseFloat(getComputedStyle(log).maxHeight) || 0) - log.offsetHeight);
  const bottom = Math.min(window.innerHeight, r.bottom + grow);
  return new DOMRect(r.x, r.y, r.width, bottom - r.y);
}
new ResizeObserver(() => scene.refit()).observe($('panel'));

$('btn-lock').addEventListener('click', toggleLock);
$('btn-view-default').addEventListener('click', () => setView('default'));
$('btn-view-top').addEventListener('click', () => setView('top'));

function toggleLock() {
  scene.setLocked(!scene.locked);
  syncViewButtons();
}

function setView(view) {
  scene.setView(view);
  syncViewButtons();
}

const TOUCH = matchMedia('(pointer: coarse)').matches;

function syncViewButtons() {
  const btn = $('btn-lock');
  btn.setAttribute('aria-pressed', String(scene.locked));
  btn.querySelector('.ico').textContent = scene.locked ? '🔒' : '🔓';
  btn.querySelector('.lbl').textContent = scene.locked ? '已鎖定' : '鎖定視角';
  // A preset stays highlighted only until the user moves the camera away from it.
  $('btn-view-default').setAttribute('aria-pressed', String(scene.view === 'default' && !scene.customized));
  $('btn-view-top').setAttribute('aria-pressed', String(scene.view === 'top' && !scene.customized));
  const modes = TOUCH ? '點面板上的按鈕切換模式' : '右鍵或 1／2／3 切換模式';
  const camera = scene.locked
    ? `視角已鎖定，${TOUCH ? '點「已鎖定」' : '按 L'}解除`
    : scene.view === 'top'
      ? `俯視不能旋轉，${TOUCH ? '雙指' : '滾輪'}縮放`
      : TOUCH ? '單指拖曳旋轉視角，雙指縮放' : '拖曳旋轉視角，滾輪縮放';
  $('controls-hint').textContent = `${modes}；${camera}。`;
}
syncViewButtons();

function showSection(name) {
  for (const s of ['lobby', 'hud', 'result']) $(s).hidden = s !== name;
}

function setMode(m) {
  mode = m;
  scene.setMode(m);
  for (const b of document.querySelectorAll('.mode')) b.classList.toggle('active', b.dataset.mode === m);
}

async function startGame() {
  difficulty = document.querySelector('input[name="level"]:checked').value;
  // The AI varies its play by seed: 16 hex digits = 64 random bits.
  const seed = Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, '0')).join('');
  try {
    game = new Game(difficulty, seed);
  } catch (err) {
    const btn = $('btn-start');
    btn.textContent = `無法開始：${err.message ?? err}`;
    setTimeout(() => { btn.textContent = '開始對局'; }, 2500);
    return;
  }
  wallOwners.clear();
  scene.reset();
  $('log').replaceChildren();
  $('ai-name').textContent = LEVEL_NAMES[difficulty];
  setMode('move');
  showSection('hud');
  refresh();
  setStatus('輪到你');
  busy = false;
  scene.interactive = true;
}

// ---------- turns ----------

async function humanMove(n) {
  if (!game || busy) return;
  try {
    game.play_human(n);
  } catch (err) {
    setStatus(`不合法的走法（${err.message ?? err}）`);
    return;
  }
  busy = true;
  scene.interactive = false;
  const current = game;
  await animate(0, n);
  if (game !== current) return; // resigned during the animation
  log(0, n);
  refresh();
  if (await checkEnd()) return;

  setStatus('AI 思考中…');
  // let the status paint before the (synchronous) search runs
  await new Promise((r) => setTimeout(r, 60));
  if (game !== current) return;
  const reply = game.play_ai();
  if (reply) {
    await animate(1, reply);
    if (game !== current) return;
    log(1, reply);
  }
  refresh();
  if (await checkEnd(!reply)) return;
  if (mode !== 'move' && JSON.parse(game.state_json()).walls_left[0] === 0) setMode('move');
  setStatus('輪到你');
  busy = false;
  scene.interactive = true;
}

async function animate(player, n) {
  const c = n.charCodeAt(0) - 97;
  if (n.length === 3) {
    const r = 8 - Number(n[1]);
    wallOwners.set(n, player);
    await scene.addWall(r, c, n[2], player);
  } else {
    await scene.movePawn(player, 9 - Number(n.slice(1)), c);
  }
}

function refresh() {
  const s = JSON.parse(game.state_json());
  $('walls-0').textContent = s.walls_left[0];
  $('walls-1').textContent = s.walls_left[1];
  scene.setLegal(s.legal_pawn);
}

async function checkEnd(aiStuck = false) {
  const current = game;
  const w = game.winner();
  if (w < 0 && !aiStuck && game.ply() < 200) return false;
  scene.interactive = false;
  scene.setLegal([]);
  if (w >= 0) scene.celebrate(w);
  setStatus(w === 0 ? '你抵達終點了！' : w === 1 ? 'AI 抵達終點。' : '和局。');
  await new Promise((r) => setTimeout(r, 900));
  if (game !== current) return true; // resigned while the end-of-game pause ran
  showResult(w, aiStuck);
  return true;
}

function showResult(w, aiStuck) {
  const titles = ['勝利', '落敗'];
  $('result-title').textContent = titles[w] ?? '和局';
  $('result-msg').textContent = w === 0
    ? `你擊敗了${LEVEL_NAMES[difficulty]}，共 ${game.ply()} 手。`
    : w === 1 ? `${LEVEL_NAMES[difficulty]} 先抵達終點，共 ${game.ply()} 手。` : aiStuck ? 'AI 已無合法走步，本局以和局結束。' : '雙方都無法在步數上限內抵達終點。';
  game = null;
  showSection('result');
}

function setStatus(text) {
  $('status').textContent = text;
}

function log(player, n) {
  const li = document.createElement('li');
  li.textContent = `${player === 0 ? '你' : 'AI'} ${n}`;
  $('log').append(li);
  li.scrollIntoView({ block: 'nearest' });
}

// ---------- skins ----------

async function pieceFor(p) {
  const style = store.pieces[p];
  if (style.startsWith('custom:')) {
    try {
      const { file, ext } = await store.modelBlob(style.slice(7));
      return await scene.loadModel(file, ext);
    } catch (err) {
      skinMsg(`載入自訂模型失敗：${err.message}`);
    }
  }
  return scene.builtinPiece(style.startsWith('builtin:') ? style : 'builtin:classic', p);
}

async function applyPieces() {
  for (const p of [0, 1]) scene.setPiece(p, await pieceFor(p));
}

const validateModel = async (blob, ext) => {
  await scene.loadModel(blob, ext);
};

function renderSkinDialog() {
  for (const p of [0, 1]) {
    const sel = $(`skin-${p}`);
    sel.replaceChildren();
    const opt = (value, label) => {
      const o = document.createElement('option');
      o.value = value;
      o.textContent = label;
      sel.append(o);
    };
    for (const b of BUILTIN) opt(b.id, b.name);
    for (const s of store.skins) opt('custom:' + s.id, `★ ${s.name}`);
    sel.value = store.pieces[p];
  }
  const list = $('custom-list');
  list.replaceChildren();
  for (const s of store.skins) {
    const li = document.createElement('li');
    const label = document.createElement('span');
    label.textContent = s.name + ' ';
    const meta = document.createElement('small');
    meta.textContent = `${s.ext.toUpperCase()} · ${(s.size / 1024 / 1024).toFixed(2)} MB`;
    label.append(meta);
    const del = document.createElement('button');
    del.type = 'button';
    del.textContent = '刪除';
    del.addEventListener('click', async () => {
      await store.removeModel(s.id);
      renderSkinDialog();
      await applyPieces();
      skinMsg(`已刪除「${s.name}」`);
    });
    li.append(label, del);
    list.append(li);
  }
  const disabled = !store.available;
  for (const id of ['model-file', 'import-file', 'btn-export', 'btn-clean', 'model-name']) $(id).disabled = disabled;
  if (disabled) skinMsg('此瀏覽器不支援 OPFS：仍可使用內建樣式，但無法儲存自訂模型。');
}

function skinMsg(t) {
  $('skin-msg').textContent = t;
}

for (const p of [0, 1]) {
  $(`skin-${p}`).addEventListener('change', async (e) => {
    await store.setPiece(p, e.target.value);
    scene.setPiece(p, await pieceFor(p));
  });
}

$('model-file').addEventListener('change', async (e) => {
  const file = e.target.files[0];
  e.target.value = '';
  if (!file) return;
  skinMsg('驗證模型中…');
  try {
    const entry = await store.addModel($('model-name').value, file, validateModel);
    $('model-name').value = '';
    renderSkinDialog();
    skinMsg(`已加入「${entry.name}」，可在上方選單選用。`);
  } catch (err) {
    skinMsg(`無法加入：${err.message ?? err}`);
  }
});

$('btn-export').addEventListener('click', async () => {
  try {
    const blob = await store.exportBundle();
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `quoridor-skins-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
    skinMsg(`已匯出 ${store.skins.length} 個自訂模型與目前設定。`);
  } catch (err) {
    skinMsg(`匯出失敗：${err.message}`);
  }
});

$('import-file').addEventListener('change', async (e) => {
  const file = e.target.files[0];
  e.target.value = '';
  if (!file) return;
  skinMsg('匯入中…');
  try {
    const n = await store.importBundle(file, validateModel);
    renderSkinDialog();
    await applyPieces();
    skinMsg(`已匯入 ${n} 個模型。`);
  } catch (err) {
    skinMsg(`匯入失敗：${err.message}`);
  }
});

let cleanArmed = null;
$('btn-clean').addEventListener('click', async () => {
  const btn = $('btn-clean');
  if (!cleanArmed) {
    btn.textContent = '再按一次確認清除';
    cleanArmed = setTimeout(() => { btn.textContent = '清除全部'; cleanArmed = null; }, 3000);
    return;
  }
  clearTimeout(cleanArmed);
  cleanArmed = null;
  btn.textContent = '清除全部';
  try {
    await store.clean();
    renderSkinDialog();
    await applyPieces();
    skinMsg('已清除所有自訂模型與設定。');
  } catch (err) {
    skinMsg(`清除失敗：${err.message}`);
  }
});

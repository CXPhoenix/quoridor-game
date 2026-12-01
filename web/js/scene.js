// three.js rendering and pointer picking for the Quoridor board.
//
// Board coordinates: cell (row, col) sits at x = (col - 4) * S, z = (row - 4) * S.
// Row 8 (the human's start) is nearest the camera. Wall anchor (row, col) is
// the groove crossing between cells (row, col) and (row + 1, col + 1).

import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';

const S = 1;
const TILE = 0.84;
const GROOVE = S - TILE;
const BORDER = 0.75;
const BASE_H = 0.42;
const TILE_H = 0.12;
const TOP = BASE_H + TILE_H; // y of the tile tops
const WALL_H = 0.38;
const WALL_LEN = 2 * S - GROOVE * 0.5;
const WALL_T = GROOVE * 0.78;
const COLORS = { you: 0x7fd6ff, ai: 0xff6b5e, gold: 0xd9b26f };

const cellPos = (r, c) => new THREE.Vector3((c - 4) * S, TOP, (r - 4) * S);
const anchorPos = (r, c) => new THREE.Vector3((c - 3.5) * S, TOP, (r - 3.5) * S);

// Camera presets: unit vectors from the orbit target toward the camera.
const VIEW_DIRS = {
  wide: new THREE.Vector3(0, 12.2, 10.9).normalize(), // landscape free area
  tall: new THREE.Vector3(0, 20, 6.3).normalize(), // portrait free area: steeper, so the board reads taller
  top: new THREE.Vector3(0, 1, 1e-4).normalize(), // straight down, AI side at the top of the screen
};
const VIEW_TARGET = new THREE.Vector3(0, 0.3, 0);
// What has to stay on screen: board, wall stocks, standing pawns.
const FIT_BOX = new THREE.Box3(new THREE.Vector3(-5.95, 0, -5.35), new THREE.Vector3(5.95, TOP + 0.9, 5.35));
const FIT_MARGIN = 10; // px between the board and the UI around it

export const cellNotation = (r, c) => String.fromCharCode(97 + c) + (9 - r);
export const wallNotation = (r, c, o) => String.fromCharCode(97 + c) + (8 - r) + o;

export class BoardScene {
  constructor(canvas, callbacks) {
    // { onCell(notation), onWall(notation), wallOk(notation) -> bool, cycleMode(),
    //   obstacles() -> { top: DOMRect[], panel: DOMRect | null } — UI drawn over the canvas }
    this.cb = callbacks;
    this.mode = 'move';
    this.interactive = false;
    this.legal = new Map(); // notation -> marker mesh
    this.walls = new Map(); // notation -> mesh
    this.pawns = [null, null];
    this.pawnCells = [[8, 4], [0, 4]];
    this.tweens = [];
    this.clock = new THREE.Clock();

    const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, powerPreference: 'high-performance' });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.05;
    this.renderer = renderer;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x0d0f14);
    scene.fog = new THREE.Fog(0x0d0f14, 22, 42);
    const pmrem = new THREE.PMREMGenerator(renderer);
    scene.environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
    scene.environmentIntensity = 0.55;
    this.scene = scene;

    this.camera = new THREE.PerspectiveCamera(40, 1, 0.1, 100);
    const controls = new OrbitControls(this.camera, canvas);
    controls.target.copy(VIEW_TARGET);
    controls.enableDamping = true;
    controls.enablePan = false;
    controls.maxPolarAngle = Math.PI * 0.44;
    // A drag or zoom that actually moves the camera leaves the preset (a plain
    // click on a cell also fires 'start', so compare positions instead).
    controls.addEventListener('change', () => {
      if (this.customized || this.framing || !this.framedPos) return;
      if (this.camera.position.distanceToSquared(this.framedPos) > 1e-6) {
        this.customized = true;
        this.cb.onCustomize?.();
      }
    });
    this.controls = controls;
    this.view = null; // 'default' | 'top', set at the end of construction
    this.locked = false;
    this.customized = false;

    this.#lights();
    this.#floor();
    this.#board();
    this.#labels();
    this.#wallStocks();
    this.#ghost();

    this.raycaster = new THREE.Raycaster();
    this.pickPlane = new THREE.Plane(new THREE.Vector3(0, 1, 0), -TOP);
    this.pointer = new THREE.Vector2();
    this.#bindPointer(canvas);

    this.loader = new GLTFLoader(blockExternalUrls());
    window.addEventListener('resize', () => this.#resize());
    this.#resize();
    this.setView('default');
    renderer.setAnimationLoop(() => this.#frame());
  }

  // ---------- scene construction ----------

  #lights() {
    this.scene.add(new THREE.HemisphereLight(0xcfd8ff, 0x1a1410, 0.5));
    const key = new THREE.DirectionalLight(0xfff1dc, 2.4);
    key.position.set(-6, 14, 8);
    key.castShadow = true;
    key.shadow.mapSize.set(2048, 2048);
    key.shadow.camera.left = key.shadow.camera.bottom = -8;
    key.shadow.camera.right = key.shadow.camera.top = 8;
    key.shadow.bias = -0.0004;
    key.shadow.normalBias = 0.02;
    key.shadow.radius = 4;
    this.scene.add(key);
    const rim = new THREE.DirectionalLight(0x88aaff, 0.9);
    rim.position.set(7, 6, -9);
    this.scene.add(rim);
  }

  #floor() {
    const tex = radialTexture('#1b1e27', '#0d0f14');
    const floor = new THREE.Mesh(
      new THREE.CircleGeometry(30, 64),
      new THREE.MeshStandardMaterial({ map: tex, roughness: 0.95 })
    );
    floor.rotation.x = -Math.PI / 2;
    floor.receiveShadow = true;
    this.scene.add(floor);
  }

  #board() {
    const half = 4.5 * S + BORDER;
    const shape = roundedRect(half * 2, half * 2, 0.45);
    const baseGeo = new THREE.ExtrudeGeometry(shape, { depth: BASE_H - 0.08, bevelEnabled: true, bevelSize: 0.06, bevelThickness: 0.08, bevelSegments: 4, curveSegments: 12 });
    baseGeo.rotateX(-Math.PI / 2);
    baseGeo.translate(0, 0.0, 0);
    planarUV(baseGeo, half * 2);
    const wood = woodTexture(this.renderer);
    const base = new THREE.Mesh(baseGeo, new THREE.MeshPhysicalMaterial({ map: wood, roughness: 0.42, clearcoat: 0.6, clearcoatRoughness: 0.25, color: 0x8a5a36 }));
    base.castShadow = base.receiveShadow = true;
    this.scene.add(base);

    // groove floor: a dark inlay beneath the tiles
    const inlay = new THREE.Mesh(
      new THREE.PlaneGeometry(9 * S + GROOVE, 9 * S + GROOVE),
      new THREE.MeshStandardMaterial({ color: 0x1a120c, roughness: 0.8 })
    );
    inlay.rotation.x = -Math.PI / 2;
    inlay.position.y = BASE_H + 0.001;
    inlay.receiveShadow = true;
    this.scene.add(inlay);

    const tileShape = roundedRect(TILE, TILE, 0.07);
    const tileGeo = new THREE.ExtrudeGeometry(tileShape, { depth: TILE_H - 0.03, bevelEnabled: true, bevelSize: 0.02, bevelThickness: 0.03, bevelSegments: 3, curveSegments: 6 });
    tileGeo.rotateX(-Math.PI / 2);
    planarUV(tileGeo, TILE);
    const stone = stoneTexture();
    const tiles = new THREE.InstancedMesh(tileGeo, new THREE.MeshPhysicalMaterial({ map: stone, roughness: 0.35, clearcoat: 0.3, color: 0xffffff }), 81);
    const m = new THREE.Matrix4();
    const goalYou = new THREE.Color(0xd5efff);
    const goalAi = new THREE.Color(0xffd9d2);
    const plain = new THREE.Color(0xf2ead8);
    for (let r = 0; r < 9; r++) {
      for (let c = 0; c < 9; c++) {
        const p = cellPos(r, c);
        m.makeTranslation(p.x, BASE_H, p.z);
        tiles.setMatrixAt(r * 9 + c, m);
        tiles.setColorAt(r * 9 + c, r === 0 ? goalYou : r === 8 ? goalAi : plain);
      }
    }
    tiles.castShadow = tiles.receiveShadow = true;
    this.scene.add(tiles);

    // goal edge strips
    for (const [row, color] of [[0, COLORS.you], [8, COLORS.ai]]) {
      const strip = new THREE.Mesh(
        new THREE.BoxGeometry(9 * S, 0.02, 0.05),
        new THREE.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: 1.6 })
      );
      strip.position.set(0, BASE_H + 0.01, (row - 4) * S + (row === 0 ? -0.5 : 0.5) * S - (row === 0 ? 0.12 : -0.12));
      this.scene.add(strip);
    }

    // hover highlight
    this.hover = new THREE.Mesh(
      new THREE.PlaneGeometry(TILE * 0.98, TILE * 0.98),
      new THREE.MeshBasicMaterial({ color: COLORS.gold, transparent: true, opacity: 0.22, depthWrite: false })
    );
    this.hover.rotation.x = -Math.PI / 2;
    this.hover.visible = false;
    this.scene.add(this.hover);

    this.markerGeo = new THREE.RingGeometry(0.2, 0.3, 40);
    this.markerMat = new THREE.MeshBasicMaterial({ color: COLORS.you, transparent: true, opacity: 0.85, depthWrite: false });
  }

  #labels() {
    const mk = (text, x, z) => {
      const t = textTexture(text);
      const mesh = new THREE.Mesh(new THREE.PlaneGeometry(0.42, 0.42), new THREE.MeshBasicMaterial({ map: t, transparent: true, depthWrite: false }));
      mesh.rotation.x = -Math.PI / 2;
      mesh.position.set(x, BASE_H + 0.012, z);
      this.scene.add(mesh);
    };
    const edge = 4.5 * S + BORDER * 0.45;
    for (let c = 0; c < 9; c++) mk(String.fromCharCode(97 + c), (c - 4) * S, edge);
    for (let r = 0; r < 9; r++) mk(String(9 - r), -edge, (r - 4) * S);
  }

  #wallStocks() {
    this.wallMats = [
      new THREE.MeshPhysicalMaterial({ color: 0xb9c6d6, metalness: 0.9, roughness: 0.28, clearcoat: 0.4 }),
      new THREE.MeshPhysicalMaterial({ color: 0xc8794e, metalness: 0.9, roughness: 0.3, clearcoat: 0.4 }),
    ];
    this.wallGeo = new THREE.BoxGeometry(WALL_LEN, WALL_H, WALL_T);
    this.stocks = [[], []];
    const half = 4.5 * S + BORDER;
    for (const p of [0, 1]) {
      for (let i = 0; i < 10; i++) {
        const w = new THREE.Mesh(this.wallGeo, this.wallMats[p]);
        w.rotation.y = Math.PI / 2;
        w.scale.set(0.9, 0.9, 0.9);
        const side = p === 0 ? 1 : -1;
        w.position.set(side * (half + 0.55), WALL_H * 0.45, side * ((i - 4.5) * 0.36));
        w.castShadow = true;
        this.scene.add(w);
        this.stocks[p].push(w);
      }
    }
  }

  #ghost() {
    this.ghostOk = new THREE.MeshBasicMaterial({ color: 0x6dffb0, transparent: true, opacity: 0.5, depthWrite: false });
    this.ghostBad = new THREE.MeshBasicMaterial({ color: 0xff4d4d, transparent: true, opacity: 0.35, depthWrite: false });
    this.ghostWall = new THREE.Mesh(this.wallGeo, this.ghostOk);
    this.ghostWall.visible = false;
    this.scene.add(this.ghostWall);
  }

  // ---------- pieces ----------

  /** Replaces player `p`'s piece with `object` (already normalised). */
  setPiece(p, object) {
    const old = this.pawns[p];
    if (old) {
      object.position.copy(old.position);
      this.scene.remove(old);
      disposeTree(old);
    } else {
      object.position.copy(cellPos(...this.pawnCells[p]));
    }
    object.traverse((o) => {
      if (o.isMesh) o.castShadow = o.receiveShadow = true;
    });
    this.pawns[p] = object;
    this.scene.add(object);
  }

  builtinPiece(style, p) {
    const color = p === 0 ? COLORS.you : COLORS.ai;
    const g = new THREE.Group();
    if (style === 'builtin:crystal') {
      const geo = new THREE.OctahedronGeometry(0.3, 0);
      geo.scale(1, 1.55, 1);
      const m = new THREE.Mesh(geo, new THREE.MeshPhysicalMaterial({ color, transmission: 0.85, thickness: 0.6, roughness: 0.05, ior: 1.6, iridescence: 0.4, emissive: color, emissiveIntensity: 0.15 }));
      m.position.y = 0.5;
      g.add(m, pedestal(color));
    } else if (style === 'builtin:orb') {
      const m = new THREE.Mesh(new THREE.SphereGeometry(0.27, 48, 32), new THREE.MeshPhysicalMaterial({ color, metalness: 1, roughness: 0.12, clearcoat: 1 }));
      m.position.y = 0.36;
      g.add(m, pedestal(color));
    } else if (style === 'builtin:knight') {
      const mat = new THREE.MeshPhysicalMaterial({ color, roughness: 0.3, metalness: 0.2, clearcoat: 0.8 });
      const body = new THREE.Mesh(new THREE.CylinderGeometry(0.2, 0.3, 0.55, 8), mat);
      body.position.y = 0.3;
      const crown = new THREE.Mesh(new THREE.CylinderGeometry(0.26, 0.22, 0.14, 8), mat);
      crown.position.y = 0.63;
      g.add(body, crown);
      for (let i = 0; i < 4; i++) {
        const t = new THREE.Mesh(new THREE.BoxGeometry(0.1, 0.1, 0.1), mat);
        const a = (i / 4) * Math.PI * 2;
        t.position.set(Math.cos(a) * 0.19, 0.74, Math.sin(a) * 0.19);
        g.add(t);
      }
    } else {
      const pts = [[0, 0], [0.32, 0], [0.32, 0.05], [0.26, 0.1], [0.18, 0.16], [0.13, 0.32], [0.11, 0.46], [0.18, 0.5], [0.12, 0.54], [0.17, 0.62], [0.17, 0.72], [0.1, 0.8], [0, 0.82]].map(([x, y]) => new THREE.Vector2(x, y));
      const m = new THREE.Mesh(new THREE.LatheGeometry(pts, 48), new THREE.MeshPhysicalMaterial({ color, roughness: 0.22, clearcoat: 1, clearcoatRoughness: 0.1, sheen: 0.4 }));
      g.add(m);
    }
    return g;
  }

  /** Parses a .glb/.gltf blob; resolves to a normalised Group. Rejects on bad files. */
  async loadModel(blob, ext) {
    const data = ext === 'gltf' ? await blob.text() : await blob.arrayBuffer();
    let gltf;
    try {
      gltf = await new Promise((resolve, reject) => this.loader.parse(data, '', resolve, reject));
    } catch {
      throw new Error('無法解析模型檔，請確認是有效的 glTF 2.0（.glb／.gltf）');
    }
    const root = gltf.scene || gltf.scenes?.[0];
    let meshes = 0;
    root?.traverse((o) => { if (o.isMesh) meshes++; });
    if (!root || meshes === 0) throw new Error('模型裡沒有任何 mesh');
    return normalise(root);
  }

  // ---------- state sync ----------

  movePawn(p, r, c, animate = true) {
    this.pawnCells[p] = [r, c];
    const piece = this.pawns[p];
    if (!piece) return Promise.resolve();
    const to = cellPos(r, c);
    if (!animate) {
      piece.position.copy(to);
      return Promise.resolve();
    }
    const from = piece.position.clone();
    return this.#tween(380, (t) => {
      const e = easeInOut(t);
      piece.position.lerpVectors(from, to, e);
      piece.position.y = TOP + Math.sin(Math.PI * t) * 0.45;
    });
  }

  addWall(r, c, o, owner, animate = true) {
    const key = wallNotation(r, c, o);
    if (this.walls.has(key)) return Promise.resolve();
    const w = new THREE.Mesh(this.wallGeo, this.wallMats[owner]);
    const p = anchorPos(r, c);
    if (o === 'v') w.rotation.y = Math.PI / 2;
    w.castShadow = w.receiveShadow = true;
    this.walls.set(key, w);
    this.scene.add(w);
    const stock = this.stocks[owner].pop();
    if (stock) this.scene.remove(stock);
    const y = BASE_H + WALL_H / 2 + 0.005;
    if (!animate) {
      w.position.set(p.x, y, p.z);
      return Promise.resolve();
    }
    return this.#tween(320, (t) => {
      w.position.set(p.x, y + (1 - easeOutBounce(t)) * 1.6, p.z);
    });
  }

  setLegal(list) {
    for (const mk of this.legal.values()) this.scene.remove(mk);
    this.legal.clear();
    for (const n of list) {
      const c = n.charCodeAt(0) - 97;
      const r = 9 - Number(n.slice(1));
      const mk = new THREE.Mesh(this.markerGeo, this.markerMat);
      mk.rotation.x = -Math.PI / 2;
      mk.position.copy(cellPos(r, c)).setY(TOP + 0.006);
      this.scene.add(mk);
      this.legal.set(n, mk);
    }
    this.legal.forEach((mk) => (mk.visible = this.mode === 'move'));
  }

  setMode(mode) {
    this.mode = mode;
    this.legal.forEach((mk) => (mk.visible = mode === 'move'));
    this.ghostWall.visible = false;
    this.hover.visible = false;
  }

  reset() {
    for (const w of this.walls.values()) this.scene.remove(w);
    this.walls.clear();
    for (const p of [0, 1]) {
      for (const s of this.stocks[p]) this.scene.remove(s);
    }
    this.#wallStocks();
    this.setLegal([]);
    this.movePawn(0, 8, 4, false);
    this.movePawn(1, 0, 4, false);
  }

  celebrate(p) {
    const piece = this.pawns[p];
    if (!piece) return;
    const y0 = piece.position.y;
    this.#tween(1600, (t) => {
      piece.position.y = y0 + Math.abs(Math.sin(t * Math.PI * 3)) * 0.5 * (1 - t);
      piece.rotation.y = t * Math.PI * 4;
    });
  }

  // ---------- picking ----------

  #bindPointer(canvas) {
    let down = null;
    canvas.addEventListener('pointerdown', (e) => (down = { x: e.clientX, y: e.clientY, button: e.button }));
    canvas.addEventListener('pointermove', (e) => this.#hoverAt(e));
    canvas.addEventListener('pointerleave', () => {
      this.hover.visible = false;
      this.ghostWall.visible = false;
    });
    canvas.addEventListener('pointerup', (e) => {
      if (!down || down.button !== 0) return;
      const moved = Math.hypot(e.clientX - down.x, e.clientY - down.y);
      down = null;
      if (moved < 7) this.#clickAt(e);
    });
    canvas.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      this.cb.cycleMode();
    });
  }

  #boardPoint(e) {
    const rect = this.renderer.domElement.getBoundingClientRect();
    this.pointer.set(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
    this.raycaster.setFromCamera(this.pointer, this.camera);
    const hit = new THREE.Vector3();
    if (!this.raycaster.ray.intersectPlane(this.pickPlane, hit)) return null;
    const fx = hit.x / S + 4;
    const fz = hit.z / S + 4;
    if (fx < -0.6 || fx > 8.6 || fz < -0.6 || fz > 8.6) return null;
    return { fx, fz };
  }

  #target(e) {
    const p = this.#boardPoint(e);
    if (!p) return null;
    if (this.mode === 'move') {
      const r = Math.round(p.fz);
      const c = Math.round(p.fx);
      if (r < 0 || r > 8 || c < 0 || c > 8) return null;
      return { kind: 'cell', r, c, n: cellNotation(r, c) };
    }
    const r = clamp(Math.round(p.fz - 0.5), 0, 7);
    const c = clamp(Math.round(p.fx - 0.5), 0, 7);
    return { kind: 'wall', r, c, n: wallNotation(r, c, this.mode) };
  }

  #hoverAt(e) {
    if (!this.interactive) {
      this.hover.visible = this.ghostWall.visible = false;
      return;
    }
    const t = this.#target(e);
    this.hover.visible = this.ghostWall.visible = false;
    this.renderer.domElement.style.cursor = 'default';
    if (!t) return;
    if (t.kind === 'cell') {
      if (this.legal.has(t.n)) {
        this.hover.position.copy(cellPos(t.r, t.c)).setY(TOP + 0.004);
        this.hover.visible = true;
        this.renderer.domElement.style.cursor = 'pointer';
      }
    } else {
      const ok = this.cb.wallOk(t.n);
      const p = anchorPos(t.r, t.c);
      this.ghostWall.material = ok ? this.ghostOk : this.ghostBad;
      this.ghostWall.rotation.y = this.mode === 'v' ? Math.PI / 2 : 0;
      this.ghostWall.position.set(p.x, BASE_H + WALL_H / 2 + 0.01, p.z);
      this.ghostWall.visible = true;
      if (ok) this.renderer.domElement.style.cursor = 'pointer';
    }
  }

  #clickAt(e) {
    if (!this.interactive) return;
    const t = this.#target(e);
    if (!t) return;
    if (t.kind === 'cell' && this.legal.has(t.n)) this.cb.onCell(t.n);
    else if (t.kind === 'wall' && this.cb.wallOk(t.n)) {
      this.ghostWall.visible = false;
      this.cb.onWall(t.n);
    }
  }

  // ---------- loop ----------

  #tween(ms, fn) {
    return new Promise((resolve) => this.tweens.push({ start: performance.now(), ms, fn, resolve }));
  }

  #frame() {
    const now = performance.now();
    this.tweens = this.tweens.filter((tw) => {
      const t = Math.min(1, (now - tw.start) / tw.ms);
      tw.fn(t);
      if (t >= 1) tw.resolve();
      return t < 1;
    });
    const pulse = 0.55 + Math.sin(now / 260) * 0.3;
    this.markerMat.opacity = pulse;
    this.controls.update();
    // Fog starts just past the board whatever the camera distance, so far views stay lit.
    const dist = this.camera.position.distanceTo(this.controls.target);
    this.scene.fog.near = dist + 6;
    this.scene.fog.far = dist + 26;
    this.renderer.render(this.scene, this.camera);
  }

  #resize() {
    const w = window.innerWidth;
    const h = window.innerHeight;
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    // A new window shape (e.g. a phone turning) always re-frames the board,
    // keeping the user's angle if they rotated, even while locked.
    if (this.view) this.refit({ force: true });
  }

  // ---------- views ----------

  /** Switches to a preset view ('default' or 'top') and frames the board in it. */
  setView(view) {
    this.view = view;
    this.customized = false;
    // The top-down view cannot rotate; zoom stays available unless locked.
    this.controls.enableRotate = view !== 'top';
    this.#frameBoard(this.#presetDir());
  }

  /**
   * Blocks the user's rotate and zoom, freezing the current angle, or releases it.
   * Automatic re-framing (window or panel size changes) still runs, at the same angle.
   */
  setLocked(locked) {
    this.locked = locked;
    this.controls.enabled = !locked;
    if (locked) {
      // Freeze exactly at the angle on screen, discarding any glide still in progress.
      const pos = this.camera.position.clone();
      this.#stopMotion();
      this.camera.position.copy(pos);
      this.#stopMotion();
    }
  }

  /**
   * Ends any damping glide. With damping off, OrbitControls.update() applies the
   * whole remaining delta and then clears it, so call this before placing the camera.
   */
  #stopMotion() {
    const damping = this.controls.enableDamping;
    this.controls.enableDamping = false;
    this.controls.update();
    this.controls.enableDamping = damping;
  }

  /**
   * Re-frames the board after the UI around it changed size, keeping the
   * user's angle if they rotated (locking only blocks the user's own input).
   * Without `force`, a change that leaves the free area as it was is ignored.
   */
  refit({ force = false } = {}) {
    const dir = this.customized
      ? this.camera.position.clone().sub(this.controls.target).normalize()
      : this.#presetDir();
    // Ignore UI size jitter that leaves the free area as it was.
    const r = this.#freeRect(dir);
    const last = this.lastRect;
    if (!force && last && Math.abs(r.x - last.x) + Math.abs(r.y - last.y) + Math.abs(r.w - last.w) + Math.abs(r.h - last.h) < 4) return;
    this.#frameBoard(dir);
  }

  #presetDir() {
    if (this.view === 'top') return VIEW_DIRS.top;
    const r = this.#freeRect(VIEW_DIRS.wide);
    return r.w / r.h < 0.8 ? VIEW_DIRS.tall : VIEW_DIRS.wide;
  }

  /** Puts the camera along `dir` so the whole board fits the screen area not covered by UI. */
  #frameBoard(dir) {
    this.framing = true;
    this.#stopMotion(); // consume any glide first, or it would land on top of the preset
    const r = this.#freeRect(dir);
    const d = this.#fitDistance(dir, r);
    this.lastRect = r;
    this.#place(dir, r, d);
    this.controls.minDistance = Math.min(8, d * 0.6);
    this.controls.maxDistance = Math.max(26, d * 1.6);
    this.#stopMotion(); // nothing left to apply: syncs OrbitControls with the new position
    this.framedPos = this.camera.position.clone();
    this.framing = false;
  }

  /** Aims `cam` at the board from distance `d` along `dir`, centred on the free area `r`. */
  #aim(cam, dir, r, d) {
    const W = window.innerWidth;
    const H = window.innerHeight;
    cam.position.copy(VIEW_TARGET).addScaledVector(dir, d);
    cam.lookAt(VIEW_TARGET);
    // Shift the projection centre to the middle of the free area.
    cam.setViewOffset(W, H, W / 2 - (r.x + r.w / 2), H / 2 - (r.y + r.h / 2), W, H);
    cam.updateMatrixWorld();
  }

  #place(dir, r, d) {
    this.controls.target.copy(VIEW_TARGET);
    this.#aim(this.camera, dir, r, d);
  }

  /** Whether the board fits `r` from distance `d`, tested on a scratch camera so the real one never moves. */
  #fits(dir, r, d) {
    const probe = (this.probe ??= new THREE.PerspectiveCamera());
    probe.fov = this.camera.fov;
    probe.aspect = this.camera.aspect;
    probe.near = this.camera.near;
    probe.far = this.camera.far;
    this.#aim(probe, dir, r, d);
    const W = window.innerWidth;
    const H = window.innerHeight;
    const v = new THREE.Vector3();
    for (let i = 0; i < 8; i++) {
      v.set(i & 1 ? FIT_BOX.max.x : FIT_BOX.min.x, i & 2 ? FIT_BOX.max.y : FIT_BOX.min.y, i & 4 ? FIT_BOX.max.z : FIT_BOX.min.z).project(probe);
      const x = ((v.x + 1) / 2) * W;
      const y = ((1 - v.y) / 2) * H;
      if (v.z > 1 || x < r.x || x > r.x + r.w || y < r.y || y > r.y + r.h) return false;
    }
    return true;
  }

  #fitDistance(dir, r) {
    let lo = 4;
    let hi = 90;
    if (!this.#fits(dir, r, hi)) return hi; // free area too small to fit: farthest allowed
    for (let i = 0; i < 24; i++) {
      const mid = (lo + hi) / 2;
      if (this.#fits(dir, r, mid)) hi = mid;
      else lo = mid;
    }
    return hi;
  }

  /**
   * The largest screen rectangle clear of the UI: below the top bar, and beside,
   * below or above the panel depending on where the panel sits.
   */
  #freeRect(dir) {
    const W = window.innerWidth;
    const H = window.innerHeight;
    const ob = this.cb.obstacles?.() ?? { top: [], panel: null };
    const top = Math.min(H * 0.4, Math.max(0, ...ob.top.map((b) => b.bottom)));
    const p = ob.panel;
    const m = FIT_MARGIN;
    const rect = (x, y, x2, y2) => ({ x: x + m, y: y + m, w: Math.max(40, x2 - x - 2 * m), h: Math.max(40, y2 - y - 2 * m) });
    if (!p || p.width === 0) return rect(0, top, W, H);
    if (p.width > W * 0.6) {
      // bottom sheet (phones): the area above it
      return p.top > H / 2 ? rect(0, top, W, p.top) : rect(0, Math.max(top, p.bottom), W, H);
    }
    // side panel: the column left of it, or the strip under it, whichever shows the board larger
    const left = rect(0, top, p.left, H);
    const below = rect(0, Math.max(top, p.bottom), W, H);
    return this.#fitDistance(dir, left) <= this.#fitDistance(dir, below) ? left : below;
  }
}

// ---------- helpers ----------

function clamp(v, lo, hi) {
  return Math.max(lo, Math.min(hi, v));
}
function easeInOut(t) {
  return t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
}
function easeOutBounce(t) {
  const n = 7.5625, d = 2.75;
  if (t < 1 / d) return n * t * t;
  if (t < 2 / d) return n * (t -= 1.5 / d) * t + 0.75;
  if (t < 2.5 / d) return n * (t -= 2.25 / d) * t + 0.9375;
  return n * (t -= 2.625 / d) * t + 0.984375;
}

function pedestal(color) {
  const m = new THREE.Mesh(new THREE.CylinderGeometry(0.26, 0.3, 0.1, 40), new THREE.MeshPhysicalMaterial({ color: 0x23252b, metalness: 0.6, roughness: 0.35 }));
  m.position.y = 0.05;
  const ring = new THREE.Mesh(new THREE.TorusGeometry(0.27, 0.015, 8, 48), new THREE.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: 1.2 }));
  ring.rotation.x = Math.PI / 2;
  ring.position.y = 0.1;
  const g = new THREE.Group();
  g.add(m, ring);
  return g;
}

function normalise(root) {
  const box = new THREE.Box3().setFromObject(root);
  const size = box.getSize(new THREE.Vector3());
  const scale = Math.min(0.85 / Math.max(size.y, 1e-6), 0.7 / Math.max(size.x, size.z, 1e-6));
  root.scale.multiplyScalar(scale);
  const b2 = new THREE.Box3().setFromObject(root);
  const center = b2.getCenter(new THREE.Vector3());
  root.position.sub(new THREE.Vector3(center.x, b2.min.y, center.z));
  const g = new THREE.Group();
  g.add(root);
  return g;
}

function disposeTree(obj) {
  obj.traverse((o) => {
    if (!o.isMesh) return;
    o.geometry?.dispose();
    const mats = Array.isArray(o.material) ? o.material : [o.material];
    for (const m of mats) {
      for (const v of Object.values(m || {})) if (v && v.isTexture) v.dispose();
      m?.dispose();
    }
  });
}

/** Uploaded glTF files may only reference embedded data, never the network. */
function blockExternalUrls() {
  const mgr = new THREE.LoadingManager();
  mgr.setURLModifier((url) => (url.startsWith('data:') || url.startsWith('blob:') ? url : 'data:application/octet-stream;base64,'));
  return mgr;
}

function roundedRect(w, h, r) {
  const s = new THREE.Shape();
  const x = -w / 2, y = -h / 2;
  s.moveTo(x + r, y);
  s.lineTo(x + w - r, y);
  s.quadraticCurveTo(x + w, y, x + w, y + r);
  s.lineTo(x + w, y + h - r);
  s.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  s.lineTo(x + r, y + h);
  s.quadraticCurveTo(x, y + h, x, y + h - r);
  s.lineTo(x, y + r);
  s.quadraticCurveTo(x, y, x + r, y);
  return s;
}

/** Top-down planar UVs so textures map cleanly onto extruded shapes. */
function planarUV(geo, extent) {
  const pos = geo.attributes.position;
  const uv = new Float32Array(pos.count * 2);
  for (let i = 0; i < pos.count; i++) {
    uv[2 * i] = pos.getX(i) / extent + 0.5;
    uv[2 * i + 1] = pos.getZ(i) / extent + 0.5;
  }
  geo.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
}

function canvasTex(size, draw, srgb = true) {
  const c = document.createElement('canvas');
  c.width = c.height = size;
  draw(c.getContext('2d'), size);
  const t = new THREE.CanvasTexture(c);
  if (srgb) t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = 8;
  return t;
}

function woodTexture(renderer) {
  const t = canvasTex(1024, (g, n) => {
    g.fillStyle = '#6b4127';
    g.fillRect(0, 0, n, n);
    for (let i = 0; i < 260; i++) {
      const y = Math.random() * n;
      const amp = 4 + Math.random() * 14;
      const freq = 0.004 + Math.random() * 0.01;
      g.strokeStyle = `rgba(${Math.random() < 0.5 ? '40,22,12' : '150,100,60'},${0.08 + Math.random() * 0.18})`;
      g.lineWidth = 0.6 + Math.random() * 2.4;
      g.beginPath();
      for (let x = 0; x <= n; x += 8) g.lineTo(x, y + Math.sin(x * freq + i) * amp);
      g.stroke();
    }
  });
  t.anisotropy = renderer.capabilities.getMaxAnisotropy();
  return t;
}

function stoneTexture() {
  return canvasTex(256, (g, n) => {
    g.fillStyle = '#f3ecdc';
    g.fillRect(0, 0, n, n);
    for (let i = 0; i < 1800; i++) {
      g.fillStyle = `rgba(${120 + Math.random() * 60},${110 + Math.random() * 50},${90 + Math.random() * 40},${Math.random() * 0.09})`;
      const r = Math.random() * 3;
      g.beginPath();
      g.arc(Math.random() * n, Math.random() * n, r, 0, Math.PI * 2);
      g.fill();
    }
    g.strokeStyle = 'rgba(140,120,95,0.12)';
    for (let i = 0; i < 6; i++) {
      g.lineWidth = Math.random() * 1.5;
      g.beginPath();
      g.moveTo(Math.random() * n, 0);
      g.bezierCurveTo(Math.random() * n, n * 0.3, Math.random() * n, n * 0.6, Math.random() * n, n);
      g.stroke();
    }
  });
}

function radialTexture(inner, outer) {
  return canvasTex(512, (g, n) => {
    const grd = g.createRadialGradient(n / 2, n / 2, 0, n / 2, n / 2, n / 2);
    grd.addColorStop(0, inner);
    grd.addColorStop(1, outer);
    g.fillStyle = grd;
    g.fillRect(0, 0, n, n);
  });
}

function textTexture(text) {
  return canvasTex(128, (g, n) => {
    g.fillStyle = 'rgba(240,220,180,0.85)';
    g.font = '600 72px system-ui, sans-serif';
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    g.fillText(text, n / 2, n / 2 + 4);
  });
}

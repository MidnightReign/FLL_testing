// 3D bathymetric cross-section view (three.js) with a 2D canvas fallback.
import * as THREE from 'three';
import { OrbitControls } from '../vendor/OrbitControls.js';
import { getTransect, getJSON } from './api.js';
import { colorFor, rgbFor, formatValue, formatTime } from './catalog.js';
import {
  latestPerKey, toScene, uncertaintyOpacity, estimateBottom, idwGrid, niceTicks, defaultExaggeration, mergeBottom,
} from './sectionmath.js';
import { gapFor } from './gaps.js';
import { rate, RATINGS } from './rating.js';
import { $, h, renderLegend, cssVar } from './ui.js';

const FLOOR_COLOR = 0x8d6e4b; // sensor-based estimate
const BATHY_COLOR = 0x4b6584; // published bathymetry (slate blue-gray, distinct from the estimate)
const BATHY_CSS = '#4b6584';

export function createSectionView(ctx) {
  const { state } = ctx;
  let data = null; // transect API response
  let bathy = null; // bathymetry profile response (null when unavailable)
  let bathyInfo = null; // last bathymetry response, even without depths
  let floorNotice = null; // warning about the bathymetric floor, shown with the scene
  let model = null; // derived per-render values
  let exagUser = false;
  let useFallback = new URLSearchParams(location.search).has('nowebgl');
  let gl = null; // { renderer, scene, camera, controls, content, raycaster, pickables, sphereGeo }
  let needsFrame = true;
  let renderQueued = false;
  let loadSeq = 0;
  let hovered = null;
  let screenPts = []; // 2D fallback hit targets

  const stage = $('s-stage');
  const tip = $('s-tip');

  // ---------- helpers ----------
  const exag = () => Number($('s-exag').value) || 1;

  function showMessage(text, button) {
    const m = $('s-msg');
    if (!text) { m.hidden = true; return; }
    m.hidden = false;
    m.replaceChildren(h('div', {}, text), button ? h('div', { style: 'margin-top:10px' }, button) : '');
  }

  function notice(text) {
    const n = $('s-notice');
    n.hidden = !text;
    n.textContent = text || '';
  }

  // ---------- data ----------
  async function reload() {
    const seq = ++loadSeq;
    const f = ctx.filters();
    const t = state.transect;
    if (!t) {
      data = null;
      showMessage('Draw a line across the water on the map first, then come back to see a slice of the water along it.',
        h('button', { class: 'primary', onclick: () => ctx.openMap() }, 'Go to the map'));
      rebuild();
      return;
    }
    if (!f.type) return;
    ctx.status('Loading…');
    try {
      const [j, b] = await Promise.all([
        getTransect({
          ...t, buffer_m: state.buffer, type: f.type, from: f.from, depth_min: f.depth_min, depth_max: f.depth_max,
        }),
        // bathymetry is optional: any failure just means the sensor-based estimate is used
        getJSON('bathymetry/profile', { ...t, samples: 200 }).catch(() => null),
      ]);
      if (seq !== loadSeq) return;
      data = j;
      bathy = b && b.covered ? b : null;
      bathyInfo = b; // kept to explain why no bathymetric floor is shown
      ctx.status(j.truncated ? 'Very many readings matched; showing a sample.' : '', j.truncated);
      if (!exagUser) {
        const maxD = Math.max(1, ...j.observations.map((o) => o.depth));
        $('s-exag').value = defaultExaggeration(j.length_m, maxD);
      }
      needsFrame = true;
      rebuild();
      ctx.dataChanged();
    } catch (e) {
      if (seq === loadSeq) ctx.status('Could not load data: ' + e.message, true);
    }
  }

  function timeRange() {
    if (!data || !data.observations.length) return null;
    let min = Infinity;
    for (const o of data.observations) min = Math.min(min, o.ts);
    return [min, Date.now() / 1000];
  }

  // ---------- derive + dispatch ----------
  function rebuild() {
    $('s-exag-val').textContent = '×' + exag();
    $('s-badge').hidden = !$('s-interp').checked || !data;
    if (!data) { $('s-bottom').hidden = true; model = null; clearContent(); clear2D(); renderLegend($('legend-section'), ctx.scaleFor([]), [], ctx.openColors); return; }
    if (!data.observations.length) {
      model = null; clearContent(); clear2D();
      showMessage('No readings found along this line for these choices. Try a wider strip, a longer time period, or draw the line closer to the sensors.');
      renderLegend($('legend-section'), ctx.scaleFor([]), [], ctx.openColors);
      return;
    }
    const asOf = state.asOf ?? Date.now() / 1000;
    const latest = latestPerKey(data.observations, asOf, (p) => `${p.device_id}|${p.depth}`);
    // only readings recent enough count; a silent sensor is drawn once, as "no reading"
    const times = new Map();
    for (const o of data.observations) times.set(o.device_id, [...(times.get(o.device_id) || []), o.ts]);
    const gap = new Map([...times].map(([d, ts]) => [d, gapFor(ts)]));
    const pts = latest.filter((p) => asOf - p.ts <= gap.get(p.device_id));
    const current = new Set(pts.map((p) => p.device_id));
    const silent = new Map();
    for (const p of latest) {
      if (!current.has(p.device_id) && !(silent.get(p.device_id)?.ts >= p.ts)) silent.set(p.device_id, p);
    }
    const missing = [...silent.values()];
    if (!latest.length) {
      model = null; clearContent(); clear2D();
      showMessage('There are no readings this early. Move the time slider forward.');
      return;
    }
    showMessage(null);
    const scale = ctx.scaleFor(pts.map((p) => p.mean), data.observations.map((p) => p.mean));
    state.scale = scale;
    const upTo = data.observations.filter((p) => p.ts <= asOf);
    const bottom = mergeBottom(bathy?.samples, estimateBottom(upTo, data.length_m), data.length_m, pts);
    const maxDepth = Math.max(1, ...pts.map((p) => p.depth), ...missing.map((p) => p.depth), ...bottom.samples.map((s) => s.depth));
    model = { pts, missing, scale, bottom, maxDepth, L: data.length_m, buffer: data.buffer_m };
    renderLegend($('legend-section'), scale, [
      missing.length ? h('span', {}, h('span', { class: 'swatch hollow' }), `Gray outline = no reading at this time (${missing.length})`) : '',
      'Fainter dots = more variable readings.',
      bottom.coverage !== 'full'
        ? h('span', {}, h('span', { class: 'swatch', style: 'background:#8d6e4b' }), 'Floor estimated from the deepest sensors; faded or dashed where sensors are far apart.')
        : '',
      bottom.coverage !== 'none'
        ? h('span', {}, h('span', { class: 'swatch', style: `background:${BATHY_CSS}` }), 'Floor from published bathymetry (see label).')
        : '',
    ].filter(Boolean), ctx.openColors);
    bottomLabel(bottom);

    if (!useFallback) initGL();
    if (useFallback) { buildFallback(); } else { buildScene(); }
  }

  function bottomLabel(bottom) {
    const el = $('s-bottom');
    if (!bathy || bottom.coverage === 'none') {
      el.hidden = false;
      const why = bathyInfo?.availability === 'no_depth'
        ? `bathymetry was downloaded (${(bathyInfo.sources || []).map((s) => `${s.dataset || s.name}, ~${Math.round(s.res_m)} m grid`).join('; ')}) but it only records the water surface here, not the bed`
        : 'no bathymetry has been downloaded for this line';
      el.replaceChildren(h('strong', {}, 'Floor: '), `estimated from sensors (${why}).`);
      floorNotice = null;
      return;
    }
    const src = bathy.sources || [];
    const ref = bathy.reference;
    const refText = ref.kind === 'override' ? `water level set to ${formatValue(ref.level_m, null)} m`
      : ref.kind === 'sensors' ? `water level estimated from ${ref.n_sensors} sensor${ref.n_sensors > 1 ? 's' : ''} that report the bottom`
      : 'depths below mean sea level';
    el.hidden = false;
    el.replaceChildren(
      h('div', {}, h('strong', {}, 'Floor: '), bottom.coverage === 'full' ? 'from bathymetry' : 'from bathymetry where available, estimated from sensors elsewhere',
        ` (${src.map((s) => `${s.dataset || s.name}, ~${Math.round(s.res_m)} m grid`).join('; ')}; ${refText}).`),
      h('div', { class: 'attr' }, [...new Set(src.map((s) => s.attribution).filter(Boolean))].join(' · ')),
    );
    floorNotice = (bottom.deeper.length
      ? `${bottom.deeper.length} reading${bottom.deeper.length > 1 ? 's are' : ' is'} deeper than the bathymetric floor, so the bathymetry may be inaccurate here (coarse grids miss narrow channels).`
      : null);
  }

  // ---------- WebGL ----------
  function initGL() {
    if (gl || useFallback) return;
    let renderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
      if (!renderer.getContext()) throw new Error('no context');
    } catch {
      useFallback = true;
      return;
    }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setClearColor(0x000000, 0);
    $('gl').appendChild(renderer.domElement);
    const camera = new THREE.PerspectiveCamera(45, 1, 1, 1e7);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.screenSpacePanning = true;
    controls.addEventListener('change', requestRender);
    const scene = new THREE.Scene();
    const content = new THREE.Group();
    scene.add(content);
    gl = {
      renderer, scene, camera, controls, content, raycaster: new THREE.Raycaster(), pickables: [],
      sphereGeo: new THREE.SphereGeometry(1, 18, 12),
    };
    gl.sphereGeo.userData.shared = true; // reused by every point; never disposed with the scene
    const el = renderer.domElement;
    let down = null;
    el.addEventListener('pointerdown', (e) => { down = { x: e.clientX, y: e.clientY }; });
    el.addEventListener('pointerup', (e) => {
      if (down && Math.hypot(e.clientX - down.x, e.clientY - down.y) < 6) pick(e);
      down = null;
    });
    el.addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse' && e.buttons === 0) pick(e); });
    el.addEventListener('pointerleave', () => setHover(null));
    new ResizeObserver(resize).observe(stage);
    resize();
  }

  function resize() {
    const w = stage.clientWidth;
    const hgt = stage.clientHeight;
    if (!w || !hgt) return;
    if (gl) {
      gl.renderer.setSize(w, hgt);
      gl.camera.aspect = w / hgt;
      gl.camera.updateProjectionMatrix();
      requestRender();
    }
    if (useFallback && model) draw2D();
  }

  function requestRender() {
    if (renderQueued || !gl) return;
    renderQueued = true;
    requestAnimationFrame(() => {
      renderQueued = false;
      gl.renderer.render(gl.scene, gl.camera);
    });
  }

  function disposeObject(o) {
    o.traverse((c) => {
      if (c.geometry && !c.geometry.userData.shared) c.geometry.dispose();
      const mats = c.material ? [].concat(c.material) : [];
      for (const m of mats) { if (m.map) m.map.dispose(); m.dispose(); }
    });
  }

  function clearContent() {
    if (!gl) return;
    for (const c of [...gl.content.children]) { gl.content.remove(c); disposeObject(c); }
    gl.pickables = [];
    hovered = null;
    requestRender();
  }

  function labelSprite(text, size, color) {
    const c = document.createElement('canvas');
    const g = c.getContext('2d');
    const font = '600 34px system-ui, sans-serif';
    g.font = font;
    c.width = Math.max(256, Math.ceil(g.measureText(text).width) + 16); c.height = 64; // resizing resets the font
    g.font = font;
    g.textAlign = 'center'; g.textBaseline = 'middle';
    g.fillStyle = color;
    g.fillText(text, c.width / 2, 34);
    const sp = new THREE.Sprite(new THREE.SpriteMaterial({ map: new THREE.CanvasTexture(c), transparent: true, depthTest: false }));
    sp.scale.set((size * c.width) / 64, size, 1);
    sp.renderOrder = 10;
    return sp;
  }

  function lines(pairs, color, opacity = 1, dashed = null) {
    const geo = new THREE.BufferGeometry().setFromPoints(pairs);
    const mat = dashed
      ? new THREE.LineDashedMaterial({ color, transparent: opacity < 1, opacity, dashSize: dashed, gapSize: dashed * 0.8 })
      : new THREE.LineBasicMaterial({ color, transparent: opacity < 1, opacity });
    const l = new THREE.LineSegments(geo, mat);
    if (dashed) l.computeLineDistances();
    return l;
  }

  function buildScene() {
    $('gl').hidden = false;
    $('s-2d').hidden = true;
    notice(floorNotice);
    clearContent();
    const { pts, missing, scale, bottom, maxDepth, L, buffer } = model;
    const ex = exag();
    const H = maxDepth * ex;
    const W = 2 * buffer;
    const span = Math.max(L, H, W);
    const V = (x, y, z) => new THREE.Vector3(x, y, z);
    const text = cssVar('--text') || '#222';
    const muted = cssVar('--muted') || '#667';
    const G = gl.content;

    // water volume outline + surface
    const box = new THREE.LineSegments(new THREE.EdgesGeometry(new THREE.BoxGeometry(L, H, W)),
      new THREE.LineBasicMaterial({ color: new THREE.Color(muted), transparent: true, opacity: 0.7 }));
    box.position.set(L / 2, -H / 2, 0);
    G.add(box);
    const surface = new THREE.Mesh(new THREE.PlaneGeometry(L, W),
      new THREE.MeshBasicMaterial({ color: 0x4aa3d8, transparent: true, opacity: 0.16, side: THREE.DoubleSide, depthWrite: false }));
    surface.rotation.x = -Math.PI / 2;
    surface.position.set(L / 2, 0, 0);
    G.add(surface);

    // grid on the back wall + tick labels on the front edges
    const along = niceTicks(L, 6);
    const depths = niceTicks(maxDepth, 5);
    const grid = [];
    for (const x of along) grid.push(V(x, 0, -buffer), V(x, -H, -buffer));
    for (const d of depths) grid.push(V(0, -d * ex, -buffer), V(L, -d * ex, -buffer));
    G.add(lines(grid, new THREE.Color(muted), 0.25));
    const ls = span * 0.03;
    for (const x of along) {
      const s = labelSprite(`${x} m`, ls, text);
      s.position.set(x, -H - ls * 0.9, buffer);
      G.add(s);
    }
    for (const d of depths) {
      const s = labelSprite(`${d} m`, ls, text);
      s.position.set(-ls * 1.7, -d * ex, buffer);
      G.add(s);
    }
    const t1 = labelSprite('Distance along your line', ls * 1.15, muted);
    t1.position.set(L / 2, -H - ls * 2.4, buffer);
    G.add(t1);
    const t2 = labelSprite(`Depth (stretched ×${ex})`, ls * 1.15, muted);
    t2.position.set(-ls * 1.7, ls * 1.6, buffer);
    G.add(t2);

    // floor
    const meas = []; const est = []; const bat = []; const edgeM = []; const edgeE = []; const edgeB = [];
    const s = bottom.samples;
    const skirt = (a, b, list) => {
      list.push(V(a.x, -a.depth * ex, -buffer), V(b.x, -b.depth * ex, -buffer), V(a.x, -H, -buffer));
      list.push(V(b.x, -b.depth * ex, -buffer), V(b.x, -H, -buffer), V(a.x, -H, -buffer));
    };
    for (let i = 0; i < s.length - 1; i++) {
      const a = s[i]; const b = s[i + 1];
      const isEst = a.estimated || b.estimated;
      const isBathy = a.kind === 'bathy' && b.kind === 'bathy';
      const tri = isBathy ? bat : isEst ? est : meas;
      const [p0, p1, p2, p3] = [V(a.x, -a.depth * ex, -buffer), V(b.x, -b.depth * ex, -buffer), V(b.x, -b.depth * ex, buffer), V(a.x, -a.depth * ex, buffer)];
      tri.push(p0, p1, p2, p0, p2, p3);
      skirt(a, b, tri);
      (isBathy ? edgeB : isEst ? edgeE : edgeM).push(V(a.x, -a.depth * ex, buffer), V(b.x, -b.depth * ex, buffer));
    }
    const floorMesh = (tris, opacity, color = FLOOR_COLOR) => {
      if (!tris.length) return;
      const m = new THREE.Mesh(new THREE.BufferGeometry().setFromPoints(tris),
        new THREE.MeshBasicMaterial({ color, transparent: opacity < 1, opacity, side: THREE.DoubleSide, depthWrite: opacity >= 1 }));
      G.add(m);
    };
    floorMesh(bat, 0.9, BATHY_COLOR);
    if (edgeB.length) G.add(lines(edgeB, 0x2d3e52));
    floorMesh(meas, 0.9);
    floorMesh(est, 0.3);
    if (edgeM.length) G.add(lines(edgeM, 0x5d4630));
    if (edgeE.length) G.add(lines(edgeE, 0x5d4630, 0.9, span * 0.012));

    // interpolated water column
    if ($('s-interp').checked) {
      const nx = 70; const ny = 36;
      const vals = idwGrid(pts, L, maxDepth, nx, ny, bottom);
      const pos = []; const col = [];
      const at = (i, j) => V((L * i) / (nx - 1), -((maxDepth * j) / (ny - 1)) * ex, 0);
      const color = (v) => { const c = new THREE.Color(colorFor(v, scale)); return [c.r, c.g, c.b]; };
      const push = (i, j) => { const p = at(i, j); pos.push(p.x, p.y, p.z); col.push(...color(vals[j * nx + i])); };
      for (let j = 0; j < ny - 1; j++) {
        for (let i = 0; i < nx - 1; i++) {
          const ok = [vals[j * nx + i], vals[j * nx + i + 1], vals[(j + 1) * nx + i], vals[(j + 1) * nx + i + 1]].every(Number.isFinite);
          if (!ok) continue;
          push(i, j); push(i + 1, j); push(i + 1, j + 1);
          push(i, j); push(i + 1, j + 1); push(i, j + 1);
        }
      }
      if (pos.length) {
        const g = new THREE.BufferGeometry();
        g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
        g.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
        G.add(new THREE.Mesh(g, new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.8, side: THREE.DoubleSide, depthWrite: false })));
      }
    }

    // observations
    const range = scale.max - scale.min;
    const r = span * 0.012;
    gl.pickables = [];
    for (const p of pts) {
      const m = new THREE.Mesh(gl.sphereGeo, new THREE.MeshBasicMaterial({
        color: new THREE.Color(colorFor(p.mean, scale, ctx.limitsFor(p.device_id))), transparent: true, opacity: uncertaintyOpacity(p.stddev, range),
      }));
      const q = toScene(p, ex);
      m.position.set(q.x, q.y, q.z);
      m.scale.setScalar(r);
      m.renderOrder = 5;
      m.userData = { p, base: r };
      G.add(m);
      gl.pickables.push(m);
    }
    gl.renderer.domElement.dataset.points = String(gl.pickables.length); // handy for automated checks
    for (const p of missing) {
      const m = new THREE.Mesh(gl.sphereGeo, new THREE.MeshBasicMaterial({ color: 0x8a9099, wireframe: true }));
      const q = toScene(p, ex);
      m.position.set(q.x, q.y, q.z);
      m.scale.setScalar(r);
      m.userData = { p: { ...p, missing: true }, base: r };
      G.add(m);
      gl.pickables.push(m);
    }
    if (needsFrame) { frame(L, H, buffer, span); needsFrame = false; }
    requestRender();
  }

  function frame(L = model.L, H = model.maxDepth * exag(), buffer = model.buffer, span = Math.max(L, H, 2 * buffer)) {
    if (!gl) return;
    const cx = L / 2; const cy = -H / 2;
    gl.camera.near = span / 1000;
    gl.camera.far = span * 60;
    gl.camera.updateProjectionMatrix();
    const fit = Math.min(2.2, Math.max(0.5, 1.6 / gl.camera.aspect)); // closer on wide screens, back on tall ones
    gl.camera.position.set(cx - L * 0.12 * fit, cy + span * 0.28 * fit, buffer + span * 1.25 * fit);
    gl.controls.target.set(cx, cy, 0);
    gl.controls.update();
    requestRender();
  }

  // ---------- picking / tooltip ----------
  function describe(p) {
    const rating = rate(p.mean, ctx.limitsFor(p.device_id));
    return [
      h('div', {}, h('strong', {}, ctx.nameOf(p.device_id))),
      h('div', {}, p.depth_unknown ? 'Depth not reported' : `Depth ${formatValue(p.depth, null)} m`),
      h('div', {}, p.missing
        ? 'No reading at this time'
        : `Average ${formatValue(p.mean, model.scale)}${p.stddev != null ? ` ± ${formatValue(p.stddev, null)}` : ''}${rating === null ? '' : ` ${RATINGS[rating].label}`}`),
      h('div', {}, p.missing ? `Last reading ${formatTime(p.ts)}` : formatTime(p.ts)),
    ];
  }

  function showTip(p, e) {
    const r = stage.getBoundingClientRect();
    tip.replaceChildren(...describe(p));
    tip.hidden = false;
    const x = Math.min(e.clientX - r.left + 12, r.width - tip.offsetWidth - 4);
    const y = Math.min(e.clientY - r.top + 12, r.height - tip.offsetHeight - 4);
    tip.style.left = Math.max(4, x) + 'px';
    tip.style.top = Math.max(4, y) + 'px';
  }

  function setHover(mesh) {
    if (hovered === mesh) return;
    if (hovered) hovered.scale.setScalar(hovered.userData.base);
    hovered = mesh;
    if (mesh) mesh.scale.setScalar(mesh.userData.base * 1.6);
    else tip.hidden = true;
    requestRender();
  }

  function pick(e) {
    if (!gl || !model) return;
    const r = gl.renderer.domElement.getBoundingClientRect();
    const ndc = new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
    gl.raycaster.setFromCamera(ndc, gl.camera);
    const hit = gl.raycaster.intersectObjects(gl.pickables, false)[0];
    if (hit) { setHover(hit.object); showTip(hit.object.userData.p, e); } else setHover(null);
  }

  // ---------- 2D fallback ----------
  function clear2D() {
    const c = $('s-2d');
    const g = c.getContext('2d');
    g.clearRect(0, 0, c.width, c.height);
    screenPts = [];
  }

  function buildFallback() {
    $('gl').hidden = true;
    $('s-2d').hidden = false;
    notice(["3D isn't available in this browser, so this is a flat chart of the same data (distance along your line across, depth down).", floorNotice].filter(Boolean).join(' '));
    draw2D();
  }

  function draw2D() {
    const c = $('s-2d');
    const dpr = window.devicePixelRatio || 1;
    const w = stage.clientWidth; const hgt = stage.clientHeight;
    if (!w || !hgt || !model) return;
    c.width = w * dpr; c.height = hgt * dpr;
    const g = c.getContext('2d');
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, hgt);
    const { pts, missing, scale, bottom, maxDepth, L } = model;
    const m = { l: 56, r: 16, t: 20, b: 44 };
    const X = (x) => m.l + (x / L) * (w - m.l - m.r);
    const Y = (d) => m.t + (d / maxDepth) * (hgt - m.t - m.b);
    const text = cssVar('--text') || '#222'; const muted = cssVar('--muted') || '#667'; const line = cssVar('--line') || '#ccc';
    g.fillStyle = (cssVar('--water') || '#cfe6f2'); g.fillRect(m.l, m.t, w - m.l - m.r, hgt - m.t - m.b);
    // floor
    const s = bottom.samples;
    for (let i = 0; i < s.length - 1; i++) {
      const a = s[i]; const b = s[i + 1];
      g.fillStyle = a.kind === 'bathy' && b.kind === 'bathy' ? 'rgba(75,101,132,.9)'
        : a.estimated || b.estimated ? 'rgba(141,110,75,.35)' : 'rgba(141,110,75,.9)';
      g.beginPath();
      g.moveTo(X(a.x), Y(a.depth)); g.lineTo(X(b.x), Y(b.depth)); g.lineTo(X(b.x), hgt - m.b); g.lineTo(X(a.x), hgt - m.b); g.fill();
    }
    g.strokeStyle = line; g.fillStyle = muted; g.font = '12px system-ui, sans-serif';
    g.textAlign = 'center';
    for (const x of niceTicks(L, 6)) { g.fillText(`${x} m`, X(x), hgt - m.b + 16); }
    g.textAlign = 'right';
    for (const d of niceTicks(maxDepth, 5)) { g.fillText(`${d} m`, m.l - 6, Y(d) + 4); }
    g.textAlign = 'center';
    g.fillText('Distance along your line', (m.l + w - m.r) / 2, hgt - 8);
    g.save(); g.translate(14, (m.t + hgt - m.b) / 2); g.rotate(-Math.PI / 2); g.fillText('Depth', 0, 0); g.restore();
    g.strokeRect(m.l, m.t, w - m.l - m.r, hgt - m.t - m.b);
    const range = scale.max - scale.min;
    screenPts = [];
    for (const p of pts) {
      const [r1, g1, b1] = rgbFor(p.mean, scale, ctx.limitsFor(p.device_id));
      g.fillStyle = `rgba(${r1},${g1},${b1},${uncertaintyOpacity(p.stddev, range)})`;
      g.strokeStyle = text; g.lineWidth = 0.5;
      g.beginPath(); g.arc(X(p.along_m), Y(p.depth), 7, 0, Math.PI * 2); g.fill(); g.stroke();
      screenPts.push({ x: X(p.along_m), y: Y(p.depth), p });
    }
    g.setLineDash([3, 3]); g.strokeStyle = muted; g.lineWidth = 2;
    for (const p of missing) {
      g.beginPath(); g.arc(X(p.along_m), Y(p.depth), 7, 0, Math.PI * 2); g.stroke();
      screenPts.push({ x: X(p.along_m), y: Y(p.depth), p: { ...p, missing: true } });
    }
    g.setLineDash([]);
  }

  function pick2D(e) {
    if (!useFallback || !model) return;
    const r = $('s-2d').getBoundingClientRect();
    const x = e.clientX - r.left; const y = e.clientY - r.top;
    let best = null; let bd = 14;
    for (const s of screenPts) { const d = Math.hypot(s.x - x, s.y - y); if (d < bd) { bd = d; best = s; } }
    if (best) showTip(best.p, e); else tip.hidden = true;
  }

  // ---------- controls ----------
  $('s-2d').addEventListener('pointermove', pick2D);
  $('s-2d').addEventListener('pointerdown', pick2D);
  $('s-exag').addEventListener('input', () => { exagUser = true; if (model) { rebuild(); } else $('s-exag-val').textContent = '×' + exag(); });
  $('s-interp').addEventListener('change', () => rebuild());
  $('s-reset').addEventListener('click', () => { if (model) { if (useFallback) draw2D(); else frame(); } });
  $('s-buffer').addEventListener('change', () => {
    const v = Math.min(5000, Math.max(10, Number($('s-buffer').value) || 200));
    $('s-buffer').value = v;
    state.buffer = v;
    ctx.bufferChanged();
    reload();
  });

  return {
    reload,
    render: rebuild,
    timeRange,
    setAsOf: () => rebuild(),
    activate() {
      $('s-buffer').value = state.buffer;
      requestAnimationFrame(() => { resize(); if (model) rebuild(); });
    },
    deactivate() { tip.hidden = true; },
  };
}

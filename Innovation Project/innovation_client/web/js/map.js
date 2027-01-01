// 2D map view: sensor markers, detail panel with history chart, transect drawing.
import { getObservations, getJSON } from './api.js';
import { colorFor, formatValue, formatAgo, formatTime } from './catalog.js';
import { $, h, renderLegend, cssVar, debounce, ratingBadge, ratingDots } from './ui.js';
import { rate, RATINGS } from './rating.js';
import { gapFor, currentAt, lastAtOrBefore, breakAtGaps } from './gaps.js';
import { createLasso, pointInPolygon } from './lasso.js';

const L = window.L;
const uPlot = window.uPlot;
const keyOf = (o) => `${o.device_id}|${o.sensor_type}`;
const deviceOf = (k) => k.slice(0, k.lastIndexOf('|'));

function haversine(lat1, lon1, lat2, lon2) {
  const r = Math.PI / 180;
  const a = Math.sin(((lat2 - lat1) * r) / 2) ** 2 + Math.cos(lat1 * r) * Math.cos(lat2 * r) * Math.sin(((lon2 - lon1) * r) / 2) ** 2;
  return 2 * 6371008.8 * Math.asin(Math.sqrt(a));
}

export function createMapView(ctx) {
  const { state } = ctx;
  const map = L.map('map', { zoomSnap: 0.5, worldCopyJump: true }).setView([20, 0], 2);
  const tiles = L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
    maxZoom: 19, attribution: '© OpenStreetMap contributors',
  }).addTo(map);
  let tileErrors = 0;
  tiles.on('tileerror', () => { if (++tileErrors >= 2) $('tiles-note').hidden = false; });
  tiles.on('tileload', () => { tileErrors = 0; $('tiles-note').hidden = true; });

  map.createPane('bathy').style.zIndex = 350; // below vector overlays (markers) at 400
  map.getPane('bathy').style.pointerEvents = 'none';
  let bathyOverlay = null;
  let bathySeq = 0;
  const ringLayer = L.layerGroup().addTo(map); // selection rings, under the markers
  const markerLayer = L.layerGroup().addTo(map);
  const drawLayer = L.layerGroup().addTo(map);
  let byKey = new Map(); // key -> observations ascending by ts
  let markers = new Map(); // key -> L.circleMarker
  let gaps = new Map(); // key -> seconds a reading stays current
  const nowT = () => state.asOf ?? Date.now() / 1000;
  const curOf = (k) => currentAt(byKey.get(k) || [], nowT(), gaps.get(k));
  /** Where to draw a key even without a current reading: its latest known place at this time. */
  function placeOf(k) {
    const arr = byKey.get(k);
    return (arr && (lastAtOrBefore(arr, nowT()) || arr[0])) || ctx.sensorOf(deviceOf(k));
  }
  /** Every sensor of this measurement, including those silent for the whole time period. */
  function allKeys() {
    const keys = new Set(byKey.keys());
    for (const s of state.sensors) {
      if (s.sensor_type !== state.type) continue;
      if (state.depthMin != null && s.depth < state.depthMin) continue;
      if (state.depthMax != null && s.depth > state.depthMax) continue;
      keys.add(keyOf(s));
    }
    return keys;
  }
  let firstFit = true;
  let selected = null; // key
  let chart = null;
  let rangeKey = null; // detail chart range, null = follow global window
  let drawing = 0; // 0 off, 1 waiting for first point, 2 waiting for second
  let draft = [];
  let anySensors = true;
  let loadSeq = 0;

  const coarse = matchMedia('(pointer: coarse)').matches;
  const sel = ctx.selection;
  let selecting = false; // selection mode on
  let selTool = 'tap'; // 'tap' | 'lasso'
  let selRemove = false; // lasso removes instead of adds
  const lasso = createLasso(map, (poly, { shiftKey }) => {
    const inside = [];
    for (const [k, m] of markers) {
      const p = map.latLngToContainerPoint(m.getLatLng());
      if (pointInPolygon([p.x, p.y], poly, 2)) inside.push(deviceOf(k));
    }
    if (selRemove !== shiftKey) sel.remove(inside); else sel.add(inside);
  });

  // ---------- data ----------
  async function reload() {
    const seq = ++loadSeq;
    const f = ctx.filters();
    if (!f.type) { byKey = new Map(); render(); return; }
    ctx.status('Loading…');
    try {
      const { rows, capped } = await getObservations({
        type: f.type, from: f.from, depth_min: f.depth_min, depth_max: f.depth_max,
      });
      if (seq !== loadSeq) return;
      byKey = new Map();
      for (const o of rows) {
        const k = keyOf(o);
        if (!byKey.has(k)) byKey.set(k, []);
        byKey.get(k).push(o);
      }
      gaps = new Map([...byKey].map(([k, arr]) => [k, gapFor(arr.map((o) => o.ts))]));
      ctx.status(capped ? 'Showing the most recent part of a very large data set.' : '', capped);
      render();
      ctx.dataChanged();
    } catch (e) {
      if (seq === loadSeq) ctx.status('Could not load data: ' + e.message, true);
    }
  }

  function timeRange() {
    let min = Infinity;
    for (const arr of byKey.values()) min = Math.min(min, arr[0].ts);
    return Number.isFinite(min) ? [min, Date.now() / 1000] : null;
  }

  // ---------- markers ----------
  function render() {
    const entries = [...allKeys()].map((k) => [k, curOf(k), placeOf(k)]).filter(([, , at]) => at);
    const windowValues = [];
    for (const arr of byKey.values()) for (const o of arr) windowValues.push(o.mean);
    const scale = ctx.scaleFor(entries.flatMap(([, o]) => (o ? [o.mean] : [])), windowValues);
    state.scale = scale;
    renderLegend($('legend-map'), scale, [
      h('span', {}, h('span', { class: 'swatch hollow' }), 'Hollow = no reading at this time'),
    ], ctx.openColors);

    const seen = new Set();
    const bounds = [];
    for (const [k, o, at] of entries) {
      seen.add(k);
      const device = deviceOf(k);
      const limits = ctx.limitsFor(device);
      const style = o
        ? { fillColor: colorFor(o.mean, scale, limits), fillOpacity: 0.95, color: '#ffffff', weight: 2, dashArray: null }
        : { fillColor: '#ffffff', fillOpacity: 0.35, color: '#5f6368', weight: 2.5, dashArray: '3 3' };
      style.radius = coarse ? 13 : 10;
      let m = markers.get(k);
      if (!m) {
        m = L.circleMarker([at.lat, at.lon], style).addTo(markerLayer);
        // while drawing, the click bubbles to the map handler, which places the line point
        m.on('click', () => {
          if (drawing) return;
          if (selecting) sel.toggle(deviceOf(k));
          else select(k);
        });
        markers.set(k, m);
      } else {
        m.setLatLng([at.lat, at.lon]);
        m.setStyle(style);
      }
      const rating = o ? rate(o.mean, limits) : null;
      m.bindTooltip(`${ctx.nameOf(device)}: ${o ? formatValue(o.mean, scale) + (rating === null ? '' : ` ${RATINGS[rating].label}`) : 'no reading'}`, { direction: 'top' });
      if (k === selected) m.setStyle({ color: cssVar('--accent') || '#0b6e99', weight: 4 });
      bounds.push([at.lat, at.lon]);
    }
    for (const [k, m] of markers) {
      if (!seen.has(k)) { markerLayer.removeLayer(m); markers.delete(k); }
    }
    drawRings();
    if (selected && !seen.has(selected)) closeDetail();
    else if (selected) refreshDetailHeader();

    if (firstFit && bounds.length) { fit(bounds); firstFit = false; }
    emptyState(entries.length);
  }

  // ---------- bathymetry layer ----------
  const DEPTH_STOPS = ['#deebf7', '#9ecae1', '#4292c6', '#2171b5', '#08306b']; // shallow -> deep

  function depthRgb(t) {
    const x = Math.min(1, Math.max(0, t)) * (DEPTH_STOPS.length - 1);
    const i = Math.min(DEPTH_STOPS.length - 2, Math.floor(x));
    const f = x - i;
    const a = parseInt(DEPTH_STOPS[i].slice(1), 16); const b = parseInt(DEPTH_STOPS[i + 1].slice(1), 16);
    return [16, 8, 0].map((s) => Math.round(((a >> s) & 255) + ((((b >> s) & 255) - ((a >> s) & 255)) * f)));
  }

  function clearBathy() {
    if (bathyOverlay) { map.removeLayer(bathyOverlay); bathyOverlay = null; }
  }

  /** One line summarising what the server has downloaded, e.g. "12 areas downloaded from NOAA NCEI". */
  function statusLine(st) {
    if (!st) return '';
    if (!st.enabled) return 'Bathymetry downloading is turned off on the server; only previously saved data is shown.';
    const t = st.tiles;
    const parts = [`Server has downloaded ${t.ok} area${t.ok === 1 ? '' : 's'} (about 1 km square each)`];
    if (t.pending) parts.push(`${t.pending} still downloading`);
    if (t.failed) parts.push(`${t.failed} failed, will retry`);
    if (t.nodata) parts.push(`${t.nodata} with no data available`);
    const errs = Object.entries(st.last_errors || {}).map(([k, v]) => `${k}: ${v}`);
    return parts.join(', ') + '.' + (errs.length ? ` Last error: ${errs.join('; ')}.` : '');
  }

  function describeSources(srcs) {
    return srcs.map((x) => `${x.dataset || x.name}, ~${Math.round(x.res_m)} m grid`).join('; ');
  }

  function bathyNote(...parts) {
    $('bathy-note').hidden = false;
    $('bathy-note').replaceChildren(...parts.filter(Boolean).map((p) => h('div', {}, p)));
  }

  async function loadBathy() {
    const seq = ++bathySeq;
    if (!$('bathy-toggle').checked) {
      clearBathy(); $('legend-bathy').hidden = true; $('bathy-note').hidden = true;
      return;
    }
    const b = map.getBounds();
    const size = map.getSize();
    const cells = Math.min(65536, Math.max(64, Math.round((size.x / 4) * (size.y / 4))));
    const bbox = [b.getWest(), b.getSouth(), b.getEast(), b.getNorth()].map((v) => v.toFixed(6)).join(',');
    try {
      const [g, st] = await Promise.all([
        getJSON('bathymetry/grid', { bbox, max_cells: cells }),
        getJSON('bathymetry/status').catch(() => null),
      ]);
      if (seq !== bathySeq || !$('bathy-toggle').checked) return;
      const status = statusLine(st);
      if (!g.covered) {
        clearBathy();
        $('legend-bathy').hidden = true;
        if (g.availability === 'no_depth') {
          const e = g.elevation || {};
          const level = g.reference.kind === 'msl' ? 'sea level' : `the water level (${formatValue(g.reference.level_m, null)} m)`;
          bathyNote(
            h('strong', {}, 'Bathymetry was downloaded here, but it has no depths to show. '),
            `The data (${describeSources(g.sources || [])}) puts this area at ${formatValue(e.min_m, null)}–${formatValue(e.max_m, null)} m above ${level}. `
              + 'That is the water surface, not the river or lake bed: coarse global grids record inland water this way. '
              + 'Depths need a finer survey, or a known water level (the server setting --bathy-water-level, or sensors that report bottom_depth).',
            status);
        } else if (st && st.enabled && st.tiles.pending) {
          bathyNote('Water-depth data for this area is still downloading. Turn the layer off and on again in a minute.', status);
        } else {
          bathyNote('No water-depth data has been downloaded for this area. The server downloads it within '
            + `${st ? Math.round(st.margin_m) : 1000} m of each sensor when it has internet access.`, status);
        }
        return;
      }
      $('bathy-note').hidden = true;
      const c = document.createElement('canvas');
      c.width = g.nx; c.height = g.ny;
      const cx = c.getContext('2d');
      const img = cx.createImageData(g.nx, g.ny);
      const maxD = g.max_depth || 1;
      g.depths.forEach((d, i) => {
        if (d == null) return; // transparent: dry land or no data
        const [r, gg, bl] = depthRgb(d / maxD);
        img.data.set([r, gg, bl, 200], i * 4);
      });
      cx.putImageData(img, 0, 0);
      const [w, s, e, n] = g.bbox;
      clearBathy();
      bathyOverlay = L.imageOverlay(c.toDataURL(), [[s, w], [n, e]], { pane: 'bathy', interactive: false, opacity: 0.85 }).addTo(map);
      const srcs = g.sources || [];
      const ref = g.reference;
      $('legend-bathy').hidden = false;
      $('legend-bathy').replaceChildren(
        h('div', { class: 'title' }, 'Water depth (m)'),
        h('div', { class: 'bar', style: `background:linear-gradient(to right, ${DEPTH_STOPS.join(', ')})` }),
        h('div', { class: 'ends' }, h('span', {}, '0'), h('span', {}, formatValue(maxD, null))),
        h('div', { class: 'extra' }, srcs.map((x) => `${x.dataset || x.name}, ~${Math.round(x.res_m)} m grid`).join('; ')
          + (ref.kind === 'sensors' ? `; water level from ${ref.n_sensors} sensor(s)` : ref.kind === 'override' ? '; water level set by the server' : '; below mean sea level')),
        h('div', { class: 'attr' }, [...new Set(srcs.map((x) => x.attribution).filter(Boolean))].join(' · ')),
        status ? h('div', { class: 'attr' }, status) : '',
      );
    } catch (err) {
      if (seq === bathySeq) { $('bathy-note').hidden = false; $('bathy-note').textContent = 'Could not load water depth: ' + err.message; }
    }
  }
  const loadBathySoon = debounce(loadBathy, 300);
  map.on('moveend', () => { if ($('bathy-toggle').checked) loadBathySoon(); });

  // ---------- selection ----------
  function drawRings() {
    ringLayer.clearLayers();
    const r = (coarse ? 13 : 10) + 6;
    const ring = cssVar('--text') || '#1b2733';
    for (const [k, m] of markers) {
      if (!sel.has(deviceOf(k))) continue;
      L.circleMarker(m.getLatLng(), { radius: r, color: ring, weight: 3, fill: false, interactive: false }).addTo(ringLayer);
      L.circleMarker(m.getLatLng(), { radius: r + 3, color: '#ffffff', weight: 1.5, fill: false, interactive: false, opacity: 0.9 }).addTo(ringLayer);
    }
  }

  function updateSelectionUi() {
    const n = sel.size;
    $('sel-chip').hidden = n === 0;
    $('sel-count').textContent = `${n} selected`;
    $('select-btn').setAttribute('aria-pressed', String(selecting));
    $('select-btn').textContent = selecting ? 'Done selecting' : 'Select sensors';
    $('select-bar').hidden = !selecting;
    $('sel-tap').setAttribute('aria-pressed', String(selTool === 'tap'));
    $('sel-lasso').setAttribute('aria-pressed', String(selTool === 'lasso'));
    $('sel-add').setAttribute('aria-pressed', String(!selRemove));
    $('sel-remove').setAttribute('aria-pressed', String(selRemove));
    $('sel-add').disabled = $('sel-remove').disabled = selTool !== 'lasso';
    $('sel-hint').textContent = selTool === 'tap'
      ? 'Tap a dot to add it; tap again to remove it.'
      : `Draw a loop around dots to ${selRemove ? 'remove them from' : 'add them to'} your selection${coarse ? '' : ' (hold Shift to do the opposite)'}. The map won't move while drawing.`;
    if (selecting && selTool === 'lasso') lasso.enable(); else lasso.disable();
    if (!$('sensor-list').hidden) renderList();
  }

  function setSelecting(on) {
    if (on && drawing) cancelDraw();
    if (on) closeDetail();
    selecting = on;
    updateSelectionUi();
  }

  // ---------- sensor list ----------
  function devicesForList() {
    const by = new Map();
    for (const s of state.sensors || []) {
      const d = by.get(s.device_id) || { id: s.device_id, types: new Set(), last: 0 };
      d.types.add(s.sensor_type);
      d.name = ctx.nameOf(s.device_id);
      d.last = Math.max(d.last, s.last_seen);
      by.set(s.device_id, d);
    }
    return [...by.values()].sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
  }

  function shownDevices() {
    const q = $('list-search').value.trim().toLowerCase();
    return devicesForList().filter((d) => !q || `${d.name} ${d.id}`.toLowerCase().includes(q));
  }

  function renderList() {
    const items = shownDevices();
    $('list-items').replaceChildren(...(items.length ? items.map((d) => h('li', {},
      h('label', {},
        h('input', { type: 'checkbox', checked: sel.has(d.id), onchange: () => sel.toggle(d.id) }),
        h('span', {},
          h('strong', {}, d.name),
          h('div', { class: 'meta' }, [...d.types].map((t) => ctx.typeLabel(t)).join(', ')),
          h('div', { class: 'meta' }, 'Last report ' + formatAgo(d.last)))))) : [h('li', { class: 'meta' }, 'No sensors match.')]));
  }

  function openList() {
    closeDetail();
    $('sensor-list').hidden = false;
    renderList();
    $('list-search').focus();
  }

  sel.subscribe(() => { drawRings(); updateSelectionUi(); });

  function fit(bounds = [...markers.values()].map((m) => m.getLatLng())) {
    if (!bounds.length) return;
    map.fitBounds(L.latLngBounds(bounds).pad(0.25), { maxZoom: 16 });
  }

  function emptyState(count) {
    const el = $('map-empty');
    if (count) { el.hidden = true; return; }
    el.hidden = false;
    el.replaceChildren(
      anySensors
        ? h('div', {}, h('strong', {}, 'No readings match these choices.'), h('div', {}, 'Try a longer time period, a different measurement, or clear the depth range.'))
        : h('div', {}, h('strong', {}, 'No data has arrived yet.'), h('div', {}, 'When your sensors send readings through Notehub, they will appear here.')),
    );
  }

  // ---------- detail panel ----------
  function select(k) {
    $('sensor-list').hidden = true;
    selected = k;
    rangeKey = null;
    for (const [mk, m] of markers) m.setStyle(mk === k ? { color: cssVar('--accent') || '#0b6e99', weight: 4 } : { color: '#ffffff', weight: 2 });
    render();
    openDetail();
  }

  function closeDetail() {
    selected = null;
    $('detail').hidden = true;
    if (chart) { chart.destroy(); chart = null; }
  }

  function refreshDetailHeader() {
    // markers restyle on render; keep panel as is while scrubbing, but update numbers
    if (!$('detail').hidden) fillDetailNumbers();
  }

  function fillDetailNumbers() {
    const box = $('detail-numbers');
    if (!selected || !box) return;
    const device = deviceOf(selected);
    const sensor = ctx.sensorOf(device);
    const o = curOf(selected);
    const last = lastAtOrBefore(byKey.get(selected) || [], nowT());
    const at = placeOf(selected);
    const sc = state.scale;
    const limits = ctx.limitsFor(device);
    const lastTs = last ? last.ts : state.asOf == null ? sensor?.last_seen : null;
    box.replaceChildren(
      o
        ? h('div', { class: 'big' }, formatValue(o.mean, sc), o.stddev != null ? h('small', {}, ` ± ${formatValue(o.stddev, null)}`) : '')
        : h('div', { class: 'no-reading' }, 'No reading at this time'),
      o && limits ? ratingBadge(rate(o.mean, limits)) : '',
      h('dl', {},
        h('dt', {}, 'Sensor'), h('dd', {}, ctx.nameOf(device)),
        h('dt', {}, 'Measuring'), h('dd', {}, sc.label),
        h('dt', {}, 'Depth'), h('dd', {}, sensor?.depth_unknown ? 'not reported' : `${formatValue(at.depth, null)} m`),
        h('dt', {}, 'Last report'), h('dd', {}, lastTs ? `${formatAgo(lastTs, state.asOf ?? undefined)} (${formatTime(lastTs)})` : 'none yet'),
        h('dt', {}, 'Location'), h('dd', {}, `${at.lat.toFixed(5)}, ${at.lon.toFixed(5)}${sensor?.position_estimated ? ' (estimated)' : ''}`),
      ),
    );
  }

  const RANGES = { '24h': 86400, '7d': 7 * 86400, '30d': 30 * 86400, all: null };

  async function openDetail() {
    const o = selected && placeOf(selected);
    if (!o) return;
    const panel = $('detail');
    panel.hidden = false;
    const key = selected;
    const body = $('detail-body');
    const rk = rangeKey ?? state.windowKey;
    body.replaceChildren(
      h('h2', {}, ctx.nameOf(o.device_id)),
      h('div', { class: 'sub' }, state.scale.blurb),
      h('button', { class: 'primary', onclick: () => ctx.openPackage(o.device_id) }, 'View sensor package'),
      h('div', { id: 'detail-numbers' }),
      h('div', { class: 'range', role: 'group', 'aria-label': 'History range' },
        ...Object.keys(RANGES).map((r) => h('button', {
          'aria-pressed': String(r === rk), onclick: () => { rangeKey = r; openDetail(); },
        }, { '24h': '24 h', '7d': '7 days', '30d': '30 days', all: 'All' }[r]))),
      h('div', { id: 'detail-chart', class: 'chart' }, 'Loading history…'),
      h('div', { class: 'caption' }, 'Line = average reading. Shaded band = how much readings varied (±1 standard deviation).'),
    );
    fillDetailNumbers();
    try {
      const from = RANGES[rk] ? Math.floor(Date.now() / 1000) - RANGES[rk] : undefined;
      const { rows } = await getObservations({
        device: o.device_id, type: o.sensor_type, from, depth_min: o.depth, depth_max: o.depth,
      }, 20000);
      if (selected !== key) return;
      drawChart(rows);
    } catch (e) {
      $('detail-chart').textContent = 'Could not load history: ' + e.message;
    }
  }

  function drawChart(rows) {
    const el = $('detail-chart');
    if (chart) { chart.destroy(); chart = null; }
    if (rows.length < 2) { el.textContent = rows.length ? 'Only one reading so far.' : 'No readings in this range.'; return; }
    el.replaceChildren();
    const pts = breakAtGaps(rows.map((r) => ({ x: r.ts, y: r.mean, sd: r.stddev ?? 0 })), gapFor(rows.map((r) => r.ts)));
    const xs = pts.map((p) => p.x);
    const mean = pts.map((p) => p.y);
    const up = pts.map((p) => (p.y === null ? null : p.y + p.sd));
    const lo = pts.map((p) => (p.y === null ? null : p.y - p.sd));
    const accent = cssVar('--accent') || '#0b6e99';
    const text = cssVar('--muted') || '#666';
    const grid = cssVar('--line') || '#ddd';
    const sc = state.scale;
    chart = new uPlot({
      width: el.clientWidth || 320, height: 220,
      legend: { show: false }, cursor: { drag: { x: true, y: false } },
      scales: { x: { time: true } },
      axes: [
        { stroke: text, grid: { stroke: grid }, ticks: { stroke: grid } },
        { stroke: text, grid: { stroke: grid }, ticks: { stroke: grid }, label: sc.unit || undefined, size: 56 },
      ],
      series: [
        {},
        { label: 'Average', stroke: accent, width: 2, points: { show: false } },
        { label: 'Upper', stroke: 'rgba(0,0,0,0)', points: { show: false } },
        { label: 'Lower', stroke: 'rgba(0,0,0,0)', points: { show: false } },
      ],
      bands: [{ series: [2, 3], fill: accent + '33' }],
      plugins: [ratingDots([ctx.limitsFor(rows[0].device_id, rows[0].sensor_type)], rows.length < 200 ? 3.5 : 2)],
    }, [xs, mean, up, lo], el);
  }

  function resizeChart() {
    if (chart) chart.setSize({ width: $('detail-chart').clientWidth || 320, height: 220 });
  }

  // ---------- transect drawing ----------
  function onMapClick(e) {
    if (!drawing) return;
    draft.push(e.latlng);
    if (drawing === 1) {
      drawing = 2;
      drawLayer.clearLayers();
      L.circleMarker(e.latlng, { radius: 6, color: '#e4572e', fillColor: '#e4572e', fillOpacity: 1 }).addTo(drawLayer);
      $('draw-hint').textContent = 'Now click where the line should end.';
    } else {
      drawing = 0;
      $('draw-btn').textContent = 'Draw a cross-section line';
      $('draw-hint').hidden = true;
      map.getContainer().style.cursor = '';
      const [a, b] = draft;
      state.transect = { lat1: a.lat, lon1: a.lng, lat2: b.lat, lon2: b.lng };
      draft = [];
      showTransect();
    }
  }

  function startDraw() {
    if (selecting) setSelecting(false);
    drawing = 1;
    draft = [];
    drawLayer.clearLayers();
    closeDetail();
    $('draw-btn').textContent = 'Cancel drawing';
    $('draw-hint').hidden = false;
    $('draw-hint').textContent = 'Click (or tap) the start of your line on the map.';
    map.getContainer().style.cursor = 'crosshair';
  }

  function cancelDraw() {
    drawing = 0;
    draft = [];
    $('draw-btn').textContent = 'Draw a cross-section line';
    $('draw-hint').hidden = true;
    map.getContainer().style.cursor = '';
    if (!state.transect) drawLayer.clearLayers();
  }

  function showTransect() {
    drawLayer.clearLayers();
    const t = state.transect;
    if (!t) { $('transect-card').hidden = true; return; }
    const A = L.latLng(t.lat1, t.lon1);
    const B = L.latLng(t.lat2, t.lon2);
    const len = haversine(t.lat1, t.lon1, t.lat2, t.lon2);
    // buffer strip as a polygon (local equirectangular offsets)
    const mLat = 111194.9;
    const mLon = mLat * Math.cos((t.lat1 * Math.PI) / 180);
    const dx = (t.lon2 - t.lon1) * mLon;
    const dy = (t.lat2 - t.lat1) * mLat;
    const n = Math.hypot(dx, dy) || 1;
    const ox = (-dy / n) * state.buffer / mLon;
    const oy = (dx / n) * state.buffer / mLat;
    L.polygon([[A.lat + oy, A.lng + ox], [B.lat + oy, B.lng + ox], [B.lat - oy, B.lng - ox], [A.lat - oy, A.lng - ox]],
      { color: '#e4572e', weight: 1, fillOpacity: 0.12, interactive: false }).addTo(drawLayer);
    L.polyline([A, B], { color: '#e4572e', weight: 3, interactive: false }).addTo(drawLayer);
    L.circleMarker(A, { radius: 6, color: '#e4572e', fillColor: '#e4572e', fillOpacity: 1, interactive: false }).addTo(drawLayer);
    L.circleMarker(B, { radius: 6, color: '#e4572e', fillColor: '#fff', fillOpacity: 1, interactive: false }).addTo(drawLayer);
    $('transect-info').textContent = `Line is ${len < 1000 ? Math.round(len) + ' m' : (len / 1000).toFixed(2) + ' km'} long.`;
    $('transect-card').hidden = false;
  }

  map.on('click', onMapClick);
  $('draw-btn').addEventListener('click', () => (drawing ? cancelDraw() : startDraw()));
  $('fit-btn').addEventListener('click', () => fit());
  $('detail-close').addEventListener('click', () => { closeDetail(); render(); });
  $('transect-open').addEventListener('click', () => ctx.openSection());
  $('transect-clear').addEventListener('click', () => { state.transect = null; showTransect(); });
  window.addEventListener('resize', resizeChart);
  $('select-btn').addEventListener('click', () => setSelecting(!selecting));
  $('bathy-toggle').addEventListener('change', loadBathy);
  $('sel-tap').addEventListener('click', () => { selTool = 'tap'; updateSelectionUi(); });
  $('sel-lasso').addEventListener('click', () => { selTool = 'lasso'; updateSelectionUi(); });
  $('sel-add').addEventListener('click', () => { selRemove = false; updateSelectionUi(); });
  $('sel-remove').addEventListener('click', () => { selRemove = true; updateSelectionUi(); });
  $('sel-clear').addEventListener('click', () => sel.clear());
  $('sel-analyze').addEventListener('click', () => ctx.openAnalysis());
  $('list-btn').addEventListener('click', () => { if ($('sensor-list').hidden) openList(); else $('sensor-list').hidden = true; });
  $('list-close').addEventListener('click', () => { $('sensor-list').hidden = true; });
  $('list-search').addEventListener('input', debounce(renderList, 120));
  $('list-all').addEventListener('click', () => sel.add(shownDevices().map((d) => d.id)));
  $('list-clear').addEventListener('click', () => sel.clear());
  updateSelectionUi();

  return {
    reload,
    render,
    timeRange,
    setAsOf: () => { render(); },
    setSensorsPresent: (v) => { anySensors = v; },
    sensorsLoaded: () => { if (!$('sensor-list').hidden) renderList(); },
    activate() { setTimeout(() => map.invalidateSize(), 0); showTransect(); },
    deactivate() { if (drawing) cancelDraw(); if (selecting) setSelecting(false); },
    startSelecting(tool = 'tap') { selTool = tool; setSelecting(true); },
    openList,
    redrawTransect: showTransect,
  };
}

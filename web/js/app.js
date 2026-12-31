// App shell: shared filters, tabs, time bar. Views own their rendering.
import { getSensors } from './api.js';
import { scaleFor, typeOrder, formatTime } from './catalog.js';
import { loadSettings, resolveScale } from './colorscale.js';
import { openColorPanel } from './colorpanel.js';
import { limitsOf } from './rating.js';
import { createPackageView } from './package.js';
import { createSelection } from './selection.js';
import { createMapView } from './map.js';
import { createSectionView } from './section.js';
import { createAnalysisView } from './analysis.js';
import { $, debounce } from './ui.js';

const WINDOWS = { '24h': 86400, '7d': 7 * 86400, '30d': 30 * 86400, all: null };
const REFRESH_MS = 60_000;

const state = {
  type: '',
  windowKey: '7d',
  depthMin: null,
  depthMax: null,
  asOf: null, // null = live (latest)
  transect: null,
  buffer: 200,
  tab: 'map',
  scale: scaleFor(''),
  sensors: [], // latest /sensors response (all types)
  packageId: null, // the Notecard shown in the sensor package view
};

let playing = false;
let timer = null;
let views = null;

const sensorOf = (device, type = state.type) => state.sensors.find((s) => s.device_id === device && s.sensor_type === type);
/** Limits for a measurement as a whole: the first sensor that sent its own, else the default. */
const typeLimits = (type) => limitsOf(type, state.sensors.find((s) => s.sensor_type === type && s.good && s.marginal));

const ctx = {
  state,
  selection: createSelection(),
  typeLabel: (t) => scaleFor(t).label,
  sensorOf,
  /** The friendly name the device sent, else its Notecard ID. */
  nameOf: (device) => state.sensors.find((s) => s.device_id === device && s.name)?.name || device,
  limitsFor: (device, type = state.type) => limitsOf(type, sensorOf(device, type)),
  openPackage: (device) => { state.packageId = device; setTab('package'); },
  filters() {
    const w = WINDOWS[state.windowKey];
    return {
      type: state.type,
      from: w ? Math.floor(Date.now() / 1000) - w : undefined,
      depth_min: state.depthMin ?? undefined,
      depth_max: state.depthMax ?? undefined,
    };
  },
  status(text, warn) {
    const el = $('f-status');
    el.textContent = text || '';
    el.classList.toggle('warn', !!warn);
  },
  dataChanged: () => updateTimebar(),
  openSection: () => setTab('section'),
  openMap: () => setTab('map'),
  openAnalysis: () => setTab('analysis'),
  startSelecting: (tool) => views.map.startSelecting(tool),
  openSensorList: () => views.map.openList(),
  bufferChanged: () => views.map.redrawTransect(),
  /** Scale for the current measurement from the user's color settings. */
  scaleFor: (displayed, windowValues) => {
    const scale = resolveScale(state.type, loadSettings(state.type), displayed, { playing, windowValues });
    const limits = typeLimits(state.type);
    return limits ? { ...scale, rated: true, limits } : scale;
  },
  colorsChanged: () => active().render?.(),
  openColors: () => openColorPanel(ctx),
};

const TABS = ['map', 'package', 'section', 'analysis'];
const active = () => views[state.tab];

function setTab(tab) {
  if (state.tab !== tab) active().deactivate();
  state.tab = tab;
  document.body.dataset.tab = tab; // the package view hides filters it does not use
  for (const t of TABS) {
    $('tab-' + t).setAttribute('aria-selected', String(tab === t));
    $('view-' + t).hidden = tab !== t;
  }
  active().activate();
  active().reload();
  updateTimebar();
}

// ---------- time bar ----------
function updateTimebar() {
  const range = active().timeRange();
  const bar = $('timebar');
  if (!range || range[1] - range[0] < 60) { bar.hidden = true; return; }
  bar.hidden = false;
  const [min, max] = range;
  const slider = $('slider');
  slider.dataset.min = min;
  slider.dataset.max = max;
  slider.value = state.asOf == null ? 1000 : Math.round(((state.asOf - min) / (max - min)) * 1000);
  $('asof').textContent = state.asOf == null ? 'Latest' : formatTime(state.asOf);
}

function sliderToAsOf() {
  const slider = $('slider');
  const min = Number(slider.dataset.min);
  const max = Number(slider.dataset.max);
  const v = Number(slider.value);
  if (v >= 1000) return null;
  return Math.round(min + ((max - min) * v) / 1000);
}

function applyAsOf() {
  state.asOf = sliderToAsOf();
  $('asof').textContent = state.asOf == null ? 'Latest' : formatTime(state.asOf);
  active().setAsOf(state.asOf);
}

function setPlaying(on) {
  const was = playing;
  playing = on;
  if (was !== on) active().render?.(); // auto color limits hold steady only while playing
  $('play').textContent = on ? '❚❚' : '▶';
  $('play').setAttribute('aria-label', on ? 'Pause' : 'Play through time');
  clearInterval(timer);
  if (!on) return;
  if (state.asOf == null) $('slider').value = 0; // restart from the beginning
  timer = setInterval(() => {
    const slider = $('slider');
    const next = Number(slider.value) + 8;
    slider.value = Math.min(1000, next);
    applyAsOf();
    if (next >= 1000) setPlaying(false);
  }, 150);
}

$('play').addEventListener('click', () => { setPlaying(!playing); if (playing) applyAsOf(); });
$('slider').addEventListener('input', () => { if (playing) setPlaying(false); applyAsOf(); });

// ---------- filters ----------
const reloadActive = debounce(() => active().reload(), 250);

function readFilters() {
  state.type = $('f-type').value;
  state.windowKey = $('f-window').value;
  const num = (id) => { const v = $(id).value; return v === '' ? null : Math.max(0, Number(v)); };
  state.depthMin = num('f-dmin');
  state.depthMax = num('f-dmax');
}

for (const id of ['f-type', 'f-window', 'f-dmin', 'f-dmax']) {
  $(id).addEventListener('change', () => { readFilters(); reloadActive(); });
}

async function loadTypes() {
  let sensors = [];
  let ok = false;
  try { sensors = await getSensors(); ok = true; } catch (e) { ctx.status('Could not reach the server: ' + e.message, true); }
  if (ok) {
    state.sensors = sensors;
    ctx.selection.prune(sensors.map((s) => s.device_id)); // devices that no longer exist drop out silently
    views.map.sensorsLoaded();
  }
  views.map.setSensorsPresent(sensors.length > 0);
  const types = [...new Set(sensors.map((s) => s.sensor_type))];
  types.sort((a, b) => typeOrder(a) - typeOrder(b) || a.localeCompare(b));
  const sel = $('f-type');
  const prev = sel.value;
  sel.replaceChildren(...(types.length ? types : ['']).map((t) => {
    const o = document.createElement('option');
    o.value = t;
    o.textContent = t ? scaleFor(t).label + (scaleFor(t).unit ? ` (${scaleFor(t).unit})` : '') : 'No data yet';
    return o;
  }));
  sel.value = types.includes(prev) ? prev : (types[0] ?? '');
  sel.disabled = !types.length;
  readFilters();
}

// ---------- boot ----------
$('help-btn').addEventListener('click', () => $('help').showModal());
$('tab-map').addEventListener('click', () => setTab('map'));
$('tab-section').addEventListener('click', () => setTab('section'));
$('tab-analysis').addEventListener('click', () => setTab('analysis'));
$('tab-package').addEventListener('click', () => setTab('package'));

document.body.dataset.tab = state.tab;
views = { map: createMapView(ctx), section: createSectionView(ctx), analysis: createAnalysisView(ctx), package: createPackageView(ctx) };

// Keep a live view fresh: only when nobody is scrubbing or playing.
setInterval(async () => {
  if (document.hidden || playing || state.asOf != null) return;
  await loadTypes();
  active().reload();
}, REFRESH_MS);

(async () => {
  await loadTypes();
  active().activate();
  await active().reload();
  if (!state.type) active().render?.();
  updateTimebar();
})();

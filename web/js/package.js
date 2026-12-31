// Sensor package view: everything sent through one Notecard — its sensors, their current values and
// ratings, and their history.
import { getObservations } from './api.js';
import { scaleFor, typeOrder, formatValue, formatAgo, formatTime } from './catalog.js';
import { rate, worst, bandText, RATINGS } from './rating.js';
import { gapFor, currentAt, lastAtOrBefore, breakAtGaps } from './gaps.js';
import { $, h, cssVar, ratingBadge, ratingDots } from './ui.js';

const uPlot = window.uPlot;

export function createPackageView(ctx) {
  const { state } = ctx;
  let loadSeq = 0;
  let parts = []; // one per sensor type: {type, sensor, rows, gap}
  let charts = [];

  const devices = () => [...new Set(state.sensors.map((s) => s.device_id))]
    .sort((a, b) => ctx.nameOf(a).localeCompare(ctx.nameOf(b), undefined, { numeric: true }));

  function fillPicker(ids) {
    if (!ids.includes(state.packageId)) state.packageId = ids[0] ?? null;
    $('p-device').replaceChildren(...ids.map((id) => h('option', { value: id, selected: id === state.packageId }, ctx.nameOf(id))));
  }

  function destroyCharts() {
    for (const c of charts) c.destroy();
    charts = [];
  }

  async function reload() {
    const seq = ++loadSeq;
    const ids = devices();
    fillPicker(ids);
    const id = state.packageId;
    if (!id) {
      destroyCharts();
      parts = [];
      $('p-body').replaceChildren(h('p', { class: 'muted' }, 'No data has arrived yet.'));
      return;
    }
    const sensors = state.sensors.filter((s) => s.device_id === id)
      .sort((a, b) => typeOrder(a.sensor_type) - typeOrder(b.sensor_type) || a.sensor_type.localeCompare(b.sensor_type));
    ctx.status('Loading…');
    try {
      const { from } = ctx.filters();
      const loaded = await Promise.all(sensors.map(async (sensor) => {
        const { rows } = await getObservations({ device: id, type: sensor.sensor_type, from }, 20000);
        return { type: sensor.sensor_type, sensor, rows, gap: gapFor(rows.map((r) => r.ts)) };
      }));
      if (seq !== loadSeq) return;
      parts = loaded;
      ctx.status('');
      render();
      ctx.dataChanged();
    } catch (e) {
      if (seq === loadSeq) ctx.status('Could not load data: ' + e.message, true);
    }
  }

  function measurementCard(part, t) {
    const { type, sensor, rows, gap } = part;
    const sc = scaleFor(type);
    const limits = ctx.limitsFor(sensor.device_id, type);
    const now = currentAt(rows, t, gap);
    const last = lastAtOrBefore(rows, t);
    const make = [sensor.make, sensor.model].filter(Boolean).join(' ');
    return h('section', { class: 'a-card' },
      h('div', { class: 'a-card-head' }, h('h3', {}, sc.label), limits ? ratingBadge(rate(now?.mean, limits)) : ''),
      now
        ? h('div', { class: 'big' }, formatValue(now.mean, sc), now.stddev != null ? h('small', {}, ` ± ${formatValue(now.stddev, null)}`) : '')
        : h('div', { class: 'no-reading' }, 'No reading at this time'),
      h('div', { class: 'caption' }, [
        now ? `Measured ${formatTime(now.ts)}` : last ? `Last reading ${formatTime(last.ts)}` : 'Nothing in this time period',
        sensor.depth_unknown ? 'depth not reported' : `depth ${formatValue(sensor.depth, null)} m`,
        make,
      ].filter(Boolean).join(' · ')),
      limits ? h('div', { class: 'caption' }, bandText(limits).map((b, i) => `${RATINGS[i].label}: ${b}`).join(' · ')) : '',
      h('div', { class: 'a-chart p-chart', 'data-type': type }));
  }

  function summaryCard(id, t) {
    const mine = parts.map((p) => p.sensor);
    const info = mine.find((s) => s.name) || mine[0];
    const newest = mine.reduce((a, b) => (b.last_seen > a.last_seen ? b : a));
    const live = parts.map((p) => ({ p, o: currentAt(p.rows, t, p.gap) }));
    const overall = worst(live.map(({ p, o }) => rate(o?.mean, ctx.limitsFor(id, p.type))));
    const rated = parts.some((p) => ctx.limitsFor(id, p.type));
    const reporting = live.some(({ o }) => o);
    const row = (k, v) => [h('dt', {}, k), h('dd', {}, v)];
    return h('section', { class: 'a-card detail-like' },
      h('div', { class: 'a-card-head' },
        h('h2', {}, ctx.nameOf(id)),
        !reporting ? ratingBadge(null) : rated ? ratingBadge(overall) : ''),
      h('div', { class: 'caption' }, rated ? 'Overall rating is the worst of the sensors with a reading, as on the device.' : ''),
      h('dl', {},
        ...row('Notecard ID', id),
        ...row('Last report', `${formatAgo(newest.last_seen)} (${formatTime(newest.last_seen)})`),
        ...row('Supply voltage', info.voltage == null ? 'not reported' : `${info.voltage.toFixed(2)} V`),
        ...row('Location', `${newest.lat.toFixed(5)}, ${newest.lon.toFixed(5)}${newest.position_estimated ? ' (estimated from cell or WiFi, not GPS)' : ''}`),
        ...(info.elev_m == null ? [] : row('Height above sea level', `${info.elev_m.toFixed(1)} m`)),
        ...row('Sensors', String(parts.length))));
  }

  function drawChart(part, el) {
    const { type, sensor, rows, gap } = part;
    if (!rows.length) { el.replaceChildren(h('p', { class: 'muted' }, 'No readings in this time period.')); return; }
    const sc = scaleFor(type);
    const pts = breakAtGaps(rows.map((r) => ({ x: r.ts, y: r.mean })), gap);
    const text = cssVar('--muted') || '#666';
    const grid = cssVar('--line') || '#ddd';
    const axis = { stroke: text, grid: { stroke: grid }, ticks: { stroke: grid } };
    const limits = ctx.limitsFor(sensor.device_id, type);
    charts.push(new uPlot({
      width: el.clientWidth || 300, height: 180,
      legend: { show: false }, cursor: { drag: { x: true, y: false } },
      scales: { x: { time: true } },
      axes: [axis, { ...axis, label: sc.unit || undefined, size: 56 }],
      series: [{}, { stroke: cssVar('--accent') || '#0b6e99', width: 2, points: { show: false } }],
      plugins: [ratingDots([limits], rows.length < 200 ? 3.5 : 2)],
    }, [pts.map((p) => p.x), pts.map((p) => p.y)], el));
  }

  function render() {
    if ($('view-package').hidden || !parts.length) return;
    destroyCharts();
    const t = state.asOf ?? Date.now() / 1000;
    const id = state.packageId;
    $('p-body').replaceChildren(summaryCard(id, t), h('div', { class: 'p-grid' }, ...parts.map((p) => measurementCard(p, t))));
    for (const part of parts) drawChart(part, $('p-body').querySelector(`[data-type="${CSS.escape(part.type)}"]`));
  }

  $('p-device').addEventListener('change', () => { state.packageId = $('p-device').value; reload(); });
  $('p-map').addEventListener('click', () => ctx.openMap());
  let lastW = 0;
  new ResizeObserver(() => {
    const w = $('p-body').clientWidth;
    if (w !== lastW) { lastW = w; render(); }
  }).observe($('p-body'));

  return {
    reload,
    render,
    timeRange: () => {
      const first = parts.flatMap((p) => (p.rows.length ? [p.rows[0].ts] : []));
      return first.length ? [Math.min(...first), Date.now() / 1000] : null;
    },
    setAsOf: render,
    activate() {},
    deactivate() {},
  };
}

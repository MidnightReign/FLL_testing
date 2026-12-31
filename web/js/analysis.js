// Data analysis view: compare the selected sensors with an overlaid time-series chart, a summary
// table, a depth-profile chart, and a CSV download, all under the shared filters.
import { getJSON, getObservations } from './api.js';
import { scaleFor, formatValue, formatTime } from './catalog.js';
import {
  BUCKET_LABEL, BUCKET_SECONDS, chooseBucket, depthLevels, levelKey, seriesFromLevels, mergeSummary, mergeBuckets,
  profilerDevices, alignSeries, latestPerDepth,
  sortRows, typesForDevices, seriesStyle,
} from './analysismath.js';
import { $, h, cssVar, ratingDots } from './ui.js';
import { gapFor, breakAtGaps } from './gaps.js';
import { rate, RATINGS } from './rating.js';

const uPlot = window.uPlot;
const MAX_EXPORT_ROWS = 200000;
const SVGNS = 'http://www.w3.org/2000/svg';

function svg(tag, attrs = {}, ...kids) {
  const e = document.createElementNS(SVGNS, tag);
  for (const [k, v] of Object.entries(attrs)) if (v != null) e.setAttribute(k, v);
  for (const k of kids.flat()) e.append(k instanceof Node ? k : document.createTextNode(String(k)));
  return e;
}

export function createAnalysisView(ctx) {
  const { state } = ctx;
  let loadSeq = 0;
  let bucketChoice = 'auto'; // user override: auto | raw | hour | day | week
  let summary = [];
  let series = [];
  let levels = new Map(); // device -> depth levels (nearby drifting depths grouped)
  let tableRows = []; // summary merged per device and depth level
  let seriesData = null; // { bucket, points }
  let profileRows = [];
  let profileCapped = false;
  let chart = null;
  let sortKey = 'device_id';
  let sortDir = 'asc';
  let tsRange = null;

  // ---------- helpers ----------
  function baseParams() {
    const f = ctx.filters();
    return { type: f.type, from: f.from, depth_min: f.depth_min, depth_max: f.depth_max, device: ctx.selection.ids().join(',') };
  }

  function empty(content) {
    $('a-empty').hidden = !content;
    $('a-body').hidden = !!content;
    if (content) $('a-empty').replaceChildren(...[].concat(content));
  }

  function selectionShortcuts() {
    return h('div', { class: 'row' },
      h('button', { class: 'primary', onclick: () => { ctx.openMap(); ctx.startSelecting('lasso'); } }, 'Select sensors on the map'),
      h('button', { onclick: () => { ctx.openMap(); ctx.openSensorList(); } }, 'Choose from a list'));
  }

  // ---------- data ----------
  async function reload() {
    const seq = ++loadSeq;
    const ids = ctx.selection.ids();
    destroyChart();
    if (!ids.length) {
      summary = []; tsRange = null;
      empty([
        h('h2', {}, 'Compare sensors'),
        h('p', {}, 'Choose the sensors you want to compare: draw around them or tap them on the map, or pick them from a list. Their readings will appear here as a chart, a summary table, and a depth profile, and you can download them.'),
        selectionShortcuts(),
      ]);
      ctx.dataChanged();
      return;
    }
    const f = ctx.filters();
    if (!f.type) { empty(h('p', {}, 'No data has arrived yet.')); return; }
    ctx.status('Loading…');
    try {
      const p = baseParams();
      const j = await getJSON('summary', p);
      if (seq !== loadSeq) return;
      summary = j.summary;
      if (!summary.length) {
        const types = typesForDevices(state.sensors, ids).map((t) => scaleFor(t).label);
        empty([
          h('h2', {}, `No ${scaleFor(f.type).label.toLowerCase()} readings`),
          h('p', {}, `None of the ${ids.length} selected sensor${ids.length > 1 ? 's' : ''} reported ${scaleFor(f.type).label.toLowerCase()} in this time period and depth range.`),
          types.length ? h('p', {}, `They do report: ${types.join(', ')}. Pick one under Measurement above, or choose a longer time period.`)
            : h('p', {}, 'Try a longer time period.'),
          selectionShortcuts(),
        ]);
        ctx.status('');
        tsRange = null;
        ctx.dataChanged();
        return;
      }
      empty(null);
      levels = depthLevels(summary);
      series = seriesFromLevels(levels);
      tableRows = mergeSummary(summary, levels);
      const first = Math.min(...summary.map((r) => r.first_ts));
      const last = Math.max(...summary.map((r) => r.last_ts));
      tsRange = [first, Math.max(last, Date.now() / 1000)];
      const total = summary.reduce((a, r) => a + r.readings, 0);
      const bucket = bucketChoice === 'auto' ? chooseBucket(total, (f.from ? Date.now() / 1000 - f.from : last - first) || 1) : bucketChoice;

      // time series
      let points = [];
      let rawRows = null;
      if (bucket === 'raw') {
        const { rows, capped } = await getObservations(p, 100000);
        if (seq !== loadSeq) return;
        rawRows = rows;
        points = rows.map((r) => ({ key: levelKey(levels, r.device_id, r.depth), x: r.ts, y: r.mean }));
        if (capped) ctx.status('Very many readings: the chart shows the earliest 100,000. Choose averaging to see the whole period.', true);
        else ctx.status('');
      } else {
        const a = await getJSON('aggregates', { ...p, bucket, group: 'device' });
        if (seq !== loadSeq) return;
        points = mergeBuckets(a.buckets, levels, BUCKET_SECONDS[bucket] / 2);
        ctx.status('');
      }
      seriesData = { bucket, points };

      // profiles: reuse raw rows when we have them, else fetch the profiling devices only
      const profs = profilerDevices(levels);
      profileCapped = false;
      if (!profs.length) profileRows = [];
      else if (rawRows) profileRows = rawRows.filter((r) => profs.includes(r.device_id));
      else {
        const { rows, capped } = await getObservations({ ...p, device: profs.join(',') }, 100000);
        if (seq !== loadSeq) return;
        profileRows = rows;
        profileCapped = capped;
      }
      renderAll();
      ctx.dataChanged();
    } catch (e) {
      if (seq === loadSeq) ctx.status('Could not load data: ' + e.message, true);
    }
  }

  // ---------- rendering ----------
  function renderAll() {
    if (!summary.length) return;
    const sc = scaleFor(state.type);
    const ids = ctx.selection.ids();
    $('a-sel').textContent = `${ids.length} sensor${ids.length > 1 ? 's' : ''} selected · ${sc.label}${sc.unit ? ` (${sc.unit})` : ''}`;
    renderCsv();
    renderChart();
    renderTable();
    renderProfile();
  }

  function renderCsv() {
    const p = baseParams();
    const q = new URLSearchParams();
    for (const [k, v] of Object.entries({ ...p, unit: scaleFor(state.type).unit })) if (v !== undefined && v !== null && v !== '') q.set(k, v);
    $('a-csv').href = '/api/v1/export.csv?' + q.toString();
    const total = summary.reduce((a, r) => a + r.readings, 0);
    const note = $('a-csv-note');
    note.hidden = total <= MAX_EXPORT_ROWS;
    note.textContent = `These choices match ${total.toLocaleString()} readings; the download is limited to the first ${MAX_EXPORT_ROWS.toLocaleString()}. Choose a shorter time period or fewer sensors to get everything.`;
  }

  function destroyChart() {
    if (chart) { chart.destroy(); chart = null; }
  }

  function renderChart() {
    destroyChart();
    const el = $('a-ts');
    el.replaceChildren();
    const { bucket, points } = seriesData;
    $('a-avg-label').textContent = BUCKET_LABEL[bucket] + (bucketChoice === 'auto' && bucket !== 'raw' ? ' (chosen because there are many readings)' : '');
    for (const b of document.querySelectorAll('#a-bucket button')) b.setAttribute('aria-pressed', String(b.dataset.b === bucketChoice));
    // break each line where a sensor has no readings (averaged charts: any empty bucket)
    const broken = series.flatMap((s) => {
      const mine = points.filter((p) => p.key === s.key).sort((a, b) => a.x - b.x);
      return breakAtGaps(mine, bucket === 'raw' ? gapFor(mine.map((p) => p.x)) : 1.5 * BUCKET_SECONDS[bucket]);
    });
    const data = alignSeries(broken, series.map((s) => s.key));
    if (data[0].length < 1) { el.textContent = 'No readings in this range.'; return; }
    const sc = scaleFor(state.type);
    const text = cssVar('--muted') || '#666';
    const grid = cssVar('--line') || '#ddd';
    chart = new uPlot({
      width: el.clientWidth || 320,
      height: Math.max(220, Math.min(360, Math.round((el.clientWidth || 320) * 0.45))),
      legend: { show: true, live: false },
      cursor: { drag: { x: true, y: false } },
      scales: { x: { time: true }, y: { auto: true } },
      axes: [
        { stroke: text, grid: { stroke: grid }, ticks: { stroke: grid } },
        { stroke: text, grid: { stroke: grid }, ticks: { stroke: grid }, label: sc.unit || sc.label, size: 60 },
      ],
      series: [
        {},
        ...series.map((s, i) => {
          const st = seriesStyle(i);
          return { label: seriesName(s), stroke: st.color, dash: st.dash, width: 2, points: { show: false } };
        }),
      ],
      plugins: [ratingDots(series.map((s) => ctx.limitsFor(s.device)), points.length < 300 ? 3.5 : 2)],
    }, data, el);
  }

  const seriesName = (s) => ctx.nameOf(s.device) + s.label.slice(s.device.length);

  function renderTable() {
    const sc = scaleFor(state.type);
    const cols = [
      ['device_id', 'Sensor', (r) => ctx.nameOf(r.device_id)],
      ['depth', 'Depth (m)', (r) => r.depth_label],
      ['readings', 'Readings', (r) => r.readings.toLocaleString()],
      ['min', 'Lowest', (r) => formatValue(r.min, sc)],
      ['max', 'Highest', (r) => formatValue(r.max, sc)],
      ['mean', 'Average', (r) => formatValue(r.mean, sc)],
      ['stddev', 'Variation (±1 SD)', (r) => (r.stddev == null ? '–' : formatValue(r.stddev, sc))],
      ['first_ts', 'First reading', (r) => formatTime(r.first_ts)],
      ['last_ts', 'Last reading', (r) => formatTime(r.last_ts)],
    ];
    const rows = sortRows(tableRows, sortKey, sortDir);
    $('a-table').replaceChildren(
      h('caption', { class: 'sr-only' }, 'Summary statistics for the selected sensors. Activate a column heading to sort.'),
      h('thead', {}, h('tr', {}, ...cols.map(([k, label]) => h('th', {
        scope: 'col', 'aria-sort': k === sortKey ? (sortDir === 'asc' ? 'ascending' : 'descending') : 'none',
      }, h('button', {
        class: 'sort', onclick: () => {
          if (sortKey === k) sortDir = sortDir === 'asc' ? 'desc' : 'asc';
          else { sortKey = k; sortDir = 'asc'; }
          renderTable();
        },
      }, label, h('span', { class: 'arrow', 'aria-hidden': 'true' }, k === sortKey ? (sortDir === 'asc' ? ' ▲' : ' ▼') : '')))))),
      h('tbody', {}, ...rows.map((r) => h('tr', {}, ...cols.map(([k, , f], i) => (i === 0 ? h('th', { scope: 'row' }, f(r)) : h('td', { class: k === 'device_id' ? '' : 'num' }, f(r))))))),
    );
  }

  function renderProfile() {
    const el = $('a-profile');
    const cap = $('a-prof-cap');
    const profs = profilerDevices(levels);
    if (!profs.length) {
      cap.textContent = '';
      el.replaceChildren(h('p', { class: 'muted' }, 'A depth profile needs sensors that measure at clearly different depths (at least 1 m apart). None of the selected sensors do. Select a profiling buoy to see how readings change with depth.'));
      return;
    }
    const sc = scaleFor(state.type);
    const asOf = state.asOf ?? Infinity;
    const byDev = latestPerDepth(profileRows, asOf, levels);
    const t = state.asOf ?? Date.now() / 1000;
    const silent = [];
    for (const d of profs) {
      const gap = gapFor(profileRows.filter((r) => r.device_id === d).map((r) => r.ts));
      const now = (byDev.get(d) || []).filter((p) => t - p.ts <= gap);
      byDev.set(d, now);
      if (!now.length) silent.push(ctx.nameOf(d));
    }
    cap.textContent = `${state.asOf == null ? 'Latest readings' : 'Readings as of ' + formatTime(state.asOf)} at each depth. Bars show ±1 standard deviation.`
      + (profileCapped ? ' (Very many readings: some recent ones may be missing.)' : '')
      + (silent.length ? ` No reading at this time: ${silent.join(', ')}.` : '');
    const lines = profs.map((d) => [d, byDev.get(d) || []]).filter(([, v]) => v.length);
    if (!lines.length) {
      el.replaceChildren(h('p', { class: 'muted' }, 'No profile readings at this time. Move the time slider to when the sensors were reporting.'));
      return;
    }
    const all = lines.flatMap(([, v]) => v);
    let vmin = Math.min(...all.map((p) => p.mean - (p.stddev || 0)));
    let vmax = Math.max(...all.map((p) => p.mean + (p.stddev || 0)));
    if (vmax - vmin < 1e-9) { vmin -= 1; vmax += 1; }
    const pad = (vmax - vmin) * 0.06; vmin -= pad; vmax += pad;
    const dmax = Math.max(...all.map((p) => p.depth)) * 1.08 || 1;
    const W = Math.max(280, el.clientWidth || 320);
    const H = Math.max(240, Math.min(380, Math.round(W * 0.6)));
    const m = { l: 52, r: 16, t: 28, b: 40 };
    const X = (v) => m.l + ((v - vmin) / (vmax - vmin)) * (W - m.l - m.r);
    const Y = (d) => m.t + (d / dmax) * (H - m.t - m.b);
    const textC = cssVar('--text') || '#222';
    const muted = cssVar('--muted') || '#666';
    const grid = cssVar('--line') || '#ddd';
    const ticks = (lo, hi, n) => { const s = (hi - lo) / n; return Array.from({ length: n + 1 }, (_, i) => lo + s * i); };
    const kids = [];
    for (const v of ticks(vmin + pad, vmax - pad, 4)) {
      kids.push(svg('line', { x1: X(v), x2: X(v), y1: m.t, y2: H - m.b, stroke: grid }));
      kids.push(svg('text', { x: X(v), y: m.t - 8, 'text-anchor': 'middle', fill: muted, 'font-size': 11 }, formatValue(v, null)));
    }
    for (const d of ticks(0, dmax / 1.08, 4)) {
      kids.push(svg('line', { x1: m.l, x2: W - m.r, y1: Y(d), y2: Y(d), stroke: grid }));
      kids.push(svg('text', { x: m.l - 6, y: Y(d) + 4, 'text-anchor': 'end', fill: muted, 'font-size': 11 }, `${formatValue(d, null, d < 10 ? 1 : 0)} m`));
    }
    kids.push(svg('text', { x: (m.l + W - m.r) / 2, y: H - 8, 'text-anchor': 'middle', fill: muted, 'font-size': 12 }, `${sc.label}${sc.unit ? ` (${sc.unit})` : ''}`));
    kids.push(svg('text', { x: 12, y: (m.t + H - m.b) / 2, 'text-anchor': 'middle', fill: muted, 'font-size': 12, transform: `rotate(-90 12 ${(m.t + H - m.b) / 2})` }, 'Depth (deeper is lower)'));
    lines.forEach(([dev, pts]) => {
      const st = seriesStyle(series.findIndex((s) => s.device === dev));
      const g = svg('g', { 'aria-label': dev });
      g.append(svg('polyline', {
        points: pts.map((p) => `${X(p.mean)},${Y(p.depth)}`).join(' '), fill: 'none', stroke: st.color, 'stroke-width': 2,
        'stroke-dasharray': st.dash.length ? st.dash.join(' ') : null,
      }));
      for (const p of pts) {
        if (p.stddev) g.append(svg('line', { x1: X(p.mean - p.stddev), x2: X(p.mean + p.stddev), y1: Y(p.depth), y2: Y(p.depth), stroke: st.color, 'stroke-width': 1.5, opacity: 0.7 }));
        const rating = rate(p.mean, ctx.limitsFor(dev));
        g.append(svg('circle', { cx: X(p.mean), cy: Y(p.depth), r: 5, fill: rating === null ? st.color : RATINGS[rating].color, stroke: textC, 'stroke-width': 0.5 },
          svg('title', {}, `${ctx.nameOf(dev)}, ${formatValue(p.depth, null)} m: ${formatValue(p.mean, sc)}${p.stddev ? ` ± ${formatValue(p.stddev, null)}` : ''}${rating === null ? '' : ` ${RATINGS[rating].label}`} (${formatTime(p.ts)})`)));
      }
      const lastP = pts[pts.length - 1];
      g.append(svg('text', { x: Math.min(X(lastP.mean) + 6, W - m.r - 4), y: Y(lastP.depth) + 14, fill: textC, 'font-size': 11, 'text-anchor': X(lastP.mean) > W * 0.7 ? 'end' : 'start' }, ctx.nameOf(dev)));
      kids.push(g);
    });
    el.replaceChildren(svg('svg', { width: W, height: H, viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': `Depth profile of ${sc.label} for ${lines.length} sensor(s)` }, ...kids));
  }

  // ---------- controls ----------
  for (const b of document.querySelectorAll('#a-bucket button')) {
    b.addEventListener('click', () => { bucketChoice = b.dataset.b; reload(); });
  }
  $('a-change').addEventListener('click', () => { ctx.openMap(); ctx.startSelecting('tap'); });
  let lastW = 0;
  new ResizeObserver(() => {
    const w = $('a-ts').clientWidth;
    if (w === lastW) return; // only react to width changes (chart height follows width)
    lastW = w;
    if (!$('view-analysis').hidden && summary.length && seriesData) { renderChart(); renderProfile(); }
  }).observe($('a-ts'));
  ctx.selection.subscribe(() => { if (!$('view-analysis').hidden) reload(); });

  return {
    reload,
    render: () => { if (summary.length && seriesData) renderAll(); },
    timeRange: () => tsRange,
    setAsOf: () => renderProfile(),
    activate() {},
    deactivate() {},
  };
}

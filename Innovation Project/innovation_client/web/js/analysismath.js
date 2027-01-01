// Pure helpers for the Data analysis view (no DOM), unit tested in Node.

export const RAW_THRESHOLD = 5000; // more readings than this -> averaged chart
export const TARGET_POINTS = 500; // per series, when averaging
export const BUCKET_SECONDS = { hour: 3600, day: 86400, week: 604800 };
export const BUCKET_LABEL = { raw: 'Every reading', hour: 'Hourly averages', day: 'Daily averages', week: 'Weekly averages' };

// Okabe–Ito categorical colors (color-blind safe), black swapped for gray so it shows in dark mode.
export const SERIES_COLORS = ['#0072B2', '#E69F00', '#009E73', '#D55E00', '#CC79A7', '#56B4E9', '#F0E442', '#999999'];
// Dash patterns cycle on a different period so lines differ by more than color.
export const SERIES_DASHES = [[], [8, 4], [2, 4], [12, 4, 2, 4], [4, 4]];

export const seriesKey = (device, depth) => `${device}|${depth}`;

export function seriesStyle(i) {
  return { color: SERIES_COLORS[i % SERIES_COLORS.length], dash: SERIES_DASHES[i % SERIES_DASHES.length] };
}

/**
 * Chooses raw readings or an averaging bucket: raw when the total is small enough, otherwise the
 * finest bucket that keeps each series near `TARGET_POINTS` points over `spanSeconds`.
 */
export function chooseBucket(totalReadings, spanSeconds, { threshold = RAW_THRESHOLD, target = TARGET_POINTS } = {}) {
  if (totalReadings <= threshold) return 'raw';
  for (const b of ['hour', 'day']) {
    if (spanSeconds / BUCKET_SECONDS[b] <= target) return b;
  }
  return 'week';
}

// ---------- depth levels ----------
// A sensor's reported depth often drifts a little between readings (e.g. 5.52, 5.56, 5.6 m...).
// Treating every exact depth as its own series would give one line per reading, so depths are
// grouped into levels: a new level starts only where consecutive depths are `gap` metres or more
// apart (a profiling buoy measuring at 1, 3, 5 m keeps one level per depth).
export const DEPTH_GAP_M = 1.0;

/** Map device -> sorted levels [{lo, hi}] from summary rows (one row per exact depth). */
export function depthLevels(summary, gap = DEPTH_GAP_M) {
  const byDev = new Map();
  for (const r of summary) {
    if (!byDev.has(r.device_id)) byDev.set(r.device_id, new Set());
    byDev.get(r.device_id).add(r.depth);
  }
  const out = new Map();
  for (const [dev, set] of byDev) {
    const ds = [...set].sort((a, b) => a - b);
    const levels = [];
    for (const d of ds) {
      const last = levels[levels.length - 1];
      if (last && d - last.hi < gap) last.hi = d;
      else levels.push({ lo: d, hi: d });
    }
    out.set(dev, levels);
  }
  return out;
}

/** Index of the level holding `depth` (nearest level if outside every range). */
export function levelIndex(levels, depth) {
  let best = 0;
  let bd = Infinity;
  for (let i = 0; i < levels.length; i++) {
    const { lo, hi } = levels[i];
    if (depth >= lo && depth <= hi) return i;
    const dist = Math.min(Math.abs(depth - lo), Math.abs(depth - hi));
    if (dist < bd) { bd = dist; best = i; }
  }
  return best;
}

export function levelKey(levelsByDev, device, depth) {
  return `${device}#${levelIndex(levelsByDev.get(device) || [], depth)}`;
}

function fmtDepth(d) {
  return Number.isInteger(d) ? String(d) : d.toFixed(1);
}

export function depthLabel({ lo, hi }) {
  return lo === hi || fmtDepth(lo) === fmtDepth(hi) ? fmtDepth(lo) : `${fmtDepth(lo)}–${fmtDepth(hi)}`;
}

/** Series descriptors: one per device and depth level; the depth appears only for multi-level devices. */
export function seriesFromLevels(levelsByDev) {
  const out = [];
  for (const dev of [...levelsByDev.keys()].sort((a, b) => a.localeCompare(b))) {
    const levels = levelsByDev.get(dev);
    levels.forEach((lv, i) => out.push({
      key: `${dev}#${i}`,
      device: dev,
      level: lv,
      label: levels.length > 1 ? `${dev} at ${depthLabel(lv)} m` : dev,
    }));
  }
  return out;
}

/** Devices with two or more depth levels (profiling sensors). */
export function profilerDevices(levelsByDev) {
  return [...levelsByDev].filter(([, lv]) => lv.length >= 2).map(([d]) => d).sort();
}

/**
 * Pools groups of (n, mean, stddev) into one: sample-count-weighted mean and the combined sample
 * standard deviation (within-group plus between-group spread), matching the server's formula.
 */
export function pool(groups) {
  const gs = groups.map((g) => ({ n: Math.max(1, g.n ?? 1), mean: g.mean, sd: g.stddev ?? 0 }));
  const N = gs.reduce((a, g) => a + g.n, 0);
  if (!N) return { n: 0, mean: NaN, stddev: null };
  const mean = gs.reduce((a, g) => a + g.n * g.mean, 0) / N;
  const ss = gs.reduce((a, g) => a + (g.n - 1) * g.sd * g.sd + g.n * (g.mean - mean) ** 2, 0);
  return { n: N, mean, stddev: N > 1 ? Math.sqrt(ss / (N - 1)) : null };
}

/** Combines per-exact-depth summary rows into one row per device and depth level. */
export function mergeSummary(summary, levelsByDev) {
  const groups = new Map();
  for (const r of summary) {
    const k = levelKey(levelsByDev, r.device_id, r.depth);
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(r);
  }
  return [...groups].map(([key, rows]) => {
    const lv = levelsByDev.get(rows[0].device_id)[Number(key.slice(key.lastIndexOf('#') + 1))];
    const p = pool(rows);
    return {
      key,
      device_id: rows[0].device_id,
      sensor_type: rows[0].sensor_type,
      depth: lv.lo,
      depth_label: depthLabel(lv),
      readings: rows.reduce((a, r) => a + r.readings, 0),
      n: p.n,
      min: Math.min(...rows.map((r) => r.min)),
      max: Math.max(...rows.map((r) => r.max)),
      mean: p.mean,
      stddev: p.stddev,
      first_ts: Math.min(...rows.map((r) => r.first_ts)),
      last_ts: Math.max(...rows.map((r) => r.last_ts)),
    };
  });
}

/** Pools per-exact-depth aggregate buckets into chart points per depth level: [{key, x, y}]. */
export function mergeBuckets(buckets, levelsByDev, halfBucket = 0) {
  const groups = new Map();
  for (const b of buckets) {
    const key = levelKey(levelsByDev, b.device_id, b.depth);
    const gk = `${key}@${b.bucket_start}`;
    if (!groups.has(gk)) groups.set(gk, { key, x: b.bucket_start + halfBucket, items: [] });
    groups.get(gk).items.push(b);
  }
  return [...groups.values()].map((g) => ({ key: g.key, x: g.x, y: pool(g.items).mean }));
}

/**
 * Aligns point lists into uPlot's columnar format: [xs, ...ys]. A series with nothing at an x gets
 * `undefined` (the line carries across it); a point with y = null is a real gap (the line breaks).
 * `points` items: {key, x, y}. `keys` fixes the series order.
 */
export function alignSeries(points, keys) {
  const xs = [...new Set(points.map((p) => p.x))].sort((a, b) => a - b);
  const xi = new Map(xs.map((x, i) => [x, i]));
  const cols = keys.map(() => new Array(xs.length).fill(undefined));
  const ki = new Map(keys.map((k, i) => [k, i]));
  for (const p of points) {
    const k = ki.get(p.key);
    if (k !== undefined) cols[k][xi.get(p.x)] = p.y;
  }
  return [xs, ...cols];
}

/**
 * Latest reading at or before `asOf` for each device and depth (or depth level, when
 * `levelsByDev` is given). Returns Map device -> [{depth, mean, stddev, ts}] sorted by depth.
 */
export function latestPerDepth(rows, asOf = Infinity, levelsByDev = null) {
  const best = new Map();
  for (const r of rows) {
    if (r.ts > asOf) continue;
    const k = levelsByDev ? levelKey(levelsByDev, r.device_id, r.depth) : seriesKey(r.device_id, r.depth);
    const cur = best.get(k);
    if (!cur || r.ts > cur.ts || (r.ts === cur.ts && (r.id ?? 0) > (cur.id ?? 0))) best.set(k, r);
  }
  const out = new Map();
  for (const r of best.values()) {
    if (!out.has(r.device_id)) out.set(r.device_id, []);
    out.get(r.device_id).push({ depth: r.depth, mean: r.mean, stddev: r.stddev ?? null, ts: r.ts });
  }
  for (const arr of out.values()) arr.sort((a, b) => a.depth - b.depth);
  return out;
}

/** Stable sort of table rows by a column; strings compare naturally, nulls always last. */
export function sortRows(rows, key, dir = 'asc') {
  const sign = dir === 'desc' ? -1 : 1;
  return rows
    .map((r, i) => [r, i])
    .sort(([a, ia], [b, ib]) => {
      const x = a[key];
      const y = b[key];
      const xn = x === null || x === undefined || Number.isNaN(x);
      const yn = y === null || y === undefined || Number.isNaN(y);
      if (xn || yn) return xn === yn ? ia - ib : xn ? 1 : -1;
      const c = typeof x === 'string' || typeof y === 'string'
        ? String(x).localeCompare(String(y), undefined, { numeric: true })
        : x - y;
      return c * sign || ia - ib;
    })
    .map(([r]) => r);
}

/** Measurement types reported by the given devices (from a /sensors list), sorted. */
export function typesForDevices(sensors, devices) {
  const set = new Set(devices);
  return [...new Set(sensors.filter((s) => set.has(s.device_id)).map((s) => s.sensor_type))].sort();
}

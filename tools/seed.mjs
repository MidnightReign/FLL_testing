// Posts synthetic readings for demo sensors in Lake Celilo (the Columbia River pool above
// The Dalles Dam, Oregon/Washington) through the real ingest API. Dev/demo use only.
//
//   node tools/seed.mjs --token s3cret [--url http://localhost:8080] [--days 7] [--interval-min 120]
//
// Sensor positions come from tools/demo-sites.json: a row of 8 profiling buoys across the river
// (the demo cross-section) plus 5 surface sensors elsewhere in the pool. Every position was checked
// to lie in the water (with shore clearance) against OpenStreetMap's Lake Celilo outline.
// Readings are synthetic. Re-running adds a newer set of readings.

import { readFileSync } from 'node:fs';

const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, a, i, all) => {
    if (a.startsWith('--')) acc.push([a.slice(2), all[i + 1] && !all[i + 1].startsWith('--') ? all[i + 1] : 'true']);
    return acc;
  }, []),
);
const url = (args.url || 'http://localhost:8080').replace(/\/$/, '');
const token = args.token || process.env.WATERWATCH_INGEST_TOKEN;
const days = Number(args.days || 7);
const intervalMin = Number(args['interval-min'] || 120);
if (!token) {
  console.error('A token is required: --token <secret> or WATERWATCH_INGEST_TOKEN');
  process.exit(1);
}

const sites = JSON.parse(readFileSync(new URL('./demo-sites.json', import.meta.url), 'utf8'));
const LON = sites.center.lon;

function rng(seed) { // mulberry32
  return () => {
    seed |= 0; seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const rand = rng(42);
const gauss = () => Math.sqrt(-2 * Math.log(rand() + 1e-12)) * Math.cos(2 * Math.PI * rand());

const sensors = [];
sites.profilers.forEach((p, i) => {
  const depths = [];
  for (let d = 1; d <= p.bottom - 0.5; d += 2) depths.push(d);
  sensors.push({ ...p, depths, across: (i + 0.5) / sites.profilers.length, profiler: true });
});
const SURFACE_ACROSS = [0.08, 0.3, 0.55, 0.78, 0.95]; // varied position across the channel
sites.surface.forEach((p, i) => sensors.push({ ...p, depths: [0.5], across: SURFACE_ACROSS[i % 5], profiler: false }));

const now = Math.floor(Date.now() / 1000);
const start = now - days * 86400;
const stepS = intervalMin * 60;

// Synthetic but plausible variation so the color scales have something to show: a warm, productive
// surface layer over cold deep water, shallow banks that run warmer, a turbid tributary plume along
// the Oregon (south) bank that pulses with a mid-week "storm", and slow week-long drift.
function reading(s, depth, ts, type) {
  const localHour = ((ts % 86400) / 3600 + 24 + LON / 15) % 24;
  const diurnal = Math.sin(((localHour - 9) / 24) * 2 * Math.PI);
  const day = (ts - start) / 86400;
  const shore = 1 - Math.sin(Math.PI * s.across); // 0 mid-channel .. 1 at the banks
  const storm = Math.exp(-(((day - days * 0.55) / 0.9) ** 2)); // pulse around 55% through the window
  let mean, sd;
  switch (type) {
    case 'temperature': {
      const layer = Math.exp(-depth / 4.5); // warm surface layer thickness
      mean = 9.5 + 0.35 * day
        + layer * (4.5 + 2.0 * diurnal)
        + 4.0 * shore * shore * Math.exp(-depth / 6)
        - 0.12 * depth;
      sd = 0.1 + 0.5 * layer + 0.3 * shore;
      break;
    }
    case 'turbidity': { // NTU
      const south = Math.max(0, 1 - s.across / 0.45); // plume hugs the south bank
      mean = 1.8
        + (5 + 16 * storm) * Math.pow(south, 1.4) * Math.exp(-depth / 14)
        + 0.18 * depth
        + (s.bottom - depth < 2.5 ? 4.5 : 0)
        + 1.0 * Math.abs(diurnal);
      sd = 0.3 + mean * 0.12;
      break;
    }
    default: { // dissolved oxygen, mg/L
      mean = 9.6 + (1.8 + 1.2 * diurnal) * Math.exp(-depth / 5) - 2.6 * (depth / 19) - 1.0 * shore;
      sd = 0.15 + depth * 0.02;
    }
  }
  mean += gauss() * sd * 0.5;
  const r = {
    device_id: s.id, timestamp: ts, lat: s.lat, lon: s.lon,
    depth, sensor_type: type, mean: Number(mean.toFixed(3)), std: Number(sd.toFixed(3)), n: 60,
    ...(s.profiler && depth === s.depths[s.depths.length - 1] ? { bottom_depth: s.bottom } : {}),
  };
  if (type === 'turbidity') {
    // Like the device firmware: mean/std are raw ADC counts; ntu_* carry the calibrated values.
    Object.assign(r, {
      mean: Math.round(30000 - 600 * mean), std: Number((600 * sd).toFixed(1)),
      ntu_mean: r.mean, ntu_std: r.std, ntu_cal: 'default',
    });
  }
  return r;
}

const all = [];
for (let ts = start; ts <= now; ts += stepS) {
  for (const s of sensors) {
    const types = s.profiler ? ['temperature', 'turbidity', 'dissolved_oxygen'] : ['temperature', 'turbidity'];
    for (const type of types) for (const depth of s.depths) all.push(reading(s, depth, ts, type));
  }
}

let stored = 0, dupes = 0, rejected = 0;
for (let i = 0; i < all.length; i += 500) {
  const res = await fetch(`${url}/api/v1/ingest`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Ingest-Token': token },
    body: JSON.stringify(all.slice(i, i + 500)),
  });
  const j = await res.json().catch(() => ({}));
  if (!res.ok && !j.results) {
    console.error(`Ingest failed (${res.status}): ${j.error || res.statusText}`);
    process.exit(1);
  }
  stored += j.stored || 0; dupes += j.duplicates || 0; rejected += j.rejected || 0;
}
const t = sites.transect;
console.log(`Posted ${all.length} readings from ${sensors.length} sensors over ${days} days: ${stored} stored, ${dupes} duplicates, ${rejected} rejected.`);
console.log(`Demo cross-river line (${sites.length_m} m): ${t.lat1},${t.lon1} -> ${t.lat2},${t.lon2}`);

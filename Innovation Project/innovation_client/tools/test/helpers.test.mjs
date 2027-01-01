import test from 'node:test';
import assert from 'node:assert/strict';
import { scaleFor, colorAt, colorFor, rgbAt, formatValue, formatAgo, CATALOG, splitDerived, typeOrder } from '../../web/js/catalog.js';
import {
  latestPerKey, toScene, uncertaintyOpacity, estimateBottom, bottomAt, idwGrid, niceTicks, defaultExaggeration,
  mergeBottom, bathyDepthAt,
} from '../../web/js/sectionmath.js';

test('catalog: known types carry units and ranges', () => {
  const s = scaleFor('temperature');
  assert.equal(s.unit, '°C');
  assert.equal(s.known, true);
  assert.ok(s.max > s.min);
  assert.ok(Object.keys(CATALOG).length >= 5);
});

test('catalog: unknown types fall back to an autoscaled generic scale', () => {
  const s = scaleFor('chlorophyll_a', [2, 8, 5]);
  assert.equal(s.known, false);
  assert.equal(s.label, 'Chlorophyll a');
  assert.equal(s.unit, '');
  assert.deepEqual([s.min, s.max], [2, 8]);
  const flat = scaleFor('x', [4, 4]);
  assert.ok(flat.max > flat.min, 'identical values still give a usable range');
  const none = scaleFor('x', []);
  assert.ok(none.max > none.min);
});

test('catalog: raw and calibrated values of one sensor are separate measurements', () => {
  const ntu = scaleFor('turbidity_ntu');
  assert.equal(ntu.unit, 'NTU');
  assert.equal(ntu.known, true);
  const raw = scaleFor('turbidity', [2800, 3000]);
  assert.equal(raw.known, false, 'raw counts have no standard range');
  assert.deepEqual([raw.min, raw.max], [2800, 3000]);
  assert.match(raw.label, /raw/i);
});

test('catalog: unlisted calibrated values borrow their sensor label and sort beside it', () => {
  assert.deepEqual(splitDerived('dissolved_oxygen_pct'), ['dissolved_oxygen', 'pct']);
  assert.equal(splitDerived('chlorophyll_a'), null);
  const s = scaleFor('dissolved_oxygen_pct', [80, 95]);
  assert.equal(s.label, 'Dissolved oxygen, pct');
  assert.deepEqual([s.min, s.max], [80, 95]);
  const types = ['chlorophyll_a', 'dissolved_oxygen_pct', 'turbidity', 'temperature', 'dissolved_oxygen', 'turbidity_ntu'];
  types.sort((a, b) => typeOrder(a) - typeOrder(b) || a.localeCompare(b));
  assert.deepEqual(types, ['temperature', 'turbidity_ntu', 'turbidity', 'dissolved_oxygen', 'dissolved_oxygen_pct', 'chlorophyll_a']);
});

test('color scale: endpoints, clamping, midpoint interpolation', () => {
  assert.equal(colorAt(0), '#440154');
  assert.equal(colorAt(1), '#fde725');
  assert.equal(colorAt(-5), '#440154');
  assert.equal(colorAt(9), '#fde725');
  assert.equal(colorAt(NaN), '#440154');
  assert.equal(colorAt(0.5), '#21908d');
  assert.equal(colorFor(15, { min: 0, max: 30 }), '#21908d');
  assert.equal(rgbAt(0.125).length, 3);
});

test('formatting', () => {
  assert.equal(formatValue(12.345, { unit: '°C' }), '12.3 °C');
  assert.equal(formatValue(0.456, { unit: '' }), '0.46');
  assert.equal(formatValue(NaN, {}), '–');
  assert.equal(formatAgo(1000, 1030), 'just now');
  assert.equal(formatAgo(0, 7200), '2 h ago');
  assert.equal(formatAgo(0, 86400 * 3), '3 days ago');
});

test('latestPerKey keeps the newest observation not after asOf', () => {
  const pts = [
    { id: 1, ts: 10, d: 'a', v: 1 }, { id: 2, ts: 20, d: 'a', v: 2 }, { id: 3, ts: 30, d: 'a', v: 3 },
    { id: 4, ts: 15, d: 'b', v: 9 },
  ];
  const r = latestPerKey(pts, 25, (p) => p.d).sort((x, y) => x.d.localeCompare(y.d));
  assert.deepEqual(r.map((p) => p.v), [2, 9]);
  assert.equal(latestPerKey(pts, 5, (p) => p.d).length, 0);
});

test('toScene maps along/depth/across to x/y/z with exaggeration', () => {
  assert.deepEqual(toScene({ along_m: 120, depth: 4, across_m: -15 }, 10), { x: 120, y: -40, z: -15 });
  assert.deepEqual(toScene({ along_m: 0, depth: 0, across_m: 0 }, 5), { x: 0, y: -0, z: 0 });
});

test('uncertainty opacity falls as variability rises and stays in range', () => {
  assert.equal(uncertaintyOpacity(0, 30), 1);
  assert.equal(uncertaintyOpacity(undefined, 30), 1);
  const lo = uncertaintyOpacity(0.5, 30);
  const hi = uncertaintyOpacity(3, 30);
  assert.ok(hi < lo && lo < 1);
  assert.ok(Math.abs(uncertaintyOpacity(100, 30) - 0.35) < 1e-9);
});

test('bottom estimate: deepest per device, smooth between, flat flagged ends, gaps flagged', () => {
  const pts = [
    { device_id: 'a', along_m: 100, depth: 2 }, { device_id: 'a', along_m: 100, depth: 6 },
    { device_id: 'b', along_m: 300, depth: 4 },
    { device_id: 'c', along_m: 900, depth: 8, bottom_depth: 10 },
  ];
  const b = estimateBottom(pts, 1000, { samples: 100, gapM: 300 });
  assert.deepEqual(b.anchors.map((a) => a.depth), [6, 4, 10]); // deepest obs / reported bottom
  assert.equal(bottomAt(b, 100), 6);
  assert.equal(bottomAt(b, 300), 4);
  assert.equal(bottomAt(b, 900), 10);
  assert.equal(bottomAt(b, 50), 6, 'flat before first anchor');
  const mid = bottomAt(b, 200);
  assert.ok(Math.abs(mid - 5) < 1e-6, 'cosine easing hits the midpoint exactly halfway');
  const at = (x) => b.samples.find((s) => Math.abs(s.x - x) < 1e-9);
  assert.equal(at(0).estimated, true, 'before the first sensor is estimated');
  assert.equal(at(200).estimated, false, 'a 200 m span is under the 300 m gap');
  assert.equal(at(600).estimated, true, 'a 600 m span exceeds the gap threshold');
  assert.equal(at(1000).estimated, true, 'after the last sensor is estimated');
  assert.equal(estimateBottom([], 100).samples.length, 0);
  assert.equal(bottomAt({ samples: [] }, 5), Infinity);
});

test('idw interpolation reproduces sample values and blends between them', () => {
  const pts = [
    { along_m: 0, depth: 0, mean: 10 },
    { along_m: 100, depth: 0, mean: 20 },
  ];
  const g = idwGrid(pts, 100, 10, 3, 2, null); // x = 0, 50, 100; depth = 0, 10
  assert.equal(g[0], 10); // exact at sample
  assert.equal(g[2], 20);
  assert.ok(Math.abs(g[1] - 15) < 1e-9, 'halfway between equal-weight samples is the average');
  assert.ok(g[3] > 10 && g[3] < 20, 'values stay within the sample range');
});

test('idw masks cells below the bottom', () => {
  const pts = [{ along_m: 0, depth: 1, mean: 5 }, { along_m: 100, depth: 1, mean: 5 }];
  const bottom = { samples: [{ x: 0, depth: 2 }, { x: 100, depth: 2 }] };
  const g = idwGrid(pts, 100, 10, 2, 3, bottom); // depths 0, 5, 10
  assert.ok(Number.isFinite(g[0]));
  assert.ok(Number.isNaN(g[2]) && Number.isNaN(g[4]));
});

test('niceTicks and default exaggeration', () => {
  assert.deepEqual(niceTicks(10, 5), [0, 2, 4, 6, 8, 10]);
  assert.deepEqual(niceTicks(0), [0]);
  assert.equal(defaultExaggeration(1000, 10), 25);
  assert.equal(defaultExaggeration(1000, 0), 1);
  assert.equal(defaultExaggeration(100000, 1), 200);
});


test('bathyDepthAt interpolates and returns null outside or across gaps', () => {
  const b = [{ along_m: 0, depth: 10 }, { along_m: 100, depth: 20 }, { along_m: 200, depth: null }];
  assert.equal(bathyDepthAt(b, 50), 15);
  assert.equal(bathyDepthAt(b, 100), 20);
  assert.equal(bathyDepthAt(b, 150), null);
  assert.equal(bathyDepthAt(b, 250), null);
  assert.equal(bathyDepthAt([], 1), null);
  // rounding slack at the far end (API distances are rounded to 0.01 m)
  assert.equal(bathyDepthAt([{ along_m: 0, depth: 10 }, { along_m: 673.99, depth: 12 }], 674.0), 12);
});

test('mergeBottom: full, partial and no bathymetry coverage', () => {
  const pts = [{ device_id: 'a', along_m: 0, depth: 4 }, { device_id: 'b', along_m: 100, depth: 6 }];
  const sensor = estimateBottom(pts, 100, { samples: 10 });
  const full = mergeBottom([{ along_m: 0, depth: 8 }, { along_m: 100, depth: 12 }], sensor, 100, pts, { samples: 10 });
  assert.equal(full.coverage, 'full');
  assert.ok(full.samples.every((s) => s.kind === 'bathy'));
  assert.equal(full.samples[5].depth, 10);

  const partial = mergeBottom([{ along_m: 0, depth: 8 }, { along_m: 50, depth: 9 }, { along_m: 100, depth: null }], sensor, 100, pts, { samples: 10 });
  assert.equal(partial.coverage, 'partial');
  assert.equal(partial.samples[0].kind, 'bathy');
  assert.equal(partial.samples[10].kind, 'sensor');
  assert.equal(partial.samples[10].depth, 6);

  const none = mergeBottom(null, sensor, 100, pts, { samples: 10 });
  assert.equal(none.coverage, 'none');
  assert.ok(none.samples.every((s) => s.kind.startsWith('sensor')));
  assert.equal(mergeBottom(null, { samples: [] }, 100, [], { samples: 10 }).samples.length, 0);
});

test('mergeBottom flags observations deeper than the bathymetric bottom', () => {
  const pts = [{ device_id: 'a', along_m: 50, depth: 9 }, { device_id: 'b', along_m: 80, depth: 3 }];
  const r = mergeBottom([{ along_m: 0, depth: 5 }, { along_m: 100, depth: 5 }], estimateBottom(pts, 100), 100, pts);
  assert.deepEqual(r.deeper.map((p) => p.device_id), ['a']);
});

test('mergeBottom keeps the sensor estimate sparse flag where bathymetry is missing', () => {
  const pts = [{ device_id: 'a', along_m: 0, depth: 4 }, { device_id: 'b', along_m: 1000, depth: 6 }];
  const sensor = estimateBottom(pts, 1000, { samples: 10, gapM: 100 });
  const r = mergeBottom(null, sensor, 1000, pts, { samples: 10 });
  assert.equal(r.samples[5].kind, 'sensor-sparse');
  assert.equal(r.samples[5].estimated, true);
});

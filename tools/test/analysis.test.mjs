import test from 'node:test';
import assert from 'node:assert/strict';
import {
  chooseBucket, depthLevels, seriesFromLevels, mergeSummary, mergeBuckets, pool, profilerDevices, alignSeries,
  latestPerDepth, sortRows, typesForDevices, seriesStyle, SERIES_COLORS,
} from '../../web/js/analysismath.js';

test('bucket choice: raw when small, else the finest bucket near the point target', () => {
  assert.equal(chooseBucket(5000, 1e9), 'raw');
  assert.equal(chooseBucket(5001, 7 * 86400), 'hour'); // 168 hourly points
  assert.equal(chooseBucket(90000, 60 * 86400), 'day'); // 1440 hours is too many; 60 days fits
  assert.equal(chooseBucket(1e6, 3 * 365 * 86400), 'week');
});

test('drifting depths of one sensor form a single level; profiler depths stay separate', () => {
  const drift = [5.52, 5.56, 5.6, 5.7, 6.1, 6.8, 7.4, 7.7].map((d) => ({ device_id: 'dev:1', depth: d }));
  const prof = [1, 3, 5].map((d) => ({ device_id: 'buoy', depth: d }));
  const lv = depthLevels([...drift, ...prof]);
  assert.deepEqual(lv.get('dev:1'), [{ lo: 5.52, hi: 7.7 }]);
  assert.deepEqual(lv.get('buoy'), [{ lo: 1, hi: 1 }, { lo: 3, hi: 3 }, { lo: 5, hi: 5 }]);
  const s = seriesFromLevels(lv);
  assert.deepEqual(s.map((x) => x.label), ['buoy at 1 m', 'buoy at 3 m', 'buoy at 5 m', 'dev:1']);
  assert.deepEqual(profilerDevices(lv), ['buoy']);
});

test('pool matches the known two-group answer', () => {
  const p = pool([{ n: 5, mean: 10, stddev: 2 }, { n: 5, mean: 20, stddev: 3 }]);
  assert.equal(p.n, 10);
  assert.equal(p.mean, 15);
  assert.ok(Math.abs(p.stddev - Math.sqrt(302 / 9)) < 1e-12);
});

test('mergeSummary combines exact-depth rows into one row per level', () => {
  const rows = [
    { device_id: 'd', sensor_type: 't', depth: 5.5, readings: 1, n: 1, min: 10, max: 10, mean: 10, stddev: null, first_ts: 100, last_ts: 100 },
    { device_id: 'd', sensor_type: 't', depth: 5.6, readings: 1, n: 1, min: 14, max: 14, mean: 14, stddev: null, first_ts: 50, last_ts: 50 },
    { device_id: 'd', sensor_type: 't', depth: 5.7, readings: 1, n: 1, min: 12, max: 12, mean: 12, stddev: null, first_ts: 200, last_ts: 200 },
  ];
  const m = mergeSummary(rows, depthLevels(rows));
  assert.equal(m.length, 1);
  const r = m[0];
  assert.deepEqual([r.readings, r.min, r.max, r.mean, r.first_ts, r.last_ts, r.depth_label], [3, 10, 14, 12, 50, 200, '5.5–5.7']);
  assert.ok(Math.abs(r.stddev - 2) < 1e-12);
});

test('mergeBuckets pools buckets from drifting depths into one point per level and time', () => {
  const b = [
    { device_id: 'd', depth: 5.5, bucket_start: 0, mean: 10, n: 1 },
    { device_id: 'd', depth: 5.6, bucket_start: 0, mean: 20, n: 3 },
    { device_id: 'd', depth: 5.6, bucket_start: 3600, mean: 7, n: 1 },
  ];
  const lv = depthLevels(b);
  const pts = mergeBuckets(b, lv, 1800).sort((x, y) => x.x - y.x);
  assert.deepEqual(pts, [{ key: 'd#0', x: 1800, y: 17.5 }, { key: 'd#0', x: 5400, y: 7 }]);
});

test('latestPerDepth by level keeps one point per level', () => {
  const rows = [
    { id: 1, device_id: 'd', depth: 5.5, ts: 1, mean: 1 },
    { id: 2, device_id: 'd', depth: 5.6, ts: 2, mean: 2 },
  ];
  const byLevel = latestPerDepth(rows, Infinity, depthLevels(rows));
  assert.deepEqual(byLevel.get('d').map((x) => x.mean), [2]);
  assert.equal(latestPerDepth(rows).get('d').length, 2);
});

test('series styles differ in color and dash beyond the palette length', () => {
  const a = seriesStyle(0);
  const b = seriesStyle(SERIES_COLORS.length);
  assert.equal(a.color, b.color);
  assert.notDeepEqual(a.dash, b.dash);
});

test('alignSeries leaves holes undefined so only real gaps break a line', () => {
  const d = alignSeries([
    { key: 'a', x: 20, y: 2 }, { key: 'a', x: 10, y: 1 }, { key: 'b', x: 20, y: 5 }, { key: 'zz', x: 30, y: 9 },
  ], ['a', 'b']);
  assert.deepEqual(d, [[10, 20, 30], [1, 2, undefined], [undefined, 5, undefined]]);
});

test('latestPerDepth keeps the newest reading at or before asOf per depth, shallow first', () => {
  const rows = [
    { id: 1, device_id: 'p', depth: 5, ts: 100, mean: 1 },
    { id: 2, device_id: 'p', depth: 1, ts: 100, mean: 2 },
    { id: 3, device_id: 'p', depth: 1, ts: 200, mean: 3 },
    { id: 4, device_id: 'p', depth: 5, ts: 300, mean: 4, stddev: 0.5 },
    { id: 5, device_id: 'q', depth: 2, ts: 50, mean: 7 },
  ];
  const all = latestPerDepth(rows);
  assert.deepEqual(all.get('p').map((x) => [x.depth, x.mean]), [[1, 3], [5, 4]]);
  assert.equal(all.get('p')[1].stddev, 0.5);
  const early = latestPerDepth(rows, 150);
  assert.deepEqual(early.get('p').map((x) => [x.depth, x.mean]), [[1, 2], [5, 1]]);
  assert.equal(latestPerDepth(rows, 10).size, 0);
});

test('sortRows sorts numbers and strings, keeps nulls last, and is stable', () => {
  const rows = [
    { id: 'b2', v: 3 }, { id: 'a10', v: null }, { id: 'a2', v: 1 }, { id: 'c', v: 3 },
  ];
  assert.deepEqual(sortRows(rows, 'v').map((r) => r.id), ['a2', 'b2', 'c', 'a10']);
  assert.deepEqual(sortRows(rows, 'v', 'desc').map((r) => r.id), ['b2', 'c', 'a2', 'a10']);
  assert.deepEqual(sortRows(rows, 'id').map((r) => r.id), ['a2', 'a10', 'b2', 'c']);
});

test('typesForDevices lists the measurements selected devices report', () => {
  const sensors = [
    { device_id: 'a', sensor_type: 'temperature' }, { device_id: 'a', sensor_type: 'ph' },
    { device_id: 'b', sensor_type: 'turbidity' },
  ];
  assert.deepEqual(typesForDevices(sensors, ['a']), ['ph', 'temperature']);
  assert.deepEqual(typesForDevices(sensors, ['zzz']), []);
});

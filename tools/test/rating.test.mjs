import { test } from 'node:test';
import assert from 'node:assert/strict';
import { rate, limitsOf, worst, GOOD, MARGINAL, BAD, RATINGS } from '../../web/js/rating.js';
import { gapFor, currentAt, breakAtGaps, MIN_GAP_S } from '../../web/js/gaps.js';
import { colorFor, rgbFor } from '../../web/js/catalog.js';

const limits = { good: [0, 10], marginal: [0, 50] };

test('rate matches the device rule, ends included', () => {
  assert.deepEqual([0, 10, 10.1, 50, 50.1, -1].map((v) => rate(v, limits)), [GOOD, GOOD, MARGINAL, MARGINAL, BAD, BAD]);
  assert.equal(rate(5, null), null);
  assert.equal(rate(undefined, limits), null);
});

test('limits come from the sensor, else the type default', () => {
  assert.deepEqual(limitsOf('turbidity_ntu', { good: [0, 1], marginal: [0, 2] }), { good: [0, 1], marginal: [0, 2] });
  assert.deepEqual(limitsOf('turbidity_ntu', undefined), limits);
  assert.equal(limitsOf('temperature', { good: null, marginal: null }), null);
  assert.equal(worst([null, GOOD, BAD, MARGINAL]), BAD);
  assert.equal(worst([null]), null);
});

test('rated scales color by rating, using per-sensor limits when given', () => {
  const s = { rated: true, limits, min: 0, max: 100 };
  assert.equal(colorFor(5, s), RATINGS[GOOD].color);
  assert.equal(colorFor(5, s, { good: [0, 1], marginal: [0, 2] }), RATINGS[BAD].color);
  assert.deepEqual(rgbFor(20, s), [242, 183, 5]);
});

test('gapFor follows the usual interval with a 15 minute floor', () => {
  assert.equal(gapFor([]), MIN_GAP_S);
  assert.equal(gapFor([100, 400, 700]), MIN_GAP_S);
  assert.equal(gapFor([0, 7200, 14400, 100000]), 18000);
  assert.equal(gapFor([0, 0, 7200, 7200]), 18000); // several depths at the same time
});

test('currentAt does not carry an old reading forward', () => {
  const rows = [{ ts: 1000 }, { ts: 2000 }];
  assert.equal(currentAt(rows, 2900, 900), rows[1]);
  assert.equal(currentAt(rows, 2901, 900), null);
  assert.equal(currentAt(rows, 999, 900), null);
});

test('breakAtGaps marks both edges of long holes only', () => {
  const out = breakAtGaps([{ x: 0, y: 1 }, { x: 600, y: 2 }, { x: 5000, y: 3 }], 900);
  assert.deepEqual(out.map((p) => [p.x, p.y]), [[0, 1], [600, 2], [601, null], [4999, null], [5000, 3]]);
});

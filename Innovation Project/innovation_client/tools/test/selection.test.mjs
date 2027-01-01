import test from 'node:test';
import assert from 'node:assert/strict';
import { pointInPolygon, simplifyPath } from '../../web/js/lasso.js';
import { createSelection } from '../../web/js/selection.js';

test('point in polygon: convex, concave, on edge, outside', () => {
  const sq = [[0, 0], [10, 0], [10, 10], [0, 10]];
  assert.equal(pointInPolygon([5, 5], sq), true);
  assert.equal(pointInPolygon([15, 5], sq), false);
  assert.equal(pointInPolygon([10, 5], sq), true, 'on an edge counts as inside');
  assert.equal(pointInPolygon([0, 0], sq), true, 'on a vertex counts as inside');
  // concave "U": the notch between the arms is outside
  const u = [[0, 0], [9, 0], [9, 9], [6, 9], [6, 3], [3, 3], [3, 9], [0, 9]];
  assert.equal(pointInPolygon([4.5, 6], u), false);
  assert.equal(pointInPolygon([1.5, 6], u), true);
  assert.equal(pointInPolygon([4.5, 1.5], u), true);
  assert.equal(pointInPolygon([1, 1], [[0, 0], [1, 1]]), false, 'fewer than 3 points selects nothing');
});

test('point in polygon: self-touching figure-eight path', () => {
  // two lobes meeting at (5,5)
  const eight = [[0, 0], [5, 5], [10, 0], [10, 10], [5, 5], [0, 10]];
  assert.equal(pointInPolygon([1, 5], eight), true);
  assert.equal(pointInPolygon([9, 5], eight), true);
  assert.equal(pointInPolygon([5, 1], eight), false);
  assert.equal(pointInPolygon([5, 5], eight), true, 'the touching point is on the boundary');
});

test('simplifyPath drops near-duplicate points but keeps the ends', () => {
  const pts = [[0, 0], [0.5, 0], [1, 0], [5, 0], [5.2, 0.1], [10, 0], [10.1, 0]];
  assert.deepEqual(simplifyPath(pts, 3), [[0, 0], [5, 0], [10, 0], [10.1, 0]]);
  assert.deepEqual(simplifyPath([[1, 1]], 3), [[1, 1]]);
});

function store() {
  const m = new Map();
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => m.set(k, v), removeItem: (k) => m.delete(k) };
}

test('selection toggles, adds, removes, clears and notifies', () => {
  const sel = createSelection(store());
  let calls = 0;
  sel.subscribe(() => calls++);
  sel.toggle('a');
  sel.toggle('a');
  assert.equal(sel.has('a'), false);
  sel.add(['c', 'b', 'c']);
  assert.deepEqual(sel.ids(), ['b', 'c']);
  sel.remove(['b', 'zzz']);
  assert.deepEqual(sel.ids(), ['c']);
  assert.equal(sel.size, 1);
  sel.clear();
  assert.equal(sel.size, 0);
  assert.equal(calls, 5);
  sel.clear(); // no change, no notification
  assert.equal(calls, 5);
});

test('selection persists across reloads and prunes devices that no longer exist', () => {
  const s = store();
  createSelection(s).add(['a', 'gone', 'b']);
  const again = createSelection(s); // reload
  assert.deepEqual(again.ids(), ['a', 'b', 'gone']);
  again.prune(['a', 'b', 'other']);
  assert.deepEqual(again.ids(), ['a', 'b']);
  assert.deepEqual(createSelection(s).ids(), ['a', 'b']);
});

test('selection works for the session when storage throws or is corrupt', () => {
  const bad = { getItem() { throw new Error('blocked'); }, setItem() { throw new Error('blocked'); } };
  const sel = createSelection(bad);
  sel.toggle('x');
  assert.deepEqual(sel.ids(), ['x']);
  assert.equal(createSelection({ getItem: () => '{oops', setItem() {} }).size, 0);
  assert.equal(createSelection(null).size, 0);
});

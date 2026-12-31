import test from 'node:test';
import assert from 'node:assert/strict';
import { colorFor, positionFor, STOPS } from '../../web/js/catalog.js';
import {
  resolveScale, defaultSettings, normalizeSettings, stopsFor, validateLimits, PALETTES,
  loadSettings, saveSettings, resetSettings, _clearMemory,
} from '../../web/js/colorscale.js';

const S = (over = {}, type = 'temperature') => ({ ...defaultSettings(type), ...over });

test('standard mode uses the catalog range regardless of readings', () => {
  const s = resolveScale('temperature', S(), [11.2, 13.8]);
  assert.equal(s.mode, 'standard');
  assert.deepEqual([s.min, s.max], [6, 20]);
  assert.equal(s.unit, '°C');
});

test('auto mode follows the displayed readings; lowest/highest get the end colors', () => {
  const s = resolveScale('temperature', S({ mode: 'auto' }), [12, 11.2, 13.8, NaN]);
  assert.deepEqual([s.min, s.max], [11.2, 13.8]);
  assert.equal(colorFor(11.2, s), STOPS[0]);
  assert.equal(colorFor(13.8, s), STOPS[STOPS.length - 1]);
  // fewer values shown -> recomputed
  assert.deepEqual([resolveScale('temperature', S({ mode: 'auto' }), [12, 13]).min], [12]);
});

test('auto mode widens a single value symmetrically so it gets the middle color', () => {
  const s = resolveScale('ph', S({ mode: 'auto' }, 'ph'), [7, 7, 7]);
  assert.ok(s.min < 7 && s.max > 7);
  assert.ok(Math.abs((7 - s.min) - (s.max - 7)) < 1e-12);
  assert.equal(colorFor(7, s), STOPS[2]);
});

test('auto mode holds the whole-window range during playback', () => {
  const settings = S({ mode: 'auto' });
  const a = resolveScale('temperature', settings, [12], { playing: true, windowValues: [8, 12, 16] });
  const b = resolveScale('temperature', settings, [15], { playing: true, windowValues: [8, 12, 16] });
  assert.deepEqual([a.min, a.max], [8, 16]);
  assert.deepEqual([b.min, b.max], [8, 16]);
  assert.equal(a.held, true);
  const c = resolveScale('temperature', settings, [15], { playing: false, windowValues: [8, 12, 16] });
  assert.equal(c.held, false);
});

test('unknown types default to auto; auto with nothing shown falls back to standard', () => {
  assert.equal(defaultSettings('chlorophyll').mode, 'auto');
  assert.equal(resolveScale('temperature', S({ mode: 'auto' }), []).mode, 'standard');
});

test('custom limits apply; invalid stored limits fall back to standard', () => {
  const s = resolveScale('temperature', S({ mode: 'custom', min: 10, max: 15 }), [17, 12]);
  assert.deepEqual([s.min, s.max], [10, 15]);
  assert.equal(s.above, true);
  assert.equal(s.below, false);
  assert.equal(colorFor(17, s), STOPS[STOPS.length - 1], 'out-of-range values use the nearest end color');
  assert.equal(resolveScale('temperature', S({ mode: 'custom', min: 20, max: 15 })).mode, 'standard');
});

test('limit validation', () => {
  assert.deepEqual(validateLimits('10', '15'), { ok: true, min: 10, max: 15 });
  assert.match(validateLimits('20', '15').error, /below/);
  assert.equal(validateLimits('', '15').ok, false);
  assert.equal(validateLimits('x', '15').ok, false);
});

test('diverging center maps to the middle color, each side to its half', () => {
  const s = resolveScale('ph', S({ mode: 'custom', min: 5, max: 10, palette: 'bwr', center: 7 }, 'ph'), [7]);
  assert.equal(s.center, 7);
  assert.equal(colorFor(7, s), PALETTES.bwr.stops[2]);
  assert.equal(positionFor(6, s), 0.25);
  assert.equal(positionFor(8.5, s), 0.75);
  // center outside the range is ignored; non-diverging palettes ignore it
  assert.equal(resolveScale('ph', S({ mode: 'custom', min: 5, max: 10, palette: 'bwr', center: 12 }, 'ph')).center, null);
  assert.equal(resolveScale('ph', S({ mode: 'custom', min: 5, max: 10, palette: 'viridis', center: 7 }, 'ph')).center, null);
});

test('custom palettes and reverse', () => {
  const st = stopsFor(S({ palette: 'custom', customStops: ['#ffffff', '#08306b'] }));
  assert.deepEqual(st, ['#ffffff', '#08306b']);
  const s = resolveScale('temperature', S({ mode: 'custom', min: 0, max: 1, palette: 'custom', customStops: ['#ffffff', '#000000'] }));
  assert.equal(colorFor(0, s), '#ffffff');
  assert.equal(colorFor(1, s), '#000000');
  assert.equal(colorFor(0.5, s), '#808080');
  const r = resolveScale('temperature', S({ reversed: true }));
  assert.equal(r.stops[0], STOPS[STOPS.length - 1]);
  // invalid custom stops fall back; more than 7 are cut
  assert.equal(normalizeSettings('x', { palette: 'custom', customStops: ['nope'] }).customStops.length, 2);
  assert.equal(normalizeSettings('x', { palette: 'custom', customStops: Array(9).fill('#000000') }).customStops.length, 7);
});

function fakeStore() {
  const m = new Map();
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => m.set(k, String(v)), removeItem: (k) => m.delete(k), m };
}

test('settings are saved per measurement and restored', () => {
  _clearMemory();
  const store = fakeStore();
  saveSettings('temperature', S({ mode: 'custom', min: 10, max: 15 }), store);
  assert.equal(loadSettings('turbidity_ntu', store).mode, 'standard');
  assert.equal(loadSettings('turbidity', store).mode, 'auto', 'raw counts have no standard range');
  _clearMemory(); // simulate a reload
  const back = loadSettings('temperature', store);
  assert.deepEqual([back.mode, back.min, back.max], ['custom', 10, 15]);
  const reset = resetSettings('temperature', store);
  assert.equal(reset.mode, 'standard');
  assert.equal(store.m.size, 0);
});

test('storage that throws or holds garbage never breaks settings', () => {
  _clearMemory();
  const throwing = { getItem() { throw new Error('blocked'); }, setItem() { throw new Error('blocked'); }, removeItem() { throw new Error('blocked'); } };
  assert.equal(loadSettings('temperature', throwing).mode, 'standard');
  const saved = saveSettings('temperature', S({ mode: 'auto' }), throwing);
  assert.equal(saved.mode, 'auto');
  assert.equal(loadSettings('temperature', throwing).mode, 'auto', 'kept for the session');
  _clearMemory();
  const junk = { getItem: () => '{not json', setItem() {}, removeItem() {} };
  assert.equal(loadSettings('ph', junk).palette, 'viridis');
  assert.equal(loadSettings('ph', null).mode, 'standard');
});

// User-controlled color scales: limit modes (auto / standard / custom), palettes (built-in or
// custom, optionally reversed, diverging with a center), and per-measurement settings saved in the
// browser. Pure apart from the guarded storage helpers, so it can be unit tested in Node.
import { scaleFor } from './catalog.js';

export const PALETTES = {
  viridis: { label: 'Viridis (purple → yellow)', stops: ['#440154', '#3b528b', '#21908d', '#5dc863', '#fde725'] },
  cividis: { label: 'Cividis (blue → yellow, color-blind safe)', stops: ['#00204c', '#414d6b', '#7c7b78', '#bcaf6f', '#ffe945'] },
  magma: { label: 'Magma (black → pale yellow)', stops: ['#000004', '#51127c', '#b73779', '#fc8961', '#fcfdbf'] },
  bwr: { label: 'Blue–white–red (diverging)', stops: ['#2166ac', '#67a9cf', '#f7f7f7', '#ef8a62', '#b2182b'], diverging: true },
};

export const MODES = { auto: 'Auto (from readings shown)', standard: 'Standard range', custom: 'Custom limits' };
export const MIN_STOPS = 2;
export const MAX_STOPS = 7;
const KEY = 'ww.color.v1.';

export function defaultSettings(type) {
  return {
    mode: scaleFor(type).known ? 'standard' : 'auto',
    min: null,
    max: null,
    palette: 'viridis',
    customStops: ['#f7fbff', '#08306b'],
    reversed: false,
    center: null,
  };
}

const HEX = /^#[0-9a-f]{6}$/i;

/** Cleans settings loaded from storage or edited by the user; anything invalid falls back to defaults. */
export function normalizeSettings(type, s) {
  const d = defaultSettings(type);
  if (!s || typeof s !== 'object') return d;
  const num = (v) => (v === null || v === '' || v === undefined ? null : Number.isFinite(Number(v)) ? Number(v) : null);
  const stops = Array.isArray(s.customStops) ? s.customStops.filter((c) => HEX.test(c)).slice(0, MAX_STOPS) : [];
  return {
    mode: MODES[s.mode] ? s.mode : d.mode,
    min: num(s.min),
    max: num(s.max),
    palette: s.palette === 'custom' || PALETTES[s.palette] ? s.palette : d.palette,
    customStops: stops.length >= MIN_STOPS ? stops : d.customStops,
    reversed: !!s.reversed,
    center: num(s.center),
  };
}

/** Palette stops for settings (custom or built-in, reversed if asked). */
export function stopsFor(settings) {
  const base = settings.palette === 'custom' ? settings.customStops : (PALETTES[settings.palette] || PALETTES.viridis).stops;
  return settings.reversed ? [...base].reverse() : [...base];
}

export function isDiverging(settings) {
  return !!PALETTES[settings.palette]?.diverging;
}

/** Validates user-entered limits. */
export function validateLimits(minText, maxText) {
  const min = Number(minText);
  const max = Number(maxText);
  if (String(minText).trim() === '' || String(maxText).trim() === '') return { ok: false, error: 'Enter both a lowest and a highest value.' };
  if (!Number.isFinite(min) || !Number.isFinite(max)) return { ok: false, error: 'Limits must be numbers.' };
  if (!(min < max)) return { ok: false, error: 'The lowest value must be below the highest value.' };
  return { ok: true, min, max };
}

function finite(values) {
  return (values || []).filter(Number.isFinite);
}

/** Widens an empty range symmetrically so a legend can still be drawn. */
function widen(min, max) {
  if (max > min) return [min, max];
  const d = Math.max(Math.abs(min) * 0.05, 0.1);
  return [min - d, max + d];
}

/**
 * Resolves the scale to draw with.
 * - `displayed`: values currently shown (drives Auto and the out-of-range flags)
 * - `playing` + `windowValues`: during playback Auto holds the range of the whole loaded period
 * Returns catalog metadata plus {mode, min, max, stops, center, below, above}.
 */
export function resolveScale(type, settings, displayed = [], { playing = false, windowValues = null } = {}) {
  const s = normalizeSettings(type, settings);
  const shown = finite(displayed);
  const meta = scaleFor(type, shown); // label/unit/blurb + standard range (autoscaled for unknown types)
  let min = meta.min;
  let max = meta.max;
  let mode = s.mode;
  if (mode === 'custom') {
    if (Number.isFinite(s.min) && Number.isFinite(s.max) && s.min < s.max) [min, max] = [s.min, s.max];
    else mode = 'standard';
  }
  if (mode === 'auto') {
    const src = playing && finite(windowValues).length ? finite(windowValues) : shown;
    if (src.length) [min, max] = widen(Math.min(...src), Math.max(...src));
    else mode = 'standard';
  }
  const center = isDiverging(s) && Number.isFinite(s.center) && s.center > min && s.center < max ? s.center : null;
  return {
    ...meta,
    mode,
    held: s.mode === 'auto' && playing,
    min,
    max,
    stops: stopsFor(s),
    center,
    below: shown.some((v) => v < min),
    above: shown.some((v) => v > max),
  };
}

// ---------- storage (every access guarded: private windows and blocked storage must not break the app) ----------

export function safeStorage() {
  try {
    const s = globalThis.localStorage;
    return s || null;
  } catch {
    return null;
  }
}

const memory = new Map();

export function loadSettings(type, store = safeStorage()) {
  if (memory.has(type)) return memory.get(type);
  let parsed = null;
  try {
    const raw = store?.getItem(KEY + type);
    parsed = raw ? JSON.parse(raw) : null;
  } catch { /* unavailable or corrupt: use defaults */ }
  const s = normalizeSettings(type, parsed);
  memory.set(type, s);
  return s;
}

export function saveSettings(type, settings, store = safeStorage()) {
  const s = normalizeSettings(type, settings);
  memory.set(type, s);
  try { store?.setItem(KEY + type, JSON.stringify(s)); } catch { /* session-only */ }
  return s;
}

export function resetSettings(type, store = safeStorage()) {
  memory.delete(type);
  try { store?.removeItem(KEY + type); } catch { /* ignore */ }
  return loadSettings(type, null);
}

/** Test hook: forget in-memory settings. */
export function _clearMemory() {
  memory.clear();
}

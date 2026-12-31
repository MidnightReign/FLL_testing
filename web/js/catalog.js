// Sensor-type catalog (units, value ranges) and the shared color scale.
//
// A sensor can report several values per reading: the raw statistics arrive under its sensor type
// (e.g. `turbidity`) and each calibrated quantity under `<type>_<quantity>` (e.g. `turbidity_ntu`).
// Each is its own measurement here. An entry without min/max has no standard range and autoscales.

import { RATINGS, rate } from './rating.js';

export const CATALOG = {
  temperature: { label: 'Water temperature', unit: '°C', min: 6, max: 20, blurb: 'How warm the water is.' },
  turbidity_ntu: { label: 'Turbidity (cloudiness)', unit: 'NTU', min: 0, max: 25, blurb: 'How cloudy the water is, calibrated to NTU. Higher means murkier.' },
  turbidity: { label: 'Turbidity, raw sensor reading', unit: '', blurb: 'The turbidity sensor’s uncalibrated output (ADC counts). Use Turbidity (NTU) to compare with standards.' },
  dissolved_oxygen: { label: 'Dissolved oxygen', unit: 'mg/L', min: 6, max: 14, blurb: 'Oxygen available to fish and other aquatic life.' },
  ph: { label: 'pH', unit: '', min: 5, max: 10, blurb: 'How acidic (low) or basic (high) the water is.' },
  conductivity: { label: 'Conductivity', unit: 'µS/cm', min: 0, max: 1500, blurb: 'How well the water carries electricity; rises with dissolved salts.' },
  salinity: { label: 'Salinity', unit: 'ppt', min: 0, max: 40, blurb: 'Salt content of the water.' },
};

// Perceptually ordered (dark purple = low, yellow = high); distinguishable in grayscale.
export const STOPS = ['#440154', '#3b528b', '#21908d', '#5dc863', '#fde725'];

function titleCase(type) {
  return String(type).replace(/_/g, ' ').replace(/^\w/, (c) => c.toUpperCase());
}

/** For `<base>_<quantity>` where `<base>` is in the catalog: [base, quantity]; otherwise null. */
export function splitDerived(type) {
  const t = String(type);
  for (let i = t.lastIndexOf('_'); i > 0; i = t.lastIndexOf('_', i - 1)) {
    if (CATALOG[t.slice(0, i)]) return [t.slice(0, i), t.slice(i + 1)];
  }
  return null;
}

/** Sort key that keeps catalog order and puts a sensor's other values right after it. */
export function typeOrder(type) {
  const keys = Object.keys(CATALOG);
  const own = keys.indexOf(type);
  if (own >= 0) return own;
  const d = splitDerived(type);
  return d ? keys.indexOf(d[0]) + 0.5 : keys.length;
}

/**
 * Scale info for a sensor type. `known` means it has a standard range; types without one autoscale
 * from the supplied values.
 */
export function scaleFor(type, values = []) {
  const finite = values.filter(Number.isFinite);
  let min = finite.length ? Math.min(...finite) : 0;
  let max = finite.length ? Math.max(...finite) : 1;
  if (min === max) { min -= 1; max += 1; }
  const entry = CATALOG[type];
  if (entry) {
    const ranged = Number.isFinite(entry.min) && Number.isFinite(entry.max);
    return ranged ? { type, ...entry, known: true } : { type, ...entry, min, max, known: false };
  }
  const d = splitDerived(type);
  if (d) {
    const base = CATALOG[d[0]];
    return { type, label: `${base.label.replace(/, raw sensor reading$/, '')}, ${d[1].replace(/_/g, ' ')}`, unit: '', min, max, blurb: `A calibrated value from the ${base.label.toLowerCase()} sensor.`, known: false };
  }
  return { type, label: titleCase(type), unit: '', min, max, blurb: 'A sensor type this app has no description for yet.', known: false };
}

function hexToRgb(h) {
  const n = parseInt(h.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** t in [0,1] -> [r,g,b] 0-255 along a palette (default: the standard palette). */
export function rgbAt(t, stops = STOPS) {
  const x = Math.min(1, Math.max(0, Number.isFinite(t) ? t : 0)) * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(x));
  const f = x - i;
  const a = hexToRgb(stops[i]);
  const b = hexToRgb(stops[i + 1]);
  return a.map((v, k) => Math.round(v + (b[k] - v) * f));
}

export function colorAt(t, stops = STOPS) {
  const [r, g, b] = rgbAt(t, stops);
  return '#' + [r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('');
}

/**
 * Palette position (0..1, unclamped) of a value. With a diverging `center`, each side of the center
 * is stretched to its half of the palette so the center value gets the middle color.
 */
export function positionFor(value, scale) {
  const { min, max, center } = scale;
  if (Number.isFinite(center) && center > min && center < max) {
    return value < center ? 0.5 * ((value - min) / (center - min)) : 0.5 + 0.5 * ((value - center) / (max - center));
  }
  return (value - min) / (max - min);
}

/**
 * A rated measurement (GOOD / MARGINAL / BAD) is colored by its rating, using the sensor's own
 * `limits` when given. Anything else follows the color scale.
 */
export function colorFor(value, scale, limits) {
  if (scale.rated) return RATINGS[rate(value, limits || scale.limits)]?.color || '#9aa0a6';
  return colorAt(positionFor(value, scale), scale.stops || STOPS);
}

export function rgbFor(value, scale, limits) {
  if (scale.rated) return hexToRgb(colorFor(value, scale, limits));
  return rgbAt(positionFor(value, scale), scale.stops || STOPS);
}

export function formatValue(v, scale, digits) {
  if (!Number.isFinite(v)) return '–';
  const d = digits ?? (Math.abs(v) >= 100 ? 0 : Math.abs(v) >= 10 ? 1 : 2);
  return v.toFixed(d) + (scale && scale.unit ? ' ' + scale.unit : '');
}

export function formatAgo(tsSec, nowSec = Date.now() / 1000) {
  const s = Math.max(0, nowSec - tsSec);
  if (s < 90) return 'just now';
  if (s < 5400) return Math.round(s / 60) + ' min ago';
  if (s < 129600) return Math.round(s / 3600) + ' h ago';
  return Math.round(s / 86400) + ' days ago';
}

export function formatTime(tsSec) {
  return new Date(tsSec * 1000).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' });
}

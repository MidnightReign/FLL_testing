// GOOD / MARGINAL / BAD water ratings, matching the field device's rule (pure, unit tested).

export const GOOD = 0;
export const MARGINAL = 1;
export const BAD = 2;

export const RATINGS = [
  { label: 'GOOD', color: '#1a9641' },
  { label: 'MARGINAL', color: '#f2b705' },
  { label: 'BAD', color: '#d7191c' },
];

// The device's defaults, for readings stored before it started sending its limits.
export const DEFAULT_LIMITS = {
  turbidity_ntu: { good: [0, 10], marginal: [0, 50] },
};

/** A number inside `good` is GOOD, else inside `marginal` is MARGINAL, else BAD. */
export function rate(value, limits) {
  if (!limits || !Number.isFinite(value)) return null;
  const inside = ([lo, hi]) => value >= lo && value <= hi;
  return inside(limits.good) ? GOOD : inside(limits.marginal) ? MARGINAL : BAD;
}

/** The limits of one sensor record from /sensors, or the default for its type, or null. */
export function limitsOf(type, sensor) {
  if (sensor?.good && sensor?.marginal) return { good: sensor.good, marginal: sensor.marginal };
  return DEFAULT_LIMITS[type] || null;
}

/** Text for each rating band, e.g. "0 to 10". */
export function bandText({ good, marginal }) {
  const span = ([lo, hi]) => `${lo} to ${hi}`;
  return [span(good), `otherwise ${span(marginal)}`, 'anything else'];
}

/** The worst of several ratings; null entries (unrated or missing) are left out. */
export function worst(ratings) {
  const known = ratings.filter((r) => r !== null && r !== undefined);
  return known.length ? Math.max(...known) : null;
}

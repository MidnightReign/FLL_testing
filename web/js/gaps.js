// When is there "no reading"? A reading only speaks for its sensor's usual reporting interval;
// after that the sensor has a gap, and the old value is not carried forward (pure, unit tested).

export const MIN_GAP_S = 900;
export const GAP_FACTOR = 2.5;

/** How long a reading stays current: 2.5 x the sensor's median interval, at least 15 minutes. */
export function gapFor(times) {
  const ts = [...new Set(times)].sort((a, b) => a - b);
  const steps = ts.slice(1).map((t, i) => t - ts[i]).sort((a, b) => a - b);
  if (!steps.length) return MIN_GAP_S;
  return Math.max(MIN_GAP_S, GAP_FACTOR * steps[Math.floor((steps.length - 1) / 2)]);
}

/** Last element with ts <= t in an ascending-by-ts array, or null. */
export function lastAtOrBefore(arr, t) {
  let lo = 0;
  let hi = arr.length - 1;
  let ans = null;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (arr[mid].ts <= t) { ans = arr[mid]; lo = mid + 1; } else hi = mid - 1;
  }
  return ans;
}

/** The reading that applies at time t, or null when there is none recent enough. */
export function currentAt(arr, t, gap) {
  const o = lastAtOrBefore(arr, t);
  return o && t - o.ts <= gap ? o : null;
}

/**
 * Adds a {y: null} point at both edges of every hole longer than `gap`, so charts break the line
 * across the whole hole. `points` must be ascending by x.
 */
export function breakAtGaps(points, gap) {
  const out = [];
  for (const p of points) {
    const prev = out[out.length - 1];
    if (prev && p.x - prev.x > gap) out.push({ ...prev, x: prev.x + 1, y: null }, { ...p, x: p.x - 1, y: null });
    out.push(p);
  }
  return out;
}

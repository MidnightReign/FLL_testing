// Pure helpers for the cross-section view (no DOM / WebGL) so they can be unit tested.

/** Keeps the newest observation (ts <= asOf) for each key. */
export function latestPerKey(points, asOf, keyFn) {
  const best = new Map();
  for (const p of points) {
    if (p.ts > asOf) continue;
    const k = keyFn(p);
    const cur = best.get(k);
    if (!cur || p.ts > cur.ts || (p.ts === cur.ts && p.id > cur.id)) best.set(k, p);
  }
  return [...best.values()];
}

/** Scene coordinates: x along the line, y up (depth is negative), z across. */
export function toScene(p, exag) {
  return { x: p.along_m, y: -p.depth * exag, z: p.across_m };
}

/** Fainter = more variable. Returns 0.35..1. */
export function uncertaintyOpacity(std, valueRange) {
  if (!Number.isFinite(std) || std <= 0 || !(valueRange > 0)) return 1;
  const r = Math.min(1, std / (0.15 * valueRange));
  return 1 - 0.65 * r;
}

/**
 * Estimated bottom along the line. One anchor per device (at its along-position) at its deepest
 * observed depth (or reported bottom depth if deeper). Between anchors the bottom is eased
 * (cosine); beyond the end anchors it is held flat. Stretches farther than `gapM` from any anchor
 * span, and the flat ends, are flagged `estimated`.
 */
export function estimateBottom(points, lengthM, { samples = 80, gapM } = {}) {
  const byDev = new Map();
  for (const p of points) {
    const d = Math.max(p.depth, Number.isFinite(p.bottom_depth) ? p.bottom_depth : 0);
    const cur = byDev.get(p.device_id);
    if (!cur) byDev.set(p.device_id, { x: p.along_m, depth: d, n: 1, sx: p.along_m });
    else { cur.depth = Math.max(cur.depth, d); cur.sx += p.along_m; cur.n += 1; cur.x = cur.sx / cur.n; }
  }
  const anchors = [...byDev.values()].map(({ x, depth }) => ({ x, depth })).sort((a, b) => a.x - b.x);
  if (!anchors.length) return { anchors, samples: [] };
  const gap = gapM ?? Math.max(150, 0.3 * lengthM);
  const out = [];
  for (let i = 0; i <= samples; i++) {
    const x = (lengthM * i) / samples;
    let depth;
    let estimated = false;
    if (x <= anchors[0].x) {
      depth = anchors[0].depth;
      estimated = anchors[0].x - x > 1e-9;
    } else if (x >= anchors[anchors.length - 1].x) {
      const a = anchors[anchors.length - 1];
      depth = a.depth;
      estimated = x - a.x > 1e-9;
    } else {
      let j = 0;
      while (anchors[j + 1].x < x) j++;
      const a = anchors[j];
      const b = anchors[j + 1];
      const f = (x - a.x) / (b.x - a.x || 1);
      const e = (1 - Math.cos(Math.PI * f)) / 2;
      depth = a.depth + (b.depth - a.depth) * e;
      estimated = b.x - a.x > gap;
    }
    out.push({ x, depth, estimated });
  }
  return { anchors, samples: out };
}

/** Bottom depth at x by linear interpolation of the sampled curve (or Infinity if none). */
export function bottomAt(bottom, x) {
  const s = bottom.samples;
  if (!s.length) return Infinity;
  if (x <= s[0].x) return s[0].depth;
  for (let i = 1; i < s.length; i++) {
    if (x <= s[i].x) {
      const f = (x - s[i - 1].x) / (s[i].x - s[i - 1].x || 1);
      return s[i - 1].depth + (s[i].depth - s[i - 1].depth) * f;
    }
  }
  return s[s.length - 1].depth;
}

/**
 * Inverse-distance-weighted (power 2) values on an nx-by-ny grid over x in [0,L], depth in
 * [0,maxDepth]. Distances are normalised by L and maxDepth so both axes count equally.
 * Returns row-major Float64Array (row 0 = surface); cells below the bottom are NaN.
 */
export function idwGrid(points, lengthM, maxDepth, nx, ny, bottom) {
  const out = new Float64Array(nx * ny).fill(NaN);
  if (!points.length || !(maxDepth > 0) || !(lengthM > 0)) return out;
  for (let j = 0; j < ny; j++) {
    const depth = (maxDepth * j) / (ny - 1);
    for (let i = 0; i < nx; i++) {
      const x = (lengthM * i) / (nx - 1);
      if (bottom && depth > bottomAt(bottom, x) + 1e-9) continue;
      let wsum = 0;
      let vsum = 0;
      let exact = null;
      for (const p of points) {
        const dx = (p.along_m - x) / lengthM;
        const dy = (p.depth - depth) / maxDepth;
        const d2 = dx * dx + dy * dy;
        if (d2 < 1e-12) { exact = p.mean; break; }
        const w = 1 / d2;
        wsum += w;
        vsum += w * p.mean;
      }
      out[j * nx + i] = exact ?? vsum / wsum;
    }
  }
  return out;
}

/** "Nice" tick values from 0 up to max (inclusive of the last step at or above max). */
export function niceTicks(max, target = 5) {
  if (!(max > 0)) return [0];
  const raw = max / target;
  const mag = Math.pow(10, Math.floor(Math.log10(raw)));
  const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw);
  const ticks = [];
  for (let v = 0; v <= max + 1e-9; v += step) ticks.push(Number(v.toFixed(10)));
  return ticks;
}

/** Default vertical exaggeration so the water column looks about a quarter as tall as it is long. */
export function defaultExaggeration(lengthM, maxDepth) {
  if (!(maxDepth > 0)) return 1;
  return Math.min(200, Math.max(1, Math.round((0.25 * lengthM) / maxDepth)));
}

/** Linear interpolation of bathymetric depth at x; null unless both neighbours have data. */
export function bathyDepthAt(samples, x) {
  if (!samples || samples.length < 1) return null;
  if (samples.length === 1) return Math.abs(samples[0].along_m - x) < 1e-6 ? samples[0].depth : null;
  // half a metre of slack at the ends: the API rounds distances, so its last sample may stop just short
  if (x < samples[0].along_m - 0.5 || x > samples[samples.length - 1].along_m + 0.5) return null;
  let i = 1;
  while (i < samples.length - 1 && samples[i].along_m < x) i++;
  const a = samples[i - 1];
  const b = samples[i];
  if (!Number.isFinite(a.depth) || !Number.isFinite(b.depth)) {
    // exactly on a sample with data still counts
    if (Math.abs(a.along_m - x) < 1e-6 && Number.isFinite(a.depth)) return a.depth;
    if (Math.abs(b.along_m - x) < 1e-6 && Number.isFinite(b.depth)) return b.depth;
    return null;
  }
  const f = (x - a.along_m) / (b.along_m - a.along_m || 1);
  return a.depth + (b.depth - a.depth) * Math.min(1, Math.max(0, f));
}

/**
 * Combines a bathymetry profile (`[{along_m, depth|null}]`) with the sensor-based bottom estimate
 * (`estimateBottom` result) into one bottom sampled over [0, lengthM]. Each sample is tagged
 * `kind`: 'bathy' where bathymetry covers it, else 'sensor' or 'sensor-sparse' (the estimate,
 * flagged where sensors are far apart). `estimated` is true for 'sensor-sparse' (drawing compat).
 * Also reports coverage ('full' | 'partial' | 'none') and the observations deeper than the
 * bathymetric bottom at their position (`deeper`, tolerance `tolM`).
 */
export function mergeBottom(bathySamples, sensorBottom, lengthM, points = [], { samples = 80, tolM = 0.1 } = {}) {
  const hasSensor = sensorBottom && sensorBottom.samples && sensorBottom.samples.length;
  const out = [];
  let nb = 0;
  for (let i = 0; i <= samples; i++) {
    const x = (lengthM * i) / samples;
    const bd = bathyDepthAt(bathySamples, x);
    if (bd !== null) {
      out.push({ x, depth: bd, kind: 'bathy', estimated: false });
      nb++;
    } else if (hasSensor) {
      const s = sensorBottom.samples;
      // the estimate's own sparse flag at the nearest sample
      const j = Math.min(s.length - 1, Math.max(0, Math.round((x / (lengthM || 1)) * (s.length - 1))));
      const sparse = !!s[j].estimated;
      out.push({ x, depth: bottomAt(sensorBottom, x), kind: sparse ? 'sensor-sparse' : 'sensor', estimated: sparse });
    }
  }
  const coverage = nb === 0 ? 'none' : nb === samples + 1 ? 'full' : 'partial';
  const deeper = points.filter((p) => {
    const bd = bathyDepthAt(bathySamples, p.along_m);
    return bd !== null && p.depth > bd + tolM;
  });
  return { anchors: sensorBottom?.anchors || [], samples: out, coverage, deeper };
}

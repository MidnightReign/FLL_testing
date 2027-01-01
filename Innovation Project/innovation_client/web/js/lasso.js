// Freehand lasso selection: pure geometry helpers (unit tested) plus a Leaflet controller.

/** Distance from point p to segment ab. Points are [x, y]. */
function segDist(p, a, b) {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const len2 = dx * dx + dy * dy;
  const t = len2 ? Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2)) : 0;
  return Math.hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy));
}

/**
 * True if p is inside the closed polygon (even-odd rule), or within `edgeTol` of its boundary.
 * Works for concave and self-touching shapes.
 */
export function pointInPolygon(p, poly, edgeTol = 1e-9) {
  const n = poly.length;
  if (n < 3) return false;
  let inside = false;
  for (let i = 0, j = n - 1; i < n; j = i++) {
    const a = poly[i];
    const b = poly[j];
    if (segDist(p, a, b) <= edgeTol) return true;
    if ((a[1] > p[1]) !== (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) inside = !inside;
  }
  return inside;
}

/** Drops points closer than `minDist` to the previously kept point (keeps the first and last). */
export function simplifyPath(points, minDist = 3) {
  if (points.length <= 2) return points.slice();
  const out = [points[0]];
  for (let i = 1; i < points.length - 1; i++) {
    const last = out[out.length - 1];
    if (Math.hypot(points[i][0] - last[0], points[i][1] - last[1]) >= minDist) out.push(points[i]);
  }
  out.push(points[points.length - 1]);
  return out;
}

/**
 * Lasso controller on a Leaflet map. While enabled, map dragging/zoom gestures are off and a
 * pointer drag draws a shape; on release `onDone(polygon, {shiftKey})` gets container-pixel points.
 */
export function createLasso(map, onDone) {
  const container = map.getContainer();
  const NS = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('class', 'lasso-layer');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(NS, 'polygon');
  svg.append(path);
  let enabled = false;
  let pts = [];
  let pointerId = null;
  let saved = null;

  const local = (e) => {
    const r = container.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const drawPath = () => path.setAttribute('points', pts.map((p) => p.join(',')).join(' '));

  function down(e) {
    if (pointerId !== null) return;
    pointerId = e.pointerId;
    try { svg.setPointerCapture?.(e.pointerId); } catch { /* synthetic or already-released pointer */ }
    pts = [local(e)];
    drawPath();
    e.preventDefault();
  }
  function move(e) {
    if (e.pointerId !== pointerId) return;
    pts.push(local(e));
    drawPath();
    e.preventDefault();
  }
  function up(e) {
    if (e.pointerId !== pointerId) return;
    pointerId = null;
    const poly = simplifyPath(pts, 3);
    pts = [];
    drawPath();
    if (poly.length >= 3) onDone(poly, { shiftKey: e.shiftKey });
  }
  svg.addEventListener('pointerdown', down);
  svg.addEventListener('pointermove', move);
  svg.addEventListener('pointerup', up);
  svg.addEventListener('pointercancel', () => { pointerId = null; pts = []; drawPath(); });

  const handlers = ['dragging', 'touchZoom', 'doubleClickZoom', 'boxZoom', 'scrollWheelZoom'];
  return {
    get enabled() { return enabled; },
    enable() {
      if (enabled) return;
      enabled = true;
      saved = handlers.filter((k) => map[k]?.enabled());
      for (const k of saved) map[k].disable();
      container.append(svg);
    },
    disable() {
      if (!enabled) return;
      enabled = false;
      pointerId = null;
      pts = [];
      drawPath();
      svg.remove();
      for (const k of saved || []) map[k].enable();
    },
  };
}

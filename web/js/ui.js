import { STOPS, formatValue } from './catalog.js';
import { RATINGS, rate, bandText } from './rating.js';

const MODE_LABEL = { auto: 'Auto', standard: 'Standard', custom: 'Custom' };

export const $ = (id) => document.getElementById(id);

export function h(tag, attrs = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'class') e.className = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (v !== false && v != null) e.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat()) e.append(k instanceof Node ? k : document.createTextNode(String(k)));
  return e;
}

/** Color key. `onColors` adds a button that opens the color settings. */
export function renderLegend(el, scale, extras = [], onColors = null) {
  if (scale.rated) {
    const bands = bandText(scale.limits);
    el.replaceChildren(
      h('div', { class: 'title' }, scale.label + (scale.unit ? ` (${scale.unit})` : '')),
      ...RATINGS.map((r, i) => h('div', { class: 'band' },
        h('span', { class: 'swatch', style: `background:${r.color}` }), h('strong', {}, r.label), h('span', { class: 'range-text' }, bands[i]))),
      ...extras.map((x) => h('div', { class: 'extra' }, x)),
    );
    return;
  }
  const grad = `linear-gradient(to right, ${(scale.stops || STOPS).join(', ')})`;
  const mode = MODE_LABEL[scale.mode];
  el.replaceChildren(
    h('div', { class: 'title-row' },
      h('div', { class: 'title' }, scale.label + (scale.unit ? ` (${scale.unit})` : '')),
      mode ? h('span', { class: 'mode', title: scale.held ? 'Held steady while playing' : '' }, mode + (scale.held ? ' (held)' : '')) : '',
      onColors ? h('button', { class: 'ghost colors-btn', onclick: onColors, 'aria-label': 'Change colors and limits' }, 'Colors…') : ''),
    h('div', { class: 'bar', style: `background:${grad}` }),
    h('div', { class: 'ends' },
      h('span', { class: scale.below ? 'out' : '', title: scale.below ? 'Some readings are below this value' : '' },
        (scale.below ? '▼ ' : '') + formatValue(scale.min, null)),
      Number.isFinite(scale.center) ? h('span', { class: 'center' }, formatValue(scale.center, null)) : '',
      h('span', { class: scale.above ? 'out' : '', title: scale.above ? 'Some readings are above this value' : '' },
        formatValue(scale.max, null) + (scale.above ? ' ▲' : ''))),
    scale.below || scale.above
      ? h('div', { class: 'extra' }, `${[scale.below && '▼ below', scale.above && '▲ above'].filter(Boolean).join(' and ')} the range: shown in the end color.`)
      : '',
    ...extras.map((x) => h('div', { class: 'extra' }, x)),
  );
}

/** A colored GOOD / MARGINAL / BAD label (the word carries the meaning, not only the color). */
export function ratingBadge(rating) {
  if (rating === null || rating === undefined) return h('span', { class: 'badge-rating none' }, 'No reading');
  return h('span', { class: `badge-rating r${rating}` }, RATINGS[rating].label);
}

/**
 * uPlot plugin: draws each reading as a dot colored by its rating. `limits[i]` belongs to data
 * series i + 1; a series without limits keeps its own line color.
 */
export function ratingDots(limits, radius = 3.5) {
  return {
    hooks: {
      draw: (u) => {
        const c = u.ctx;
        const r = radius * devicePixelRatio;
        c.save();
        c.beginPath();
        c.rect(u.bbox.left - r, u.bbox.top - r, u.bbox.width + 2 * r, u.bbox.height + 2 * r);
        c.clip();
        limits.forEach((lim, i) => {
          const s = u.series[i + 1];
          if (!s.show) return;
          u.data[i + 1].forEach((y, k) => {
            if (y === null || y === undefined) return;
            const rating = rate(y, lim);
            c.fillStyle = rating === null ? (typeof s.stroke === 'function' ? s.stroke(u, i + 1) : s.stroke) : RATINGS[rating].color;
            c.beginPath();
            c.arc(u.valToPos(u.data[0][k], 'x', true), u.valToPos(y, 'y', true), r, 0, 2 * Math.PI);
            c.fill();
          });
        });
        c.restore();
      },
    },
  };
}

export function cssVar(name) {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

export function debounce(fn, ms) {
  let t;
  return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
}

import { STOPS, formatValue } from './catalog.js';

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

export function cssVar(name) {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

export function debounce(fn, ms) {
  let t;
  return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
}

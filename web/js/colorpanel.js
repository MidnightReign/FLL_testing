// Color settings dialog for the current measurement: limit mode, custom limits, palettes.
// Every valid change is saved and applied immediately (no data reload).
import {
  PALETTES, MODES, MIN_STOPS, MAX_STOPS, loadSettings, saveSettings, resetSettings, stopsFor, isDiverging, validateLimits,
} from './colorscale.js';
import { scaleFor, formatValue } from './catalog.js';
import { h } from './ui.js';

let dlg = null;

function round(v) {
  return Number.isFinite(v) ? Number(v.toPrecision(4)) : '';
}

export function openColorPanel(ctx) {
  const type = ctx.state.type;
  if (!type) return;
  if (!dlg) {
    dlg = h('dialog', { id: 'colors', class: 'colors', 'aria-labelledby': 'colors-title' });
    document.body.append(dlg);
  }
  const meta = scaleFor(type);
  let s = loadSettings(type);
  let error = '';
  let draft = null; // typed limits kept while invalid

  const apply = (next) => {
    s = saveSettings(type, next);
    ctx.colorsChanged();
    draw();
  };

  function limits() {
    const minEl = h('input', { type: 'number', step: 'any', id: 'c-min', value: draft?.min ?? s.min ?? round(ctx.state.scale?.min), 'aria-describedby': 'c-err', 'aria-invalid': error ? 'true' : 'false' });
    const maxEl = h('input', { type: 'number', step: 'any', id: 'c-max', value: draft?.max ?? s.max ?? round(ctx.state.scale?.max), 'aria-describedby': 'c-err', 'aria-invalid': error ? 'true' : 'false' });
    const onChange = () => {
      const v = validateLimits(minEl.value, maxEl.value);
      if (!v.ok) { error = v.error; draft = { min: minEl.value, max: maxEl.value }; draw(); return; }
      error = '';
      draft = null;
      apply({ ...s, mode: 'custom', min: v.min, max: v.max });
    };
    minEl.addEventListener('change', onChange);
    maxEl.addEventListener('change', onChange);
    return h('div', { class: 'c-limits' },
      h('label', {}, 'Lowest', minEl),
      h('label', {}, 'Highest', maxEl),
      h('div', { id: 'c-err', class: 'c-err', role: 'alert' }, error));
  }

  function stopEditor() {
    const stops = s.customStops;
    return h('div', { class: 'c-stops' },
      h('div', { class: 'c-hint' }, 'Colors from low to high:'),
      ...stops.map((c, i) => h('span', { class: 'c-stop' },
        h('input', {
          type: 'color', value: c, 'aria-label': `Color ${i + 1} of ${stops.length}`,
          onchange: (e) => { const next = [...stops]; next[i] = e.target.value; apply({ ...s, palette: 'custom', customStops: next }); },
        }),
        stops.length > MIN_STOPS
          ? h('button', { class: 'ghost', 'aria-label': `Remove color ${i + 1}`, onclick: () => apply({ ...s, customStops: stops.filter((_, k) => k !== i) }) }, '✕')
          : '')),
      stops.length < MAX_STOPS
        ? h('button', { onclick: () => apply({ ...s, customStops: [...stops, stops[stops.length - 1]] }) }, '+ Add color')
        : '');
  }

  function draw() {
    const preview = `linear-gradient(to right, ${stopsFor(s).join(', ')})`;
    const sc = ctx.state.scale;
    dlg.replaceChildren(
      h('h2', { id: 'colors-title' }, `Colors for ${meta.label}`),
      h('fieldset', {},
        h('legend', {}, 'Color limits'),
        ...Object.entries(MODES).map(([k, label]) => h('label', { class: 'c-radio' },
          h('input', {
            type: 'radio', name: 'c-mode', value: k, checked: s.mode === k,
            onchange: () => {
              if (k === 'custom') {
                const min = s.min ?? round(sc?.min); const max = s.max ?? round(sc?.max);
                apply({ ...s, mode: 'custom', min, max });
              } else apply({ ...s, mode: k });
            },
          }), label)),
        s.mode === 'auto' && sc && Number.isFinite(sc.min)
          ? h('div', { class: 'c-row' },
            h('span', {}, `Now ${formatValue(sc.min, meta)} to ${formatValue(sc.max, meta)}`),
            h('button', { onclick: () => apply({ ...s, mode: 'custom', min: round(sc.min), max: round(sc.max) }) }, 'Keep these limits'))
          : '',
        s.mode === 'standard' && meta.known ? h('div', { class: 'c-hint' }, `Standard range: ${formatValue(meta.min, meta)} to ${formatValue(meta.max, meta)}`) : '',
        s.mode === 'custom' ? limits() : ''),
      h('fieldset', {},
        h('legend', {}, 'Palette'),
        h('select', {
          'aria-label': 'Palette',
          onchange: (e) => apply({ ...s, palette: e.target.value }),
        }, ...Object.entries(PALETTES).map(([k, p]) => h('option', { value: k, selected: s.palette === k }, p.label)),
        h('option', { value: 'custom', selected: s.palette === 'custom' }, 'Custom…')),
        h('label', { class: 'c-radio' },
          h('input', { type: 'checkbox', checked: s.reversed, onchange: (e) => apply({ ...s, reversed: e.target.checked }) }), 'Reverse (swap low and high colors)'),
        isDiverging(s)
          ? h('label', {}, 'Center value (gets the middle color)',
            h('input', {
              type: 'number', step: 'any', value: s.center ?? '', placeholder: 'none',
              onchange: (e) => apply({ ...s, center: e.target.value === '' ? null : Number(e.target.value) }),
            }))
          : '',
        s.palette === 'custom' ? stopEditor() : '',
        h('div', { class: 'c-preview', style: `background:${preview}`, role: 'img', 'aria-label': 'Palette preview' })),
      h('div', { class: 'c-actions' },
        h('button', { class: 'ghost', onclick: () => { s = resetSettings(type); error = ''; draft = null; ctx.colorsChanged(); draw(); } }, 'Reset to default'),
        h('button', { class: 'primary', onclick: () => dlg.close() }, 'Done')),
    );
  }

  draw();
  if (!dlg.open) dlg.showModal();
}

// The set of selected sensors (device ids), shared by every view and kept in the browser.
import { safeStorage } from './colorscale.js';

const KEY = 'ww.selection.v1';

export function createSelection(store = safeStorage()) {
  let ids = new Set();
  try {
    const raw = store?.getItem(KEY);
    const arr = raw ? JSON.parse(raw) : [];
    if (Array.isArray(arr)) ids = new Set(arr.filter((x) => typeof x === 'string' && x));
  } catch { /* storage blocked or corrupt: start empty */ }
  const subs = new Set();

  function changed() {
    try { store?.setItem(KEY, JSON.stringify([...ids])); } catch { /* session-only */ }
    for (const fn of subs) fn(api);
  }

  const api = {
    has: (id) => ids.has(id),
    get size() { return ids.size; },
    ids: () => [...ids].sort(),
    toggle(id) { if (ids.has(id)) ids.delete(id); else ids.add(id); changed(); },
    add(list) { const n = ids.size; for (const id of list) ids.add(id); if (ids.size !== n) changed(); },
    remove(list) { let c = false; for (const id of list) c = ids.delete(id) || c; if (c) changed(); },
    clear() { if (ids.size) { ids.clear(); changed(); } },
    /** Drops ids that are not in `valid` (device ids that exist). Silent: no message to the user. */
    prune(valid) {
      const v = new Set(valid);
      let c = false;
      for (const id of [...ids]) if (!v.has(id)) { ids.delete(id); c = true; }
      if (c) changed();
    },
    subscribe(fn) { subs.add(fn); return () => subs.delete(fn); },
  };
  return api;
}

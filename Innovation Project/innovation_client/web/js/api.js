// Thin wrapper around the read API.

function qs(params) {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(params || {})) {
    if (v !== undefined && v !== null && v !== '') p.set(k, v);
  }
  const s = p.toString();
  return s ? '?' + s : '';
}

export async function getJSON(path, params) {
  const r = await fetch('/api/v1/' + path + qs(params));
  if (!r.ok) {
    let msg = r.statusText;
    try { msg = (await r.json()).error || msg; } catch { /* keep status text */ }
    throw new Error(msg);
  }
  return r.json();
}

export const getSensors = (params) => getJSON('sensors', params).then((j) => j.sensors);

/** Follows next_cursor until done or maxRows is reached. Returns {rows, capped}. */
export async function getObservations(params, maxRows = 50000) {
  const rows = [];
  let cursor;
  for (;;) {
    const j = await getJSON('observations', { ...params, limit: 5000, cursor });
    rows.push(...j.observations);
    if (!j.next_cursor) return { rows, capped: false };
    if (rows.length >= maxRows) return { rows, capped: true };
    cursor = j.next_cursor;
  }
}

export const getTransect = (params) => getJSON('transect', params);

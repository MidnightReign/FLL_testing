# Design

## Context

See proposal.md for motivation and the specs for required behavior. This section covers the parts of the current code that shape the approach.

- **Server:** One Rust binary (axum + tokio). It uses SQLite through `rusqlite` behind a writer mutex plus a reader pool, and handles reads with `spawn_blocking`. Schema migrations are numbered and tracked with `PRAGMA user_version`. A newer database is refused by an older binary. The read API is under `/api/v1` and currently has:
  - `sensors`
  - `observations`, with a single-valued `device` filter
  - `aggregates`, pooled per time bucket over every matching row
  - `transect`

  The server makes no outbound network calls today.
- **Web client:** Plain ES modules with no build step. The vendored libraries are Leaflet, uPlot and three.js. `app.js` owns the shared filters, tabs, time bar and the `ctx` object passed to each view. Views are factories exposing `reload / render / timeRange / setAsOf / activate / deactivate`.
- **Color today:** `catalog.js` holds one fixed palette (`STOPS`, viridis-like) and a fixed per-type range. Unknown types are autoscaled.
- **Pure helpers and tests:** `sectionmath.js` holds pure helpers tested by `tools/test/helpers.test.mjs` under `node --test`.
- **Units:** The catalog of measurement types and units exists only in the client.
- **Bottom depth:** The cross-section bottom comes from `sectionmath.estimateBottom()`, which uses observed depths and the optional `bottom_depth` field from ingest.
- **Spec dependency:** The base specs this change modifies (`observation-storage`, `sensor-map-view`, `bathymetric-cross-section-view`) are still in the unarchived change `add-notehub-water-sensor-platform`.

## Goals / Non-Goals

**Goals:**
- Keep the single-binary, offline-capable model. Bathymetry is fetched by the server and served from its own database. The browser never calls third-party bathymetry services.
- Keep the client build-free. New views and helpers follow the existing factory pattern, and pure logic lives in separately testable modules.
- Make every new API addition backward compatible.

**Non-Goals:**
- Raster formats (GeoTIFF, LERC) and a general GIS stack on the server.
- Tidal or time-varying water levels. The reference level is a single value per request.
- Selections shared between viewers or saved in links (the selection is per browser).
- Server-side rendering of charts or images.

## Decisions

### D1. Bathymetry is cached as fixed geographic tiles in SQLite

The world is divided into fixed 0.01° × 0.01° tiles (about 1.1 km north–south) keyed by integer `(tx, ty) = floor(lon/0.01), floor(lat/0.01)`. Each tile stores a small row-major grid of bed elevations as little-endian `f32` in a BLOB (`NaN` = no data). Each tile also records:

- grid size, source name and native resolution in metres
- fetch time and state (`ok`, `nodata` or `failed`)
- attempt count and next retry time

Migration M3 adds a `bathy_tiles` table with primary key `(tx, ty)`.

The grid size depends on the source's resolution: `n = clamp(ceil(tile_m / res_m) + 1, 2, 64)`. A roughly 450 m global source stores about 4×4 samples per tile, and a 10 m coastal source stores the 64×64 cap. This keeps both storage and outbound request counts proportional to the useful detail.

Fixed tiles make "is this area cached?" a primary-key lookup, make de-duplication across nearby sensors automatic, and keep a refresh granular.

*Alternatives:*
- Per-sensor circular caches overlap and are hard to merge.
- Storing whole downloaded rasters needs a TIFF decoder and wastes space.
- A separate cache file or directory breaks the "back up one `.db` file" story.

### D2. Background worker fetches tiles

A dedicated OS thread owns fetching. It receives tile requests over a `std::sync::mpsc` channel and is never on the tokio runtime, so a slow source cannot starve request handling. Three things enqueue requests:

- **Startup:** enumerate sensors and enqueue the tiles within `--bathy-margin-m` (default 1000) of each sensor.
- **Ingest:** after a successful insert, `ensure_around(lat, lon)` checks an in-memory set of cached tiles and sends only the tiles that are missing. It never blocks.
- **Refresh:** `POST /api/v1/bathymetry/refresh` requires `X-Ingest-Token`, uses the same constant-time compare as ingest, and marks tiles stale. Old data stays readable until it is replaced.

How the worker fetches:

- At most 1 request per second per source, with a 20 s timeout.
- Failures retry with exponential backoff, from 5 minutes up to a 24 hour cap.
- `--bathy-max-tiles` (default 2000) caps the total cached tiles. This guards against a mis-located sensor pulling large areas. If the cap is hit, `status` reports it.

Shutdown does not wait for in-flight fetches. The worker's writes are single-row upserts, so a killed fetch leaves no partial state.

*Alternative:* tokio tasks with an async HTTP client. This was rejected because it adds `reqwest` and `hyper` client weight for a low-volume background job.

### D3. HTTP client is `ureq` with rustls

`ureq` is small, blocking and pure Rust apart from `ring`, which already fits the "needs a C compiler" build requirement. It is used only by the worker thread. *Alternative:* `reqwest` is larger, async, and would pull in more of the dependency tree than this job needs.

### D4. Sources are pluggable

The source abstraction looks like this:

```
trait BathySource { name, attribution, nominal_res_m, fetch(bbox, nx, ny) -> Result<Fetched> }
```

`Fetched` is either `Grid { elevations, res_m }` or `NoCoverage`. `--bathy-sources` takes an ordered comma list (default `ncei,gebco`), or `off` to turn fetching off. For each tile the worker tries the sources in order. `NoCoverage` or an error moves on to the next source. If every source fails, the tile is retried later. If every source reports no coverage, the tile is stored as `nodata`.

- **`ncei`:** the NOAA NCEI DEM Global Mosaic ArcGIS ImageServer, using its `getSamples` operation with a multipoint geometry. It returns JSON values with a per-sample resolution, so no raster decoding is needed. The mosaic places fine coastal and CUDEM DEMs over a global backdrop, and the reported resolution is stored so the UI can show it.
- **`gebco`:** a GEBCO-grid point service (OpenTopoData's `gebco2020` dataset; 100 points per request). It is the global fallback.

Both sources return elevation, which is negative below the source datum. Tests use a `FakeSource` and recorded JSON fixtures; tests make no network calls.

*Alternatives:*
- Downloading GEBCO NetCDF tiles: large files, and it needs a NetCDF reader.
- USACE eHydro channel surveys: fine data, but only for federal channels and in irregular survey formats. It can be added later as another source.

### D5. Elevation becomes depth against a reference level computed per request

`depth = reference_level − bed_elevation`. A cell whose result is ≤ 0 or `NaN` becomes `null` (no water depth). The reference level is picked in this order:

1. **Operator override.** `--bathy-water-level <m>`, in the source datum.
2. **Sensor calibration.** For sensors in or near the requested area that report `bottom_depth`, take the latest reading per device and compute `median(bed_elevation_at_sensor + bottom_depth)`.
3. **Mean sea level (0).**

Every bathymetry response includes `reference: { level_m, kind: "override" | "sensors" | "msl", n_sensors }`. Computing the level per request keeps the cache source-faithful: tiles are never rewritten when water levels or sensors change.

*Alternative:* a stored per-area water level. That needs an editing UI and write API, which are deferred.

### D6. Bathymetry read endpoints

- **`GET /api/v1/bathymetry/grid?bbox=&max_cells=`** returns:

  ```
  { bbox, nx, ny, depths: [..|null], reference, sources: [{name, attribution, res_m}], covered: bool }
  ```

  The server mosaics the overlapping tiles onto the requested grid with bilinear resampling, skipping `NaN` values. `max_cells` is capped at 65,536 (256×256). Larger requests are resampled down, which keeps the response bounded.
- **`GET /api/v1/bathymetry/profile?lat1&lon1&lat2&lon2&samples=`** samples evenly along the line, reusing `geo.rs` distance math, and returns `[{along_m, depth|null, source}]` plus the reference and sources. `samples` is capped at 1000.
- **`GET /api/v1/bathymetry/status`** returns:
  - counts by state
  - the configured sources
  - whether fetching is enabled
  - the last error per source
  - whether the tile cap was hit

Reads never trigger fetches. Fetching happens only through D2.

### D7. Read API extensions

- **`device`:** accepts a comma-separated list, with at most 100 devices. A single value behaves as before. This is implemented as `IN (...)` with bound parameters in `ObsFilter`.
- **`aggregates`:** gains `group=device`. Each bucket then also carries `device_id` and `depth`. Grouping is done in Rust over the existing fetched rows, keyed by `(device_id, depth, bucket_start)`, and reuses `agg::pool`.
- **`GET /api/v1/summary`:** takes the same filters and runs one SQL `GROUP BY device_id, sensor_type, depth`. It returns `COUNT`, `MIN(mean)`, `MAX(mean)`, `MIN(ts)` and `MAX(ts)`, plus the sums needed for exact pooled statistics: `Σn`, `Σn·mean` and `Σ((n−1)·sd² + n·mean²)`, with `n` defaulting to 1. Rust finishes the arithmetic. A test checks it matches `agg::pool` on the same rows.
- **`GET /api/v1/export.csv`:** takes the same filters plus an optional `unit` that is echoed into a `unit` column, because the units catalog is client-side. The response:
  - starts with a UTF-8 BOM so spreadsheet programs decode `°C` and `µS/cm`
  - uses ISO 8601 UTC times
  - is built in a blocking task, up to 200,000 rows
  - sets `X-Truncated: true` when it hits that cap
  - is served with `Content-Disposition: attachment`

### D8. Client modules

- **`selection.js`:** a `Set` of device ids with `subscribe`. It persists to `localStorage` under `ww.selection.v1`, with every access in `try/catch` so a blocked store falls back to memory. On load, it prunes ids that are not in `/sensors`. It lives on `ctx.selection` so every view shares it.
- **`lasso.js`:** pure `pointInPolygon` and `simplifyPath` helpers, which are unit tested, plus a Leaflet controller. In lasso mode the controller disables `map.dragging` and tap handling and collects pointer events in container pixels. On release, it tests each marker's container point. Add or remove is chosen by an on-screen toggle, so it works on touch, with Shift as a desktop shortcut.
- **Map changes:**
  - A **Select sensors** toggle and a **Sensors** list drawer, which is searchable and grouped by device.
  - Selected markers get an outer dark ring drawn as a second, larger, non-interactive circle. The ring does not rely on color alone.
  - In selection mode, a marker click toggles that sensor instead of opening its detail panel.
- **`colorscale.js`:** replaces `STOPS`.
  - Palettes are stop arrays: viridis (default), cividis, magma, and blue–white–red (diverging).
  - Settings are kept per type as `{mode: auto|standard|custom, min, max, palette, customStops, reversed, center}`. They are stored in `localStorage` under `ww.color.v1.<type>`, with the same guarded access as the selection.
  - `resolveScale(type, displayedValues, {playing, windowValues})` returns `{min, max, stops, center, below, above}`. When `playing` and the mode is Auto, it uses `windowValues`, which keeps colors stable during playback.
  - The diverging mapping is piecewise linear on each side of `center`.
  - `catalog.js` keeps the type metadata and gains `rgbAt(t, stops)`.
- **Color panel:** opened from the legend. It has:
  - a mode selector and min/max fields with inline validation
  - a "Keep these limits" button
  - a palette picker, a 2–7 stop editor using `<input type=color>`, and a reverse option
  - a preview bar and a reset button
- **Legend:** shows ▼ and ▲ markers when values fall outside the limits.
- **`analysis.js`:** the new view, with pure helpers in `analysismath.js`. Its data flow:
  1. Call `summary` for the selection and filters. This fills the table and gives row counts.
  2. If the total row count is at most 5,000, fetch raw observations for the time-series chart. Otherwise fetch `aggregates?group=device`, choosing the bucket so the chart has roughly 500 or fewer points per series. The user can override the bucket.
  3. For devices whose summary shows two or more depths, fetch observations in `[max(from, asOf−7d), asOf]` and take the latest reading per depth for the profile chart.

  The two charts are drawn differently:
  - **Time series:** uPlot. Series get the Okabe–Ito categorical colors plus dash patterns, so lines are distinguishable without color, and uPlot's legend provides show/hide.
  - **Profile:** a small SVG renderer, because uPlot expects an ascending x axis and profiles need depth increasing downward with error bars.

  CSV download is a plain link to `export.csv` with the current filters and `unit`.
- **Cross-section changes:**
  - `section.js` requests `/bathymetry/profile` in parallel with `/transect`.
  - A new pure `mergeBottom(bathySamples, sensorBottom)` in `sectionmath.js` returns samples tagged `bathy`, `sensor` or `sensor-sparse`. Bathymetry segments are drawn solid in a distinct color, and sensor segments keep the dashed or faded style.
  - A source, resolution and reference label replaces the "Estimated" badge where bathymetry is used.
  - Observations deeper than the bathymetric bottom set a notice.
- **Map bathymetry layer:** a checkbox, off by default. When on, the map requests `/bathymetry/grid` for the view bbox, debounced on `moveend`, at about 1 cell per 4 screen pixels. It paints a fixed sequential blue depth ramp into a canvas and shows it as an `L.imageOverlay` in a pane below the markers, with its own depth legend and attribution.

### D9. Tabs and shared state

`app.js` adds an **Analysis** tab and `state.selection`. The filter bar stays shared. The analysis view's `timeRange()` returns the filter window, so the time bar drives the profile chart's as-of time.

## Risks / Trade-offs

- **[Inland DEMs often record the water surface, not the bed (lidar does not penetrate water)]** → After D5 those cells come out about 0 m deep and are treated as no depth, so the cross-section falls back to the sensor estimate. Status and labels show the source resolution so users can judge it.
- **[Global data (about 450 m) misrepresents narrow rivers and small lakes]** → The resolution is always shown next to bathymetry. Sensor-based depths win visually wherever an observation is deeper than the bathymetry (notice shown).
- **[Mixed vertical datums in the NOAA mosaic (MSL, NAVD88, MLLW)]** → Sensor calibration (D5) absorbs a constant offset per area. The override flag covers the rest, and the reference kind is always reported.
- **[Third-party endpoints or limits change]** → Sources sit behind a trait and are tested with fixtures. Failures degrade to the sensor estimate. `off` disables fetching entirely.
- **[Outbound requests reveal approximate sensor locations to NOAA or the GEBCO host]** → Documented in the README. Fetching can be turned off with `--bathy-sources off`. Requests carry a generic User-Agent with no identifying details.
- **[Fair use of public services]** → Rate limiting (1 request per second per source), resolution-aware sample counts, a tile cap, and caching forever unless refreshed.
- **[Large CSV exports are held in memory]** → The 200,000-row cap (about 20–30 MB) is reported via `X-Truncated`. Streaming can come later without changing the API.
- **[Auto scale can make tiny differences look dramatic]** → The legend always shows the numeric limits and the mode name. Standard stays one click away.
- **[Lasso on touch conflicts with map gestures]** → Lasso is an explicit mode that disables map dragging until it is turned off. Pinch-zoom is restored when the mode ends.

## Migration Plan

1. Archive `add-notehub-water-sensor-platform` before archiving this change, so the MODIFIED requirements have base specs.
2. Deploy the new binary. Migration M3 (`bathy_tiles`) is additive and runs at startup. Existing data and API clients are unaffected.
3. By default the server begins fetching bathymetry for existing sensors after startup. Set `--bathy-sources off` on hosts without internet access, or where outbound requests are not wanted.
4. **Rollback:** an older binary refuses a database migrated to M3, because of the user_version check. Back up the `.db` before upgrading and restore it with the old binary if needed. Readings ingested after the upgrade would be lost in that case. Alternatively, keep the new binary and turn bathymetry off.

## Open Questions

- What are the exact `getSamples` limits on the NCEI ImageServer (sample count per request, and which output fields carry resolution and source)? Confirm against the live service when implementing the `ncei` source and capture fixtures. This affects batching inside the source only.
- Should the `gebco` fallback use OpenTopoData's public API (about 1000 requests per day) or a self-hosted or alternative GEBCO point service? Under D1's sample sizing, about 1 request per tile stays well within that limit for typical deployments. Revisit if deployments grow.

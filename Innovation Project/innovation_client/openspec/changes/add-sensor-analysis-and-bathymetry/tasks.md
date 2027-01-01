# Tasks

## 1. Read API extensions (server)

- [x] 1.1 Change `ObsFilter.device` to a list. Parse `device=a,b,c` (trimmed, empty items dropped, max 100) into a bound-parameter `IN (...)`, keeping the single-value form working. Verify with db and handler tests for one device, several devices, and the over-limit 400.
- [x] 1.2 Add `group=device` to `GET /api/v1/aggregates`, returning buckets keyed by `(device_id, depth, bucket_start)` and pooled with `agg::pool`. Verify with a test: two devices, one of them at two depths, return three series with hand-computed means.
- [x] 1.3 Implement `GET /api/v1/summary` using one SQL `GROUP BY device_id, sensor_type, depth`. It returns count, min, max, pooled mean and stddev from exact sums, and first/last ts. Verify with a test against the 10/12/14 scenario and a property-style test that its mean/stddev equal `agg::pool` on the same rows.
- [x] 1.4 Implement `GET /api/v1/export.csv`. It takes the same filters plus optional `unit` and returns:
  - a UTF-8 BOM and a header row
  - ISO 8601 UTC times, rows in time order, and correct quoting
  - `Content-Disposition: attachment`
  - a 200,000-row cap with `X-Truncated: true`

  Verify with handler tests for content, ordering, quoting of a device id containing a comma, BOM presence, and truncation (cap lowered via a test constant).
- [x] 1.5 Update `docs/api.md` for the multi-device filter, `group=device`, `/summary` and `/export.csv`. Verify each documented example matches a passing test request.

## 2. Bathymetry cache and fetching (server)

- [x] 2.1 Add migration M3 creating `bathy_tiles`, plus tile math in a new `bathy` module:
  - tile key from lat/lon
  - tiles within a margin of a point
  - resolution-aware grid size
  - f32 BLOB encode/decode with NaN

  Verify with the existing migration tests (an older DB upgrades and keeps rows) and with unit tests for tile keys at negative coordinates, margin coverage and BLOB round-trip.
- [x] 2.2 Define the `BathySource` trait, the `Fetched` result and a `FakeSource`. Implement the per-tile fallback across an ordered source list:
  - ok: store the grid
  - no coverage from every source: store `nodata`
  - errors: store `failed` with exponential backoff, from 5 min up to a 24 h cap

  Verify with unit tests using fakes for first-source success, fallback, all-nodata and failure-then-recovery.
- [x] 2.3 Implement the background worker thread. It has a channel queue, dedup against the cache and in-flight set, per-source rate limiting (1 request/s), the tile cap, startup enqueue from existing sensors, and a non-blocking `ensure_around` called from ingest after a successful insert. Verify with tests:
  - ingest returns without waiting on a slow fake source
  - a second nearby sensor enqueues no new tiles
  - the cap stops enqueuing and is reported
- [x] 2.4 Add `ureq` (rustls) and implement the `ncei` source (NCEI DEM Global Mosaic `getSamples`, batched within the service's sample limit, resolution taken from the response) and the `gebco` source (OpenTopoData `gebco2020`, 100 points per request). Both use a 20 s timeout and a generic User-Agent. Confirm request and response shapes against the live services once and save trimmed JSON fixtures under `tests/fixtures/bathy/`. Verify with fixture-based parse tests; no network in `cargo test`.
- [x] 2.5 Add config flags:
  - `--bathy-sources` (default `ncei,gebco`, or `off`)
  - `--bathy-margin-m` (default 1000)
  - `--bathy-water-level`
  - `--bathy-max-tiles` (default 2000)

  Each flag has a matching `WATERWATCH_*` env var. Wire them in `main.rs`. Verify with config tests for defaults, overrides and `off` (no worker started, no outbound calls).
- [x] 2.6 Implement the reference-level resolution: override, then sensors (median of bed elevation + latest `bottom_depth` per device near the area), then MSL. Depth conversion turns cells at ≤ 0 m into null. Verify with unit tests for each reference kind and for dry cells.
- [x] 2.7 Implement `GET /api/v1/bathymetry/grid`, which mosaics tiles with bilinear resampling that skips NaN. It caps `max_cells` at 65,536, never fetches, and returns `covered:false` when empty. Verify with handler tests for coverage across a tile boundary, an uncached box, and the oversized request being resampled.
- [x] 2.8 Implement `GET /api/v1/bathymetry/profile` and `GET /api/v1/bathymetry/status`, plus a token-protected `POST /api/v1/bathymetry/refresh` that marks tiles stale and keeps serving the old data. Verify with handler tests: profile depths along a line over a known fake grid, status counts, and refresh returning 401 without the token and queuing with it.
- [x] 2.9 Document bathymetry in `docs/api.md` (endpoints) and the README:
  - flags and the offline behavior
  - the outbound-request privacy note
  - source attribution
  - how to turn fetching off

  Verify the README flag table matches `--help` output.

## 3. Color-scale controls (client)

- [x] 3.1 Create `web/js/colorscale.js` with:
  - the built-in palettes (viridis, cividis, magma, blue–white–red diverging)
  - `rgbAt(t, stops)`, reverse, and the diverging center mapping
  - `resolveScale(type, displayed, {playing, windowValues})` for the Auto, Standard and Custom modes, including the equal-values widening and the below/above flags
  - per-type settings load/save in guarded `localStorage`

  Verify with new `node --test` cases for each mode, the playback hold, center mapping, reverse, and storage throwing.
- [x] 3.2 Replace `STOPS` usage in `catalog.js`, `ui.js`, `map.js` and `section.js` (points, interpolated fill and the 2D fallback) with `resolveScale` and the stops it returns. The legend shows the mode name and ▼/▲ indicators for out-of-range values. Verify that the existing helper tests still pass, and manually check that map and cross-section colors match for the same settings.
- [x] 3.3 Build the color panel, opened from the legend. It has the mode selector, min/max fields with inline validation, "Keep these limits", the palette picker, a 2–7 stop custom editor with `<input type=color>`, reverse, a preview bar and reset. Changes apply without reloading data. Verify manually against each color-scale scenario in the spec, including min > max being rejected and the settings surviving a reload.
- [x] 3.4 Update the in-page Help text to explain color modes and palettes. Verify the help dialog shows the new text.

## 4. Sensor selection (client)

- [x] 4.1 Create `web/js/selection.js` (a device-id set with subscribe, persisted under `ww.selection.v1`, pruned against `/sensors` on load) and `web/js/lasso.js` with the pure `pointInPolygon` and `simplifyPath` helpers. Verify with `node --test` cases for polygon edge cases (concave shape, point on edge, self-touching path) and for pruning and persistence when storage throws.
- [x] 4.2 Add to the map:
  - a **Select sensors** mode with Tap / Lasso and Add / Remove toggles
  - a lasso controller that disables map dragging during drawing and accepts Shift as a desktop shortcut for remove
  - an outer-ring highlight for selected markers
  - a "N selected · Clear" chip

  Verify manually on desktop and a phone-width touch emulator:
  - tap toggles a sensor
  - lasso adds and removes sensors
  - the map does not pan while drawing
  - normal mode still opens the detail panel
- [x] 4.3 Add the **Sensors** list drawer, which is searchable by device id and shows the types and last report time for each device. It has checkboxes, "select all shown" and "clear", and stays in sync with the map selection. Verify manually against the list-selection scenarios.

## 5. Data analysis view (client)

- [x] 5.1 Add the **Analysis** tab and section to `index.html`. Register the view in `app.js` with the shared filters, selection and time bar. Show the empty state with a shortcut to the selection tools, and a message naming the available measurements when the selection lacks the chosen one. Verify manually by switching tabs with and without a selection.
- [x] 5.2 Create `web/js/analysismath.js` with these pure helpers:
  - series keys and labels per device and depth
  - bucket choice from the total count (5,000 raw threshold, about 500 points per series)
  - latest-per-depth at the as-of time for profiles
  - table sorting

  Verify with `node --test` cases.
- [x] 5.3 Implement the summary table from `/summary`, with units, sortable headers (`aria-sort`), and horizontal scrolling inside its container. Verify manually against the 10/12/14 example from seeded data and by sorting each column.
- [x] 5.4 Implement the overlaid time-series chart (uPlot):
  - raw data, or `aggregates?group=device` when over the threshold
  - Okabe–Ito colors plus dash patterns
  - show/hide from the legend with the y axis rescaling
  - an averaging label and a Raw / Hourly / Daily / Weekly override

  Verify manually with three seeded sensors, including a profiler, over 24 h and "All time".
- [x] 5.5 Implement the SVG depth-profile chart, with depth increasing downward, ±1 SD bars, one labeled line per profiler and updates driven by the time bar. It shows an explanatory message when no selected sensor has several depths. Verify manually with the seeded profiler row while scrubbing the time bar.
- [x] 5.6 Add **Download CSV**, linking to `/api/v1/export.csv` with the current filters, selected devices and the catalog unit. Show a notice when the response was truncated. Verify by downloading for two seeded sensors over 7 days and opening the file in a spreadsheet program, checking that `°C` displays correctly.
- [x] 5.7 Check the phone-width layout at 375 px: the charts fit, the table scrolls inside its box, and the page has no horizontal scroll. Verify manually in a device emulator.

## 6. Bathymetry in the map and cross-section (client)

- [x] 6.1 Add `mergeBottom(bathySamples, sensorBottom)` to `sectionmath.js`. It returns tagged segments (`bathy` / `sensor` / `sensor-sparse`) and flags observations deeper than the bathymetry. Verify with `node --test` cases for full, partial and no coverage, and for the deeper-observation flag.
- [x] 6.2 In `section.js`, fetch `/bathymetry/profile` alongside `/transect`. Draw bathymetry segments solid in a distinct color and keep sensor segments dashed or faded, in both the 3D and 2D fallback. Show a source, resolution and reference label with attribution, and the "may be inaccurate" notice. Verify manually with the bathymetry source turned off and with a `FakeSource`-seeded or real cache over the demo transect.
- [x] 6.3 Add the map **Bathymetry** layer checkbox, off by default. When on, request `/bathymetry/grid` for the view bounds (debounced on `moveend`) and render a sequential blue canvas `imageOverlay` in a pane below the markers. Show a depth legend and attribution, and a "no bathymetry here" note when the area is not covered. Verify manually that markers stay clickable and selectable with the layer on.
- [x] 6.4 Update the Help text, which currently says the sea floor is a guess, to explain bathymetry sources, resolution and estimates. Verify the help dialog shows the new text.

## 7. Integration checks

- [x] 7.1 Run `cargo test` and `npm run test:web`; both pass.
- [x] 7.2 End-to-end on the demo data: run `node tools/seed.mjs` against a fresh server with internet access and confirm:
  - bathymetry tiles for Lake Celilo appear in `/bathymetry/status`
  - the cross-section shows a labeled bottom
  - the analysis view works for a lasso-selected group
  - the CSV matches the table counts
- [x] 7.3 Offline check: stop the server, disconnect from the internet and restart. Confirm the cached bathymetry still displays, `status` reports fetch failures without errors in the UI, and ingest still works.
- [x] 7.4 Run `openspec validate add-sensor-analysis-and-bathymetry --strict` and confirm it passes.

## Workflow follow-up

- Archive `add-notehub-water-sensor-platform` before archiving this change, so the MODIFIED requirements for `observation-storage`, `sensor-map-view` and `bathymetric-cross-section-view` have base specs.
- Then archive this change after review.

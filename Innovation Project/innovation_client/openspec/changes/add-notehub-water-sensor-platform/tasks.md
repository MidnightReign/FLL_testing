# Tasks

## 1. Project scaffold and configuration

- [x] 1.1 Initialize the Cargo project (axum, tokio, rusqlite bundled, rust-embed, serde) with modules and an embedded `web/` directory; verify `cargo build` succeeds and produces one executable.
- [x] 1.2 Implement flag/env configuration (listen address, port, DB path, ingest secret) with startup failure when the secret is missing; verify with unit tests for defaults, overrides, and the missing-secret error.
- [x] 1.3 Add `/healthz` returning version and graceful shutdown on SIGINT/SIGTERM; verify with a test that the endpoint returns 200 and that shutdown lets an in-flight request finish.

## 2. Storage layer

- [x] 2.1 Open SQLite (rusqlite, bundled) in WAL mode with creation of the data file on first start; verify with a test that a fresh path yields a working database.
- [x] 2.2 Add numbered migrations tracked by `PRAGMA user_version` creating `sensors` and `observations` with the unique key and indexes; verify a test that migrates an older-version fixture without losing rows.
- [x] 2.3 Implement insert-or-ignore observation writes and sensor upsert (latest location, last_seen); verify tests for duplicate suppression, new sensor creation, and sensor movement preserving old observation positions.
- [x] 2.4 Verify persistence by a test that writes, closes, reopens, and reads back all rows.

## 3. Ingest endpoint

- [x] 3.1 Implement payload normalization for the native Notehub envelope and the flat object, including body-timestamp precedence; verify with table-driven tests using sample payloads of both forms.
- [x] 3.2 Implement field validation (required fields, lat/lon ranges, non-negative stddev, numeric types); verify tests for each rejection case and the 400 message naming the field.
- [x] 3.3 Implement `POST /api/v1/ingest` with constant-time token check, 405 for other methods, batch arrays with per-item results; verify with HTTP handler tests for 2xx, 401, 405, 400, duplicate retry, and a partially invalid batch.
- [x] 3.4 Document the ingest contract and a sample Notehub route (headers, JSONata transform, example payloads) in `docs/notehub-route.md`; verify the documented `curl` example succeeds against a running server.

## 4. Read API

- [x] 4.1 Implement `GET /api/v1/sensors` with type and bounding-box filters; verify handler tests for each filter and for anonymous access.
- [x] 4.2 Implement `GET /api/v1/observations` with time, type, device, depth, bbox filters, cursor paging, and a maximum page size; verify tests for ordering, filters, and the result cap with next-page cursor.
- [x] 4.3 Implement `GET /api/v1/aggregates` with hour/day/week buckets and pooled mean/stddev using sample counts; verify against hand-computed values in unit tests, including rows without a sample count.
- [x] 4.4 Implement `GET /api/v1/transect` with equirectangular projection, buffer filter, and along/across distances; verify with tests using known geometry, including points just inside and outside the buffer.
- [x] 4.5 Document the read API in `docs/api.md`; verify every documented endpoint and parameter appears in a test or example request that passes.

## 5. Web client foundation

- [x] 5.1 Vendor Leaflet, three.js, and the chart library into `web/vendor` and serve the client from the embedded filesystem at `/`; verify the page loads with the network blocked and no third-party hosts are requested.
- [x] 5.2 Build the app shell (navigation between Map and Cross-section, sensor-type selector, time-window and depth filters, plain-language help panel, responsive layout) with a sensor-type catalog for units and color scales; verify manually at desktop and phone widths and with a unit test for the catalog fallback on unknown types.
- [x] 5.3 Add a small development seed tool that generates synthetic sensors, depths, and readings through the ingest API; verify that running it populates the client with data for manual testing.

## 6. Map view

- [ ] 6.1 Implement the Leaflet map with sensor markers, initial fit-to-bounds, empty-state message, and plain background when tiles fail; verify manually with data, without data, and with tiles blocked.
- [ ] 6.2 Implement color-coded markers, legend with units, and stale-sensor styling; verify manually with seeded fresh and stale sensors.
- [x] 6.3 Implement the sensor detail panel with latest values and a history chart with a standard-deviation band and range selector; verify manually that selecting a marker and changing the range updates the chart.
- [x] 6.4 Implement filters and the time slider with play/pause; verify that scrubbing changes marker values and filters update without a reload.
- [x] 6.5 Implement transect drawing and the hand-off to the cross-section view; verify that a drawn line opens the cross-section with the correct endpoints.

## 7. Cross-section view

- [ ] 7.1 Implement the three.js scene with axes, orbit/zoom/pan, camera reset, and points placed from `/transect` results; verify manually that point positions match the API's along/depth values and add a unit test for the coordinate-mapping helper.
- [ ] 7.2 Implement color by mean, uncertainty cue from stddev, legend, and hover/tap tooltip; verify manually and with a test of the value-to-color and stddev-to-size helpers.
- [ ] 7.3 Implement bottom-profile estimation (max observed depth, smoothing, sparse-gap flag) and rendering with dashed/faded estimated stretches; verify helper unit tests for smoothing and gap detection plus a manual check.
- [ ] 7.4 Implement the interpolated water-column surface (inverse-distance weighting) with toggle and "estimate" label; verify an interpolation unit test with known inputs and a manual check of the toggle.
- [x] 7.5 Implement vertical exaggeration, type and time-window controls with playback, the no-data message, and the 2D fallback chart when WebGL is unavailable; verify manually, including with WebGL disabled.

## 8. Packaging and integration checks

- [x] 8.1 Add a release build (`cargo build --release`, optimized and stripped) and write `README.md` covering run, configuration, Tailscale access, cross-target build notes, and Notehub setup; verify the release binary builds and the README steps work as written on the dev machine.
- [x] 8.2 Integration check: start the binary on a clean directory, POST seeded readings via the documented `curl`, restart the process, and confirm the map and cross-section show the data and the duplicates were not stored twice.
- [ ] 8.3 Integration check: from a second device on the tailnet, open the client, exercise the map and cross-section, and confirm reads work while ingest continues.
- [ ] 8.4 Decide and document how Notehub reaches the ingest endpoint (Tailscale Funnel limited to the ingest path, or a relay); verify a real or simulated Notehub route delivers a reading end to end.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result.

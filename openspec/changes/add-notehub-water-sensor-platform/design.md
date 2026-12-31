# Design

## Context

Greenfield repository (no application code yet). Constraints from the request: receive Notehub route POSTs, persist across reboots, serve an interactive web client (2D map and 3D cross-section), run as one executable on a local server reached over Tailscale. Dev machine is Windows; the server target is unstated. See proposal.md for motivation and the specs for behavior.

## Goals / Non-Goals

**Goals:**
- One executable with no external services or installed runtime.
- Simple, inspectable storage that a single small server can hold for years of readings.
- A client that loads offline and is responsive on phones.

**Non-Goals:**
- Horizontal scaling, multi-tenant accounts, or viewer login.
- Real bathymetric survey ingestion; the bottom is inferred from sensors.
- A JS build pipeline requiring Node at runtime (a build step is acceptable only if its output is committed or run in CI).

## Decisions

**D1. Rust for the server (axum + tokio).** Decided with the user at apply time (Go is not installed here; Cargo/MSVC are). Compiles to one native binary, supports graceful shutdown, and `rust-embed` bundles web assets into the executable. *Alternatives:* Go (originally assumed; would need installing), Node/Python (need runtime or heavier packaging).

**D2. SQLite via `rusqlite` with the `bundled` feature, WAL mode.** SQLite is compiled into the executable (needs a C compiler at build time, which MSVC provides), giving durability across power loss, concurrent reads during writes, and a single backup-friendly file. A connection behind a mutex run on blocking threads is enough at sensor-report volumes. *Alternatives:* embedded KV like sled/redb (no ad hoc SQL for spatial/time filtering and aggregation); Postgres/TimescaleDB (separate server, violates single executable).

**D3. Schema and idempotency.** Tables `sensors` (PK device_id + sensor_type so a multi-sensor device gets one record per type; latest lat/lon/depth/mean/stddev/n, last_seen; only a reading at least as new as the current one moves the sensor) and `observations` (id, device_id, sensor_type, ts, lat, lon, depth, mean, stddev, n, raw JSON) with a UNIQUE constraint on (device_id, sensor_type, depth, ts) and `INSERT ... ON CONFLICT DO NOTHING`, giving idempotent retries. Indexes on (ts), (sensor_type, ts), and (lat, lon) for bounding-box filters. Raw payload is kept so parsing can be improved later. Migrations are numbered SQL applied at startup, tracked with `PRAGMA user_version`.

**D4. Ingest payload.** Accept the native Notehub event envelope (`device`, `when`, `body`) and a flat object, normalized to one internal struct. Auth is a shared secret in a header (e.g. `X-Ingest-Token`) compared in constant time; the server refuses to start without one. Recommend a Notehub route with a JSONata transform that emits the flat form, but support both so either route style works.

**D5. Aggregation math.** Combined mean is the sample-count-weighted mean; combined variance is computed from per-row (n, mean, stddev) using the parallel/pooled formula (within-group plus between-group variance). Rows lacking n are treated as n=1. Computed in Rust over SQL-fetched rows, or in SQL where simple.

**D6. Transect projection.** Project each observation onto the transect with a local equirectangular approximation (accurate for transects of kilometres), filter by perpendicular distance within the buffer, and return `along` and `across` distances in metres. Done server-side so clients stay thin.

**D7. Web client: vanilla ES modules, Leaflet (2D) and three.js (3D), charts via uPlot or a small SVG helper.** All libraries are vendored under the embedded assets (no CDN) to satisfy offline use. No framework or runtime build step, so the assets embed directly. *Alternatives:* React/Vite (needs a build pipeline and larger surface); Plotly 3D (heavy, less control over the bottom surface and uncertainty cues); CesiumJS (large, tile-dependent).

**D8. Bottom and interpolation.** Bottom is the per-position max observed depth (plus any optional `bottom_depth` field in readings), smoothed along the transect and dashed where gaps exceed a threshold. Water-column fill uses inverse-distance weighting on a regular grid computed in the browser; chosen over kriging for simplicity and predictability, and labeled as an estimate.

**D9. API shape.** JSON under `/api/v1`: `POST /ingest`, `GET /sensors`, `GET /observations`, `GET /aggregates`, `GET /transect`, `GET /healthz`; static client at `/`. Cursor-based paging with a hard max page size.

**D10. Network exposure.** Server binds to a configurable address (default all interfaces so Tailscale reaches it). Reads are unauthenticated because access control is the tailnet; ingest requires the token.

## Risks / Trade-offs

- **Notehub cloud cannot reach a tailnet-only address** → Notehub routes originate from the public internet. Options: expose only `/api/v1/ingest` via Tailscale Funnel (token-protected), or put a small public relay in front. Needs a user decision before deployment, but does not change the code or specs; the token protects the exposed endpoint in either case.
- **Tile maps need internet** → plain-background fallback is specified; optional later: bundle offline tiles for the local region.
- **Bundled SQLite needs a C compiler to build** → MSVC is present on the dev machine; CI/cross builds need a C toolchain for each target.
- **Unauthenticated reads** → fine inside a tailnet; if Funnel is used, expose only the ingest path.
- **Bottom is inferred, not surveyed** → misleading if sensors are all shallow; mitigated by the "estimated" labeling and by supporting an optional reported bottom depth.
- **Unit/scale ambiguity across sensor types** → a small server-side catalog (type → unit, default color range) with a generic fallback for unknown types.
- **Payload format is assumed** (field names such as `lat`, `lon`, `depth`, `mean`, `std`, `n`, `type`) → the exact Notehub note schema should be confirmed against the real firmware; the normalizer is isolated so mapping can change cheaply.

## Migration Plan

New system, no migration. Deployment: copy the executable, set the ingest secret, run it (as a Windows service/scheduled task or systemd unit), and configure the Notehub route URL and header. Rollback: stop the process and restore the previous binary; the database file is backward-safe within a version and backed up by copying while WAL-checkpointed.

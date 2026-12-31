# Proposal

## Why

Water-quality sensors in the field report through Blues Notehub, but there is nowhere to keep that data over time or explore it. Citizen scientists need to see where sensors are, how readings vary by location and depth, and how the water column looks in cross-section, without needing database or GIS skills. The repository is greenfield, so this change establishes the whole platform.

## What Changes

- Add an HTTP endpoint that accepts REST-style POSTs from a Notehub route, validates them, authenticates them with a shared token, and stores each reading.
- Add a persistent embedded database so readings survive restarts and accumulate over time; duplicate deliveries (Notehub retries) must not create duplicate rows.
- Add a read API for sensors, observations, and time/space-filtered summaries used by the web client.
- Add a web client served by the same process with an interactive 2D map of sensors and an interactive 3D bathymetric cross-section of the water column built from sensor depth and statistics.
- Package server, API, database, and web client as a single self-contained executable, intended to run on a local machine reached over Tailscale.

## Capabilities

### New Capabilities
- `notehub-ingest`: Receiving, authenticating, validating, normalizing, and de-duplicating Notehub route POSTs.
- `observation-storage`: Durable storage of sensors and observations, plus the read API that exposes them with filtering and aggregation.
- `sensor-map-view`: Interactive 2D map in the web client showing sensors, readings, time and type filters, and sensor detail.
- `bathymetric-cross-section-view`: Interactive 3D cross-section in the web client showing sensor depth profiles, reading statistics, and bottom/bathymetry along a chosen transect.
- `single-binary-deployment`: Delivery as one executable with embedded web assets and database, configurable for Tailscale-reachable hosting.

### Modified Capabilities
<!-- None: no existing specs. -->

## Impact

- New code: server, ingest handler, storage layer, read API, embedded web client (all new; no existing code).
- New dependencies: an embedded SQL database driver, a 2D map library, and a 3D rendering library, all bundled into the executable.
- External systems: Blues Notehub (a route must be configured to POST to this server with the token header); Tailscale for network access. Note that Notehub's cloud must be able to reach the ingest URL, which a tailnet-only address does not allow by itself (see design.md).
- Out of scope: user accounts/login for viewers, writing data back to devices, alerting, and data export formats beyond the read API.

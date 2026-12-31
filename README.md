# WaterWatch

One executable that receives water-sensor readings from Blues Notehub, stores them in a built-in
database, and serves an interactive web client: a 2D map of sensors, a view of each sensor package
(everything on one Notecard), a 3D cross-section of the water column and data analysis. It works on
phones. Built for citizen-science use on a local server reached over Tailscale.

Readings with a water rating are colored GOOD / MARGINAL / BAD using the limits the device sends
(turbidity defaults to 0–10 and 0–50 NTU). A sensor whose last report is older than 2.5 times its usual
interval (at least 15 minutes) shows **no reading**; old values are not carried forward.

## Run

```bash
# build (needs Rust and a C compiler; on Windows, the Visual Studio C++ build tools)
cargo build --release

# run (the secret is required)
WATERWATCH_INGEST_TOKEN=choose-a-secret ./target/release/waterwatch
```

PowerShell: `$env:WATERWATCH_INGEST_TOKEN="choose-a-secret"; .\target\release\waterwatch.exe`

Open `http://<server>:8080/`. The release binary contains the web client and the database engine; copy
it anywhere and run it. It creates its database file on first start.

| Flag | Environment variable | Default |
|---|---|---|
| `--listen` | `WATERWATCH_LISTEN` | `0.0.0.0` |
| `--port` | `WATERWATCH_PORT` | `8080` |
| `--db` | `WATERWATCH_DB` | `waterwatch.db` |
| `--ingest-token` | `WATERWATCH_INGEST_TOKEN` | none (required) |
| `--bathy-sources` | `WATERWATCH_BATHY_SOURCES` | `ncei,gebco` (`off` = no outbound requests) |
| `--bathy-margin-m` | `WATERWATCH_BATHY_MARGIN_M` | `1000` |
| `--bathy-water-level` | `WATERWATCH_BATHY_WATER_LEVEL` | none (estimate from sensors, else sea level) |
| `--bathy-max-tiles` | `WATERWATCH_BATHY_MAX_TILES` | `2000` |

Stop it with Ctrl+C or a termination signal; in-flight requests finish and the database closes cleanly.
Back up by copying the `.db` file (and any `-wal` file beside it) while the server is stopped. Back up
before upgrading too: once a newer version has updated the database, older versions refuse to open it.

## Bathymetry (water depth around sensors)

When the server has internet access, it downloads bed elevations for the area within
`--bathy-margin-m` of each sensor. It does this in the background, without slowing down ingest. The
data goes into the database in tiles of roughly 1 km square, so it is still available after a restart
with no internet connection. The cross-section and the map's **Bathymetry** layer use it.

- **Sources:** the server tries the sources in `--bathy-sources` in order.
  - `ncei` is NOAA NCEI's DEM Global Mosaic. It has fine coastal elevation models where they exist,
    and ETOPO 2022 (about 460 m resolution) elsewhere.
  - `gebco` is the GEBCO 2020 grid, served by OpenTopoData's public API (about 460 m resolution).
  - Each view names the source, its resolution and attribution.
- **Depth:** the data is elevation, so the server converts it to depth below a water-surface level:
  1. `--bathy-water-level`, if set.
  2. Otherwise, a level estimated from sensors that report a bottom depth (`bottom_depth`).
  3. Otherwise, mean sea level.

  Coarse global data cannot resolve narrow rivers or small lakes. For inland water it often holds the
  water surface rather than the bed, so treat depths there as rough.
- **Privacy:** the downloads tell NOAA and the GEBCO service roughly where your sensors are. Use
  `--bathy-sources off` to make no outbound requests. Cached data is still served.
- **Refreshing:** to download cached areas again, run `curl -X POST -H "X-Ingest-Token: <secret>"
  http://<server>:8080/api/v1/bathymetry/refresh`. Progress is shown at `/api/v1/bathymetry/status`.

## Tailscale

Install Tailscale on the server and on viewing devices, then browse to `http://<server-tailnet-name>:8080/`.
Reads need no login (the tailnet is the access control). Only the ingest endpoint needs the secret.

Notehub's cloud cannot reach a tailnet-only address. Expose just `/api/v1/ingest` to the internet
(for example with Tailscale Funnel) or put a small relay in front, and keep the secret private. See
[docs/notehub-route.md](docs/notehub-route.md) for the route settings and payload format.

## Docs

- [docs/notehub-route.md](docs/notehub-route.md): sending data from Notehub
- [docs/api.md](docs/api.md): read API
- [docs/deploy-lightsail.md](docs/deploy-lightsail.md): cloud deployment (Lightsail + Caddy). To deploy an
  update, run `.\deploy\deploy.ps1` from PowerShell.

## Try it with demo data

```bash
WATERWATCH_INGEST_TOKEN=demo ./target/release/waterwatch --port 8080 &
node tools/seed.mjs --token demo        # 13 synthetic sensors, 7 days of readings
```

The demo sensors sit in Lake Celilo, the Columbia River pool above The Dalles Dam, Oregon: a row of 8
profiling buoys across the river plus 5 surface sensors. The readings are synthetic. Positions are in
`tools/demo-sites.json`; each was checked against the lake outline from OpenStreetMap (© OpenStreetMap
contributors, ODbL) to be in the water with shore clearance.

Open the page, choose **Draw a cross-section line**, click the two outer buoys of the row, then
**View cross-section**.

## Develop and test

```bash
cargo test            # server, database, ingest, API
npm run test:web      # client helper tests (Node 20+, no dependencies)
```

The web client is plain ES modules in `web/` with libraries vendored in `web/vendor/` (Leaflet 1.9.4,
three.js r160, uPlot 1.6.31), so there is no front-end build step. In debug builds the server reads `web/`
from disk, so edits show up on refresh; release builds embed it.

Map background tiles come from OpenStreetMap and need internet. Without it the map shows a plain
background with the sensors.

## Other targets

Cross-compile with `cargo build --release --target <triple>`. The bundled SQLite needs a C compiler for the
target (for example `cargo zigbuild` or a cross toolchain for Raspberry Pi `aarch64-unknown-linux-gnu`).

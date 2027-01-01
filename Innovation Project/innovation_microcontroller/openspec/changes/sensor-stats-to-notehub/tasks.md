# Tasks

## 1. Repo scaffolding and secrets hygiene

- [x] 1.1 Create the `device/` and `tests/` directories. Copy the current `D:\code.py` (blink test) to `device/code.py` as a baseline. Verify that `device/code.py` matches `D:\code.py`.
- [x] 1.2 Add `.gitignore` excluding `settings.toml`, `device/settings.toml`, `device/lib/` and `__pycache__/`. Verify that `git check-ignore device/settings.toml` prints the path.
- [x] 1.3 Add `settings.toml.example` with placeholder values for `NOTEHUB_PRODUCT_UID`, `POLL_INTERVAL_S`, `SAMPLES_PER_BATCH`, `HUB_OUTBOUND_MIN`, `WIFI_SSID` and `WIFI_PASSWORD`, with a comment on each key. Verify that the file contains no real UID or password.

## 2. Common statistics and geo calculations (`sample-statistics`)

- [x] 2.1 Implement `device/stats.py` `summarize(values) -> (n, mean, std)` (two-pass, n−1, clamped at ≥ 0, raises `ValueError` when n < 2). Verify that `tests/test_stats.py` passes for the 2,4,4,4,5,5,7,9 case (std ≈ 2.138), constant values, the 1000.1/1000.2/1000.3 offset case and the single-value error. The tests pass plain float lists only, with no sensor objects, to show the module is sensor-independent.
- [x] 2.2 Implement `device/geo.py`: `to_local`, `to_degrees` (equirectangular about an origin) and `centroid(fixes)` (offset-from-first-fix method for lat/lon, direct means for elevation and depth). It holds no simulation constants. Verify that `tests/test_geo.py` passes for a meters→degrees→meters round trip within 0.01 m, a 0.001° latitude step ≈ 111 m, the two-fix centroid scenario, and 10 fixes within 50 m of (45.61, -121.19) with error under 3 m, also run on float32-rounded inputs via `struct`.

## 3. Sensor and position sources, batching, settings (`sensor-sampling`, `position-simulation`)

- [x] 3.1 Write `tests/sensor_contract.py`, a reusable check that any sensor source has string `sensor_type`, `make` and `model`, and that `read()` returns a finite float. Implement `device/sensor_sim.py` `SimSensor` (14.0 + uniform ±0.5, injectable `rng`) with the interface documented in its docstring. Verify that `tests/test_sensor_sim.py` passes: the contract check, 100 reads within 13.5–14.5 with at least two distinct, and stable identity.
- [x] 3.2 Implement `device/position_sim.py` `SimPosition.fix() -> (lat, lon, elev_m, depth_m)` (polyline and vertex water depths, ping-pong at 0.12 m/s, fixed-direction cross-channel offset with depth reduction, slow elevation, mid-column sensor depth clamped to `[0.3, water_depth − 0.3]`, bounded noise, injectable `rng` and `clock`). Expose `true_state(t)` for tests, returning the noise-free position, elevation, water depth and sensor depth. Verify that `tests/test_position_sim.py` passes for a 24 h run covering: inside the bounding box, ≤ 15 m true displacement per 60 s, noise ≤ 3 m horizontal and vertical, noise-free elevation in 110–115 m, water depth in 0.6–4 m, sensor depth in `[0.3, water_depth − 0.3]`, and noise-free sensor depth steps ≤ 0.05 m/s.
- [x] 3.3 Implement `device/batching.py` `Batcher` (`(value, lat, lon, elev_m, depth_m)` tuples, completed list at `size`, then reset, size clamped to ≥ 2). Verify that `tests/test_batching.py` passes for completion at 10, size 1 → 2, samples carrying all five fields from one poll, and no sample shared between batches.
- [x] 3.4 Check the simulation's geography against real data (relocated to the Klamath River at Orleans, CA, on 2026-11-26). (a) Take the centerline from OpenStreetMap and confirm against the bathymetry that the track stays in the wetted channel. (b) Derive each vertex's water depth and water-surface elevation from the USGS 2018 Klamath topobathymetric DEM and the 3DEP hydro-flattened surface, cross-checked with gage 11523000. Verify by recording the sources and the date checked in a comment in `position_sim.py`, then re-running `tests/test_position_sim.py`.
- [x] 3.5 Implement `device/config.py` `load(getenv)`: the defaults from design.md, `POLL_INTERVAL_S` accepting int, float or str with a minimum of 0.1, invalid values falling back to the default, and a missing `NOTEHUB_PRODUCT_UID` reported. Verify that `tests/test_config.py` passes for the defaults, overrides (including `0.5` and `"5"`), `0.01` → 0.1, invalid values and a missing UID.

## 4. Notecard reporting and main loop (`notehub-reporting`)

- [x] 4.1 Implement `device/reporter.py` `Reporter(card, cfg)`. `setup()` sends `card.transport` (wifi), `card.wifi` (a query, then a set only if the SSID differs), `hub.set` and `hub.status`, printing the responses. `send(sensor, stats, centroid)` sends `note.add` to `sensor_stats.qo` with the identity taken from the sensor object, `n`, `mean`, `std`, `lat`, `lon`, `elev_m`, `depth_m` and `batch`, using the rounding from design.md. Errors are logged and swallowed. Verify that `tests/test_reporter.py` passes with a fake card and a stub sensor that has a different identity. It checks request order and contents, an exact body for the "Summary sent" scenario, the stub's identity appearing in the body, no `card.wifi` set when the SSID matches or is absent, the incrementing `batch` counter, and no exception on an `{"err":…}` response or a raised exception.
- [x] 4.2 Write `device/code.py`: load the config, stop with a clear console error if the UID is missing, construct `SimSensor` and `SimPosition` (the only place that names the concrete classes), open `notecard.OpenI2C(board.I2C(), 0, 0)`, run `Reporter.setup()`, then the main loop with the `t0`/sleep-remaining timing from design.md. Verify that `python -m py_compile device/code.py` succeeds on the host.
- [x] 4.3 Run the full host test suite with `python -m unittest discover -s tests -v`. Verify that all tests pass.

## 5. Deploy and verify on hardware

- [x] 5.1 Download the `notecard/` package from the blues/note-python GitHub repo into `D:\lib\notecard\` and record the version used in `device/README.md`. Verify on the COM5 REPL that `import notecard` succeeds.
- [x] 5.2 Create `D:\settings.toml` from the example with the real product UID (WiFi credentials optional, or provision WiFi on the Notecard directly). Copy the `device/*.py` modules to `D:\`, with `code.py` last. Verify on the COM5 console that setup responses show the WiFi transport and the product UID with no tracebacks, and that batch summaries print a mean near 14, a nonzero std, a centroid near (45.61, -121.19) and a depth of about 4–9 m. Also check on the REPL that `geo.centroid()` on 10 fixes near (45.61, -121.19) is within 3 m on the device's floats.
- [x] 5.3 Verify polling configuration on hardware: set `POLL_INTERVAL_S = 2`, and confirm from console timestamps that polls are about 2 s apart and that a 10-sample batch completes about every 20 s.
- [ ] 5.4 Verify end to end in Notehub: `sensor_stats.qo` events arrive with all the body fields and an increasing `batch`, and plotting successive `lat`/`lon` shows a slow track on the Klamath River upstream of Orleans.
- [ ] 5.5 Verify the failure path: boot with the Notecard unseated (power off first), and confirm that errors are logged while polling and batching continue.
- [x] 5.6 Update `CLAUDE.md` with the `device/` → `D:\` deploy steps, the host test command, the sensor-source interface and how to swap in an ADC sensor, the WiFi-only `card.transport` setting (and how to revert it for LTE), and where secrets live. Verify that the documented commands run as written.

## Workflow follow-up

- Commit the change once hardware verification passes. It will be the repo's first commit.
- Archive the change with `/opsx:archive` after review.

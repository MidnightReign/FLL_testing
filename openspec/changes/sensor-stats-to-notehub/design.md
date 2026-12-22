# Design

## Context

- The CIRCUITPY drive (`D:\`) holds only a blink-test `code.py`. `lib/` and `settings.toml` are empty, and the repo has no source code yet.
- The Swan R5 runs CircuitPython 10.3.2. Floats have 8 exponent bits and 22 mantissa bits, there is no threading, and RAM is modest. Writing to `D:\` auto-reloads `code.py`.
- The Notecard sits in the Notecarrier F and is reached over the Feather I2C bus (`board.I2C()`, address `0x17`). It is a WiFi+LTE model, but only WiFi will be used.
- The simulated sensor is a placeholder. It will be replaced by a single ADC input (`analogio.AnalogIn`). The statistics and geo calculations are meant to be common code that outlives the simulation.
- See [proposal.md](proposal.md) for the motivation and [specs/](specs/) for the requirements.

## Goals / Non-Goals

**Goals:**
- Split the pure logic (statistics, geo, batching, settings parsing, simulations) from hardware I/O, so it can be unit-tested on the PC under CPython.
- Make swapping the simulated sensor for an ADC sensor a change to one module plus one line in `code.py`.
- Keep the repo as the source of truth, with a device tree that mirrors `D:\` and can be copied over as-is.

**Non-Goals:**
- Implementing the ADC sensor, choosing its pin, or defining its scaling or calibration. Only the interface it must satisfy is defined here.
- Low-power operation, such as sleeping between polls or ATTN-pin wakeups.
- Buffering summaries on the Swan when the Notecard rejects a request. The Notecard's own queue already handles offline periods.
- Inbound commands from Notehub (`.qi` Notefiles), remote configuration, or dashboards.
- Using LTE.

## Decisions

### Repo layout: common modules vs. replaceable sources
```
device/
  code.py              # wiring + main loop only
  # --- common (kept when the hardware changes) ---
  stats.py             # summarize(values) -> n, mean, std
  geo.py               # meters<->degrees helpers, centroid(fixes)
  batching.py          # Batcher
  config.py            # settings with defaults/validation
  reporter.py          # Notecard setup + note.add
  # --- replaceable sources ---
  sensor_sim.py        # SimSensor (future: sensor_adc.py)
  position_sim.py      # SimPosition: river track, elevation, depth
  lib/                 # third-party only (notecard/ from note-python); not committed
settings.toml.example  # placeholder keys, committed
tests/                 # unittest, CPython on PC
```
The app modules live at the device root, next to `code.py`, so `lib/` holds only third-party code. CircuitPython puts the root on `sys.path`.
*Alternative:* one large `code.py`. It is simpler to copy, but it can't be tested on the host.

### Sensor-source interface: duck typing, not a base class
A sensor source is any object with the string attributes `sensor_type`, `make` and `model`, and a method `read() -> float` that returns the reading in engineering units. `code.py` constructs one, and only `code.py` knows which class it is. `reporter.py` reads the identity attributes, and nothing else touches the sensor. CircuitPython has no `abc` module, and a base class would add nothing, so the contract is written in a docstring in `sensor_sim.py` and checked by a shared test helper (`tests/sensor_contract.py`) that any future sensor's tests can reuse.

The future `sensor_adc.py` would wrap `analogio.AnalogIn(board.A0)`, for example, and convert `.value` (0–65535) to engineering units with a scale and offset in `read()`. Polling, batching, statistics and reporting stay the same.

### Simulated sensor: nominal value plus uniform noise
`SimSensor(rng=random)` has `sensor_type="water_temperature"`, `make="Simulated"` and `model="SIM-WT-100"`. `read()` returns `14.0 + rng.uniform(-0.5, 0.5)`. It has no time dependence and no hardware, just enough variation for a nonzero std. `rng` is injectable for tests. The noise uses `uniform` because CircuitPython's `random` doesn't guarantee `gauss`.
*Alternative:* the earlier sine-drift-plus-noise model. It was dropped as more simulation than a placeholder needs.

### Simulated position: ping-pong along a river centerline in local meters
`SimPosition(rng=random, clock=time.monotonic).fix()` returns `(lat, lon, elev_m, depth_m)`. Depth lives here rather than in the sensor because it describes where the sensor is deployed, not what it measures. That way an ADC sensor never needs to report depth.
- **Track:** `position_sim.py` holds `VERTICES`, 33 points along the Klamath River centerline from the Orleans Hwy 96 bridge (41.3023 N, 123.5342 W, next to USGS gage 11523000) about 2.5 km upstream to 41.3190 N, 123.5249 W. The points are the OpenStreetMap river centerline (way 88158199) unchanged; overlaid on the 2018 USGS bathymetry it follows the deep thread of the channel. Distance along the line moves back and forth between the ends at 0.12 m/s (an out-and-back takes about 11.5 h). A cross-channel offset of `8 m·sin(2π·t/1200)` is added along one fixed direction, perpendicular to the overall river axis, which avoids jumps at the polyline's corners. The low-flow channel is about 40–70 m wide. The worst-case true speed is 0.12 + 0.042 ≈ 0.16 m/s, under the 0.25 m/s limit. The track runs upstream from Orleans because the DEM tile just downstream of the bridge is missing.
- **Water surface and elevation:** each vertex carries the water-surface elevation (NAVD88) from the USGS 3DEP hydro-flattened DEM, 109.35 m at Orleans rising in riffle steps to 113.38 m upstream, interpolated linearly along the track. That matches the gage: datum 357.43 ft NAVD88 plus about 2.1 ft stage at about 1900 cfs gives 109.6 m. Elevation is `surface + 1 m antenna + 0.2*sin(2π·t/21600)` m (slow stage change), plus `uniform(±2.0)` m of noise, about 110.2–114.6 m noise-free.
- **Water depth (bathymetry):** each vertex carries a depth equal to the water surface minus the lowest bed cell within 10 m in the USGS 2018 Klamath topobathymetric lidar/sonar 1 m DEM (project CA_Klamath_Bathymetry_2018). Riffle-crest values below 1.0 m are floored at 1.0 m. Where lidar voids (deep or white water) leave no bed data, the depth is interpolated between measured neighbors. Vertex depths are 1.0–3.3 m. The same stage term is added, and a smooth cross-channel reduction of `15 %·(offset/8 m)²` makes the water shallower toward the edges of the wander, so the modeled depth stays within about 0.65–3.5 m, inside the spec's 0.6–4 m. These are late-summer, low-flow depths. The noise-free track was checked against the DEM: it stays in the wetted channel except where it brushes individual in-channel boulders.
- **Sensor depth:** `0.5 × water_depth` (mid-column, about 0.3–1.75 m) plus `uniform(±0.05)` m, clamped to `[0.3, water_depth − 0.3]`. The noise-free rate of change from the wander, the stage and the along-track depth gradient (at most about 1 m over 50 m) is well under 0.05 m/s.
- Mid-column is an assumption about how the sensor is suspended. The fraction is a constant in `position_sim.py` and can change if the real deployment is near the bed or at a fixed cable length.
- **Horizontal noise:** `uniform(±1.5)` m east and north.
- **Precision:** geometry is computed in local east/north meters about a fixed origin, using the `geo.py` helpers, and converted to degrees only at output.

*Alternative:* a random walk inside a bounding box. It can wander onto land and has no guaranteed speed bound.

### Common geo calculations in `geo.py`
- `to_local(lat, lon, origin)` and `to_degrees(east_m, north_m, origin)` use an equirectangular approximation (`m_per_deg_lat ≈ 111_132`, `m_per_deg_lon ≈ 111_320·cos(lat0)`). It is accurate to centimeters over the few-kilometer spans involved.
- `centroid(fixes)` takes `(lat, lon, elev_m, depth_m)` tuples. It uses the first fix as the reference, averages `(lat - lat_ref)` and `(lon - lon_ref)`, adds the reference back, and averages elevation and depth directly. Summing ten raw longitudes near −121 in CircuitPython floats lands near −1212, where the resolution is about 3e-4°, or more than 20 m. Averaging offsets avoids that. The remaining error is the about 2 m quantization of the output degrees, within the spec's 3 m.
- `geo.py` has no knowledge of the simulation, so a real GNSS source could reuse it later. The polyline and bounding-box constants used by `position_sim.py` live in `position_sim.py`, not in `geo.py`.

### Common statistics in `stats.py`: two-pass mean, then squared deviations
`summarize(values)` takes a list of floats and returns `(n, mean, std)`: the mean first, then `sqrt(sum((x-mean)^2)/(n-1))`, clamped at ≥ 0. It raises `ValueError` for n < 2. The two-pass form avoids the cancellation error of the one-pass formula in single precision. Batches are small, so holding the list costs very little.
*Alternative:* Welford's online algorithm. Its O(1) memory doesn't matter at these batch sizes.

### Batching
A sample is a tuple `(value, lat, lon, elev_m, depth_m)` from one poll. Tuples keep RAM low compared with dicts. `Batcher(size).add(sample)` returns the completed list at `size`, and `None` otherwise, then starts fresh. `size` is clamped to at least 2. `code.py` splits a batch into `[s[0] for s in batch]` for `stats` and `[s[1:] for s in batch]` for `geo.centroid`.

### Settings: `config.load(getenv=os.getenv)`
The settings are `NOTEHUB_PRODUCT_UID` (required), `POLL_INTERVAL_S` (default 1, minimum 0.1, may be fractional), `SAMPLES_PER_BATCH` (default 10, minimum 2), `HUB_OUTBOUND_MIN` (default 5), `WIFI_SSID` and `WIFI_PASSWORD`. Invalid values fall back to their defaults and print a warning. `getenv` is injected for tests. CircuitPython's `os.getenv` returns ints or floats for unquoted TOML numbers, so the parser accepts int, float and str values.

### Secrets handling
- The real `settings.toml` exists only on `D:\`. `.gitignore` lists `settings.toml` and `device/settings.toml`. The committed `settings.toml.example` holds placeholders only.
- WiFi credentials are meant to live on the Notecard, which keeps them across power cycles. Set them once with `{"req":"card.wifi","ssid":"…","password":"…"}` from the Blues in-browser terminal (dev.blues.io) or the Notecard CLI, over the Notecarrier F's USB port. The `WIFI_*` settings are an optional convenience.
- `settings.toml` is plain text, readable by anyone with USB access to the board. That is acceptable here, and the `WIFI_*` keys can be deleted after the first successful boot.

### Notecard access: note-python over I2C, wrapped by `reporter.py`
`code.py` opens the card with `notecard.OpenI2C(board.I2C(), 0, 0)` and passes the card object to `Reporter`. `Reporter` only calls `card.Transaction(dict)`, so tests can use a fake card. Startup sends these requests in order:
1. `{"req":"card.transport","method":"wifi"}`: WiFi only.
2. `{"req":"card.wifi"}`: reads the current SSID. If `WIFI_SSID` is set and differs, send `{"req":"card.wifi","ssid":…,"password":…}`.
3. `{"req":"hub.set","product":<uid>,"mode":"periodic","outbound":<HUB_OUTBOUND_MIN>}`.
4. `{"req":"hub.status"}`: the response is printed for diagnosis.

`send(sensor, stats, centroid)` sends `{"req":"note.add","file":"sensor_stats.qo","body":{…}}`. The body holds `sensor_type`, `make`, `model` (read from the sensor object), `n`, `mean`, `std`, `lat`, `lon`, `elev_m`, `depth_m` and `batch`. `mean`, `std`, `elev_m` and `depth_m` are rounded to 2 decimals. `lat`/`lon` are left unrounded, because rounding a float can't improve its resolution. A response containing `"err"`, or any exception, is printed and swallowed.
*Alternative:* `mode:"continuous"`. Periodic with a tunable `HUB_OUTBOUND_MIN` is simpler to reason about.

### Main loop timing
Each iteration records `t0 = time.monotonic()`, polls `sensor.read()` and `position.fix()` into one sample, and adds it to the batch. When a batch completes, it calls `stats.summarize`, then `geo.centroid`, then `reporter.send`. It then sleeps `max(0, POLL_INTERVAL_S - (time.monotonic() - t0))`, so Notecard I/O doesn't stretch the polling period. If an iteration overruns the interval, the next poll starts immediately and no catch-up burst follows.

## Risks / Trade-offs

- **[The ADC sensor may need things the interface lacks, such as calibration, units or an error state]** → The interface is deliberately minimal. Extending it is a later change, scoped to the sensor module and the Note body.
- **[`card.transport` persists on the Notecard]** → Enabling LTE later needs an explicit transport change (for example `"method":"-"`). Document this in CLAUDE.md.
- **[`hub.set` and `card.transport` are resent on every boot]** → Both are idempotent. WiFi credentials are only resent when the SSID differs, because applying them forces a reconnect.
- **[22-bit-mantissa floats on the device]** → Host tests run in double precision. The precision-sensitive tests also run on float32-rounded inputs, and task 5.2 includes on-device REPL checks.
- **[Lat/lon resolution in the Note is about 2 m]** → The user accepted this. Integer `lat_e6`/`lon_e6` fields can be added later if needed.
- **[River polyline coordinates are approximate]** → Task 3.4 checks them against OpenStreetMap. The bounding-box test can't detect a riverbank crossing inside the box.
- **[A very small `POLL_INTERVAL_S` with Notecard I/O]** → A `note.add` over I2C takes tens of milliseconds, so near 0.1 s some polls slip. The loop never bursts to catch up, and the drift is acceptable for summary statistics.
- **[note-python is not managed by `circup`]** → Copy the `notecard/` package from the blues/note-python GitHub repo into `D:\lib\` by hand, and record the version used.
- **[Writing several files to `D:\` triggers repeated reloads]** → Copy `lib/` and the modules first and `code.py` last.
- **[The Notecard is unclaimed, or WiFi is unreachable]** → Notes queue on the Notecard, and the startup `hub.status` and `card.wifi` output helps diagnose the problem.

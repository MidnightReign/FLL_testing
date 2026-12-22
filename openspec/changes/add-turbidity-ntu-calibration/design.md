# Design

## Context

See proposal.md (Why). Current state, as observed in the code:

- `device/sensor_sim.py` holds both `SimSensor` and a draft `TurbiditySensor`. The draft creates `analogio.AnalogIn(board.A2)` as a class attribute when the module is imported. Its `_to_volts` is missing `self`, and `read()` returns an `int`. Because the module imports `board` and `analogio` at the top, `tests/test_sensor_sim.py` can no longer import it on the PC.
- `device/code.py` calls `sensor.read()` twice per poll: once for the sample and once for the `print`. The printed value is therefore not the sampled value.
- A sample is `(value, lat, lon, elev_m, depth_m)` (`batching.py`). `stats.summarize` works on a plain list of floats. `Reporter.send(sensor, stats, centroid)` builds the Note body.
- CircuitPython constraints: single-precision floats, a `json` module, and `AnalogIn.reference_voltage`. Every write to `D:` restarts `code.py`.

## Goals / Non-Goals

**Goals:**
- Keep the calibration table logic pure and test it on the PC.
- Keep `stats`, `geo` and `batching` unchanged and sensor-independent.
- Add calibration as an optional sensor extension, so the Note path for uncalibrated sensors stays byte-for-byte the same.

**Non-Goals:**
- Temperature compensation or multi-variable calibration.
- Changing calibration at runtime without a restart. Editing the file on `D:` restarts the board anyway.
- Sending the calibration table, or a hash of it, to Notehub. `ntu_cal` only distinguishes `file` from `default`.
- Averaging several ADC reads per poll (oversampling).

## Decisions

**1. Split pure logic (`turbidity.py`) from hardware (`sensor_turbidity.py`).**
`turbidity.py` provides `parse_table(text) -> points` (raises `ValueError` with a readable message), `load_table(path) -> (points, source)` (file → `"file"`; any error → logged, `DEFAULT_POINTS`, `"default"`), and `volts_to_ntu(points, v)`. It has no hardware imports, so `tests/test_turbidity.py` covers every spec scenario. `sensor_turbidity.py` wraps `AnalogIn(board.A2)`, created in `__init__` rather than at import time, and is verified only on the device. This follows the `sensor_adc.py` pattern described in `CLAUDE.md`.
*Alternative:* a single module guarded by `try: import board`. Rejected because it hides hardware failures and complicates the tests.

**2. Optional calibration interface, using duck typing like the rest of the sensor contract.**
A calibrated sensor adds `calibrated_field: str` (`"ntu"`), `calibration_source: str` (`"file"` / `"default"`) and `calibrate(raw: float) -> float`. In `code.py`:
```python
reading = sensor.read()                 # once per poll
...
cal = None
if hasattr(sensor, "calibrate"):
    cal = stats.summarize([sensor.calibrate(s[0]) for s in batch])
reporter.send(sensor, summary, center, cal)
```
`Reporter.send(..., cal=None)` adds `<field>_mean`, `<field>_std` (rounded to 2 dp) and `<field>_cal` only when `cal` is given. The calibrated statistics use `stats.summarize` on the converted samples, so the existing two-pass numerics apply.
*Alternatives:* making `read()` return NTU. The user chose to keep raw `mean`/`std`. Converting only the raw mean was also rejected: the table is nonlinear, so f(mean) ≠ mean(f).

**3. The table file is `D:\turbidity_cal.json`, in the form `{"points": [[volts, ntu], ...]}`.**
JSON parses natively in CircuitPython and is easy to edit by hand. The object wrapper leaves room for later keys such as `"note"` or `"date"`, which `parse_table` ignores. Points are stored in volts, not ADC counts, so a table survives a change of reference voltage or ADC resolution. The file is read once at startup.
*Alternatives:* `settings.toml` (awkward for a table) and a Python constant (needs a code redeploy). The user chose a file on the drive.

**4. Interpolation: sort by voltage, scan linearly, clamp at both ends.**
Tables are small, fewer than about 20 points, so a linear scan is cheaper on RAM than `bisect`, which CircuitPython may not have. Points are sorted once at load time. Validation rejects duplicate voltages, which would otherwise cause a divide by zero, as well as non-finite values and negative NTU. Because NTU at the points is at least 0 and the result is clamped, every output is non-negative.

**5. Default table.**
`DEFAULT_POINTS` in `turbidity.py` is a short monotonic-decreasing curve for the Seeed sensor over the Swan's 0 to 3.3 V ADC range. The same points are written to the repo template `device/turbidity_cal.json`, and a test checks that the two match. `ntu_cal: "default"` in the Note marks data from the uncalibrated table.

**6. Clean up `sensor_sim.py`.** Remove `TurbiditySensor` and the `board`/`analogio`/`time` imports. Fix `code.py` to read once per poll and print that value (`%.1f`, not `%d`).

## Risks / Trade-offs

- [The Seeed sensor's output may exceed 3.3 V on a 5 V supply, which would damage or saturate the STM32 ADC.] → A wiring check task: power the sensor at 3.3 V, or confirm a divider is in place, before deploying. Clamping hides saturation at the table end, so a saturated raw `mean` near 65535 is still visible in the Note.
- [The default table is not a real calibration.] → `ntu_cal: "default"` flags the data. The README documents how to calibrate against formazin/StablCal standards.
- [Single-precision interpolation error.] → Negligible relative to sensor accuracy at volt/NTU magnitudes. Tests use tolerances.
- [A bad JSON edit on `D:` silently degrades to the default table.] → The serial console logs the reason, and every Note carries `ntu_cal`.

## Migration Plan

1. Archive `sensor-stats-to-notehub` first, so `sensor-sampling` and `notehub-reporting` exist as main specs.
2. Deploy `turbidity.py`, `sensor_turbidity.py`, the updated `sensor_sim.py`/`reporter.py` and `turbidity_cal.json`, then `code.py` last.
3. Rollback: switch `code.py` back to `SimSensor()`. Notehub consumers ignore the absent `ntu_*` fields.

## Open Questions

- The exact default curve points for the 101020752 at 3.3 V. These only change data values, not the spec or the approach. Confirm them from the Seeed wiki or a bench measurement during implementation.

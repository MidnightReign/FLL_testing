# Proposal

## Why

The device now reads a real Seeed Studio turbidity sensor (model 101020752, on analog pin A2), but it reports only raw ADC counts, which mean nothing on their own. Turbidity is reported in NTU (Nephelometric Turbidity Units). The sensor's output is nonlinear and varies from unit to unit, so turning counts into NTU needs a calibration table that can be updated against known standards without changing code.

## What Changes

- Add a voltage-to-NTU **calibration table** stored as a JSON file on the CIRCUITPY drive (`turbidity_cal.json`), with a template committed to the repo. Conversion uses piecewise-linear interpolation and clamps readings outside the table's range to the end points.
- When the file is missing or invalid, fall back to a built-in default table, log the reason on the serial console and keep running.
- The Note body for a calibrated sensor gains **`ntu_mean`** and **`ntu_std`**, computed from each sample's NTU value, plus **`ntu_cal`** (`"file"` or `"default"`) that records which table produced them. The existing `mean`/`std` fields keep their current meaning: raw sensor readings (ADC counts for this sensor).
- Sensors without calibration (the simulated temperature sensor) send exactly the same Note as before.
- Move `TurbiditySensor` out of `sensor_sim.py` into its own hardware module. Today `sensor_sim.py` imports `board`/`analogio`, which breaks the host tests. Make `read()` return a float, as the sensor-source contract requires.
- Read the sensor once per poll in `code.py`. Today it is read twice, once for the sample and once more for the debug print.

## Capabilities

### New Capabilities
- `turbidity-calibration`: the calibration table file format, loading and validation, the default fallback, and the conversion of raw readings to NTU (interpolation and clamping).

### Modified Capabilities
<!-- No main specs exist yet: `sensor-stats-to-notehub` (which introduces
     `sensor-sampling` and `notehub-reporting`) is not archived. This change adds
     requirements to those capabilities and must be archived after it. -->
- `sensor-sampling`: adds an optional calibration extension to the sensor-source interface, and a turbidity sensor source on A2.
- `notehub-reporting`: adds the `ntu_mean`, `ntu_std` and `ntu_cal` Note fields for calibrated sensors.

## Impact

- **Code:** new `device/turbidity.py` (pure table logic, host-tested); new `device/sensor_turbidity.py` (hardware); `device/sensor_sim.py` (remove the turbidity class and the hardware imports); `device/reporter.py` (optional calibrated summary); `device/code.py` (wiring, one read per poll).
- **Device files:** new `turbidity_cal.json` on `D:\`, with a template at `device/turbidity_cal.json`. The deploy command in `CLAUDE.md` gains the new modules.
- **Data consumers:** Notehub events from the turbidity sensor gain three fields. No existing field is removed or renamed.
- **Tests:** new `tests/test_turbidity.py`; `tests/test_reporter.py` gains cases for calibrated summaries.
- **Ordering:** `sensor-stats-to-notehub` must be archived before this change.

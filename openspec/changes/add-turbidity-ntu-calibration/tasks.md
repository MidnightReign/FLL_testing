# Tasks

## 1. Calibration table logic (host-tested)

- [x] 1.1 Create `device/turbidity.py` with `parse_table(text)`. It validates the JSON object, requires `points` with at least 2 pairs, rejects non-finite values, negative NTU and duplicate voltages, and returns the points sorted by voltage. Verify with `tests/test_turbidity.py`, which covers the valid, unordered, too-few-points, duplicate-voltage, negative-NTU and non-JSON cases.
- [x] 1.2 Add `volts_to_ntu(points, v)`: piecewise-linear interpolation, with clamping below the first point and above the last. Verify with tests for the spec scenarios (2.5 V → 500, 2.0 V → 1000, 0.2 V → 3000, 3.3 V → 0) and with a rising-NTU table.
- [ ] 1.3 Add `DEFAULT_POINTS` for the Seeed 101020752 over 0 to 3.3 V, taken from the Seeed wiki curve or a bench check, and record the source in a comment. Add `load_table(path)`, which returns `(points, "file")` or logs the reason and returns `(DEFAULT_POINTS, "default")`. Verify with tests for a missing file, a malformed file and a valid temporary file.
- [x] 1.4 Create the template `device/turbidity_cal.json` from `DEFAULT_POINTS`. Verify with a test that `parse_table` on the template equals `DEFAULT_POINTS`.

## 2. Sensor sources

- [x] 2.1 Remove `TurbiditySensor` and the `board`/`analogio`/`time` imports from `device/sensor_sim.py`. Verify that `python -m unittest tests.test_sensor_sim -v` passes on the PC.
- [x] 2.2 Create `device/sensor_turbidity.py` with `TurbiditySensor(table_path="/turbidity_cal.json")`. It creates `AnalogIn(board.A2)` in `__init__`, sets identity `water_turbidity` / `Seeed Studio` / `101020752`, returns `float(adc.value)` from `read()`, converts counts to volts with `reference_voltage` in `calibrate(raw)` and then calls `volts_to_ntu`, and sets `calibrated_field = "ntu"` and `calibration_source` from `load_table`. Verify by importing it in the device REPL and checking that `read()` gives a float in 0 to 65535 and that `calibrate(read())` gives a finite value of at least 0.
- [x] 2.3 Extend `tests/sensor_contract.py` with an optional check: if a sensor has `calibrate`, then `calibrated_field` and `calibration_source` are non-empty strings and `calibrate(read())` is a finite float. Verify with a fake calibrated sensor in `tests/test_turbidity.py`.

## 3. Reporting

- [x] 3.1 Change `Reporter.send(sensor, stats, centroid, cal=None)` to add `<field>_mean`, `<field>_std` (rounded to 2 dp) and `<field>_cal` when `cal` is given. Verify with new `tests/test_reporter.py` cases: a turbidity body with NTU values 100/110/120 gives `ntu_mean` 110.0, `ntu_std` 10.0 and `ntu_cal` `"file"`, and the existing exact-body test still passes unchanged when `cal` is omitted.

## 4. Wiring and docs

- [x] 4.1 Update `device/code.py` to import `TurbiditySensor` from `sensor_turbidity`, read the sensor once per poll, print that value with `%.1f`, compute `cal` from per-sample `calibrate` when the sensor has it, and pass it to `reporter.send`. Verify on the device: the serial console shows one value per poll and batch lines that include NTU.
- [x] 4.2 Update the deploy line in `CLAUDE.md` (add `turbidity sensor_turbidity` and `cp turbidity_cal.json /d/`) and the host-tested module list (add `turbidity`). Document the calibration file format and a calibration procedure (measure the voltage in 0 NTU water and in known standards, then edit `points`) in `device/README.md`. Verify that the documented deploy command copies every module.
- [ ] 4.3 Before powering the sensor from the Swan, confirm that its output on A2 cannot exceed 3.3 V (3.3 V supply or a divider). Verify by measuring the sensor output with a multimeter in air or clear water, and record the result in `device/README.md`.

## 5. Integration check

- [ ] 5.1 Run `python -m unittest discover -s tests -v` and confirm that every test passes.
- [ ] 5.2 Deploy to `D:` (modules and `turbidity_cal.json` first, `code.py` last) and confirm in Notehub that a `sensor_stats.qo` event contains `ntu_mean`, `ntu_std`, `ntu_cal: "file"` and the raw `mean`/`std`. Then rename `turbidity_cal.json` on the device and confirm that the console logs the fallback and new events carry `ntu_cal: "default"`.

## Workflow follow-up

- Archive `sensor-stats-to-notehub` before archiving this change, so the `sensor-sampling` and `notehub-reporting` main specs exist.

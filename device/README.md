# Device code

Copy the contents of this directory to the CIRCUITPY drive (`D:\`), with `code.py` last.

## Third-party libraries (not committed)

`lib/` on the device holds the Blues `notecard` package from
[blues/note-python](https://github.com/blues/note-python), copied in by hand
(`circup` does not manage it):

- **note-python version:** v2.5.1 (released 2026-09-18), `notecard/*.py` copied to `D:\lib\notecard\`.

## Turbidity calibration (`turbidity_cal.json`)

`sensor_turbidity.py` converts the A2 voltage to NTU with the table in
`D:\turbidity_cal.json`, read once at startup:

```json
{"points": [[volts, ntu], [volts, ntu], ...]}
```

- At least 2 points, finite numbers, NTU >= 0, no voltage repeated. Order does not matter. Extra keys (such as `"note"`) are ignored.
- Between points the NTU is linearly interpolated. Below the lowest or above the highest voltage it is clamped to that end point's NTU.
- If the file is missing or invalid, the console prints why, a built-in default table is used, and Notes carry `ntu_cal: "default"`. Otherwise `ntu_cal: "file"`.
- The file in this repo holds the built-in default, which is **provisional, not a calibration**: a community curve for this sensor class rescaled to 3.3 V. No vendor curve was found.

Calibrating:

1. Deploy, open the serial console and note `current sensor value` (raw counts). Volts = raw × 3.3 / 65535.
2. Put the probe in particle-free water (0 NTU) and then in each known standard (for example formazin or StablCal at 100, 500, 1000, 3000 NTU). Let each settle and average about 10 readings.
3. Write the `[volts, ntu]` pairs into `D:\turbidity_cal.json` (saving it restarts the board) and copy it back to `device/` in the repo.

The output voltage falls as turbidity rises.

### Wiring and voltage check

The STM32 ADC input must stay within 0 to 3.3 V. Power the sensor from 3.3 V, or put a divider on its output if it is powered from 5 V. Measure the output with a multimeter in clear water before trusting the readings.

- **Measured:** _not yet recorded_. On 2026-11-26 the board read about 63,500 counts (about 3.2 V) on A2, which is near the top of the ADC range. Check the supply and output before relying on NTU values.

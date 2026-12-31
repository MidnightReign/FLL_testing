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

## Low-power operation

Defaults: a sample every 30 s, one summary Note per 10 samples (5 minutes), synced
as it is queued. The sensor is powered `SENSOR_SETTLE_MS` (500) before it is read.

| `FEATHER_EN` switch | Between samples | USB drive and console |
|---|---|---|
| `ON` | Swan stays powered, `time.sleep` | available |
| `N_ATTN` | Notecard cuts Swan power | gone while asleep |

Put the switch at `ON` to deploy or debug. On `ON` the console prints
`power: not cut, staying awake` each cycle. To stop ATTN switching entirely, send
`{"req":"card.attn","off":true}` to the Notecard.

- `WAKE_OVERHEAD_S` in `power.py` (2.0 s) is an estimate until measured on battery.
- The Notecard keeps at most 100 unsent Notes per file (about 8 hours at one per
  5 minutes). After that `note.add` fails and new summaries are lost until it syncs.
- While its WiFi network is unreachable the Notecard keeps trying to join, so
  measure power with the network available.

### Board checks (2026-12-22, CircuitPython 10.3.2, Notecard 11.4.1)

- `alarm`, `struct`, `binascii` import.
- `alarm` light sleep with a `TimeAlarm` **does not return** (1 s and 10 s tried, USB connected). `time.sleep` works.
- `card.attn` returned 400-byte and 1024-byte payloads unchanged, and deletes the payload once read.
- With `FEATHER_EN` at `ON`: polls 15.0 s apart, a batch of 20 (at the earlier 15 s setting), state restored after a restart.

### Not yet measured

- Average current, before and after (battery, meter in series, no USB).
  To run the old always-on firmware for the baseline, deploy `device/` from commit
  `e6cb953` and set `POLL_INTERVAL_S = 2`, `SAMPLES_PER_BATCH = 10`, `HUB_OUTBOUND_MIN = 1`.
- Turbidity sensor supply wiring, and whether it drops when the Feather is disabled.


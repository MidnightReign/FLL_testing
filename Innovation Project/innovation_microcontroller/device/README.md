# River water checker

A small computer that checks how cloudy river water is, blinks a light to show
whether it is good or bad, and sends the results to the internet.

## How it works

Over and over:

1. **Read** the sensor, and find out where we are.
2. **Rate** the water: GOOD, MARGINAL or BAD.
3. **Blink** the light. Worse water blinks faster.
4. **Send** a summary to the internet after every 10 measurements.

```
sensor  ->  Swan board  ->  Notecard  ->  WiFi  ->  Notehub
                |
              light
```

## The files

| File | Job |
|---|---|
| `code.py` | Settings, sensors and the main loop |
| `calculations.py` | All the math: ratings, averages and the calibration table |
| `gps.py` | Where are we? Pretend or real GPS |
| `cloud.py` | Talks to Notehub through the Notecard |
| `turbidity_cal.json` | Table that turns volts into NTU |

## Putting it on the board

1. Set the Notecarrier F `FEATHER_EN` switch to `ON`.
2. Copy `settings.toml.example` to the board as `settings.toml` and fill it in.
   This is needed only once. Never share it: it holds your WiFi password.
3. Copy the files above to the CIRCUITPY drive (`D:\`), with `code.py` last.
   The program restarts by itself.

`lib/notecard/` on the board is Blues
[note-python](https://github.com/blues/note-python) v2.5.1, copied in by hand.

To watch it run, open the serial console (115200 baud). Each measurement prints:

```
water_turbidity: raw 33528, 2975.6 ntu, BAD
Combined water rating is BAD
```

## Settings

These go in `settings.toml` on the board.

| Setting | What it does | If left out |
|---|---|---|
| `NOTEHUB_PRODUCT_UID` | Which Notehub project gets the data | required |
| `SENSOR_NAME` | A friendly name for this box, shown on the website | its Notecard ID |
| `WIFI_SSID`, `WIFI_PASSWORD` | Your WiFi | the Notecard uses the one it saved |
| `POLL_INTERVAL_S` | Seconds between measurements | 30 |
| `SAMPLES_PER_BATCH` | Measurements in each summary (at least 2) | 10 |
| `HUB_OUTBOUND_MIN` | Minutes between syncs to Notehub | 5 |
| `SIMULATED_GPS` | `1` pretend GPS, `0` real GPS | 1 |
| `SENSOR_DEPTH_M` | How deep the sensor hangs, in meters | see [Sensor depth](#sensor-depth) |
| `TURBIDITY_GOOD` | NTU range rated GOOD | `"0,10"` |
| `TURBIDITY_MARGINAL` | NTU range rated MARGINAL | `"0,50"` |

## Water rating

Each sensor has a GOOD range and a MARGINAL range, written `"lowest,highest"`.
A reading outside both is BAD. The water gets one rating: **the worst of all the
sensors**.

| Rating | Light |
|---|---|
| GOOD | slow blink (1 second on, 1 second off) |
| MARGINAL | medium blink (0.4 seconds) |
| BAD | fast blink (0.05 seconds) |

The default ranges are examples, not a water standard. Choose your own and write
down where they came from.

## What gets sent

Each sensor sends one message to `sensor_stats.qo` for every summary. With the
default settings that is every 5 minutes.

| Field | Meaning |
|---|---|
| `sensor_type`, `make`, `model` | Which sensor |
| `batch`, `n` | Summary number since restart, and how many measurements |
| `mean`, `std` | Average and spread of the raw readings |
| `ntu_mean`, `ntu_std`, `ntu_cal` | The same in NTU |
| `lat`, `lon`, `elev_m`, `depth_m` | Average position and depth |
| `ntu_good`, `ntu_marginal` | The rating ranges, as `[lowest, highest]` (just `good`, `marginal` for a sensor with no unit) |
| `voltage` | Supply voltage the Notecard sees |

The GOOD / MARGINAL / BAD rating itself is not sent. The website works it out
from the average and these ranges. The name is sent separately, as the
Notecard's serial number, and the Notecard remembers it until it is changed.

## Out of range

The Notecard saves messages it cannot send, and sends them when it can connect
again. It holds up to 100 messages. When the list is full, the oldest message is
dropped, so the newest are kept.

One message is one summary from one sensor. With one sensor and the default
settings, 100 messages cover about 8 hours. To cover longer, raise
`SAMPLES_PER_BATCH` so that each message covers more time.

## Pretend or real GPS

Set `SIMULATED_GPS` in `settings.toml`.

| Value | Position comes from | Fields sent |
|---|---|---|
| `1` (default) | a pretend float down the Klamath River | `lat`, `lon`, `elev_m`, `depth_m` |
| `0` | the Notecard's GPS | `lat`, `lon` |

The real GPS needs a GPS antenna on the Notecard and a view of the sky. It starts
only after the Notecard has synced with Notehub once, and the first fix can take
a few minutes. Until then, messages have no position.

## Sensor depth

Set `SENSOR_DEPTH_M` in `settings.toml` to how far below the surface the sensor
hangs, in meters (for example `0.5`). Messages send it as `depth_m`, with either
GPS. It is one value for all sensors. If it is left out, the pretend GPS uses
half the river depth and the real GPS sends no `depth_m`.

## Calibrating the sensor

The table in this repo is a **guess, not a calibration**, even though messages
say `ntu_cal: "file"`.

1. Open the serial console and read the `raw` numbers. Volts = raw × 3.3 / 65535.
2. Put the probe in clean water (0 NTU), then in known standards
   (for example 100, 500, 1000 and 3000 NTU). Average about 10 readings of each.
3. Write the `[volts, ntu]` pairs into `turbidity_cal.json` (at least 2 pairs,
   no voltage twice).

## Adding a sensor

For example, a light sensor wired to pin A1. In `code.py`, above `SENSORS`:

```python
light_pin = analogio.AnalogIn(board.A1)


def read_light():
    return float(light_pin.value)


light_level = {
    "kind": "light_level",
    "make": "your sensor's maker",
    "model": "your sensor's model",
    "read": read_light,
    "good": setting_range("LIGHT_GOOD", "20000,65535"),
    "marginal": setting_range("LIGHT_MARGINAL", "10000,65535"),
    "readings": [],
}

SENSORS = [turbidity, light_level]
```

The new sensor is measured and summarized like the others. To convert its number
to another unit, also give it `"convert"` (a function) and `"unit"` (a short
name). Messages then label the conversion `<unit>_cal: "file"`.

## Wiring

Pin A2 must stay between 0 and 3.3 V, so power the sensor from 3.3 V. The supply
wiring has not been checked. The board has read about 33,900 (1.7 V) and, on
2026-11-26, about 63,500 (3.2 V). Check the wiring before trusting the readings.

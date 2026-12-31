"""Entry point: wiring and main loop only. Logic lives in the other modules.

Sensor source and position source are chosen here and nowhere else.

One cycle: poll, add to the batch, report a full batch, then have the Notecard
cut power until the next poll (power.py). With FEATHER_EN at N_ATTN the program
starts again from the top; otherwise it sleeps here and loops.
"""
import time

STARTED = time.monotonic()

import os

import board
import notecard

import batching
import math
import digitalio
import config
import geo
import power
import stats
from position_sim import SimPosition
from reporter import Reporter
from sensor_sim import SimSensor  # noqa: F401  (swap back in below if needed)
from sensor_turbidity import TurbiditySensor

cfg = config.load(os.getenv)

if not cfg["product_uid"]:
    # Clear console error; no summaries are sent without a Notehub project.
    raise RuntimeError("settings.toml: NOTEHUB_PRODUCT_UID is missing; copy settings.toml.example to the CIRCUITPY drive and set it")

POWER_CUT_WAIT_S = 2  # if still running after this, power is not being cut

#sensor = SimSensor()
sensor = TurbiditySensor()
led = digitalio.DigitalInOut(board.LED)
led.direction = digitalio.Direction.OUTPUT

card = notecard.OpenI2C(board.I2C(), 0, 0)
state = power.restore(card)
settings_hash = power.fingerprint(cfg)

reporter = Reporter(card, cfg, state["batch"] if state else 0)
batcher = batching.Batcher(cfg["samples_per_batch"], state["samples"] if state else None)
elapsed_ms = state["elapsed_ms"] if state else 0  # running time at this poll

configured = state is not None and state["fingerprint"] == settings_hash
if not configured:
    configured = reporter.setup()

interval = cfg["poll_interval_s"]
settle_s = cfg["sensor_settle_ms"] / 1000

wait = settle_s - (time.monotonic() - STARTED)
if wait > 0:
    time.sleep(wait)

t_poll = time.monotonic()
position = SimPosition(clock=lambda: elapsed_ms / 1000 + (time.monotonic() - t_poll))

def norm_turbidity(raw_reading):
    return raw_reading / 65535.0

def LED_duration_seconds(LR_RULES):
    return LR_RULES + 0.05


while True:
    lat, lon, elev_m, depth_m = position.fix()

    reading = sensor.read()  # exactly once per poll


    num_cycles = math.ceil(5.0 / LED_duration_seconds(norm_turbidity(reading))) #LEDs cycle for about 10 seconds

    for i in range(num_cycles):
        led.value = True
        time.sleep(LED_duration_seconds(norm_turbidity(reading)))
        led.value = False
        time.sleep(LED_duration_seconds(norm_turbidity(reading)))

    batch = batcher.add((reading, lat, lon, elev_m, depth_m))
    print("current raw sensor value: %.1f; NTU value: %.1f" % (reading, sensor.calibrate(reading)))
    if batch is not None:
        summary = stats.summarize([s[0] for s in batch])
        center = geo.centroid([s[1:] for s in batch])
        print("batch: n=%d mean=%.2f std=%.2f lat=%.5f lon=%.5f elev=%.1f depth=%.1f" % (
            summary[0], summary[1], summary[2], center[0], center[1], center[2], center[3]))
        cal = None
        if hasattr(sensor, "calibrate"):
            # Convert each sample, then summarize: the table is nonlinear.
            cal = stats.summarize([sensor.calibrate(s[0]) for s in batch])
            print("  %s: mean=%.2f std=%.2f (%s table)" % (
                sensor.calibrated_field, cal[1], cal[2], sensor.calibration_source))
        reporter.send(sensor, summary, center, cal)

    since_poll = time.monotonic() - t_poll
    off_s = power.off_seconds(interval, since_poll, settle_s)
    if off_s:
        payload = power.pack(
            settings_hash if configured else 0, reporter.batch,
            power.next_elapsed_ms(elapsed_ms, since_poll, off_s, settle_s),
            batcher.pending())
        if power.request_off(card, off_s, payload):
            time.sleep(POWER_CUT_WAIT_S)  # nothing below runs if power is cut
            print("power: not cut, staying awake")

    # Still powered: sleep the rest of the interval, never bursting to catch up.
    # (alarm light sleep does not return on this board, so time.sleep.)
    remaining = interval - (time.monotonic() - t_poll)
    if remaining > 0:
        time.sleep(remaining)
    now = time.monotonic()
    elapsed_ms += int((now - t_poll) * 1000)
    t_poll = now

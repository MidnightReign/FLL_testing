"""Entry point: wiring and main loop only. Logic lives in the other modules.

Sensor source and position source are chosen here and nowhere else.
"""
import os
import time

import board
import notecard

import batching
import config
import geo
import stats
from position_sim import SimPosition
from reporter import Reporter
from sensor_sim import SimSensor  # noqa: F401  (swap back in below if needed)
from sensor_turbidity import TurbiditySensor

cfg = config.load(os.getenv)

if not cfg["product_uid"]:
    # Clear console error; no summaries are sent without a Notehub project.
    raise RuntimeError("settings.toml: NOTEHUB_PRODUCT_UID is missing; copy settings.toml.example to the CIRCUITPY drive and set it")

#sensor = SimSensor()
sensor = TurbiditySensor()

position = SimPosition()

card = notecard.OpenI2C(board.I2C(), 0, 0)
reporter = Reporter(card, cfg)
reporter.setup()

batcher = batching.Batcher(cfg["samples_per_batch"])
interval = cfg["poll_interval_s"]

while True:
    t0 = time.monotonic()

    lat, lon, elev_m, depth_m = position.fix()
    reading = sensor.read()  # exactly once per poll
    ntu = sensor.calibrate(reading)
    batch = batcher.add((reading, lat, lon, elev_m, depth_m))
    print("current raw sensor value: %.1f; NTU value: %.1f" % (reading, ntu))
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

    # Sleep the remainder of the interval; never burst to catch up after an overrun.
    remaining = interval - (time.monotonic() - t0)
    if remaining > 0:
        time.sleep(remaining)

"""Simulated sensor source.

Sensor-source interface (duck typed; any object providing this can replace SimSensor):
  sensor_type: str   constant, e.g. "water_temperature"
  make:        str   constant
  model:       str   constant
  read() -> float    one finite reading per call

Optional calibrated quantity (see sensor_turbidity.py):
  calibrated_field:   str   e.g. "ntu"; Notes gain <field>_mean/_std/_cal
  calibration_source: str   e.g. "file" or "default"
  calibrate(raw) -> float   one raw reading -> one finite calibrated value

Only code.py knows which concrete class is used. This module must not import
hardware-only modules, so it stays testable on the PC.
"""
import random

NOMINAL = 14.0
NOISE = 0.5


class SimSensor:
    sensor_type = "water_temperature"
    make = "Simulated"
    model = "Simulated"

    def __init__(self, rng=random):
        self._rng = rng

    def read(self):
        return NOMINAL + self._rng.uniform(-NOISE, NOISE)

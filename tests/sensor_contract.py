"""Reusable contract check for any sensor source (simulated, ADC, ...)."""
import math


def check_sensor_contract(testcase, sensor):
    for attr in ("sensor_type", "make", "model"):
        value = getattr(sensor, attr)
        testcase.assertIsInstance(value, str, attr)
        testcase.assertTrue(value, attr + " must be non-empty")
    reading = sensor.read()
    testcase.assertIsInstance(reading, float)
    testcase.assertTrue(math.isfinite(reading))
    if hasattr(sensor, "calibrate"):
        for attr in ("calibrated_field", "calibration_source"):
            value = getattr(sensor, attr)
            testcase.assertIsInstance(value, str, attr)
            testcase.assertTrue(value, attr + " must be non-empty")
        cal = sensor.calibrate(reading)
        testcase.assertIsInstance(cal, float)
        testcase.assertTrue(math.isfinite(cal))

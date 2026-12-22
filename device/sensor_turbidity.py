"""Seeed Studio 101020752 turbidity sensor on analog pin A2 (device only).

read() returns the raw ADC value (0-65535) as a float. calibrate(raw) converts
it to volts with the ADC reference voltage, then to NTU with the calibration
table loaded once from turbidity_cal.json (see turbidity.py).

Wiring: power the sensor at 3.3 V so its output can never exceed the
STM32 ADC's 3.3 V input range.
"""
import analogio
import board

import turbidity


class TurbiditySensor:
    sensor_type = "water_turbidity"
    make = "Seeed Studio"
    model = "101020752"
    calibrated_field = "ntu"

    def __init__(self, table_path="/turbidity_cal.json", pin=board.A2):
        self._adc = analogio.AnalogIn(pin)
        self._points, self.calibration_source = turbidity.load_table(table_path)

    def read(self):
        return float(self._adc.value)

    def calibrate(self, raw):
        volts = raw * self._adc.reference_voltage / 65535
        return turbidity.volts_to_ntu(self._points, volts)

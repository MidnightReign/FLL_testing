import unittest

import _setup  # noqa: F401
import sensor_sim
from sensor_contract import check_sensor_contract


class SimSensorTests(unittest.TestCase):
    def test_contract(self):
        check_sensor_contract(self, sensor_sim.SimSensor())

    def test_readings_vary_within_bounds(self):
        s = sensor_sim.SimSensor()
        vals = [s.read() for _ in range(100)]
        self.assertTrue(all(13.5 <= v <= 14.5 for v in vals))
        self.assertGreaterEqual(len(set(vals)), 2)

    def test_identity_stable(self):
        s = sensor_sim.SimSensor()
        for _ in range(5):
            s.read()
            self.assertEqual((s.sensor_type, s.make, s.model),
                             ("water_temperature", "Simulated", "SIM-WT-100"))


if __name__ == "__main__":
    unittest.main()

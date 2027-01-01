import os
import unittest

from _setup import DEVICE, main_code as code

class TurbidityTests(unittest.TestCase):
    def test_real_table_loads_in_order(self):
        table = code.load_table(os.path.join(DEVICE, "turbidity_cal.json"))
        self.assertGreaterEqual(len(table), 2)
        self.assertEqual(table, sorted(table))


class SettingTests(unittest.TestCase):
    def test_range_from_text(self):
        self.assertEqual(code.setting_range("NOT_SET", "6.5, 8.5"), (6.5, 8.5))


class DepthTests(unittest.TestCase):
    def tearDown(self):
        code.SENSOR_DEPTH_M = None

    def test_setting_replaces_pretend_depth(self):
        code.SENSOR_DEPTH_M = "0.5"
        self.assertEqual(code.find_place(None, 0)["depth_m"], 0.5)

    def test_no_setting_keeps_pretend_depth(self):
        self.assertEqual(code.find_place(None, 0)["depth_m"], 1.4)


if __name__ == "__main__":
    unittest.main()

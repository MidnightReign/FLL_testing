import io
import os
import tempfile
import unittest
from contextlib import redirect_stdout

import _setup  # noqa: F401
import turbidity
from sensor_contract import check_sensor_contract

TABLE = [(1.0, 3000.0), (2.0, 1000.0), (3.0, 0.0)]
TEMPLATE = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        "..", "device", "turbidity_cal.json")


class ParseTests(unittest.TestCase):
    def test_valid(self):
        self.assertEqual(
            turbidity.parse_table('{"points": [[1.0, 3000], [2.0, 1000], [3.0, 0]]}'),
            TABLE)

    def test_unordered_is_sorted(self):
        self.assertEqual(
            turbidity.parse_table('{"points": [[3.0, 0], [1.0, 3000], [2.0, 1000]]}'),
            TABLE)

    def test_extra_keys_ignored(self):
        pts = turbidity.parse_table('{"note": "x", "points": [[1, 5], [2, 0]]}')
        self.assertEqual(pts, [(1.0, 5.0), (2.0, 0.0)])

    def assertRejects(self, text, fragment):
        with self.assertRaises(ValueError) as cm:
            turbidity.parse_table(text)
        self.assertIn(fragment, str(cm.exception))

    def test_too_few_points(self):
        self.assertRejects('{"points": [[1.0, 5]]}', "at least 2 points")

    def test_duplicate_voltage(self):
        self.assertRejects('{"points": [[1.0, 5], [1.0, 6]]}', "twice")

    def test_negative_ntu(self):
        self.assertRejects('{"points": [[1.0, -5], [2.0, 6]]}', "negative")

    def test_non_finite(self):
        self.assertRejects('{"points": [[1.0, NaN], [2.0, 6]]}', "finite")
        self.assertRejects('{"points": [[1.0, "5"], [2.0, 6]]}', "finite")

    def test_bad_shape(self):
        self.assertRejects('{"points": [[1.0, 5, 3], [2.0, 6]]}', "[volts, ntu]")
        self.assertRejects('[[1, 2], [3, 4]]', '"points"')

    def test_not_json(self):
        self.assertRejects("points = 1", "JSON")


class ConvertTests(unittest.TestCase):
    def test_between_points(self):
        self.assertAlmostEqual(turbidity.volts_to_ntu(TABLE, 2.5), 500.0, places=3)

    def test_on_point(self):
        self.assertEqual(turbidity.volts_to_ntu(TABLE, 2.0), 1000.0)
        self.assertEqual(turbidity.volts_to_ntu(TABLE, 1.0), 3000.0)
        self.assertEqual(turbidity.volts_to_ntu(TABLE, 3.0), 0.0)

    def test_clamp_below(self):
        self.assertEqual(turbidity.volts_to_ntu(TABLE, 0.2), 3000.0)

    def test_clamp_above(self):
        self.assertEqual(turbidity.volts_to_ntu(TABLE, 3.3), 0.0)

    def test_rising_table(self):
        rising = [(0.0, 0.0), (1.0, 100.0), (2.0, 400.0)]
        self.assertAlmostEqual(turbidity.volts_to_ntu(rising, 1.5), 250.0, places=3)
        self.assertEqual(turbidity.volts_to_ntu(rising, 5.0), 400.0)

    def test_never_negative(self):
        for i in range(0, 400):
            v = i / 100.0
            ntu = turbidity.volts_to_ntu(turbidity.DEFAULT_POINTS, v)
            self.assertGreaterEqual(ntu, 0.0)


class LoadTests(unittest.TestCase):
    def _load(self, path):
        buf = io.StringIO()
        with redirect_stdout(buf):
            result = turbidity.load_table(path)
        return result, buf.getvalue()

    def test_missing_file(self):
        (pts, src), out = self._load("/no/such/turbidity_cal.json")
        self.assertEqual((pts, src), (list(turbidity.DEFAULT_POINTS), "default"))
        self.assertIn("turbidity_cal.json", out)

    def _tmp(self, text):
        fd, path = tempfile.mkstemp(suffix=".json")
        with os.fdopen(fd, "w") as f:
            f.write(text)
        self.addCleanup(os.remove, path)
        return path

    def test_malformed_file(self):
        (pts, src), out = self._load(self._tmp('{"points": [[1.0, 5]]}'))
        self.assertEqual(src, "default")
        self.assertEqual(pts, list(turbidity.DEFAULT_POINTS))
        self.assertIn("at least 2 points", out)

    def test_valid_file(self):
        (pts, src), _ = self._load(
            self._tmp('{"points": [[1.0, 3000], [2.0, 1000], [3.0, 0]]}'))
        self.assertEqual((pts, src), (TABLE, "file"))

    def test_template_matches_default(self):
        (pts, src), _ = self._load(TEMPLATE)
        self.assertEqual(src, "file")
        self.assertEqual(pts, list(turbidity.DEFAULT_POINTS))


class FakeCalibratedSensor:
    sensor_type = "water_turbidity"
    make = "Fake"
    model = "F-1"
    calibrated_field = "ntu"
    calibration_source = "file"

    def read(self):
        return 40000.0

    def calibrate(self, raw):
        return turbidity.volts_to_ntu(TABLE, raw * 3.3 / 65535)


class CalibratedContractTests(unittest.TestCase):
    def test_contract(self):
        check_sensor_contract(self, FakeCalibratedSensor())


if __name__ == "__main__":
    unittest.main()

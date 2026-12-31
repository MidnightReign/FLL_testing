import unittest

import _setup  # noqa: F401
import calculations as calc

TABLE = [[1.0, 3000.0], [2.0, 1000.0], [3.0, 0.0]]


class MathTests(unittest.TestCase):
    def test_known_values(self):
        values = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]
        self.assertEqual(calc.average(values), 5.0)
        self.assertAlmostEqual(calc.spread(values), 2.138, delta=0.001)


class LookUpTests(unittest.TestCase):
    def test_between_points(self):
        self.assertAlmostEqual(calc.look_up(2.5, TABLE), 500.0)

    def test_outside_the_table(self):
        self.assertEqual(calc.look_up(0.2, TABLE), 3000.0)
        self.assertEqual(calc.look_up(3.3, TABLE), 0.0)


def ranged(**extra):
    sensor = {"good": (0, 10), "marginal": (0, 50)}
    sensor.update(extra)
    return sensor


class RatingTests(unittest.TestCase):
    def test_three_levels_and_their_edges(self):
        for value, want in ((0, calc.GOOD), (10, calc.GOOD), (11, calc.MARGINAL),
                            (50, calc.MARGINAL), (51, calc.BAD)):
            self.assertEqual(calc.rate(value, (0, 10), (0, 50)), want, value)

    def test_bad_on_both_sides(self):
        for value, want in ((7, calc.GOOD), (6.2, calc.MARGINAL), (5, calc.BAD), (10, calc.BAD)):
            self.assertEqual(calc.rate(value, (6.5, 8.5), (6, 9)), want, value)

    def test_worst_sensor_wins(self):
        readings = [(ranged(), 5), (ranged(), 100), (ranged(), 20)]
        self.assertEqual(calc.fused_rating(readings), calc.BAD)

    def test_rates_the_converted_number(self):
        sensor = ranged(convert=lambda raw: raw / 1000)
        self.assertEqual(calc.fused_rating([(sensor, 5000.0)]), calc.GOOD)

    def test_missing_readings_are_left_out(self):
        self.assertEqual(calc.fused_rating([(ranged(), None), (ranged(), 20)]), calc.MARGINAL)
        self.assertIsNone(calc.fused_rating([(ranged(), None)]))


class DescribeTests(unittest.TestCase):
    def test_converted_sensor(self):
        sensor = ranged(kind="k", unit="ntu", convert=lambda raw: raw / 1000)
        self.assertEqual(calc.describe(sensor, 20000.0), "k: raw 20000, 20.0 ntu, MARGINAL")

    def test_plain_sensor_and_no_answer(self):
        sensor = ranged(kind="k")
        self.assertEqual(calc.describe(sensor, 5.0), "k: raw 5, GOOD")
        self.assertEqual(calc.describe(sensor, None), "k: no answer")


def fake_sensor(**extra):
    sensor = {"kind": "k", "make": "m", "model": "x", "readings": [100.0, 110.0, 120.0]}
    sensor.update(extra)
    return sensor


class SummaryTests(unittest.TestCase):
    def test_plain_sensor(self):
        place = {"lat": 41.0, "lon": -123.5, "elev_m": 110.0, "depth_m": 1.0}
        message = calc.summarize(fake_sensor(), [place] * 3, 7)
        self.assertEqual((message["batch"], message["n"], message["mean"], message["std"]),
                         (7, 3, 110.0, 10.0))
        self.assertEqual((message["lat"], message["depth_m"]), (41.0, 1.0))
        self.assertNotIn("ntu_mean", message)

    def test_converted_sensor(self):
        sensor = fake_sensor(convert=lambda raw: raw / 10, unit="ntu")
        message = calc.summarize(sensor, [{}], 1)
        self.assertEqual((message["ntu_mean"], message["ntu_std"]), (11.0, 1.0))

    def test_position_only_uses_what_is_known(self):
        places = [{}, {"lat": 41.0, "lon": -123.0}, {"lat": 43.0, "lon": -123.0}]
        message = calc.summarize(fake_sensor(), places, 1)
        self.assertEqual(message["lat"], 42.0)
        self.assertNotIn("depth_m", message)
        self.assertNotIn("lat", calc.summarize(fake_sensor(), [{}], 1))


class LimitTests(unittest.TestCase):
    def test_limits_are_named_after_the_unit_they_rate(self):
        sensor = fake_sensor()
        sensor.update({"good": (0, 10), "marginal": (0, 50), "unit": "ntu",
                       "convert": lambda raw: raw})
        message = calc.summarize(sensor, [{}], 1)
        self.assertEqual((message["ntu_good"], message["ntu_marginal"]), ([0, 10], [0, 50]))

    def test_limits_without_a_unit(self):
        sensor = fake_sensor()
        sensor.pop("convert", None)
        sensor.update({"good": (1, 2), "marginal": (0, 3)})
        self.assertEqual(calc.summarize(sensor, [{}], 1)["good"], [1, 2])


if __name__ == "__main__":
    unittest.main()

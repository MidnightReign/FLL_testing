import math
import random
import unittest

import _setup  # noqa: F401
import position_sim as ps
from geo import to_local

DAY = 24 * 3600


class Clock:
    t = 0.0

    def __call__(self):
        return self.t


def hdist(a, b):
    e, n = to_local(a[0], a[1], (b[0], b[1]))
    return math.hypot(e, n)


class TestPositionSim(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.clock = Clock()
        cls.sim = ps.SimPosition(rng=random.Random(1), clock=cls.clock)
        cls.rows = []  # (noisy fix, true state) per simulated second
        for t in range(DAY + 1):
            cls.clock.t = float(t)
            cls.rows.append((cls.sim.fix(), cls.sim.true_state(float(t))))

    def test_fix_contents_finite(self):
        for fx, _ in self.rows[:100]:
            self.assertEqual(len(fx), 4)
            self.assertTrue(all(math.isfinite(v) for v in fx))

    def test_bounding_box(self):
        for fx, tr in self.rows:
            for p in (fx, tr):
                self.assertTrue(ps.LAT_MIN <= p[0] <= ps.LAT_MAX, p)
                self.assertTrue(ps.LON_MIN <= p[1] <= ps.LON_MAX, p)

    def test_true_speed(self):
        for i in range(0, DAY - 60, 7):
            self.assertLessEqual(hdist(self.rows[i][1], self.rows[i + 60][1]), 15.0)

    def test_noise_bounded(self):
        for fx, tr in self.rows:
            self.assertLessEqual(hdist(fx, tr), 3.0)
            self.assertLessEqual(abs(fx[2] - tr[2]), 3.0)

    def test_elevation_range(self):
        for _, tr in self.rows:
            self.assertTrue(110.0 <= tr[2] <= 115.0, tr[2])

    def test_water_depth_range(self):
        for _, tr in self.rows:
            self.assertTrue(0.6 <= tr[3] <= 4.0, tr[3])

    def test_sensor_depth_bounds(self):
        for fx, tr in self.rows:
            for d in (fx[3], tr[4]):
                self.assertGreaterEqual(d, 0.3)
                self.assertLessEqual(d, tr[3] - 0.3)

    def test_depth_rate(self):
        for i in range(DAY):
            self.assertLessEqual(abs(self.rows[i + 1][1][4] - self.rows[i][1][4]), 0.05)

    def test_run_covers_the_whole_track(self):
        # a full out-and-back (2*L at 0.12 m/s) fits inside the 24 h run
        self.assertLess(2 * ps.LENGTH_M / ps.SPEED_MPS, DAY)


if __name__ == "__main__":
    unittest.main()

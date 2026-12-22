import math
import random
import struct
import unittest

import _setup  # noqa: F401
import geo

ORIGIN = (45.61, -121.19)


def f32(x):
    return struct.unpack("f", struct.pack("f", x))[0]


def dist_m(a, b):
    e, n = geo.to_local(a[0], a[1], b)
    return math.hypot(e, n)


class ConversionTests(unittest.TestCase):
    def test_round_trip(self):
        for e, n in [(0, 0), (123.4, -56.7), (-2500.0, 1800.0)]:
            lat, lon = geo.to_degrees(e, n, ORIGIN)
            e2, n2 = geo.to_local(lat, lon, ORIGIN)
            self.assertAlmostEqual(e, e2, delta=0.01)
            self.assertAlmostEqual(n, n2, delta=0.01)

    def test_latitude_step(self):
        _, n = geo.to_local(ORIGIN[0] + 0.001, ORIGIN[1], ORIGIN)
        self.assertAlmostEqual(n, 111.0, delta=1.0)


class CentroidTests(unittest.TestCase):
    def test_two_fix_centroid(self):
        c = geo.centroid([(45.6100, -121.1900, 24.0, 5.0), (45.6102, -121.1896, 26.0, 7.0)])
        self.assertLess(dist_m((c[0], c[1]), (45.6101, -121.1898)), 3.0)
        self.assertAlmostEqual(c[2], 25.0, delta=0.01)
        self.assertAlmostEqual(c[3], 6.0, delta=0.01)

    def _ten_fixes(self, rounder):
        rng = random.Random(1)
        fixes = []
        for _ in range(10):
            lat, lon = geo.to_degrees(rng.uniform(-50, 50), rng.uniform(-50, 50), ORIGIN)
            fixes.append((rounder(lat), rounder(lon), 24.0, 5.0))
        return fixes

    def test_ten_fixes_double(self):
        fixes = self._ten_fixes(lambda x: x)
        c = geo.centroid(fixes)
        true = (sum(f[0] for f in fixes) / 10, sum(f[1] for f in fixes) / 10)
        self.assertLess(dist_m((c[0], c[1]), true), 3.0)

    def test_ten_fixes_float32(self):
        fixes = self._ten_fixes(f32)
        # Emulate the device: every intermediate rounded to float32.
        n = len(fixes)
        dlat = dlon = 0.0
        for f in fixes:
            dlat = f32(dlat + f32(f[0] - fixes[0][0]))
            dlon = f32(dlon + f32(f[1] - fixes[0][1]))
        lat = f32(fixes[0][0] + f32(dlat / n))
        lon = f32(fixes[0][1] + f32(dlon / n))
        true = (sum(f[0] for f in fixes) / n, sum(f[1] for f in fixes) / n)
        self.assertLess(dist_m((lat, lon), true), 3.0)
        # The library function on float32-rounded inputs also stays within spec.
        c = geo.centroid(fixes)
        self.assertLess(dist_m((c[0], c[1]), true), 3.0)

    def test_empty_raises(self):
        with self.assertRaises(ValueError):
            geo.centroid([])


if __name__ == "__main__":
    unittest.main()

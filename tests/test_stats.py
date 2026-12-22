import unittest

import _setup  # noqa: F401
import stats


class SummarizeTests(unittest.TestCase):
    def test_known_values(self):
        n, mean, std = stats.summarize([2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0])
        self.assertEqual(n, 8)
        self.assertEqual(mean, 5.0)
        self.assertAlmostEqual(std, 2.138, delta=0.001)

    def test_constant_values(self):
        n, mean, std = stats.summarize([3.5] * 6)
        self.assertEqual(mean, 3.5)
        self.assertEqual(std, 0.0)

    def test_large_offset_small_spread(self):
        _, _, std = stats.summarize([1000.1, 1000.2, 1000.3])
        self.assertGreaterEqual(std, 0.0)
        self.assertAlmostEqual(std, 0.1, delta=0.01)

    def test_single_value_raises(self):
        with self.assertRaises(ValueError):
            stats.summarize([1.0])

    def test_empty_raises(self):
        with self.assertRaises(ValueError):
            stats.summarize([])


if __name__ == "__main__":
    unittest.main()

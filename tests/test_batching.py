import unittest

import _setup  # noqa: F401
from batching import Batcher


def sample(i):
    return (14.0 + i, 45.6, -121.2, 24.0, 5.0)


class BatcherTests(unittest.TestCase):
    def test_completes_at_size(self):
        b = Batcher(10)
        for i in range(9):
            self.assertIsNone(b.add(sample(i)))
        done = b.add(sample(9))
        self.assertEqual(len(done), 10)
        self.assertIsNone(b.add(sample(10)))  # next sample starts a new batch

    def test_size_clamped_to_two(self):
        b = Batcher(1)
        self.assertIsNone(b.add(sample(0)))
        self.assertEqual(len(b.add(sample(1))), 2)

    def test_sample_has_five_fields(self):
        b = Batcher(2)
        b.add(sample(0))
        done = b.add(sample(1))
        self.assertTrue(all(len(s) == 5 for s in done))

    def test_no_sample_shared_between_batches(self):
        b = Batcher(3)
        batches = []
        for i in range(6):
            r = b.add(sample(i))
            if r is not None:
                batches.append(r)
        self.assertEqual(len(batches), 2)
        self.assertFalse(set(batches[0]) & set(batches[1]))
        self.assertIsNot(batches[0], batches[1])


if __name__ == "__main__":
    unittest.main()

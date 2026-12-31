import unittest

import _setup  # noqa: F401
import gps

STEP = gps.SECONDS_PER_POINT
LAST = len(gps.POINTS) - 1


class FakeCard:
    def __init__(self, answer):
        self.answer = answer
        self.requests = []

    def Transaction(self, request):
        self.requests.append(request)
        return self.answer


class PretendTests(unittest.TestCase):
    def test_starts_at_the_bridge(self):
        place = gps.pretend(0)
        self.assertEqual((place["lat"], place["lon"]), gps.POINTS[0][:2])

    def test_turns_around_and_comes_back(self):
        self.assertAlmostEqual(gps.pretend(LAST * STEP)["lat"], gps.POINTS[LAST][0])
        self.assertAlmostEqual(gps.pretend(2 * LAST * STEP)["lat"], gps.POINTS[0][0])


class RealTests(unittest.TestCase):
    def test_fresh_fix(self):
        card = FakeCard({"status": "GPS updated {gps}", "lat": 41.0, "lon": -123.0})
        self.assertEqual(gps.where_am_i(card, False, 0), {"lat": 41.0, "lon": -123.0})

    def test_old_position_is_ignored(self):
        card = FakeCard({"status": "GPS inactive {gps-inactive}", "lat": 41.0, "lon": -123.0})
        self.assertEqual(gps.where_am_i(card, False, 0), {})

    def test_start_turns_gps_on_or_off(self):
        card = FakeCard({})
        gps.start(card, False)
        gps.start(card, True)
        self.assertEqual([r["mode"] for r in card.requests], ["continuous", "off"])


if __name__ == "__main__":
    unittest.main()

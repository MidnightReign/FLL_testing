import struct
import unittest

import _setup  # noqa: F401
import power
import stats
from batching import Batcher
from position_sim import SimPosition
from reporter import Reporter


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def sample(i):
    return (40000.0 + i, 41.3023 + i * 1e-5, -123.5342, 110.4, 0.75)


class Card:
    """Keeps a card.attn payload the way the Notecard does: deleted once read."""

    def __init__(self, payload=None, sleep_rsp=None, raises=False):
        self.payload = payload
        self.sleep_rsp = sleep_rsp
        self.raises = raises
        self.reqs = []

    def Transaction(self, req):
        self.reqs.append(req)
        if self.raises:
            raise OSError("i2c")
        if req["req"] == "card.attn" and req.get("start"):
            p, self.payload = self.payload, None
            return {"payload": p} if p else {}
        if req["req"] == "card.attn":
            if self.sleep_rsp is not None:
                return self.sleep_rsp
            self.payload = req["payload"]
        return {}


class Sensor:
    sensor_type = "water_turbidity"
    make = "Seeed Studio"
    model = "101020752"


class StateTests(unittest.TestCase):
    def test_round_trip_19_samples(self):
        samples = [sample(i) for i in range(19)]
        s = power.unpack(power.pack(0xFFFFFFFF, 7, 5000000000, samples))
        self.assertEqual((s["fingerprint"], s["batch"], s["elapsed_ms"]),
                         (0xFFFFFFFF, 7, 5000000000))
        self.assertEqual(s["samples"], [tuple(f32(v) for v in x) for x in samples])

    def test_cold_start_inputs(self):
        good = power.pack(1, 2, 3, [sample(0)])
        wrong_version = power.binascii.b2a_base64(
            b"\x63" + power.binascii.a2b_base64(good)[1:]).decode().strip()
        for bad in ("", good[:20], good[:-4], wrong_version, "not base64 at all!", "abc"):
            self.assertIsNone(power.restore(Card(payload=bad)), repr(bad))

    def test_restore_good_and_notecard_failure(self):
        self.assertEqual(power.restore(Card(payload=power.pack(1, 2, 3, [])))["batch"], 2)
        self.assertIsNone(power.restore(Card(raises=True)))

    def test_fingerprint_follows_notecard_settings(self):
        cfg = {"product_uid": "u", "hub_outbound_min": 5, "wifi_ssid": None,
               "wifi_password": None, "poll_interval_s": 15.0}
        self.assertEqual(power.fingerprint(cfg), power.fingerprint(dict(cfg, poll_interval_s=60.0)))
        self.assertNotEqual(power.fingerprint(cfg), power.fingerprint(dict(cfg, wifi_ssid="n")))


class TimingTests(unittest.TestCase):
    def test_normal_cycle(self):
        off = power.off_seconds(15.0, 1.0, 0.5)
        self.assertEqual(off, int(round(15.0 - 1.0 - power.WAKE_OVERHEAD_S - 0.5)))
        period = power.next_elapsed_ms(0, 1.0, off, 0.5) / 1000
        self.assertLessEqual(abs(period - 15.0), 0.5)

    def test_overrun_and_short_interval_stay_awake(self):
        self.assertEqual(power.off_seconds(15.0, 20.0, 0.5), 0)
        self.assertEqual(power.off_seconds(0.1, 0.02, 0.5), 0)

    def test_request_off(self):
        card = Card()
        self.assertTrue(power.request_off(card, 12, "abcd"))
        self.assertEqual(card.reqs, [{"req": "card.attn", "mode": "sleep",
                                      "seconds": 12, "payload": "abcd"}])
        self.assertFalse(power.request_off(Card(sleep_rsp={"err": "no"}), 12, "x"))
        self.assertFalse(power.request_off(Card(raises=True), 12, "x"))


class RestartTests(unittest.TestCase):
    def test_20_restarts_give_one_summary(self):
        card = Card(payload=power.pack(1, 4, 0, []))
        notes = []
        for i in range(20):
            state = power.restore(card)
            batcher = Batcher(20, state["samples"])
            batch_no = state["batch"]
            done = batcher.add(sample(i))
            if done is not None:
                sent = Card()
                reporter = Reporter(sent, {}, batch_no)
                reporter.send(Sensor(), stats.summarize([s[0] for s in done]),
                              (41.3, -123.5, 110.0, 0.7))
                batch_no = reporter.batch
                notes += [r["body"] for r in sent.reqs]
            power.request_off(card, 12, power.pack(1, batch_no, 0, batcher.pending()))
        self.assertEqual([(n["n"], n["batch"]) for n in notes], [(20, 5)])
        self.assertEqual(power.restore(card)["samples"], [])

    def test_position_continues_across_restarts(self):
        off = power.off_seconds(30.0, 0.5, 0.5)
        payload = power.pack(1, 0, 0, [])
        for _ in range(20):
            elapsed = power.unpack(payload)["elapsed_ms"]
            payload = power.pack(1, 0, power.next_elapsed_ms(elapsed, 0.5, off, 0.5), [])
        elapsed_s = power.unpack(payload)["elapsed_ms"] / 1000

        def true_at(t):
            return SimPosition(clock=lambda: t).true_state(t)

        self.assertEqual(true_at(elapsed_s), true_at(600.0))  # 20 x 30 s
        self.assertNotEqual(true_at(elapsed_s), true_at(0.0))


if __name__ == "__main__":
    unittest.main()

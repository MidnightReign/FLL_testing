import unittest

import _setup  # noqa: F401
import stats
from reporter import Reporter


class FakeCard:
    def __init__(self, wifi_ssid="", responses=None, raises=False):
        self.reqs = []
        self.wifi_ssid = wifi_ssid
        self.responses = responses
        self.raises = raises

    def Transaction(self, req):
        self.reqs.append(req)
        if self.raises:
            raise OSError("i2c")
        if self.responses is not None:
            return self.responses
        if req["req"] == "card.wifi" and "ssid" not in req:
            return {"ssid": self.wifi_ssid}
        return {}


class StubSensor:
    sensor_type = "turbidity"
    make = "Acme"
    model = "T-9"


class SimLike:
    sensor_type = "water_temperature"
    make = "Simulated"
    model = "SIM-WT-100"


class TurbidityLike:
    sensor_type = "water_turbidity"
    make = "Seeed Studio"
    model = "101020752"
    calibrated_field = "ntu"
    calibration_source = "file"


def cfg(**kw):
    d = {"product_uid": "com.example:test", "hub_outbound_min": 5,
         "wifi_ssid": None, "wifi_password": None}
    d.update(kw)
    return d


CENTROID = (45.61012, -121.18976, 24.1, 5.3)


class SetupTests(unittest.TestCase):
    def test_order_and_contents_without_wifi(self):
        card = FakeCard()
        Reporter(card, cfg()).setup()
        self.assertEqual(card.reqs, [
            {"req": "card.transport", "method": "wifi"},
            {"req": "card.wifi"},
            {"req": "hub.set", "product": "com.example:test",
             "mode": "periodic", "outbound": 5, "inbound": 1440},
            {"req": "card.motion.mode", "stop": True},
            {"req": "card.location.mode", "mode": "off"},
            {"req": "hub.status"},
        ])

    def test_setup_result(self):
        self.assertTrue(Reporter(FakeCard(), cfg()).setup())
        self.assertFalse(Reporter(FakeCard(responses={"err": "bad"}), cfg()).setup())
        self.assertFalse(Reporter(FakeCard(raises=True), cfg()).setup())

    def test_wifi_set_when_ssid_differs(self):
        card = FakeCard(wifi_ssid="old")
        Reporter(card, cfg(wifi_ssid="new", wifi_password="pw")).setup()
        self.assertEqual([r["req"] for r in card.reqs],
                         ["card.transport", "card.wifi", "card.wifi",
                          "hub.set", "card.motion.mode", "card.location.mode",
                          "hub.status"])
        self.assertEqual(card.reqs[2],
                         {"req": "card.wifi", "ssid": "new", "password": "pw"})

    def test_no_wifi_set_when_ssid_matches(self):
        card = FakeCard(wifi_ssid="same")
        Reporter(card, cfg(wifi_ssid="same", wifi_password="pw")).setup()
        self.assertEqual(sum(1 for r in card.reqs if "ssid" in r), 0)
        self.assertEqual(len(card.reqs), 6)

    def test_no_wifi_set_when_absent(self):
        card = FakeCard(wifi_ssid="x")
        Reporter(card, cfg()).setup()
        self.assertEqual(sum(1 for r in card.reqs if "ssid" in r), 0)


class SendTests(unittest.TestCase):
    def test_summary_sent_exact_body(self):
        card = FakeCard()
        r = Reporter(card, cfg())
        r.batch = 2
        r.send(SimLike(), (10, 14.2, 0.4), CENTROID)
        self.assertEqual(card.reqs, [{
            "req": "note.add", "file": "sensor_stats.qo",
            "body": {"sensor_type": "water_temperature", "make": "Simulated",
                     "model": "SIM-WT-100", "n": 10, "mean": 14.2, "std": 0.4,
                     "lat": 45.61012, "lon": -121.18976, "elev_m": 24.1,
                     "depth_m": 5.3, "batch": 3},
            "sync": True}])

    def test_stub_identity_and_rounding(self):
        card = FakeCard()
        Reporter(card, cfg()).send(
            StubSensor(), (4, 1.23456, 0.98765), (45.123456789, -121.5, 24.1234, 5.6789))
        b = card.reqs[0]["body"]
        self.assertEqual((b["sensor_type"], b["make"], b["model"]),
                         ("turbidity", "Acme", "T-9"))
        self.assertEqual((b["mean"], b["std"], b["elev_m"], b["depth_m"]),
                         (1.23, 0.99, 24.12, 5.68))
        self.assertEqual(b["lat"], 45.123456789)

    def test_calibrated_fields(self):
        card = FakeCard()
        cal = stats.summarize([100.0, 110.0, 120.0])
        Reporter(card, cfg()).send(TurbidityLike(), (3, 40000.0, 12.345), CENTROID, cal)
        b = card.reqs[0]["body"]
        self.assertEqual((b["ntu_mean"], b["ntu_std"], b["ntu_cal"]),
                         (110.0, 10.0, "file"))
        self.assertEqual((b["mean"], b["std"]), (40000.0, 12.35))
        self.assertEqual(b["sensor_type"], "water_turbidity")
        self.assertEqual(len(b), 14)

    def test_calibrated_rounding(self):
        card = FakeCard()
        Reporter(card, cfg()).send(TurbidityLike(), (2, 1.0, 0.1), CENTROID,
                                   (2, 123.4567, 8.9012))
        b = card.reqs[0]["body"]
        self.assertEqual((b["ntu_mean"], b["ntu_std"]), (123.46, 8.9))

    def test_uncalibrated_has_no_extra_fields(self):
        card = FakeCard()
        Reporter(card, cfg()).send(SimLike(), (10, 14.2, 0.4), CENTROID)
        self.assertFalse([k for k in card.reqs[0]["body"] if k.startswith("ntu")])

    def test_batch_increments(self):
        card = FakeCard()
        r = Reporter(card, cfg())
        for _ in range(3):
            r.send(StubSensor(), (2, 1.0, 0.1), CENTROID)
        self.assertEqual([q["body"]["batch"] for q in card.reqs], [1, 2, 3])

    def test_err_response_swallowed(self):
        r = Reporter(FakeCard(responses={"err": "bad"}), cfg())
        r.setup()
        r.send(StubSensor(), (2, 1.0, 0.1), CENTROID)

    def test_exception_swallowed(self):
        r = Reporter(FakeCard(raises=True), cfg())
        r.setup()
        r.send(StubSensor(), (2, 1.0, 0.1), CENTROID)
        self.assertEqual(r.batch, 1)


if __name__ == "__main__":
    unittest.main()

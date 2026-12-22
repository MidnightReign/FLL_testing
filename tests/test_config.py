import unittest

import _setup  # noqa: F401
import config


def env(**kw):
    return lambda k: kw.get(k)


class ConfigTests(unittest.TestCase):
    def test_defaults(self):
        c = config.load(env(NOTEHUB_PRODUCT_UID="com.x:y"))
        self.assertEqual(c["product_uid"], "com.x:y")
        self.assertEqual(c["poll_interval_s"], 30.0)
        self.assertEqual(c["samples_per_batch"], 10)
        self.assertEqual(c["hub_outbound_min"], 5)
        self.assertEqual(c["sensor_settle_ms"], 500)
        self.assertIsNone(c["wifi_ssid"])
        self.assertIsNone(c["wifi_password"])

    def test_overrides(self):
        c = config.load(env(NOTEHUB_PRODUCT_UID="u", POLL_INTERVAL_S=0.5, SAMPLES_PER_BATCH=20,
                            HUB_OUTBOUND_MIN=1, WIFI_SSID="net", WIFI_PASSWORD="pw"))
        self.assertEqual(c["poll_interval_s"], 0.5)
        self.assertEqual(c["samples_per_batch"], 20)
        self.assertEqual(c["hub_outbound_min"], 1)
        self.assertEqual((c["wifi_ssid"], c["wifi_password"]), ("net", "pw"))

    def test_poll_accepts_int_float_str(self):
        for raw, want in [(5, 5.0), (0.5, 0.5), ("5", 5.0), ("0.25", 0.25)]:
            c = config.load(env(NOTEHUB_PRODUCT_UID="u", POLL_INTERVAL_S=raw))
            self.assertEqual(c["poll_interval_s"], want, raw)

    def test_poll_minimum(self):
        c = config.load(env(NOTEHUB_PRODUCT_UID="u", POLL_INTERVAL_S=0.01))
        self.assertEqual(c["poll_interval_s"], 0.1)

    def test_batch_minimum(self):
        c = config.load(env(NOTEHUB_PRODUCT_UID="u", SAMPLES_PER_BATCH=1))
        self.assertEqual(c["samples_per_batch"], 2)

    def test_invalid_values_fall_back(self):
        c = config.load(env(NOTEHUB_PRODUCT_UID="u", POLL_INTERVAL_S="abc",
                            SAMPLES_PER_BATCH="x", HUB_OUTBOUND_MIN="nan"))
        self.assertEqual(c["poll_interval_s"], 30.0)
        self.assertEqual(c["samples_per_batch"], 10)
        self.assertEqual(c["hub_outbound_min"], 5)

    def test_sensor_settle(self):
        for raw, want in [(1000, 1000), ("250", 250), (-5, 0), ("x", 500)]:
            c = config.load(env(NOTEHUB_PRODUCT_UID="u", SENSOR_SETTLE_MS=raw))
            self.assertEqual(c["sensor_settle_ms"], want, raw)

    def test_missing_uid_reported(self):
        self.assertIsNone(config.load(env())["product_uid"])
        self.assertIsNone(config.load(env(NOTEHUB_PRODUCT_UID=""))["product_uid"])


if __name__ == "__main__":
    unittest.main()

"""Notecard setup and Note reporting.

Reporter(card, cfg): card is any object with Transaction(dict) -> dict
(note-python's Notecard, or a fake in tests). cfg is a plain dict with keys:
  product_uid     Notehub product UID (str)
  hub_outbound_min  outbound sync period in minutes (int)
  wifi_ssid       optional WiFi SSID (str or None)
  wifi_password   optional WiFi password (str or None)
"""

INBOUND_MIN = 1440  # check for inbound data once a day


class Reporter:
    def __init__(self, card, cfg, batch=0):
        """batch: number of the last summary sent, when restored after a power-off."""
        self.card = card
        self.cfg = cfg
        self.batch = batch

    def _tx(self, req):
        """Send one request; print and return the response, or None on error."""
        try:
            rsp = self.card.Transaction(req)
        except Exception as e:
            print("notecard error:", req.get("req"), e)
            return None
        if rsp is not None and "err" in rsp:
            print("notecard error:", req.get("req"), rsp["err"])
            return None
        print(req.get("req"), "->", rsp)
        return rsp

    def setup(self):
        """Configure the Notecard. Returns False if any request failed."""
        cfg = self.cfg
        ok = self._tx({"req": "card.transport", "method": "wifi"}) is not None
        rsp = self._tx({"req": "card.wifi"})
        ok = ok and rsp is not None
        ssid = cfg.get("wifi_ssid")
        if ssid:
            current = rsp.get("ssid") if rsp else None
            if current != ssid:
                ok = self._tx({"req": "card.wifi", "ssid": ssid,
                               "password": cfg.get("wifi_password") or ""}) is not None and ok
        for req in (
            {"req": "hub.set", "product": cfg.get("product_uid"), "mode": "periodic",
             "outbound": cfg.get("hub_outbound_min"), "inbound": INBOUND_MIN},
            {"req": "card.motion.mode", "stop": True},   # accelerometer off
            {"req": "card.location.mode", "mode": "off"},  # GPS off
        ):
            ok = self._tx(req) is not None and ok
        self._tx({"req": "hub.status"})
        return ok

    def send(self, sensor, stats, centroid, cal=None):
        """Queue one summary Note and ask the Notecard to sync it now.

        cal: optional (n, mean, std) of the batch's calibrated values, for a
        sensor that declares calibrated_field and calibration_source.
        """
        n, mean, std = stats
        lat, lon, elev_m, depth_m = centroid
        self.batch += 1
        body = {
            "sensor_type": sensor.sensor_type,
            "make": sensor.make,
            "model": sensor.model,
            "n": n,
            "mean": round(mean, 2),
            "std": round(std, 2),
            "lat": lat,
            "lon": lon,
            "elev_m": round(elev_m, 2),
            "depth_m": round(depth_m, 2),
            "batch": self.batch,
        }
        if cal is not None:
            q = sensor.calibrated_field
            body[q + "_mean"] = round(cal[1], 2)
            body[q + "_std"] = round(cal[2], 2)
            body[q + "_cal"] = sensor.calibration_source
        self._tx({"req": "note.add", "file": "sensor_stats.qo", "body": body,
                  "sync": True})

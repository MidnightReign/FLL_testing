"""Notecard setup and Note reporting.

Reporter(card, cfg): card is any object with Transaction(dict) -> dict
(note-python's Notecard, or a fake in tests). cfg is a plain dict with keys:
  product_uid     Notehub product UID (str)
  hub_outbound_min  outbound sync period in minutes (int)
  wifi_ssid       optional WiFi SSID (str or None)
  wifi_password   optional WiFi password (str or None)
"""


class Reporter:
    def __init__(self, card, cfg):
        self.card = card
        self.cfg = cfg
        self.batch = 0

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
        cfg = self.cfg
        self._tx({"req": "card.transport", "method": "wifi"})
        rsp = self._tx({"req": "card.wifi"})
        ssid = cfg.get("wifi_ssid")
        if ssid:
            current = rsp.get("ssid") if rsp else None
            if current != ssid:
                self._tx({"req": "card.wifi", "ssid": ssid,
                          "password": cfg.get("wifi_password") or ""})
        self._tx({"req": "hub.set", "product": cfg.get("product_uid"),
                  "mode": "periodic", "outbound": cfg.get("hub_outbound_min")})
        self._tx({"req": "hub.status"})

    def send(self, sensor, stats, centroid, cal=None):
        """Queue one summary Note.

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
        self._tx({"req": "note.add", "file": "sensor_stats.qo", "body": body})

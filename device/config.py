"""Runtime settings from settings.toml (via os.getenv), with defaults and validation."""

DEFAULTS = {
    "poll_interval_s": 15.0,
    "samples_per_batch": 20,
    "hub_outbound_min": 5,
    "sensor_settle_ms": 500,
}
MIN_POLL_S = 0.1
MIN_BATCH = 2
_INF = float("inf")


def _num(raw, default, minimum, name, as_int=False):
    if raw is None:
        return default
    try:
        v = float(raw)
        if v != v or v == _INF or v == -_INF:
            raise ValueError("not finite")
    except (ValueError, TypeError):
        print("config: invalid %s=%r, using %s" % (name, raw, default))
        return default
    if v < minimum:
        v = minimum
    return int(v) if as_int else v


def _text(raw):
    if raw is None:
        return None
    raw = str(raw)
    return raw if raw else None


def load(getenv):
    """Return a settings dict. `product_uid` is None when NOTEHUB_PRODUCT_UID is missing."""
    return {
        "product_uid": _text(getenv("NOTEHUB_PRODUCT_UID")),
        "poll_interval_s": _num(getenv("POLL_INTERVAL_S"), DEFAULTS["poll_interval_s"],
                                MIN_POLL_S, "POLL_INTERVAL_S"),
        "samples_per_batch": _num(getenv("SAMPLES_PER_BATCH"), DEFAULTS["samples_per_batch"],
                                  MIN_BATCH, "SAMPLES_PER_BATCH", as_int=True),
        "hub_outbound_min": _num(getenv("HUB_OUTBOUND_MIN"), DEFAULTS["hub_outbound_min"],
                                 1, "HUB_OUTBOUND_MIN", as_int=True),
        "sensor_settle_ms": _num(getenv("SENSOR_SETTLE_MS"), DEFAULTS["sensor_settle_ms"],
                                 0, "SENSOR_SETTLE_MS", as_int=True),
        "wifi_ssid": _text(getenv("WIFI_SSID")),
        "wifi_password": _text(getenv("WIFI_PASSWORD")),
    }

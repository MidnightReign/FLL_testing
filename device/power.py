"""Power-off between samples: saved state, sleep timing and the Notecard requests.

With FEATHER_EN at N_ATTN, card.attn sleep cuts the Swan's power, so RAM is
lost. The state travels to the Notecard as the request's base64 payload and is
read back at the next start. No hardware imports; card is any object with
Transaction(dict) -> dict.
"""
import binascii
import struct

VERSION = 1
# version, settings fingerprint, batch counter, elapsed ms, sample count
_HEADER = "<BIIQH"
_SAMPLE = "<5f"  # value, lat, lon, elev_m, depth_m

# Seconds from the Notecard restoring power to code.py running. ESTIMATE: not
# yet measured on battery (openspec task 5.3).
WAKE_OVERHEAD_S = 2.0
# Shorter than this, a power cycle is not worth it: stay awake.
MIN_OFF_S = 5


def fingerprint(cfg):
    """32-bit FNV-1a hash of the settings that are sent to the Notecard."""
    text = "|".join(str(cfg.get(k)) for k in (
        "product_uid", "hub_outbound_min", "wifi_ssid", "wifi_password"))
    h = 2166136261
    for b in text.encode():
        h = ((h ^ b) * 16777619) & 0xFFFFFFFF
    return h


def pack(settings_hash, batch, elapsed_ms, samples):
    """Return the state as a base64 string."""
    data = struct.pack(_HEADER, VERSION, settings_hash, batch, elapsed_ms, len(samples))
    for s in samples:
        data += struct.pack(_SAMPLE, *s)
    return binascii.b2a_base64(data).decode().strip()


def unpack(text):
    """Return the state dict packed by pack(). Raises ValueError if unreadable."""
    try:
        data = binascii.a2b_base64(text)
    except (TypeError, ValueError):
        raise ValueError("not base64")
    head = struct.calcsize(_HEADER)
    size = struct.calcsize(_SAMPLE)
    if len(data) < head:
        raise ValueError("too short")
    version, settings_hash, batch, elapsed_ms, count = struct.unpack(_HEADER, data[:head])
    if version != VERSION:
        raise ValueError("version %d" % version)
    if len(data) != head + count * size:
        raise ValueError("wrong length")
    samples = [struct.unpack(_SAMPLE, data[head + i * size:head + (i + 1) * size])
               for i in range(count)]
    return {"fingerprint": settings_hash, "batch": batch,
            "elapsed_ms": elapsed_ms, "samples": samples}


def off_seconds(interval_s, since_poll_s, settle_s):
    """Whole seconds to stay powered off so the next poll is on time, or 0 to stay awake.

    since_poll_s: time since this cycle's poll. settle_s: the sensor settle
    time the next start spends before it polls.
    """
    off = int(round(interval_s - since_poll_s - WAKE_OVERHEAD_S - settle_s))
    return off if off >= MIN_OFF_S else 0


def next_elapsed_ms(elapsed_ms, since_poll_s, off_s, settle_s):
    """Elapsed running time at the next poll, after being off for off_s."""
    return elapsed_ms + int(round((since_poll_s + off_s + WAKE_OVERHEAD_S + settle_s) * 1000))


def restore(card):
    """Return the saved state from the Notecard, or None for a cold start.

    The Notecard deletes the payload once it has been read.
    """
    try:
        rsp = card.Transaction({"req": "card.attn", "start": True})
    except Exception as e:
        print("power: cannot read saved state:", e)
        return None
    text = rsp.get("payload") if rsp else None
    if not text:
        print("power: no saved state, cold start")
        return None
    try:
        return unpack(text)
    except ValueError as e:
        print("power: saved state unreadable (%s), cold start" % e)
        return None


def request_off(card, seconds, payload):
    """Ask the Notecard to cut power for `seconds`. Returns False if it refused."""
    try:
        rsp = card.Transaction({"req": "card.attn", "mode": "sleep",
                                "seconds": seconds, "payload": payload})
    except Exception as e:
        print("notecard error: card.attn", e)
        return False
    if rsp is not None and "err" in rsp:
        print("notecard error: card.attn", rsp["err"])
        return False
    return True

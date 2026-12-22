# Proposal

## Why

The Swan runs continuously, waiting in `time.sleep` between polls, and keeps the turbidity sensor powered the whole time. For a battery-powered river deployment this wastes most of the energy: water conditions change slowly, so four samples a minute and one report every five minutes are enough, and the device can be off in between.

## What Changes

- Sample **four times a minute** (every 15 s) instead of the current default of 1 s.
- Send one statistics Note **every five minutes** (20 samples per batch), and ask the Notecard to sync it right away.
- **Sleep between samples.** The Notecard cuts the Swan's power through ATTN (`card.attn` sleep) and restores it for the next sample. The partial batch is kept on the Notecard while the Swan is off.
- When power is not cut (bench setup, or the switch left at `ON`), the same code falls back to the microcontroller's light sleep and keeps running.
- Put the Notecard in its low-power configuration: periodic sync, rare inbound checks, accelerometer and GPS off.
- Configure the Notecard once per cold start or settings change, not on every wake.
- Give the sensor 0.5 s of on-time after power-up before reading it.
- **BREAKING (hardware):** the Notecarrier F `FEATHER_EN` DIP switch moves from `ON` to `N_ATTN`. In that position the Swan's USB drive and serial console disappear while it sleeps. Move the switch back to `ON` to develop or deploy.
- **BREAKING (configuration):** default `POLL_INTERVAL_S` becomes 15 and `SAMPLES_PER_BATCH` becomes 20. The `D:\settings.toml` now on the board overrides the defaults (2 s, 10 samples, 1 min) and must be updated.

## Capabilities

### New Capabilities
- `power-management`: sleeping between samples, keeping state across power-off, the bench fallback, the Notecard low-power configuration and sensor settling.

### Modified Capabilities
<!-- No main specs exist yet. These capabilities are introduced by
     `sensor-stats-to-notehub`, which must be archived before this change. -->
- `sensor-sampling`: default polling interval 1 s → 15 s, default batch size 10 → 20.
- `notehub-reporting`: each summary is synced when it is queued, one every five minutes.
- `position-simulation`: the simulated track continues across power-off instead of restarting.

## Impact

- **Code:** `device/code.py` (restructured as wake, sample, sleep), new `device/power.py` (state packing and sleep timing, host-tested), `device/reporter.py`, `device/config.py`, their tests, `settings.toml.example`, `CLAUDE.md`, `device/README.md`.
- **Hardware:** the `FEATHER_EN` DIP switch. The sensor only powers down with the Swan if it is fed from the Feather 3V3 rail; this is assumed and has to be checked.
- **Data consumers:** Notes have the same fields. `n` becomes 20 and events arrive about every five minutes.
- **Ordering:** archive `sensor-stats-to-notehub` first, then `add-turbidity-ntu-calibration` (both are still in progress), then this change.

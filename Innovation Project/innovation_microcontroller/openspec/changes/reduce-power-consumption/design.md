# Design

## Context

- `code.py` is a `while True` loop that configures the Notecard once, then polls and calls `time.sleep`. The batch, the batch counter and the simulation clock (`time.monotonic`) all live in RAM.
- Swan R5, CircuitPython 10.3.2. From the CircuitPython STM port source: `alarm` light sleep only executes `WFI` with clocks running, so it saves little. `alarm` deep sleep is STANDBY: RAM is lost, `code.py` restarts, and it is not entered on the first request while a USB host is connected.
- Notecarrier F: with `FEATHER_EN` at `N_ATTN`, ATTN drives the Feather regulator enable. `card.attn` sleep pulls ATTN low for a number of seconds and can hold a base64 `payload` for the host.
- The Notecard only reaches its microamp idle current when USB power is absent.
- No sleep-current figure for the Swan was found in Blues or CircuitPython documentation.

## Goals / Non-Goals

**Goals:**
- Lowest power the current hardware allows, without soldering or new parts.
- One code path for field and bench; the DIP switch alone selects the behavior.
- Timing and state logic testable on the PC.

**Non-Goals:**
- A numeric battery-life target or a battery sizing study.
- Switching to LTE, inbound commands, or remote configuration.
- Changing statistics, geo calculations, calibration or Note fields.
- Power gating through `ENABLE_3V3`: it is the same pin as the Feather `EN`, and driving it low may cut the MCU's own power.

## Decisions

### Sleep by cutting Swan power with `card.attn`
*Alternatives:* `alarm` light sleep alone is simple but barely saves power. `alarm` deep sleep needs no switch change, but the Swan's regulator and everything on 3V3 (including the sensor) stay powered, and state would depend on `alarm.sleep_memory`, not verified on this port. Cutting power turns off the Swan and, assuming it is fed from 3V3, the sensor too. It is Blues' documented low-power pattern.

### One program: request power-off, then fall back
Each cycle: restore state → settle → sample → (summarize and send if the batch is full) → send `card.attn` sleep with the state as payload → wait a few seconds. If power is cut, nothing after the request runs. If the program is still alive, it sleeps with `time.sleep` for the rest of the interval and loops with the state still in RAM. When the time left is too short to be worth a power cycle (under about 5 s), skip the request and just sleep. `alarm` light sleep was planned, but on the board it never returned (tried 2026-12-22); it only idles the CPU, as `time.sleep` does.
*Alternative:* a settings flag selecting the mode. It could disagree with the physical switch.

### State in the `card.attn` payload
A new `power.py` packs a version byte, a settings fingerprint, the batch counter, elapsed seconds and the samples with `struct`, then base64. A sample is five floats (20 bytes), so 19 samples are about 400 bytes. Raw readings are stored; NTU is computed at batch end as now. On boot, `card.attn` with `start:true` returns the payload. No payload, a bad version or a decode error means cold start.
*Alternative:* writing to the CircuitPython filesystem. It is read-only to code while USB owns it, and wears flash.

### Configuration only on cold start
`Reporter.setup()` runs when there is no valid state or the settings fingerprint differs. It gains `card.motion.mode` `stop:true`, `card.location.mode` `off` and `inbound: 1440` on `hub.set`. `card.transport` stays `wifi`.

### Transmit with `note.add` `sync:true`
It ties each transmission to a completed batch. `HUB_OUTBOUND_MIN` (5) stays as a backstop for Notes that could not sync.
*Alternative:* rely on the periodic `outbound` timer. It is not aligned with batches and can delay a summary by almost five more minutes.

### Sleep length and elapsed time
`sleep_s = round(interval − time awake − boot overhead)`. Boot overhead (power restored to `code.py` running) is a constant measured on the device. Elapsed time advances by time awake, sleep length and boot overhead each cycle, and `SimPosition` gets a `clock` that returns it (the class already accepts one).

## Risks / Trade-offs

- [Swan USB drive and console vanish while asleep] → Set `FEATHER_EN` to `ON` to deploy or debug; document it first in `CLAUDE.md` and `device/README.md`.
- [The sensor may not be fed from the switched 3V3 rail] → Check the wiring. If it is on another supply, it stays on; record that and handle switching in a later change.
- [0.5 s may not be enough for the turbidity sensor to settle] → The user chose 500 ms as sufficient for now; it has not been measured. Compare readings on hardware and raise `SENSOR_SETTLE_MS` if they differ from the always-powered value.
- [A boot every 30 s may use much of the saving] → Measure current before and after. If awake time dominates, a longer interval or deep sleep can be reconsidered.
- [The payload may have a size limit we have not confirmed] → Verify a 400-byte payload round trip on hardware before building on it.
- [The Notecard queue holds 100 Notes per file] → About 8 hours without WiFi; later summaries are lost. Accepted for now.
- [Losing Notecard or battery power loses the partial batch] → Accepted: at most five minutes of data.
- [Sample timing drifts with boot variation] → The requirement allows 2 s; adjust the boot overhead constant.

## Migration Plan

1. Measure the baseline current on battery.
2. With `FEATHER_EN` at `ON`, deploy and update `D:\settings.toml`; verify on the console.
3. Move the switch to `N_ATTN`, unplug USB, run on battery and verify in Notehub.

Rollback: set the switch to `ON`, redeploy the previous `code.py`, and send `card.attn` with `off:true` if ATTN stays active.

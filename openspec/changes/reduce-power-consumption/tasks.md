# Tasks

## 1. Hardware checks and baseline

- [ ] 1.1 With the current firmware, measure average current on battery (meter in series with the battery, no USB) over at least 5 minutes. Verify by recording the figure and method in `device/README.md`.
- [ ] 1.2 Check how the turbidity sensor is powered and that its supply drops when the Feather is disabled. Verify with a multimeter and record the wiring in `device/README.md`.
- [x] 1.3 In the REPL, confirm that `alarm`, `struct` and `binascii` import, check whether light sleep returns (it does not; use `time.sleep`), and confirm that a 400-byte payload survives `card.attn` sleep and `card.attn` `start:true` unchanged. Verify by recording the results in `device/README.md`.

## 2. Settings and reporting

- [x] 2.1 In `device/config.py`, set the defaults to 15 s and 20 samples and add `SENSOR_SETTLE_MS` (default 500, minimum 0). Update `tests/test_config.py` and `settings.toml.example`. Verify that `tests/test_config.py` passes.
- [x] 2.2 In `device/reporter.py`, add `sync: true` to `note.add`, add `inbound: 1440` to `hub.set`, and send `card.motion.mode` stop and `card.location.mode` off in `setup()`. Verify with updated request assertions in `tests/test_reporter.py`.

## 3. Power module (host-tested)

- [x] 3.1 Create `device/power.py` with state pack and unpack (version, settings fingerprint, batch counter, elapsed seconds, samples). Verify with `tests/test_power.py`: round trip of 19 samples within float32 precision, and cold start for empty, truncated, wrong-version and non-base64 input.
- [x] 3.2 Add the sleep-length and elapsed-time calculations, including the "too short to power off" case. Verify with tests for a normal 15 s cycle, an overrun and a 0.1 s interval.
- [x] 3.3 Let `Batcher` be restored from saved samples and `Reporter` from a saved batch counter. Verify with tests that 20 samples spread over 20 simulated restarts give one summary with `n` = 20 and the next `batch` number.
- [x] 3.4 Drive `SimPosition` from the preserved elapsed time through its `clock` argument. Verify with a test that 40 restored cycles match an uninterrupted 10 minute run.

## 4. Main loop and docs

- [x] 4.1 Restructure `device/code.py` to restore, configure only when needed, settle, sample, report, request power-off and fall back to light sleep. Verify with `FEATHER_EN` at `ON`: samples 15 s apart, a summary every 20 samples, configuration requests only once.
- [x] 4.2 Document the `FEATHER_EN` switch (development versus field), the new settings, the deploy line including `power`, and the host-tested module list in `CLAUDE.md` and `device/README.md`. Verify that the documented deploy command copies every module.

## 5. Field verification

- [ ] 5.1 Run `python -m unittest discover -s tests -v` and confirm that every test passes.
- [x] 5.2 Deploy and update `D:\settings.toml` (`POLL_INTERVAL_S = 15`, `SAMPLES_PER_BATCH = 20`, `HUB_OUTBOUND_MIN = 5`). Verify that the console shows these values taking effect.
- [ ] 5.3 Set `FEATHER_EN` to `N_ATTN`, run on battery, measure boot overhead and set the constant from it. Keep `SENSOR_SETTLE_MS` at 500. Verify polls are 15 s apart within 2 s and that readings after 0.5 s of on-time match the always-powered reading in the same water; if not, raise the value and record it in `device/README.md`.
- [ ] 5.4 Run 30 minutes on battery. Verify in Notehub about 6 events, five minutes apart, each with `n` = 20, increasing `batch` and a continuing position track.
- [ ] 5.5 Measure average current the same way as in 1.1. Verify that it is lower and record both figures in `device/README.md`.

## Workflow follow-up

- Archive `sensor-stats-to-notehub`, then `add-turbidity-ntu-calibration`, before archiving this change.

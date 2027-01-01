# Proposal

## Why

The Swan + Notecarrier F + Notecard stack is only running a blink test, so nothing yet shows the full path from a sensor on the micro to the Notehub. A simulated sensor proves the data path from end to end (sampling, on-device aggregation, Notecard queuing, cloud delivery) before real sensor hardware is chosen. Sending summary statistics instead of raw samples also keeps cellular data use low.

## What Changes

- Add a basic simulated sensor (a nominal value plus small noise) with a fixed identity: sensor type, make and model. It sits behind a minimal sensor-source interface, so a single ADC input can replace it later without touching anything else.
- Poll the sensor at a configurable polling interval (`POLL_INTERVAL_S`) and collect samples into batches of a configurable size.
- Add a simulated position source: a GNSS receiver that reports latitude, longitude and elevation, drifting slowly on the Klamath River at Orleans, California, plus the sensor's simulated depth below it.
- Keep the statistics and geo calculations as common modules that don't depend on the sensor source.
- When a batch is full, compute its count, mean and standard deviation, plus the batch's centroid location: mean latitude, longitude, receiver elevation and sensor depth.
- Configure the Notecard to use **WiFi only**, because LTE is not in use yet. WiFi credentials are kept on the Notecard, and the device can optionally supply them from `settings.toml`.
- Configure the Notecard to associate with a Notehub project. Queue each batch summary as a Note in an outbound Notefile, and let the Notecard forward it to Notehub.
- Read the runtime settings (Notehub product UID, polling interval, batch size) from `settings.toml` on the device.
- Replace the current blink-test `code.py` on the CIRCUITPY drive. Keep the device code in the repo and mirror the `D:\` layout.

## Capabilities

### New Capabilities
- `sensor-sampling`: the replaceable sensor source and the basic simulated sensor, the configurable polling rate, and how readings and positions are collected into fixed-size batches.
- `position-simulation`: the simulated GNSS receiver and sensor depth, including the geographic area on the Klamath River at Orleans, elevation, depth, and slow-movement limits.
- `sample-statistics`: the sensor-independent summary computed over a batch, meaning reading statistics (count, mean, standard deviation) and the location centroid, including edge cases.
- `notehub-reporting`: Notecard setup and delivery of batch summaries to Notehub, including the Note format and behavior when the Notecard is unavailable.

### Modified Capabilities
<!-- None: there are no existing specs. -->

## Impact

- **Device code:** a new `code.py` and supporting modules on the CIRCUITPY drive (`D:\`). The blink test is replaced.
- **Dependencies:** Blues `note-python` (`notecard` package), copied into `D:\lib\`.
- **Configuration:** new keys in `D:\settings.toml`, including the Notehub product UID, which the user must supply, and optionally the WiFi SSID and password. The repo gets a `settings.toml.example` with placeholders, and `.gitignore` excludes the real file.
- **External systems:** a Notehub project must exist so the Notecard can be claimed. Summaries are sent over WiFi only through the Notecard. LTE stays disabled for now.
- **Repo:** the first committed source code. The pure-logic modules get host-side unit tests that run under CPython on the PC.

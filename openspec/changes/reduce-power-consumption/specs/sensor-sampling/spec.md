# Spec Delta

## MODIFIED Requirements

### Requirement: Polling rate is configurable
The device SHALL poll the sensor source and the position source once per poll interval, from the `POLL_INTERVAL_S` setting in seconds. It SHALL default to 15 s (four samples a minute) when absent or invalid, and values below 0.1 s SHALL be treated as 0.1 s.

#### Scenario: Default interval
- **WHEN** `POLL_INTERVAL_S` is not set in `settings.toml`
- **THEN** the device polls four times a minute, with polls 15 s apart to within 2 s

#### Scenario: Configured interval
- **WHEN** `POLL_INTERVAL_S` is set to `60`
- **THEN** the device polls about once every 60 seconds

#### Scenario: Interval too small
- **WHEN** `POLL_INTERVAL_S` is set to `0.01`
- **THEN** the device polls about once every 0.1 seconds, without powering off between polls

#### Scenario: Notecard I/O does not stretch the interval
- **WHEN** sending a batch summary takes part of an interval
- **THEN** the next poll still starts about one interval after the previous poll started

### Requirement: Samples are collected into fixed-size batches
Each sample SHALL pair one sensor reading with the position fix and sensor depth from the same poll. The device SHALL collect samples until a batch holds `SAMPLES_PER_BATCH` samples (default 20, values below 2 treated as 2), then hand the batch off for summarization and start a new, empty batch.

#### Scenario: Batch completes
- **WHEN** `SAMPLES_PER_BATCH` is not set and the 20th sample in the current batch is polled
- **THEN** the 20 samples are handed off as one batch and the next sample starts a new batch

#### Scenario: Batch size too small
- **WHEN** `SAMPLES_PER_BATCH` is set to `1`
- **THEN** the device uses a batch size of 2

#### Scenario: Sample pairs reading with position
- **WHEN** a sample is added to a batch
- **THEN** it contains the reading, latitude, longitude, elevation and depth from the same poll

#### Scenario: No sample is shared between batches
- **WHEN** two consecutive batches are completed
- **THEN** no sample appears in both batches

# Spec Delta

## Purpose

Defines how the device obtains sensor readings through a replaceable sensor source (a basic simulated sensor now, a single ADC input later), polls it at a configured rate, and collects readings with their positions into fixed-size batches.

## ADDED Requirements

### Requirement: Sensor source provides readings and identity
A sensor source SHALL return one finite floating-point reading per poll and SHALL expose a constant sensor type, make and model. The rest of the device (batching, statistics, geo calculations, reporting) SHALL depend only on this, so a sensor source can be replaced without changing them.

#### Scenario: Poll returns a numeric reading
- **WHEN** the sensor source is polled
- **THEN** it returns a single finite float

#### Scenario: Replacing the sensor source
- **WHEN** the simulated sensor is replaced by another source that provides readings and identity, such as a single ADC input
- **THEN** batching, statistics, geo calculations and reporting work unchanged, and the Note carries the new source's identity

### Requirement: Simulated sensor is basic
The simulated sensor SHALL return a nominal value plus small bounded random noise on each poll and use no hardware. Its identity SHALL be type `water_temperature`, make `Simulated`, model `SIM-WT-100`, with a nominal 14.0 and noise of at most ±0.5.

#### Scenario: Readings vary within bounds
- **WHEN** the simulated sensor is polled 100 times
- **THEN** every reading is between 13.5 and 14.5, and at least two readings differ

#### Scenario: Identity is stable
- **WHEN** the simulated sensor's type, make and model are read multiple times
- **THEN** they are always `water_temperature`, `Simulated` and `SIM-WT-100`

### Requirement: Polling rate is configurable
The device SHALL poll the sensor source and the position source once per poll interval, from the `POLL_INTERVAL_S` setting in seconds. It SHALL default to 1 s when absent or invalid, and values below 0.1 s SHALL be treated as 0.1 s.

#### Scenario: Default interval
- **WHEN** `POLL_INTERVAL_S` is not set in `settings.toml`
- **THEN** the device polls about once per second

#### Scenario: Configured interval
- **WHEN** `POLL_INTERVAL_S` is set to `5`
- **THEN** the device polls about once every 5 seconds

#### Scenario: Interval too small
- **WHEN** `POLL_INTERVAL_S` is set to `0.01`
- **THEN** the device polls about once every 0.1 seconds

#### Scenario: Notecard I/O does not stretch the interval
- **WHEN** sending a batch summary takes part of an interval
- **THEN** the next poll still starts about one interval after the previous poll started

### Requirement: Samples are collected into fixed-size batches
Each sample SHALL pair one sensor reading with the position fix and sensor depth from the same poll. The device SHALL collect samples until a batch holds `SAMPLES_PER_BATCH` samples (default 10, values below 2 treated as 2), then hand the batch off for summarization and start a new, empty batch.

#### Scenario: Batch completes
- **WHEN** `SAMPLES_PER_BATCH` is 10 and the 10th sample in the current batch is polled
- **THEN** the 10 samples are handed off as one batch and the next sample starts a new batch

#### Scenario: Batch size too small
- **WHEN** `SAMPLES_PER_BATCH` is set to `1`
- **THEN** the device uses a batch size of 2

#### Scenario: Sample pairs reading with position
- **WHEN** a sample is added to a batch
- **THEN** it contains the reading, latitude, longitude, elevation and depth from the same poll

#### Scenario: No sample is shared between batches
- **WHEN** two consecutive batches are completed
- **THEN** no sample appears in both batches

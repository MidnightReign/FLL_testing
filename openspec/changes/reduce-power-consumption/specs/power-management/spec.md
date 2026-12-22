# Spec Delta

## Purpose

Keeps the energy used by the microcontroller, sensor and Notecard low between samples, without losing collected data or the ability to develop on the bench.

## ADDED Requirements

### Requirement: The microcontroller is powered off between samples
After each sample, the device SHALL ask the Notecard to remove the microcontroller's power until the next sample is due.

#### Scenario: Normal cycle
- **WHEN** a sample has been taken, the `FEATHER_EN` switch is at `N_ATTN` and the poll interval is 15 s
- **THEN** the Swan is unpowered until the Notecard restores power for the next sample

### Requirement: Collected data survives power-off
The partial batch, the batch counter and the elapsed running time SHALL be preserved while the microcontroller is unpowered. If the saved state is missing or unreadable, the device SHALL log it, start an empty batch and keep running.

#### Scenario: Batch spans many power cycles
- **WHEN** 20 samples are taken, each in a separate power cycle
- **THEN** one summary with `n` = 20 is produced from those samples, and `batch` is one higher than in the previous summary

#### Scenario: Saved state is corrupt
- **WHEN** the device wakes and the saved state cannot be decoded
- **THEN** it logs the problem, starts an empty batch and takes a sample

### Requirement: The device keeps working when power is not removed
If the microcontroller is still powered after asking to be switched off, or the request fails, the device SHALL sleep on the microcontroller for the rest of the interval and continue sampling with its state intact.

#### Scenario: Bench setup
- **WHEN** the `FEATHER_EN` switch is at `ON`
- **THEN** the device samples every interval, the serial console stays available and a summary is produced every 20 samples

#### Scenario: Notecard does not accept the request
- **WHEN** the sleep request returns an error
- **THEN** the error is printed and sampling continues at the configured interval

### Requirement: The Notecard runs in a low-power configuration
The device SHALL configure the Notecard for periodic syncing with inbound checks no more often than once a day, and SHALL disable its accelerometer and GPS.

#### Scenario: Configuration applied
- **WHEN** the device cold-starts
- **THEN** the Notecard is in periodic mode with a daily inbound period, and motion tracking and location are off

### Requirement: Notecard configuration is not repeated on every wake
The device SHALL apply its Notecard configuration on a cold start and after the settings change, and SHALL NOT reapply it on an ordinary wake from power-off.

#### Scenario: Ordinary wake
- **WHEN** the device wakes with valid saved state and unchanged settings
- **THEN** no configuration requests are sent to the Notecard

#### Scenario: Settings changed
- **WHEN** a setting that affects the Notecard differs from the one the saved state was made with
- **THEN** the configuration is applied again

### Requirement: The sensor settles before it is read
After power-up the device SHALL wait the settle time before reading the sensor. The time is set by `SENSOR_SETTLE_MS` and SHALL default to 500 ms.

#### Scenario: Read after wake
- **WHEN** the device wakes and `SENSOR_SETTLE_MS` is not set
- **THEN** the sensor is read no sooner than 500 ms after the program starts

#### Scenario: Configured settle time
- **WHEN** `SENSOR_SETTLE_MS` is set to `1000`
- **THEN** the sensor is read no sooner than 1 s after the program starts

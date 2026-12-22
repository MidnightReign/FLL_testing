# Spec Delta

## ADDED Requirements

### Requirement: Each summary is transmitted when it is queued
The device SHALL request an immediate sync for each batch summary, so that with default settings one summary is transmitted every five minutes.

#### Scenario: Default cadence
- **WHEN** the device runs for 30 minutes with default settings and WiFi available
- **THEN** Notehub receives 6 `sensor_stats.qo` events (allowing one either way), about five minutes apart, each with `n` = 20

#### Scenario: WiFi unavailable
- **WHEN** a summary is queued while no WiFi network is reachable
- **THEN** it stays on the Notecard and is delivered after WiFi returns

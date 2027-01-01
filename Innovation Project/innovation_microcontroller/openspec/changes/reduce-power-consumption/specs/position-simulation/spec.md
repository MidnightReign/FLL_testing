# Spec Delta

## ADDED Requirements

### Requirement: Simulated track continues across power-off
The simulated position SHALL be computed from the total elapsed running time, including time spent powered off, so that it does not return to the start of the track when the device wakes.

#### Scenario: Wake after sleeping
- **WHEN** the device has slept and woken 20 times at a 30 s interval
- **THEN** the noise-free position is that of a receiver that has drifted for about 10 minutes

#### Scenario: Cold start
- **WHEN** the device starts with no saved state
- **THEN** the track begins at its start point

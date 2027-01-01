# Spec Delta

## Purpose

Provides a simulated deployment position for each reading. This covers a GNSS receiver floating on the Klamath River at Orleans, California (latitude, longitude, elevation) and the sensor's depth below it, so location handling can be developed without GNSS hardware and independently of the sensor source.

## ADDED Requirements

### Requirement: Position source reports a fix and sensor depth when polled
The device SHALL provide a simulated position source that returns, on each poll, latitude and longitude in decimal degrees (WGS84), receiver elevation in meters above mean sea level, and sensor depth in meters below that elevation.

#### Scenario: Fix contents
- **WHEN** the position source is polled
- **THEN** it returns finite values for latitude, longitude, elevation and depth

### Requirement: Positions stay on the Klamath River at Orleans
Every simulated fix SHALL fall within the bounding box latitude 41.300° to 41.322° N and longitude 123.537° to 123.522° W, and its underlying true track SHALL follow the river channel rather than crossing land. The track SHALL cover about 2.5 km of river, from the Orleans bridge (USGS gage 11523000) upstream, where the USGS 2018 topobathymetric survey provides bed elevations.

#### Scenario: Long run stays in the area
- **WHEN** the position source is polled once per simulated second for 24 simulated hours
- **THEN** every returned fix lies within the bounding box

### Requirement: Simulated receiver moves slowly
The receiver's true (noise-free) position SHALL move no faster than 0.25 m/s horizontally. Fixes SHALL include small random measurement noise of at most 3 m horizontally and 3 m vertically.

#### Scenario: Speed limit on the true track
- **WHEN** the true position is sampled at two times 60 simulated seconds apart
- **THEN** the horizontal distance between them is at most 15 m

#### Scenario: Fix noise is bounded
- **WHEN** a fix is compared with the true position at the same instant
- **THEN** the horizontal difference is at most 3 m and the vertical difference is at most 3 m

### Requirement: Elevation reflects a receiver floating at the river surface
Elevation SHALL represent a receiver antenna about 1 m above the river surface (NAVD88), following the water-surface slope along the track, from about 109.4 m at Orleans to about 113.4 m at the upstream end. The true elevation SHALL stay within 110 m to 115 m and change slowly.

#### Scenario: Elevation range
- **WHEN** the position source is polled over 24 simulated hours
- **THEN** every noise-free elevation is between 110 m and 115 m

### Requirement: Sensor depth is realistic for the local river depth
The position source SHALL model the local water depth along the track from USGS bathymetry of the Klamath River at low flow, between 0.6 m and 4 m. The sensor depth SHALL be about mid-column, at least 0.3 m below the surface and at least 0.3 m above the riverbed.

#### Scenario: Water depth range
- **WHEN** the position source is polled once per simulated second for 24 simulated hours
- **THEN** every modeled local water depth is between 0.6 m and 4 m

#### Scenario: Sensor stays above the riverbed
- **WHEN** any fix is produced
- **THEN** the sensor depth is at least 0.3 m and at most the local water depth minus 0.3 m

### Requirement: Sensor depth changes slowly
The noise-free sensor depth SHALL change by no more than 0.05 m per second as the receiver moves.

#### Scenario: Depth rate
- **WHEN** the position source is polled once per simulated second for 24 simulated hours
- **THEN** no two consecutive noise-free sensor depths differ by more than 0.05 m

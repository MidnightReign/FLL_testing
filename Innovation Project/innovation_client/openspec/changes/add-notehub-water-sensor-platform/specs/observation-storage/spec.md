# Spec Delta

## Purpose

Defines durable storage of sensors and their observations and the read API through which the web client and other consumers retrieve and aggregate that data.

## ADDED Requirements

### Requirement: Observations persist across restarts
The system SHALL retain every accepted observation and sensor record across process restarts and machine reboots without operator action.

#### Scenario: Restart keeps data
- **WHEN** the server is stopped and started again
- **THEN** all previously accepted observations are returned by the read API

### Requirement: Sensors are tracked by device
The system SHALL maintain one record per sensor containing device identifier, sensor type, and most recent known location and depth, updated as new observations arrive.

#### Scenario: Sensor first seen
- **WHEN** an observation arrives from an unknown device
- **THEN** a sensor record is created and appears in the sensor list

#### Scenario: Sensor moves
- **WHEN** a later observation reports a different location
- **THEN** the sensor's latest location updates while earlier observations keep their original locations

### Requirement: Observations keep their own position
Each stored observation SHALL retain the latitude, longitude, depth, sensor type, mean, standard deviation, sample count, and measurement time reported with it.

#### Scenario: Profiling sensor at several depths
- **WHEN** one device reports readings at 1 m, 3 m, and 5 m
- **THEN** all three are stored and retrievable with their individual depths

### Requirement: Sensor list API
The system SHALL provide a read endpoint returning sensors as JSON, filterable by sensor type and geographic bounding box.

#### Scenario: Filter by type
- **WHEN** a client requests sensors of type "temperature"
- **THEN** only sensors of that type are returned

#### Scenario: Filter by bounding box
- **WHEN** a client supplies a bounding box
- **THEN** only sensors whose latest location lies inside it are returned

### Requirement: Observation query API
The system SHALL provide a read endpoint returning observations filtered by time range, sensor type, device, depth range, and bounding box, with a bounded page size and paging.

#### Scenario: Time range filter
- **WHEN** a client requests observations between two timestamps
- **THEN** only observations within that range are returned, ordered by time

#### Scenario: Result cap
- **WHEN** a request matches more rows than the maximum page size
- **THEN** the response contains at most the maximum and indicates how to fetch the next page

### Requirement: Time-bucketed aggregation
The system SHALL provide a read endpoint that returns observations aggregated into time buckets (hour, day, week) with combined mean and standard deviation that account for sample counts.

#### Scenario: Daily aggregation
- **WHEN** a client requests daily aggregates for a sensor
- **THEN** each day returns one record with combined mean, combined standard deviation, and total sample count

### Requirement: Transect profile API
The system SHALL provide a read endpoint that, given a line between two coordinates, a buffer distance, and a time window, returns observations projected onto that line as distance-along-line and depth.

#### Scenario: Observations near the line
- **WHEN** a client requests a transect with a 200 m buffer
- **THEN** only observations within 200 m of the line are returned, each with its distance along the line

### Requirement: Read API is open on the network, writes are not
Read endpoints SHALL NOT require the ingest secret, and no read endpoint SHALL modify data.

#### Scenario: Anonymous read
- **WHEN** a client requests the sensor list without credentials
- **THEN** the system returns the data

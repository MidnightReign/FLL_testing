# Spec Delta

## MODIFIED Requirements

### Requirement: Observation query API
The system SHALL provide a read endpoint returning observations filtered by time range, sensor type, one or more devices, depth range, and bounding box, with a bounded page size and paging. A single device identifier SHALL continue to be accepted as before.

#### Scenario: Time range filter
- **WHEN** a client requests observations between two timestamps
- **THEN** only observations within that range are returned, ordered by time

#### Scenario: Result cap
- **WHEN** a request matches more rows than the maximum page size
- **THEN** the response contains at most the maximum and indicates how to fetch the next page

#### Scenario: Several devices
- **WHEN** a client requests observations for devices "a" and "c"
- **THEN** only observations from those two devices are returned

#### Scenario: Too many devices
- **WHEN** a client lists more devices than the allowed maximum
- **THEN** the request is rejected with a clear error

### Requirement: Time-bucketed aggregation
The system SHALL provide a read endpoint that returns observations aggregated into time buckets (hour, day, week) with combined mean and standard deviation that account for sample counts, accepting the same device filter as the observation query. On request, it SHALL return separate buckets for each device and depth.

#### Scenario: Daily aggregation
- **WHEN** a client requests daily aggregates for a sensor
- **THEN** each day returns one record with combined mean, combined standard deviation, and total sample count

#### Scenario: Grouped by device and depth
- **WHEN** a client requests hourly aggregates for two devices, grouped by device and depth, and one device reports at two depths
- **THEN** the response contains three separate series, each identified by device and depth

## ADDED Requirements

### Requirement: Per-sensor summary API
The system SHALL provide a read endpoint that, for the same filters as the observation query, returns one summary per device, sensor type and depth. Each summary SHALL give the reading count, minimum, maximum and combined mean of the reading means, the combined standard deviation, and the first and last reading times.

#### Scenario: Summary values
- **WHEN** a device has temperature readings with means 10, 12 and 14 at 2 m in the requested range
- **THEN** its summary reports count 3, minimum 10, maximum 14, mean 12, and the first and last times

### Requirement: CSV export API
The system SHALL provide a read endpoint that returns all observations matching the observation-query filters as a single UTF-8 CSV download, without page-size paging. Rows SHALL be in time order, up to a documented maximum row count. A response cut off by that limit SHALL say so.

#### Scenario: Export
- **WHEN** a client requests a CSV export for two devices over 7 days
- **THEN** the response is a CSV file with a header row and one row per matching observation, in time order

#### Scenario: Export too large
- **WHEN** the filters match more rows than the export maximum
- **THEN** the export contains the maximum number of rows and indicates that it was truncated

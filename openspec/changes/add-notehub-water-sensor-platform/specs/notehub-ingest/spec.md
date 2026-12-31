# Spec Delta

## Purpose

Defines how the server accepts sensor readings posted by a Blues Notehub route, so that only authentic, well-formed readings enter the system exactly once.

## ADDED Requirements

### Requirement: Ingest endpoint accepts Notehub POSTs
The system SHALL expose an HTTP POST endpoint that accepts a JSON body from a Notehub route and responds with a 2xx status once the reading is durably stored.

#### Scenario: Valid reading accepted
- **WHEN** a POST with a valid token and a well-formed reading is received
- **THEN** the system stores the reading and responds 2xx

#### Scenario: Non-POST method rejected
- **WHEN** a GET is sent to the ingest endpoint
- **THEN** the system responds 405 and stores nothing

### Requirement: Ingest requests are authenticated
The system SHALL require a configured shared secret in a request header on the ingest endpoint and SHALL reject requests without a matching secret.

#### Scenario: Missing or wrong token
- **WHEN** a POST arrives with no token or an incorrect token
- **THEN** the system responds 401 and stores nothing

#### Scenario: Server has no token configured
- **WHEN** the server starts without a configured ingest secret
- **THEN** it refuses to start and reports that a secret is required

### Requirement: Reading fields are validated
Each reading SHALL include device identifier, timestamp, latitude, longitude, depth, sensor type, and mean value; standard deviation and sample count SHALL be optional. The system MUST reject readings with out-of-range or non-numeric values.

#### Scenario: Missing required field
- **WHEN** a POST omits latitude
- **THEN** the system responds 400 naming the missing field and stores nothing

#### Scenario: Out-of-range coordinates
- **WHEN** a POST has latitude 123.0 or longitude 200.0
- **THEN** the system responds 400 and stores nothing

#### Scenario: Negative standard deviation
- **WHEN** a POST has a standard deviation below zero
- **THEN** the system responds 400 and stores nothing

### Requirement: Notehub event envelope is understood
The system SHALL accept both the native Notehub event envelope (reading in the event body, device and time in the envelope) and a flat reading object, and SHALL normalize both to the same stored form.

#### Scenario: Native envelope
- **WHEN** a POST carries a Notehub event with device ID, `when` timestamp, and body fields
- **THEN** the stored reading uses the envelope device ID and timestamp and the body values

#### Scenario: Body timestamp overrides
- **WHEN** the body contains its own measurement timestamp
- **THEN** the stored reading uses the body timestamp rather than the delivery time

### Requirement: Duplicate deliveries are idempotent
The system SHALL store a reading at most once per device, sensor type, depth, and timestamp, so that Notehub retries do not create duplicates.

#### Scenario: Same event delivered twice
- **WHEN** an identical reading is posted a second time
- **THEN** the system responds 2xx and the stored data is unchanged

### Requirement: Batched readings
The system SHALL accept a JSON array of readings in one POST and process each independently, reporting per-item outcomes.

#### Scenario: Partially invalid batch
- **WHEN** a batch contains three valid readings and one invalid reading
- **THEN** the three valid readings are stored and the response identifies the rejected item and why

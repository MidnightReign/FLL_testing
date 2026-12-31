# Spec Delta

## Purpose

Defines how the platform is packaged and run: one self-contained executable that serves the API, the web client, and its own database on a local server reachable over Tailscale.

## ADDED Requirements

### Requirement: Single executable
The system SHALL be delivered as one executable file that contains the server, API, web client assets, and embedded database engine, requiring no separately installed runtime or database server.

#### Scenario: Run on a clean machine
- **WHEN** the executable is copied to a machine with no other software installed and started
- **THEN** it serves the API and the web client

### Requirement: Runtime configuration
The system SHALL accept configuration of listen address and port, database file path, and ingest secret through command-line flags or environment variables, with documented defaults.

#### Scenario: Custom port and data path
- **WHEN** started with a port and database path
- **THEN** it listens on that port and stores data at that path

#### Scenario: Data directory is created
- **WHEN** the database file does not exist
- **THEN** the system creates it and its schema on first start

### Requirement: Schema upgrades preserve data
When started with a newer version, the system SHALL upgrade an existing database schema in place without losing stored data.

#### Scenario: Upgrade
- **WHEN** a newer executable starts against an older database
- **THEN** the schema is migrated and existing observations remain readable

### Requirement: Works offline from the web client perspective
Web client code and libraries SHALL be served by the executable itself, with no dependency on third-party script or style hosts, so the client loads on a network without internet access. Map base tiles MAY require internet and the client SHALL show a plain background with sensor markers when tiles are unavailable.

#### Scenario: No internet
- **WHEN** a client on an isolated tailnet opens the web client
- **THEN** the page, markers, and charts work and the map shows a plain background

### Requirement: Health and graceful shutdown
The system SHALL provide an unauthenticated health endpoint and, on a termination signal, SHALL finish in-flight requests and close the database cleanly.

#### Scenario: Health check
- **WHEN** a client requests the health endpoint
- **THEN** it returns 200 with the server version

#### Scenario: Stop during ingest
- **WHEN** the process receives a termination signal during a POST
- **THEN** the request completes or fails cleanly and no partial reading is stored

### Requirement: Concurrent, resilient operation
The system SHALL serve reads while ingesting writes and SHALL remain consistent after an abrupt power loss.

#### Scenario: Read during write
- **WHEN** a client reads while observations are being ingested
- **THEN** the read succeeds with a consistent snapshot

#### Scenario: Power loss
- **WHEN** the machine loses power mid-ingest and restarts
- **THEN** the database opens without manual repair and contains only complete readings

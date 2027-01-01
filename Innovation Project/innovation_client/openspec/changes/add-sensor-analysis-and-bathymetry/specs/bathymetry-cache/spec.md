# Spec Delta

## Purpose

Supplies published bed-elevation data for the water around sensors. The server fetches it automatically from public sources, keeps it in its own database so it works offline, and serves it to the web client as water depth.

## ADDED Requirements

### Requirement: Automatic retrieval around sensors
The server SHALL ensure bathymetry is cached for the area within a configurable margin (default 1 km) of every sensor's latest location. It SHALL check at startup and whenever a sensor first appears or moves outside the area already covered. Retrieval SHALL run in the background and SHALL NOT delay ingest or read requests.

#### Scenario: New sensor
- **WHEN** a reading arrives from a sensor in an area with no cached bathymetry
- **THEN** the reading is stored immediately, and bathymetry for the area around the sensor is fetched and cached afterward

#### Scenario: Startup with existing sensors
- **WHEN** the server starts with sensors whose surroundings are not yet cached
- **THEN** it fetches the missing areas in the background while serving requests

### Requirement: Durable cache
Fetched bathymetry SHALL be stored in the server's database, with its source, resolution and fetch time, and SHALL survive restarts. Cached areas SHALL NOT be fetched again unless the user asks for a refresh. The server SHALL serve cached bathymetry when it has no internet connection.

#### Scenario: Restart offline
- **WHEN** the server restarts with no internet connection
- **THEN** bathymetry fetched earlier is still returned by the read API

#### Scenario: No duplicate fetch
- **WHEN** a second sensor appears inside an already cached area
- **THEN** no new request is made to the external source for that area

### Requirement: Configurable sources with fallback
Sources SHALL be configurable as an ordered list. For each area, the server SHALL use the first source that returns valid data and SHALL record which source supplied it. The default order SHALL be a fine-resolution NOAA source, then a global GEBCO-based source. Retrieval SHALL be possible to turn off entirely.

#### Scenario: Fine source lacks coverage
- **WHEN** the first source has no data for an area and the global source does
- **THEN** the area is cached from the global source and labeled with that source and its resolution

#### Scenario: Retrieval turned off
- **WHEN** the operator starts the server with bathymetry retrieval turned off
- **THEN** no outbound requests are made and the client falls back to the sensor-based bottom estimate

### Requirement: Polite and resilient fetching
The server SHALL limit its request rate to each source, SHALL time out stalled requests, and SHALL retry failed areas later with increasing delays. A failure SHALL NOT stop the server or block other areas.

#### Scenario: Source unreachable
- **WHEN** the source cannot be reached
- **THEN** the area is marked as pending retry, other features keep working and the status endpoint reports the failure

#### Scenario: Recovery
- **WHEN** the source becomes reachable again
- **THEN** pending areas are fetched on a later retry without restarting the server

### Requirement: Elevation converted to water depth
Bathymetry SHALL be reported as water depth in metres, positive downward, below a water-surface reference level. By default the reference SHALL be estimated from sensors that report a bottom depth and fall back to mean sea level. The operator SHALL be able to override the reference level. Every response SHALL state which reference was used.

#### Scenario: Coastal default
- **WHEN** no sensor in an area reports a bottom depth and no override is set
- **THEN** depth is computed below mean sea level and the response says so

#### Scenario: Calibrated from sensors
- **WHEN** sensors in an area report bottom depths
- **THEN** the reference level is chosen so the bathymetric depths at those sensors best match their reported bottom depths, and the response says the level was estimated from sensors

#### Scenario: Dry or no-bathymetry cells
- **WHEN** a cell's bed elevation is at or above the reference level
- **THEN** the cell is reported as having no water depth instead of a negative depth

### Requirement: Bathymetry read API
The server SHALL provide endpoints without credentials that return: cached depth for a bounding box as a regular grid; a depth profile sampled along a line between two coordinates; and cache status listing areas with their source, resolution, fetch time and state. A request outside cached areas SHALL return an empty result and SHALL NOT trigger a fetch.

#### Scenario: Profile along a transect
- **WHEN** the client requests a depth profile for a line that lies within cached areas
- **THEN** the response contains depths at evenly spaced distances along the line, with source, resolution and reference level

#### Scenario: Uncached area
- **WHEN** the client requests a grid for a box with no cached data
- **THEN** the response is empty with a clear indication that no bathymetry is available there

#### Scenario: Request size limit
- **WHEN** a grid request covers more cells than the maximum
- **THEN** the server returns a resampled coarser grid or a clear error instead of an unbounded response

### Requirement: Manual refresh
The operator SHALL be able to force the server to fetch cached areas again. A refresh request SHALL require the ingest secret, because it causes outbound requests and database writes.

#### Scenario: Refresh without the secret
- **WHEN** a client requests a refresh without the ingest secret
- **THEN** the request is rejected and nothing is fetched

#### Scenario: Refresh with the secret
- **WHEN** a client requests a refresh with the ingest secret
- **THEN** cached areas are queued for refetching and the old data is served until new data replaces it

### Requirement: Attribution
Wherever bathymetry is shown, the client SHALL display the data source's required attribution.

#### Scenario: Attribution shown
- **WHEN** the map bathymetry layer or a bathymetry-based bottom is shown
- **THEN** the source name and attribution text are visible in that view

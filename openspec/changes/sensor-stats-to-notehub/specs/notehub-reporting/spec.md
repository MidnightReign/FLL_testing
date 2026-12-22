# Spec Delta

## Purpose

Delivers each batch summary from the microcontroller to Notehub through the Notecard. It covers Notecard setup, the Note format, the handling of configuration secrets, and behavior when the Notecard is unavailable.

## ADDED Requirements

### Requirement: Notecard is associated with the configured Notehub project
At startup the device SHALL configure the Notecard with the Notehub product UID from the `NOTEHUB_PRODUCT_UID` setting, so that queued Notes are delivered to that project.

#### Scenario: Product UID configured
- **WHEN** the device starts with `NOTEHUB_PRODUCT_UID` set
- **THEN** the Notecard is configured with that product UID before any summary is sent

#### Scenario: Product UID missing
- **WHEN** the device starts without `NOTEHUB_PRODUCT_UID`
- **THEN** the device reports a clear configuration error on the serial console and sends no summaries

### Requirement: Notecard uses WiFi only
At startup the device SHALL restrict the Notecard's transport to WiFi, so the Notecard never connects over LTE, even when WiFi is unavailable.

#### Scenario: Transport restricted at startup
- **WHEN** the device starts
- **THEN** the Notecard's transport method is set to WiFi only before any summary is sent

#### Scenario: WiFi unavailable
- **WHEN** no configured WiFi network is reachable
- **THEN** the Notecard does not fall back to LTE, and queued Notes stay on the Notecard until WiFi is available

### Requirement: Each batch summary is queued as an outbound Note
For every completed batch, the device SHALL add one Note to the outbound Notefile `sensor_stats.qo`. Its body SHALL contain the summary and sensor identity fields defined below, plus `batch`, a counter that increases by one per summary since boot.

#### Scenario: Summary sent
- **WHEN** the 3rd batch since boot produces `n` = 10, `mean` = 14.2, `std` = 0.4 and centroid (45.61012, -121.18976, 24.1 m, depth 5.3 m)
- **THEN** a Note is added to `sensor_stats.qo` with body `{"sensor_type": "water_temperature", "make": "Simulated", "model": "SIM-WT-100", "n": 10, "mean": 14.2, "std": 0.4, "lat": 45.61012, "lon": -121.18976, "elev_m": 24.1, "depth_m": 5.3, "batch": 3}`

#### Scenario: Location precision in the Note
- **WHEN** a Note body is built
- **THEN** `lat` and `lon` are JSON numbers in decimal degrees, accurate to the device's float resolution (about 2 m), and `elev_m` and `depth_m` are JSON numbers rounded to 2 decimal places

#### Scenario: Summary reaches Notehub
- **WHEN** the Notecard has connectivity and its next sync completes after a summary was queued
- **THEN** the corresponding event appears in the Notehub project for the `sensor_stats.qo` Notefile

### Requirement: Secrets are not stored in source code
The Notehub product UID and any WiFi credentials SHALL be read at runtime from the device's `settings.toml`. They SHALL NOT appear in source files committed to the repository.

#### Scenario: Repository contents
- **WHEN** the repository is inspected
- **THEN** it contains no product UID or WiFi password values, only placeholder keys in an example settings file

### Requirement: Optional WiFi credentials are applied only when they differ
When `WIFI_SSID` and `WIFI_PASSWORD` are both set, the device SHALL send them to the Notecard only if the Notecard's configured SSID differs. When they are absent, the device SHALL leave the Notecard's stored WiFi configuration unchanged.

#### Scenario: Credentials absent
- **WHEN** `WIFI_SSID` is not set
- **THEN** the device does not change the Notecard's WiFi configuration

#### Scenario: Credentials already applied
- **WHEN** `WIFI_SSID` matches the SSID the Notecard already has configured
- **THEN** the device does not resend the WiFi credentials

### Requirement: Notecard failures do not stop sampling
If the Notecard does not respond or returns an error, the device SHALL log the failure on the serial console and continue sampling and summarizing. Summaries that fail to queue MAY be dropped.

#### Scenario: Notecard unreachable
- **WHEN** a summary is ready but the Notecard does not respond on I2C
- **THEN** an error is printed to the serial console and the device continues collecting the next batch

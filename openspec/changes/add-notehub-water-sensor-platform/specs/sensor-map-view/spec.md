# Spec Delta

## Purpose

Defines the interactive 2D map through which citizen scientists see where sensors are and explore their readings over space and time.

## ADDED Requirements

### Requirement: Map displays sensors
The web client SHALL show a pannable, zoomable map with a marker for each sensor at its latest location, initially fitted to all sensors.

#### Scenario: Initial load
- **WHEN** a user opens the web client
- **THEN** the map shows a marker for every sensor and is framed to include them all

#### Scenario: No data yet
- **WHEN** there are no sensors
- **THEN** the map shows an empty-state message explaining that no data has arrived

### Requirement: Markers encode the reading
Markers SHALL be colored by the selected sensor type's most recent mean value using a legend, and SHALL visually indicate stale sensors that have not reported recently.

#### Scenario: Legend shown
- **WHEN** a sensor type is selected
- **THEN** a legend maps the color scale to values and units

#### Scenario: Stale sensor
- **WHEN** a sensor's last report is older than the staleness threshold
- **THEN** its marker is shown in a distinct stale style

### Requirement: Sensor detail on selection
Selecting a marker SHALL show the sensor's identifier, type, latest mean and standard deviation with units, depth, last report time, and a time-series chart of its history.

#### Scenario: Select a sensor
- **WHEN** a user clicks a marker
- **THEN** a detail panel shows the latest values and a history chart with a standard-deviation band

#### Scenario: Chart range
- **WHEN** a user changes the chart time range
- **THEN** the chart updates to the chosen range

### Requirement: Filters
The map SHALL let users filter by sensor type, time window, and depth range, and the markers SHALL update without a page reload.

#### Scenario: Time window
- **WHEN** a user selects "last 7 days"
- **THEN** markers and values reflect only observations in that window

### Requirement: Time playback
The map SHALL provide a time slider with play/pause that steps the displayed values through history.

#### Scenario: Scrub
- **WHEN** a user drags the slider to an earlier time
- **THEN** markers show values as of that time

### Requirement: Link to cross-section
The map SHALL let a user draw a line (transect) and open the bathymetric cross-section view for it.

#### Scenario: Draw transect
- **WHEN** a user draws a line across the map and chooses to view the cross-section
- **THEN** the cross-section view opens for that line

### Requirement: Usable on phones and without training
The map view SHALL be usable on a phone-width screen with touch gestures and SHALL provide plain-language labels and a short in-page explanation of what is shown.

#### Scenario: Touch interaction
- **WHEN** a user pinches and drags on a touch device
- **THEN** the map zooms and pans

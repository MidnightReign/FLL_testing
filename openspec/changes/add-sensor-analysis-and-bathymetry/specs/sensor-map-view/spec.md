# Spec Delta

## MODIFIED Requirements

### Requirement: Markers encode the reading
Markers SHALL be colored by the selected sensor type's most recent mean value, using the color scale and palette chosen by the user (see color-scale controls), with a legend. Markers SHALL visually indicate stale sensors that have not reported recently.

#### Scenario: Legend shown
- **WHEN** a sensor type is selected
- **THEN** a legend maps the color scale to values and units, and shows the current limit mode

#### Scenario: Stale sensor
- **WHEN** a sensor's last report is older than the staleness threshold
- **THEN** its marker is shown in a distinct stale style

#### Scenario: User scale applied
- **WHEN** the user changes the color limits or palette
- **THEN** markers and legend update immediately without reloading data

## ADDED Requirements

### Requirement: Bathymetry layer on the map
The map SHALL offer a layer, off by default, that shades cached water depth around sensors with its own depth legend. The layer SHALL include source attribution, SHALL let sensor markers remain visible and selectable, and SHALL explain when no bathymetry is available for the visible area.

#### Scenario: Turn on layer
- **WHEN** a user turns on the bathymetry layer over an area with cached data
- **THEN** shaded depths appear beneath the markers with a depth legend and source attribution

#### Scenario: No coverage
- **WHEN** the layer is on but no bathymetry is cached for the visible area
- **THEN** a note says no bathymetry is available here and the map otherwise works normally

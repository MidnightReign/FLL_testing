# Spec Delta

## Purpose

Lets users choose a set of sensors to study, either by drawing on the map or from a list, and keeps that choice consistent across the map, cross-section, and analysis views.

## ADDED Requirements

### Requirement: Toggle sensors on the map
In selection mode, tapping or clicking a sensor marker SHALL add it to the selection if absent and remove it if present, without opening the single-sensor detail panel.

#### Scenario: Add and remove by tapping
- **WHEN** a user in selection mode taps an unselected marker, then taps it again
- **THEN** the sensor is selected after the first tap and deselected after the second

#### Scenario: Normal mode unchanged
- **WHEN** selection mode is off and a user taps a marker
- **THEN** the single-sensor detail panel opens as before and the selection does not change

### Requirement: Lasso selection on the map
The map SHALL let users draw a freehand closed shape with mouse or touch and select every displayed sensor whose marker lies inside it. A modifier or on-screen option SHALL let the shape remove sensors from the selection instead of adding them.

#### Scenario: Lasso adds sensors
- **WHEN** a user draws a lasso around three markers
- **THEN** those three sensors are added to the selection and any earlier selection is kept

#### Scenario: Lasso removes sensors
- **WHEN** a user chooses "remove" and draws a lasso around two selected markers
- **THEN** those two sensors are removed from the selection

#### Scenario: Touch lasso does not pan
- **WHEN** a user drags a finger in lasso mode on a phone
- **THEN** the shape is drawn and the map does not pan

### Requirement: Sensor list selection
The client SHALL provide a searchable list of sensors with a checkbox for each. Each entry SHALL show the device identifier, measurement types and last report time. The list SHALL offer "select all shown" and "clear".

#### Scenario: Search and select
- **WHEN** a user types part of a device identifier and ticks a result
- **THEN** the list narrows to matching sensors and the ticked sensor is added to the selection

#### Scenario: Select all shown
- **WHEN** a user filters the list and chooses "select all shown"
- **THEN** every sensor currently listed is selected and unlisted sensors are unchanged

### Requirement: Selection is visible and shared
Selected sensors SHALL be visually distinct on the map in a way that does not rely on color alone. A selection count with a clear action SHALL be shown, and the same selection SHALL apply in the map, cross-section, and analysis views.

#### Scenario: Count and clear
- **WHEN** four sensors are selected
- **THEN** the interface shows "4 selected", and choosing clear empties the selection and removes the highlight

#### Scenario: Switching views
- **WHEN** a user selects sensors on the map and opens the analysis view
- **THEN** the analysis view uses exactly those sensors

### Requirement: Selection identifies devices
The selection SHALL hold device identifiers, so a selected device contributes its readings for whichever measurement type is chosen, at every depth it reports.

#### Scenario: Change measurement
- **WHEN** a device reporting temperature and turbidity is selected and the user switches from temperature to turbidity
- **THEN** the device stays selected and its turbidity readings are used

### Requirement: Selection persists in the browser
The selection SHALL survive a page reload in the same browser. On load, identifiers of devices that no longer exist SHALL be dropped silently. If browser storage is unavailable, the app SHALL still work with an empty selection.

#### Scenario: Reload
- **WHEN** a user selects sensors and reloads the page
- **THEN** the same sensors are selected

#### Scenario: Storage blocked
- **WHEN** browser storage is unavailable
- **THEN** selection still works for the session and no error is shown

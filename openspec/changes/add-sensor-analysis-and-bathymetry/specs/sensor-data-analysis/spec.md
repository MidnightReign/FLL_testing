# Spec Delta

## Purpose

Gives citizen scientists one place to compare, summarize, and export readings from a chosen set of sensors under the same measurement, time, and depth filters used elsewhere in the app.

## ADDED Requirements

### Requirement: Analysis view uses selection and filters
The client SHALL provide a Data analysis view. Its contents SHALL reflect only the selected sensors and the current measurement type, time period and depth range, and SHALL update without a page reload when any of these changes.

#### Scenario: Filters applied
- **WHEN** two sensors are selected, the measurement is temperature and the time period is the last 7 days
- **THEN** every part of the analysis view shows only those two sensors' temperature readings from the last 7 days

#### Scenario: Nothing selected
- **WHEN** the analysis view opens with no sensors selected
- **THEN** it explains how to select sensors and offers a shortcut to the selection tools instead of showing empty charts

#### Scenario: Selected sensors lack the measurement
- **WHEN** none of the selected sensors report the chosen measurement in the time period
- **THEN** the view says so and names the measurements the selected sensors do report

### Requirement: Overlaid time-series chart
The view SHALL show one time-series chart with a separate, labeled line for each selected sensor and depth level. Lines SHALL be distinguishable by more than color alone. A depth level groups a sensor's depths that lie less than 1 m apart, so small changes in reported depth between readings do not create separate lines.

#### Scenario: Multiple sensors
- **WHEN** three sensors, one of them reporting at two depths, are selected
- **THEN** the chart shows four labeled lines on a shared time axis with the measurement's unit

#### Scenario: Drifting reported depth
- **WHEN** one selected sensor reports depths that vary between 5.5 m and 7.7 m with no gap of 1 m or more
- **THEN** the chart shows a single line for that sensor and the summary table shows a single row with the depth range

#### Scenario: Hide a line
- **WHEN** a user turns off one line from the chart key
- **THEN** that line is hidden and the vertical axis rescales to the remaining lines

### Requirement: Averaging over long ranges
When the readings in range exceed a display threshold, the chart SHALL show hourly, daily, or weekly averages instead of raw readings and SHALL state which. The user SHALL be able to override the choice.

#### Scenario: Long range
- **WHEN** the time period is "All time" and the selected sensors have more readings than the threshold
- **THEN** the chart shows averaged values and a label such as "Daily averages"

#### Scenario: Manual averaging
- **WHEN** a user chooses "Hourly" averaging
- **THEN** the chart redraws with hourly averages

### Requirement: Summary statistics table
The view SHALL show a table with one row per selected sensor and depth level. Each row SHALL give the number of readings, minimum, maximum, mean, combined standard deviation, first reading time and last reading time over the filtered range, with units.

#### Scenario: Table values
- **WHEN** a sensor has readings with means 10, 12 and 14 in range
- **THEN** its row shows count 3, minimum 10, maximum 14 and mean 12, with the unit

#### Scenario: Sort table
- **WHEN** a user activates a column header
- **THEN** the rows sort by that column, and activating it again reverses the order

### Requirement: Depth profile chart
For selected sensors that report at two or more depths, the view SHALL show a chart of value against depth, with depth increasing downward, as of the current time-bar position. Each sensor SHALL appear as a labeled line and each reading's standard deviation SHALL be shown.

#### Scenario: Profiler shown
- **WHEN** a selected profiler has readings at 1, 3 and 5 m
- **THEN** the profile chart shows its value at each depth, joined by a line, with depth increasing downward

#### Scenario: No profilers
- **WHEN** no selected sensor reports more than one depth
- **THEN** the profile chart area explains that profiles need sensors that measure at several depths

#### Scenario: Time bar moves
- **WHEN** the user moves the time bar to an earlier time
- **THEN** the profile chart shows each depth's latest reading at or before that time

### Requirement: CSV download
The view SHALL offer a download of the filtered readings for the selected sensors as a CSV file. The file SHALL have a header row, ISO 8601 UTC times, and columns for device, measurement type, unit, time, latitude, longitude, depth, mean, standard deviation, sample count and reported bottom depth.

#### Scenario: Download
- **WHEN** a user chooses "Download CSV" with two sensors selected and a 7-day period
- **THEN** the browser saves a CSV file containing every matching reading for those two sensors in those 7 days, in time order

#### Scenario: Opens in spreadsheets
- **WHEN** the CSV file is opened in a common spreadsheet program
- **THEN** columns and accented unit characters appear correctly

### Requirement: Analysis view on phones
The analysis view SHALL be usable at phone width. The table SHALL scroll horizontally within its own area, and the charts SHALL fit the screen width.

#### Scenario: Phone width
- **WHEN** the view is shown on a 375-pixel-wide screen
- **THEN** the charts fit the width and the page itself does not scroll horizontally

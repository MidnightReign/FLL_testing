# Spec Delta

## Purpose

Converts raw turbidity sensor voltages into NTU (Nephelometric Turbidity Units) using a calibration table stored on the device. The table can be updated against known turbidity standards without changing code.

## ADDED Requirements

### Requirement: Calibration table is read from a file on the device
At startup the device SHALL load the turbidity calibration table from `turbidity_cal.json` at the root of the CIRCUITPY drive. The file SHALL be a JSON object with a `points` array of `[volts, ntu]` pairs. Each value SHALL be a finite number, and every `ntu` SHALL be at least 0.

#### Scenario: Valid file
- **WHEN** `turbidity_cal.json` contains `{"points": [[1.0, 3000], [2.0, 1000], [3.0, 0]]}`
- **THEN** the device uses those three points as its calibration table and reports the calibration source as `file`

#### Scenario: Points in any order
- **WHEN** the file lists its points out of voltage order
- **THEN** the device sorts them by voltage before use, and conversion gives the same results as for a sorted file

### Requirement: Invalid or missing calibration file falls back to a default table
If `turbidity_cal.json` is missing, is not valid JSON, has fewer than 2 points, contains a non-finite or negative-NTU value, or repeats a voltage, the device SHALL log the reason on the serial console, use a built-in default table, report the calibration source as `default`, and continue sampling.

#### Scenario: File missing
- **WHEN** the device starts without `turbidity_cal.json`
- **THEN** a message naming the missing file is printed, the default table is used, and sampling continues

#### Scenario: Malformed file
- **WHEN** `turbidity_cal.json` contains `{"points": [[1.0, 5]]}`
- **THEN** a message saying the table needs at least 2 points is printed, and the default table is used

#### Scenario: Duplicate voltage
- **WHEN** two points in the file have the same voltage
- **THEN** the file is rejected with a message and the default table is used

### Requirement: Voltages convert to NTU by piecewise-linear interpolation
A voltage between two adjacent table points SHALL convert to the NTU on the straight line between them. A voltage equal to a table point SHALL convert to exactly that point's NTU. This SHALL hold whether NTU rises or falls with voltage.

#### Scenario: Between points
- **WHEN** the table is `[[1.0, 3000], [2.0, 1000], [3.0, 0]]` and the voltage is 2.5
- **THEN** the result is 500 NTU

#### Scenario: On a point
- **WHEN** the table is `[[1.0, 3000], [2.0, 1000], [3.0, 0]]` and the voltage is 2.0
- **THEN** the result is 1000 NTU

### Requirement: Voltages outside the table are clamped
A voltage below the lowest table voltage SHALL convert to the NTU of the lowest point. A voltage above the highest table voltage SHALL convert to the NTU of the highest point. Conversion SHALL never return a negative or non-finite NTU.

#### Scenario: Below range
- **WHEN** the table is `[[1.0, 3000], [2.0, 1000], [3.0, 0]]` and the voltage is 0.2
- **THEN** the result is 3000 NTU

#### Scenario: Above range
- **WHEN** the table is `[[1.0, 3000], [2.0, 1000], [3.0, 0]]` and the voltage is 3.3
- **THEN** the result is 0 NTU

### Requirement: Repository holds a calibration template
The repository SHALL contain a template `turbidity_cal.json` with the default table's points, ready to copy to the device and edit. It SHALL contain no secrets.

#### Scenario: Template parses
- **WHEN** the repository template is loaded as a calibration file
- **THEN** it is accepted as valid and gives the same conversions as the built-in default table

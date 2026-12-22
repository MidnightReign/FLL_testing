# Spec Delta

## ADDED Requirements

### Requirement: Notes from calibrated sensors carry calibrated statistics
When the sensor source declares a calibrated quantity named `<q>`, each batch's Note body SHALL also contain `<q>_mean` and `<q>_std`, computed from the calibrated value of every sample, and `<q>_cal`, the calibration source label. `mean` and `std` SHALL stay the statistics of the raw readings.

#### Scenario: Turbidity summary sent
- **WHEN** a batch from the turbidity sensor has raw readings whose NTU values are 100, 110 and 120, and the calibration source is `file`
- **THEN** the Note body includes `"ntu_mean": 110.0`, `"ntu_std": 10.0` and `"ntu_cal": "file"`, together with `mean` and `std` of the raw readings and all the existing fields

#### Scenario: Calibrated statistics use per-sample conversion
- **WHEN** the calibration table is nonlinear
- **THEN** `ntu_mean` is the mean of the converted samples, not the conversion of the raw `mean`

#### Scenario: Calibrated values are rounded
- **WHEN** a Note body is built with calibrated statistics
- **THEN** `<q>_mean` and `<q>_std` are JSON numbers rounded to 2 decimal places

### Requirement: Notes from uncalibrated sensors are unchanged
When the sensor source declares no calibrated quantity, the Note body SHALL contain exactly the fields it contained before this change, and no calibrated fields.

#### Scenario: Simulated temperature sensor
- **WHEN** a batch from the simulated temperature sensor is reported
- **THEN** the Note body has no `ntu_mean`, `ntu_std` or `ntu_cal` fields

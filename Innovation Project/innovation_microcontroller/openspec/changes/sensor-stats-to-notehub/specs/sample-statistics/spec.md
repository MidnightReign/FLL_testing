# Spec Delta

## Purpose

Defines the summary computed on the device for each completed batch of samples (reading statistics and location centroid), so that only compact summaries, not raw samples, are sent upstream.

## ADDED Requirements

### Requirement: Statistics and geo calculations are sensor-independent
Reading statistics SHALL operate on plain numeric readings, and the location centroid SHALL operate on plain position fixes. Neither SHALL depend on the sensor's type or source, so they stay correct when the simulated sensor is replaced.

#### Scenario: Different sensor source
- **WHEN** a batch of readings comes from a non-simulated source, such as ADC-derived values
- **THEN** the same count, mean, standard deviation and centroid calculations apply without modification

### Requirement: Batch summary contains count, mean and standard deviation
For each completed batch, the device SHALL compute a summary with the number of samples (`n`), the arithmetic mean (`mean`) and the sample standard deviation (`std`, using an n−1 denominator).

#### Scenario: Known values
- **WHEN** a batch contains the samples 2, 4, 4, 4, 5, 5, 7, 9
- **THEN** the summary has `n` = 8, `mean` = 5.0 and `std` ≈ 2.138 (within 0.001)

#### Scenario: Constant samples
- **WHEN** every sample in a batch is 3.5
- **THEN** the summary has `mean` = 3.5 and `std` = 0.0

### Requirement: Statistics are numerically robust
The standard deviation SHALL never be negative or NaN for a batch of finite samples, including batches whose values have a large offset relative to their spread, within the device's single-precision float range.

#### Scenario: Offset with small spread
- **WHEN** a batch contains 1000.1, 1000.2 and 1000.3
- **THEN** `std` is within 0.01 of 0.1 and is not negative

### Requirement: Batch summary contains the location centroid
Each batch summary SHALL include the centroid of the batch's samples: mean latitude, mean longitude, mean elevation and mean sensor depth. For batches spanning less than 1 km, the centroid's horizontal position SHALL be within 3 m of the true arithmetic centroid on the device. The averaging itself SHALL add no error beyond the device's float resolution.

#### Scenario: Centroid of known positions
- **WHEN** a batch has fixes at (45.6100, -121.1900, 24.0 m, depth 5.0 m) and (45.6102, -121.1896, 26.0 m, depth 7.0 m)
- **THEN** the centroid is (45.6101, -121.1898) within 3 m horizontally, with elevation 25.0 m and depth 6.0 m within 0.01 m

#### Scenario: No accumulation error near large coordinate values
- **WHEN** a batch of 10 fixes lies within 50 m of (45.61, -121.19)
- **THEN** the centroid's horizontal error on the device is under 3 m, whereas naive summing of the raw degree values could be off by tens of meters

### Requirement: Batches too small for a standard deviation are rejected
Computing a summary for a batch with fewer than 2 samples SHALL fail with an error rather than produce a summary.

#### Scenario: Single-sample batch
- **WHEN** a summary is requested for a batch containing one sample
- **THEN** an error is raised and no summary is produced

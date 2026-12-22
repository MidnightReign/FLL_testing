# Spec Delta

## ADDED Requirements

### Requirement: Sensor source may provide a calibrated quantity
A sensor source MAY also declare a calibrated quantity: a field name (for example `ntu`), a calibration source label, and a conversion from one raw reading to one finite calibrated value. Sensor sources without one SHALL keep working unchanged.

#### Scenario: Uncalibrated source
- **WHEN** the simulated temperature sensor is in use
- **THEN** sampling, batching and reporting behave exactly as before this change

#### Scenario: Calibrated source
- **WHEN** a sensor source declares a calibrated quantity
- **THEN** each raw reading in a batch can be converted to that quantity without polling the sensor again

### Requirement: Turbidity sensor reads analog pin A2
The device SHALL provide a turbidity sensor source for the Seeed Studio 101020752 on analog pin A2. Its identity SHALL be type `water_turbidity`, make `Seeed Studio`, model `101020752`. Each poll SHALL return the raw ADC value (0 to 65535) as a float. Its calibrated quantity SHALL be `ntu`, using the pin voltage and the turbidity calibration table.

#### Scenario: Raw reading
- **WHEN** the turbidity sensor is polled
- **THEN** it returns one finite float between 0 and 65535

#### Scenario: Calibrated value
- **WHEN** a raw reading is converted
- **THEN** it is scaled to volts by the ADC reference voltage and converted to NTU with the turbidity calibration table

### Requirement: Sensor is read once per poll
The device SHALL read the sensor source exactly once per poll. Any value printed for that poll SHALL be the same reading that was added to the batch.

#### Scenario: Debug print matches the sample
- **WHEN** a poll prints the current sensor value on the serial console
- **THEN** the printed value equals the reading stored in that poll's sample, and the sensor was read once

### Requirement: Simulated sensor module needs no hardware
The simulated sensor's module SHALL import no hardware-only modules, so it can be loaded and tested on the host PC.

#### Scenario: Host import
- **WHEN** the simulated sensor's module is imported under CPython on the PC
- **THEN** the import succeeds without `board` or `analogio`

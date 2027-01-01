# Spec Delta

## MODIFIED Requirements

### Requirement: Values are color-coded with uncertainty
Points SHALL be colored by mean value for the selected sensor type, using the user's chosen color scale and palette (see color-scale controls), and standard deviation SHALL be conveyed visually (for example by size or opacity) with an explanatory legend.

#### Scenario: Higher variability
- **WHEN** one point has a larger standard deviation than another
- **THEN** it is rendered with a visibly different uncertainty cue

#### Scenario: Shared scale with map
- **WHEN** the user sets Custom limits for a measurement on the map and opens the cross-section
- **THEN** the cross-section points and interpolated fill use the same limits and palette

### Requirement: Bottom profile
The view SHALL draw a bottom (bathymetry) profile along the transect. Where cached bathymetry covers the line, the bottom SHALL follow it. Elsewhere, the bottom SHALL derive from the deepest observation or reported bottom depth near each point. The view SHALL label which source each part uses and SHALL indicate where the sensor-based bottom is an estimate from sparse data.

#### Scenario: Bottom estimated from sensors
- **WHEN** sensors report depths along the transect and no bathymetry is cached there
- **THEN** a bottom surface is drawn at or below the deepest observation at each location

#### Scenario: Sparse data
- **WHEN** gaps between sensors exceed a threshold and no bathymetry covers the gap
- **THEN** the bottom in the gaps is drawn with a dashed or faded style and labeled as estimated

#### Scenario: Bathymetry available
- **WHEN** cached bathymetry covers the whole transect
- **THEN** the bottom follows the bathymetric depths, and a label names the source, its resolution and the water-level reference

#### Scenario: Partial coverage
- **WHEN** cached bathymetry covers only part of the transect
- **THEN** the covered part follows the bathymetry, the rest uses the sensor-based estimate, and the two parts are visually distinguishable

#### Scenario: Sensor deeper than bathymetry
- **WHEN** an observation lies deeper than the bathymetric bottom at its position
- **THEN** the observation is still shown and the view notes that the bathymetry may be inaccurate there

# Spec Delta

## Purpose

Defines the interactive 3D cross-section that shows how readings vary with depth along a transect, giving users an intuitive picture of the water column and bottom.

## ADDED Requirements

### Requirement: 3D cross-section rendering
The web client SHALL render a 3D scene for a chosen transect with distance along the line on one axis, depth on the vertical axis, and the buffer width on the third, showing observations as points at their positions.

#### Scenario: Open for a transect
- **WHEN** a user opens the view for a transect containing observations
- **THEN** a 3D scene shows one point per observation at its distance-along-line and depth

#### Scenario: No observations on transect
- **WHEN** the transect has no observations in the time window
- **THEN** the view explains that no data is available and suggests widening the buffer or time window

### Requirement: Values are color-coded with uncertainty
Points SHALL be colored by mean value for the selected sensor type, and standard deviation SHALL be conveyed visually (for example by size or opacity) with an explanatory legend.

#### Scenario: Higher variability
- **WHEN** one point has a larger standard deviation than another
- **THEN** it is rendered with a visibly different uncertainty cue

### Requirement: Interpolated water-column surface
The view SHALL offer a toggle that fills the cross-section with a smoothed interpolation of values between observations, clearly marked as an estimate.

#### Scenario: Interpolation on
- **WHEN** the user enables interpolation
- **THEN** a continuous colored surface appears and a label states it is interpolated

### Requirement: Bottom profile
The view SHALL draw a bottom (bathymetry) profile along the transect. The bottom SHALL derive from the deepest observation or reported bottom depth near each point along the line, and the view SHALL indicate that it is an estimate where data is sparse.

#### Scenario: Bottom estimated from sensors
- **WHEN** sensors report depths along the transect
- **THEN** a bottom surface is drawn at or below the deepest observation at each location

#### Scenario: Sparse data
- **WHEN** gaps between sensors exceed a threshold
- **THEN** the bottom in the gaps is drawn with a dashed or faded style and labeled as estimated

### Requirement: Camera and inspection controls
Users SHALL be able to orbit, zoom, and pan the scene, reset the camera, adjust vertical exaggeration, and hover or tap a point to see its sensor, depth, mean, standard deviation, and time.

#### Scenario: Hover a point
- **WHEN** a user hovers or taps a point
- **THEN** a tooltip shows device, depth, mean, standard deviation, and measurement time

#### Scenario: Vertical exaggeration
- **WHEN** a user increases vertical exaggeration
- **THEN** the depth axis rescales and the scene redraws without reloading data

### Requirement: Time and type controls
The view SHALL allow selecting sensor type and time window, with playback through time, and SHALL update the scene accordingly.

#### Scenario: Change sensor type
- **WHEN** a user switches from temperature to turbidity
- **THEN** the scene recolors using that type's scale and units

### Requirement: Graceful fallback
If the browser cannot create a 3D rendering context, the view SHALL show a 2D depth-versus-distance chart of the same data and a notice.

#### Scenario: No WebGL
- **WHEN** WebGL is unavailable
- **THEN** a 2D cross-section chart is shown instead

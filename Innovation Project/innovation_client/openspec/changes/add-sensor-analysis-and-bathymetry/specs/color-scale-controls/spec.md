# Spec Delta

## Purpose

Lets users control how reading values map to colors (automatic, standard, or custom limits, and built-in or custom palettes) so differences they care about are visible on the map and in the cross-section.

## ADDED Requirements

### Requirement: Scale limit modes
For each measurement type, the client SHALL offer three ways to set the color limits. **Auto** uses the minimum and maximum of the readings currently displayed. **Standard** uses the app's built-in range for that measurement. **Custom** uses minimum and maximum values entered by the user.

#### Scenario: Auto limits
- **WHEN** Auto is chosen and the displayed temperature readings range from 11.2 to 13.8 °C
- **THEN** the legend runs from 11.2 to 13.8 °C, and the lowest and highest sensors get the two end colors

#### Scenario: Standard limits
- **WHEN** Standard is chosen for temperature
- **THEN** the legend uses the built-in temperature range regardless of the current readings

#### Scenario: Custom limits
- **WHEN** a user chooses Custom and enters 10 and 15
- **THEN** the legend runs from 10 to 15 and colors are recomputed immediately

### Requirement: Auto limits follow the displayed readings
In Auto mode, "currently displayed" SHALL mean the readings shown at the current time-bar position within the active filters and view. If all displayed values are equal, the range SHALL be widened symmetrically so a legend can still be drawn. Unknown measurement types SHALL default to Auto.

#### Scenario: Filter change
- **WHEN** Auto is on and the user narrows the depth range so fewer sensors are shown
- **THEN** the limits are recomputed from the readings that remain displayed

#### Scenario: Single value
- **WHEN** Auto is on and every displayed reading is 7.0
- **THEN** the legend shows a small range around 7.0 and all markers get the middle color

### Requirement: Stable colors during playback
While time playback is running in Auto mode, the limits SHALL be held at the min/max of all readings in the loaded time period, so colors stay comparable from one frame to the next. Auto limits SHALL resume tracking the displayed readings when playback stops.

#### Scenario: Playing
- **WHEN** Auto is on and the user presses play
- **THEN** the legend limits do not change from frame to frame while playback runs

### Requirement: Lock current limits
In Auto mode, the user SHALL be able to switch to Custom with the current Auto limits as the starting values.

#### Scenario: Lock
- **WHEN** Auto shows 11.2 to 13.8 and the user chooses "Keep these limits"
- **THEN** the mode becomes Custom with minimum 11.2 and maximum 13.8

### Requirement: Custom limit validation
Custom limits SHALL be finite numbers with the minimum less than the maximum. Invalid input SHALL be explained next to the field and SHALL NOT change the colors.

#### Scenario: Minimum above maximum
- **WHEN** a user enters minimum 20 and maximum 15
- **THEN** a message explains the minimum must be below the maximum and the previous colors remain

### Requirement: Palette choice
The client SHALL offer built-in palettes that include at least one perceptually ordered palette usable by people with common color-vision deficiencies and at least one diverging palette. For a diverging palette, the user SHALL be able to set a center value.

#### Scenario: Choose palette
- **WHEN** a user picks a different built-in palette
- **THEN** markers, cross-section points, interpolated fill and legend all redraw with that palette

#### Scenario: Diverging center
- **WHEN** a user picks a diverging palette for pH and sets the center to 7
- **THEN** readings of 7 get the palette's center color, and readings above and below 7 get the two sides

### Requirement: Custom palette
The user SHALL be able to define a custom palette of 2 to 7 color stops, chosen with color pickers in low-to-high order, and SHALL be able to reverse any palette. The client SHALL show a preview of the palette as it is edited.

#### Scenario: Two-stop palette
- **WHEN** a user defines a custom palette from white to dark blue
- **THEN** low values are white, high values are dark blue, and values between them are interpolated

#### Scenario: Reverse
- **WHEN** a user chooses "reverse" on a palette
- **THEN** the low and high ends swap everywhere the palette is used

### Requirement: Out-of-range values are marked
Values outside the current limits SHALL be drawn with the nearest end color. The legend SHALL indicate when any displayed value lies below the minimum or above the maximum.

#### Scenario: Value above maximum
- **WHEN** Custom limits are 10 to 15 and a sensor reads 17
- **THEN** its marker uses the top color and the legend shows an "above range" indicator

### Requirement: Settings are shared across views and saved per measurement
Color settings SHALL be kept separately for each measurement type. They SHALL apply to both the map and the cross-section, and SHALL be restored on the next visit in the same browser. A reset action SHALL restore the defaults.

#### Scenario: Per type
- **WHEN** a user sets Custom 10–15 for temperature and then switches to turbidity
- **THEN** turbidity uses its own settings, and switching back to temperature restores 10–15

#### Scenario: Reload
- **WHEN** the page is reloaded
- **THEN** each measurement's color settings are as the user left them

#### Scenario: Reset
- **WHEN** a user chooses reset for a measurement
- **THEN** that measurement returns to its default mode and palette

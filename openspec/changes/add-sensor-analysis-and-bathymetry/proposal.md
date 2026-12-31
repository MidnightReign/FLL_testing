# Proposal

## Why

WaterWatch can show where sensors are and what one sensor has reported, but it cannot compare a chosen group of sensors, summarize them, or hand the numbers to someone else. Colors use fixed ranges per measurement, so small but real differences between sensors can all look the same color, and users cannot pick limits or palettes that suit their question. The water bottom in the cross-section is guessed from how deep sensors reach, which is wrong wherever sensors do not touch the bottom. Published bathymetry exists for many areas and can fill that gap.

## What Changes

- Add a **Data analysis** tab for a set of selected sensors, filtered by measurement, time period and depth. It has four parts: an overlaid time-series chart (one line per sensor and depth, averaged by hour, day or week over long ranges), a summary statistics table, a value-versus-depth profile chart for profiling sensors, and a CSV download of the filtered readings.
- Add graphical multi-select of sensors. Users can tap markers to toggle them, draw a lasso on the map, or tick boxes in a searchable sensor list. The selection is shared by the map, cross-section and analysis views and is kept when the page reloads.
- Add color-scale controls shared by the map and cross-section. There are three modes: **Auto**, which uses the min/max of the readings currently on screen; **Standard**, which uses today's per-measurement range; and **Custom**, where the user enters limits. Users can also pick a built-in palette or define a custom one, and the legend marks values outside the range. Settings are saved per measurement in the viewer's browser.
- Add server-side bathymetry. The server fetches bed elevations for the area around each sensor from configurable online sources and caches them in its database. The default tries a fine NOAA source first and falls back to global GEBCO-based data. Cached data stays available with no internet connection.
- The cross-section bottom uses cached bathymetry where it exists and the sensor-based estimate elsewhere, and labels which one is shown. The map gains an optional bathymetry shading layer.
- Extend the read API. The `device` filter accepts several devices, aggregates can be grouped per device and depth, and the API gains a per-sensor summary endpoint, a CSV export endpoint and bathymetry endpoints. Existing single-device queries keep working, so there are no breaking changes.

## Capabilities

### New Capabilities
- `sensor-selection`: Choosing a set of sensors graphically (marker toggle, lasso) or from a list, shown consistently across views and kept between visits.
- `sensor-data-analysis`: The analysis view, with the overlaid time-series chart, summary statistics, depth profile chart and CSV export for the selected sensors and filters.
- `color-scale-controls`: User control of value-to-color mapping, with auto, standard and custom limits, built-in and custom palettes, out-of-range marking and saved preferences.
- `bathymetry-cache`: Fetching bed elevation around sensors from configurable online sources, caching it durably, converting it to water depth, and serving it to the client.

### Modified Capabilities
- `observation-storage`: The read API gains multi-device filtering, per-device and per-depth aggregate grouping, a per-sensor summary endpoint and a CSV export endpoint.
- `sensor-map-view`: The marker color requirement now follows the user's color-scale settings, and the map gains a bathymetry shading layer.
- `bathymetric-cross-section-view`: The bottom profile prefers cached bathymetry over the sensor-based estimate and labels its source, and the point colors follow the user's color-scale settings.

These three capabilities are defined by the in-progress change `add-notehub-water-sensor-platform`, which has not been archived yet. That change must be archived before this one so the requirements modified here exist in `openspec/specs/`.

## Impact

- **Server (Rust):**
  - New bathymetry module with background fetching, a source abstraction and a database cache table.
  - New migration.
  - New query parameters and endpoints in `src/api.rs` and `src/db.rs`.
  - New configuration flags for bathymetry sources, the margin around sensors, and turning fetching off.
  - New dependency: a small blocking HTTPS client.
- **Web client:**
  - New analysis view module, selection module and color-scale module.
  - Changes to `index.html`, `app.js`, `map.js`, `section.js`, `catalog.js` and `ui.js`.
  - The palette moves from a single constant to user-selectable palettes.
- **External systems:** The server makes outbound HTTPS requests to public elevation services such as NOAA NCEI and a GEBCO-backed service when it has internet access. It needs no keys. Usage limits and attribution apply.
- **Docs:** Update `docs/api.md` and the README (flags, attribution, offline behavior).
- **Out of scope:**
  - Uploading private survey files
  - Sharing color settings between viewers
  - Statistical tests or correlations between sensors
  - Editing or deleting readings
  - Offline map tiles

"""Simulated deployment position: a receiver drifting on the Klamath River at Orleans, CA.

SimPosition(rng, clock).fix() -> (lat, lon, elev_m, depth_m), the same tuple shape
geo.centroid() takes. The true track ping-pongs along a ~2.5 km river-centerline
polyline, from the Orleans bridge (USGS gage 11523000) upstream, at 0.12 m/s with a
slow cross-channel wander; fixes add bounded noise. Geometry is in local east/north
meters about the first vertex (geo.py helpers) and converted to degrees only at output.

DATA SOURCES (assembled 2026-11-26; scripts were run off-repo):
  * Centerline: OpenStreetMap way 88158199 "Klamath River" (Overpass API), vertices
    unchanged. Overlaid on the bathymetry below, it follows the deep thread of the
    channel: the lidar voids (no bottom return) lie along it.
  * Bed elevation: USGS 2018 Klamath River topobathymetric lidar + sonar, 1 m DEM,
    NAVD88 (project CA_Klamath_Bathymetry_2018, tiles 10TDL 535710..560745 on
    rockyweb.usgs.gov; see also USGS data release doi:10.5066/P90KEKPH). Per vertex,
    the bed is the minimum DEM cell within 10 m of the vertex.
  * Water surface: USGS 3DEP hydro-flattened elevation (EPQS point service) at each
    vertex, 109.35 m at Orleans rising to 113.38 m at the upstream end. Cross-check:
    gage 11523000 datum 357.43 ft NAVD88 (108.95 m) + ~2.1 ft stage at ~1900 cfs
    (Nov 2026) = 109.6 m.
  * Depth = water surface - bed, floored at 1.0 m (vertices 545 m and 632 m upstream
    sit on a riffle crest that measures 0.8 m and -0.2 m). Where the DEM has a void
    within 10 m of a vertex (deep water or whitewater the lidar could not see through)
    the depth is linearly interpolated between measured neighbors, so those values
    are estimates. These are late-summer, low-flow (~1600-2300 cfs) depths.
  * The DEM tile just downstream of the Orleans bridge (10TDL 545720) is missing,
    which is why the track runs upstream from Orleans rather than across the bridge.
"""
import math
import random
import time

from geo import to_local, to_degrees

# (lat, lon, water_depth_m, water_surface_m NAVD88), Orleans bridge -> upstream.
# Depth: m = measured from the 2018 DEM, i = interpolated across a DEM void.
VERTICES = (
    (41.302256, -123.534242, 2.8, 109.35),  # i  Orleans, Hwy 96 bridge
    (41.302358, -123.534042, 2.9, 109.35),  # i
    (41.302835, -123.533801, 3.3, 109.35),  # m
    (41.303802, -123.534027, 2.9, 109.35),  # i  USGS gage 11523000
    (41.304461, -123.533881, 2.5, 109.35),  # m
    (41.304626, -123.533811, 2.0, 109.35),  # m
    (41.305147, -123.533582, 2.6, 109.35),  # m
    (41.305932, -123.533028, 1.8, 109.35),  # i
    (41.306717, -123.532321, 1.0, 110.13),  # m  riffle (0.8 m, floored)
    (41.307211, -123.531506, 1.0, 110.15),  # m  riffle crest (floored)
    (41.308150, -123.529517, 1.6, 110.85),  # m
    (41.308479, -123.529058, 1.0, 110.85),  # m
    (41.309851, -123.527630, 2.1, 111.45),  # m
    (41.310516, -123.527331, 2.2, 111.45),  # m
    (41.311207, -123.526712, 1.6, 111.75),  # m
    (41.312305, -123.525568, 1.9, 111.75),  # i
    (41.312756, -123.525473, 1.9, 111.75),  # i
    (41.313206, -123.525495, 2.0, 111.75),  # m
    (41.313656, -123.525575, 2.2, 111.75),  # m
    (41.314030, -123.526040, 2.0, 111.78),  # m
    (41.314266, -123.526412, 1.9, 112.80),  # i
    (41.314689, -123.527329, 1.6, 112.80),  # i
    (41.314887, -123.527584, 1.5, 112.80),  # i
    (41.315222, -123.527773, 1.4, 112.80),  # i
    (41.316232, -123.527882, 1.1, 112.91),  # m
    (41.317989, -123.528005, 1.4, 113.18),  # i
    (41.318720, -123.527800, 1.6, 113.18),  # i
    (41.319093, -123.527429, 1.7, 113.30),  # m
    (41.319285, -123.526962, 2.4, 113.38),  # m
    (41.319350, -123.526278, 2.1, 113.38),  # m
    (41.319345, -123.525644, 2.0, 113.38),  # m
    (41.319224, -123.525193, 2.2, 113.38),  # i
    (41.318960, -123.524879, 2.3, 113.38),  # m
)

# Spec bounding box.
LAT_MIN, LAT_MAX = 41.300, 41.322
LON_MIN, LON_MAX = -123.537, -123.522

SPEED_MPS = 0.12
OFFSET_AMP_M = 8.0         # cross-channel wander; low-flow channel is ~40-70 m wide
OFFSET_PERIOD_S = 1200.0
DEPTH_REDUCTION = 0.15     # fraction of depth lost at the edge of the wander
ANTENNA_M = 1.0            # antenna height above the water surface
STAGE_AMP_M = 0.2          # slow river-stage change
STAGE_PERIOD_S = 21600.0
ELEV_NOISE_M = 2.0
HORIZ_NOISE_M = 1.5
DEPTH_NOISE_M = 0.05
SENSOR_FRACTION = 0.5  # mid-column; change if the real sensor hangs elsewhere
MIN_SENSOR_DEPTH_M = 0.3
BED_CLEARANCE_M = 0.3

_TWO_PI = 2.0 * math.pi
_ORIGIN = (VERTICES[0][0], VERTICES[0][1])
_PTS = [to_local(v[0], v[1], _ORIGIN) for v in VERTICES]


def _hypot(x, y):
    # CircuitPython's math module has no hypot().
    return math.sqrt(x * x + y * y)


_CUM = [0.0]
for _i in range(1, len(_PTS)):
    _CUM.append(_CUM[-1] + _hypot(_PTS[_i][0] - _PTS[_i - 1][0],
                                  _PTS[_i][1] - _PTS[_i - 1][1]))
LENGTH_M = _CUM[-1]

# Fixed cross-channel direction: perpendicular to the overall river axis.
_ax = _PTS[-1][0] - _PTS[0][0]
_ay = _PTS[-1][1] - _PTS[0][1]
_an = _hypot(_ax, _ay)
_PERP = (-_ay / _an, _ax / _an)


def _along(s):
    """(east, north, water_depth, water_surface) at distance s along the polyline."""
    i = 1
    while i < len(_CUM) - 1 and s > _CUM[i]:
        i += 1
    f = (s - _CUM[i - 1]) / (_CUM[i] - _CUM[i - 1])
    a, b = _PTS[i - 1], _PTS[i]
    va, vb = VERTICES[i - 1], VERTICES[i]
    return (a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1]),
            va[2] + f * (vb[2] - va[2]), va[3] + f * (vb[3] - va[3]))


def _clamp(x, lo, hi):
    return lo if x < lo else hi if x > hi else x


class SimPosition:
    """Simulated GNSS fix plus sensor depth. Injectable rng and clock."""

    def __init__(self, rng=random, clock=time.monotonic):
        self._rng = rng
        self._clock = clock

    def _state(self, t):
        d = math.fmod(t * SPEED_MPS, 2.0 * LENGTH_M)
        s = d if d <= LENGTH_M else 2.0 * LENGTH_M - d
        east, north, base, surface = _along(s)
        off = OFFSET_AMP_M * math.sin(
            _TWO_PI * math.fmod(t, OFFSET_PERIOD_S) / OFFSET_PERIOD_S)
        east += off * _PERP[0]
        north += off * _PERP[1]
        stage = STAGE_AMP_M * math.sin(
            _TWO_PI * math.fmod(t, STAGE_PERIOD_S) / STAGE_PERIOD_S)
        water = base * (1.0 - DEPTH_REDUCTION * (off / OFFSET_AMP_M) ** 2) + stage
        elev = surface + stage + ANTENNA_M
        sensor = _clamp(SENSOR_FRACTION * water, MIN_SENSOR_DEPTH_M,
                        water - BED_CLEARANCE_M)
        return east, north, elev, water, sensor

    def true_state(self, t):
        """Noise-free (lat, lon, elev_m, water_depth_m, sensor_depth_m) at time t."""
        east, north, elev, water, sensor = self._state(t)
        lat, lon = to_degrees(east, north, _ORIGIN)
        return lat, lon, elev, water, sensor

    def fix(self):
        """Noisy (lat, lon, elev_m, depth_m) at the current clock time."""
        east, north, elev, water, sensor = self._state(self._clock())
        r = self._rng
        east += r.uniform(-HORIZ_NOISE_M, HORIZ_NOISE_M)
        north += r.uniform(-HORIZ_NOISE_M, HORIZ_NOISE_M)
        elev += r.uniform(-ELEV_NOISE_M, ELEV_NOISE_M)
        depth = _clamp(sensor + r.uniform(-DEPTH_NOISE_M, DEPTH_NOISE_M),
                       MIN_SENSOR_DEPTH_M, water - BED_CLEARANCE_M)
        lat, lon = to_degrees(east, north, _ORIGIN)
        return (lat, lon, elev, depth)

"""Sensor-independent geo helpers: local meters <-> degrees, and a fix centroid.

Uses an equirectangular approximation about an origin (lat0, lon0), accurate to
centimeters over the few-kilometer spans involved. No simulation constants here.
"""
import math

M_PER_DEG_LAT = 111132.0
M_PER_DEG_LON_EQ = 111320.0


def _m_per_deg_lon(lat0):
    return M_PER_DEG_LON_EQ * math.cos(math.radians(lat0))


def to_local(lat, lon, origin):
    """(lat, lon) degrees -> (east_m, north_m) relative to origin (lat0, lon0)."""
    lat0, lon0 = origin
    return ((lon - lon0) * _m_per_deg_lon(lat0), (lat - lat0) * M_PER_DEG_LAT)


def to_degrees(east_m, north_m, origin):
    """(east_m, north_m) relative to origin -> (lat, lon) degrees."""
    lat0, lon0 = origin
    return (lat0 + north_m / M_PER_DEG_LAT, lon0 + east_m / _m_per_deg_lon(lat0))


def centroid(fixes):
    """Centroid of (lat, lon, elev_m, depth_m) fixes -> (lat, lon, elev_m, depth_m).

    Lat/lon are averaged as offsets from the first fix, then the reference is added
    back. Summing raw longitudes near -121 loses resolution in single-precision
    floats (CircuitPython), so offsets keep the accumulator small. Elevation and
    depth are averaged directly.
    """
    n = len(fixes)
    if n < 1:
        raise ValueError("need at least 1 fix")
    lat_ref, lon_ref = fixes[0][0], fixes[0][1]
    dlat = dlon = elev = depth = 0.0
    for f in fixes:
        dlat += f[0] - lat_ref
        dlon += f[1] - lon_ref
        elev += f[2]
        depth += f[3]
    return (lat_ref + dlat / n, lon_ref + dlon / n, elev / n, depth / n)

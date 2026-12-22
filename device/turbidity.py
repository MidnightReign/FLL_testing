"""Turbidity calibration table: voltage -> NTU. Pure logic, no hardware.

Table file (JSON, on the CIRCUITPY drive): {"points": [[volts, ntu], ...]}
At least 2 points, finite numbers, ntu >= 0, no repeated voltage. Other keys
are ignored. Conversion is piecewise-linear and clamps outside the table.
"""
import json

_INF = float("inf")

# PROVISIONAL, NOT A CALIBRATION. No vendor curve for the Seeed 101020752 at
# 3.3 V was found. These points are the community fit for this sensor class
# (NTU = -1120.4 V^2 + 5742.3 V - 4352.9, 2.5-4.2 V at a 5 V supply), with the
# voltages scaled by 3.3/5. Output falls as turbidity rises. Replace these
# with a bench calibration against standards. Notes made with this table
# carry ntu_cal = "default".
DEFAULT_POINTS = [
    (1.65, 3000.0),
    (1.98, 2790.0),
    (2.31, 2020.0),
    (2.64, 690.0),
    (2.77, 0.0),
]


def _finite(x):
    return isinstance(x, (int, float)) and not isinstance(x, bool) \
        and x == x and x != _INF and x != -_INF


def parse_table(text):
    """Parse calibration JSON text; return points sorted by voltage.

    Raises ValueError with a readable message when the table is invalid.
    """
    try:
        data = json.loads(text)
    except ValueError:
        raise ValueError("not valid JSON")
    if not isinstance(data, dict) or not isinstance(data.get("points"), list):
        raise ValueError('expected an object with a "points" list')
    points = []
    for p in data["points"]:
        if not isinstance(p, list) or len(p) != 2:
            raise ValueError("each point must be [volts, ntu]")
        v, ntu = p
        if not (_finite(v) and _finite(ntu)):
            raise ValueError("point %r is not two finite numbers" % (p,))
        if ntu < 0:
            raise ValueError("point %r has negative NTU" % (p,))
        points.append((float(v), float(ntu)))
    if len(points) < 2:
        raise ValueError("table needs at least 2 points")
    points.sort(key=lambda q: q[0])
    for i in range(1, len(points)):
        if points[i][0] == points[i - 1][0]:
            raise ValueError("voltage %r appears twice" % points[i][0])
    return points


def load_table(path):
    """Return (points, "file") from path, or (DEFAULT_POINTS, "default") on any error."""
    try:
        with open(path, "r") as f:
            text = f.read()
    except OSError:
        print("turbidity: %s not found, using default table" % path)
        return list(DEFAULT_POINTS), "default"
    try:
        return parse_table(text), "file"
    except ValueError as e:
        print("turbidity: %s invalid (%s), using default table" % (path, e))
        return list(DEFAULT_POINTS), "default"


def volts_to_ntu(points, v):
    """Piecewise-linear NTU for voltage v; clamps to the end points. points sorted by volts."""
    if v <= points[0][0]:
        return points[0][1]
    for i in range(1, len(points)):
        v1, n1 = points[i]
        if v <= v1:
            v0, n0 = points[i - 1]
            ntu = n0 + (n1 - n0) * (v - v0) / (v1 - v0)
            return ntu if ntu > 0 else 0.0
    return points[-1][1]

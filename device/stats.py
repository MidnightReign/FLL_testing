"""Sensor-independent batch statistics."""
import math


def summarize(values):
    """Return (n, mean, std) for a sequence of floats.

    Two-pass: mean first, then the sum of squared deviations, so a large offset
    relative to the spread does not cancel away in single precision. std uses an
    n-1 denominator and is never negative. Raises ValueError when n < 2.
    """
    n = len(values)
    if n < 2:
        raise ValueError("need at least 2 values, got %d" % n)
    mean = sum(values) / n
    ss = 0.0
    for x in values:
        d = x - mean
        ss += d * d
    var = ss / (n - 1)
    std = math.sqrt(var) if var > 0 else 0.0
    return n, mean, std

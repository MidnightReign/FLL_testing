"""All the math: ratings, averages, spread, the calibration table and the summary."""
import math

# The ratings. A bigger number is worse.
GOOD = 0
MARGINAL = 1
BAD = 2
RATING_NAMES = ("GOOD", "MARGINAL", "BAD")


def rate(value, good, marginal):
    """Rate one number. good and marginal are (lowest, highest) ranges."""
    if good[0] <= value <= good[1]:
        return GOOD
    if marginal[0] <= value <= marginal[1]:
        return MARGINAL
    return BAD


def rate_reading(sensor, raw):
    """Return (value in the sensor's unit, rating) for one raw reading."""
    value = raw
    if "convert" in sensor:  # rate it in its real unit, such as NTU
        value = sensor["convert"](raw)
    return value, rate(value, sensor["good"], sensor["marginal"])


def describe(sensor, raw):
    """One line to print: the raw reading, the converted value and the rating."""
    if raw is None:
        return "%s: no answer" % sensor["kind"]
    value, rating = rate_reading(sensor, raw)
    line = "%s: raw %.0f" % (sensor["kind"], raw)
    if "convert" in sensor:
        line += ", %.1f %s" % (value, sensor["unit"])
    return line + ", " + RATING_NAMES[rating]


def fused_rating(readings):
    """One rating for all the sensors: the worst one wins.

    readings is a list of (sensor, number) pairs. A sensor with no answer
    (None) is left out. If no sensor answered, the result is None.
    """
    worst = None
    for sensor, value in readings:
        if value is None:
            continue
        rating = rate_reading(sensor, value)[1]
        if worst is None or rating > worst:
            worst = rating
    return worst


def average(values):
    """Add up the numbers and divide by how many there are.

    The chip only keeps about 7 digits, and a longitude like -123.534242 uses
    them all. So we average the small differences from the first number.
    """
    first = values[0]
    return first + sum(v - first for v in values) / len(values)


def spread(values):
    """Standard deviation: how far the numbers usually are from the average."""
    middle = average(values)
    total = sum((v - middle) ** 2 for v in values)
    return math.sqrt(total / (len(values) - 1))


def summarize(sensor, places, number):
    """Shrink one sensor's measurements into one small message."""
    values = sensor["readings"]
    message = {
        "sensor_type": sensor["kind"],
        "make": sensor["make"],
        "model": sensor["model"],
        "batch": number,
        "n": len(values),
        "mean": round(average(values), 2),
        "std": round(spread(values), 2),
    }
    if "convert" in sensor:
        converted = [sensor["convert"](v) for v in values]
        unit = sensor["unit"]
        message[unit + "_mean"] = round(average(converted), 2)
        message[unit + "_std"] = round(spread(converted), 2)
        message[unit + "_cal"] = "file"
    # Send the rating limits, so the website colors match the light. They are in
    # the same unit as the number they rate, such as "ntu_good".
    prefix = sensor["unit"] + "_" if "convert" in sensor else ""
    for name in ("good", "marginal"):
        if name in sensor:
            message[prefix + name] = list(sensor[name])
    # Average the position. A real GPS may not know some or all of these.
    for name in ("lat", "lon", "elev_m", "depth_m"):
        known = [place[name] for place in places if name in place]
        if known:
            message[name] = average(known)
            if name.endswith("_m"):  # meters: 2 decimals is plenty
                message[name] = round(message[name], 2)
    return message


def look_up(volts, table):
    """Find value by drawing a straight line between the two nearest table points."""
    if volts <= table[0][0]:  # below the table
        return table[0][1]
    for i in range(1, len(table)):
        high_reading, high_value = table[i]
        if volts <= high_reading:
            low_reading, low_value = table[i - 1]
            fraction = (volts - low_reading) / (high_reading - low_reading)
            return low_value + fraction * (high_value - low_value)
    return table[-1][1]  # above the table
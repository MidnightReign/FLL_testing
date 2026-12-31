"""Where are we? Either a pretend GPS or the real GPS in the Notecard.

Pretend: we float up and down the Klamath River at Orleans, California.
Real: the Notecard's GPS. It needs a GPS antenna and a view of the sky.

Both give a dictionary. The pretend one has lat, lon, elev_m and depth_m.
The real one has only lat and lon, and is empty until the GPS finds us.

River points: river line from OpenStreetMap (way 88158199), depth from the
2018 USGS lidar/sonar survey (some depths are estimates), water height from
USGS 3DEP.
"""
import cloud

SECONDS_PER_POINT = 600  # 10 minutes to float from one point to the next

# (latitude, longitude, water depth in meters, water height above sea level in meters)
# The first point is the Highway 96 bridge. Each next point is further upstream.
POINTS = (
    (41.302256, -123.534242, 2.8, 109.35),
    (41.302358, -123.534042, 2.9, 109.35),
    (41.302835, -123.533801, 3.3, 109.35),
    (41.303802, -123.534027, 2.9, 109.35),
    (41.304461, -123.533881, 2.5, 109.35),
    (41.304626, -123.533811, 2.0, 109.35),
    (41.305147, -123.533582, 2.6, 109.35),
    (41.305932, -123.533028, 1.8, 109.35),
    (41.306717, -123.532321, 1.0, 110.13),
    (41.307211, -123.531506, 1.0, 110.15),
    (41.308150, -123.529517, 1.6, 110.85),
    (41.308479, -123.529058, 1.0, 110.85),
    (41.309851, -123.527630, 2.1, 111.45),
    (41.310516, -123.527331, 2.2, 111.45),
    (41.311207, -123.526712, 1.6, 111.75),
    (41.312305, -123.525568, 1.9, 111.75),
    (41.312756, -123.525473, 1.9, 111.75),
    (41.313206, -123.525495, 2.0, 111.75),
    (41.313656, -123.525575, 2.2, 111.75),
    (41.314030, -123.526040, 2.0, 111.78),
    (41.314266, -123.526412, 1.9, 112.80),
    (41.314689, -123.527329, 1.6, 112.80),
    (41.314887, -123.527584, 1.5, 112.80),
    (41.315222, -123.527773, 1.4, 112.80),
    (41.316232, -123.527882, 1.1, 112.91),
    (41.317989, -123.528005, 1.4, 113.18),
    (41.318720, -123.527800, 1.6, 113.18),
    (41.319093, -123.527429, 1.7, 113.30),
    (41.319285, -123.526962, 2.4, 113.38),
    (41.319350, -123.526278, 2.1, 113.38),
    (41.319345, -123.525644, 2.0, 113.38),
    (41.319224, -123.525193, 2.2, 113.38),
    (41.318960, -123.524879, 2.3, 113.38),
)


def start(card, simulated):
    """Turn the Notecard's GPS on for real readings, or off for pretend ones."""
    cloud.ask(card, {"req": "card.location.mode", "mode": "off" if simulated else "continuous"})


def where_am_i(card, simulated, seconds):
    """Return our position. seconds is how long the program has been running."""
    if simulated:
        return pretend(seconds)
    return real(card)


def real(card):
    """Ask the Notecard. {gps} in the status means the GPS has a fresh position."""
    answer = cloud.ask(card, {"req": "card.location"})
    if "{gps}" in answer.get("status", "") and "lat" in answer and "lon" in answer:
        return {"lat": answer["lat"], "lon": answer["lon"]}
    return {}


def pretend(seconds):
    """Slide along the river points."""
    last = len(POINTS) - 1
    steps = (seconds / SECONDS_PER_POINT) % (2 * last)  # up the river and back
    if steps > last:
        steps = 2 * last - steps  # on the way back

    i = min(int(steps), last - 1)  # the point behind us
    fraction = steps - i  # how far we are toward the next point, 0 to 1
    lat, lon, water_depth, water_height = [
        a + fraction * (b - a) for a, b in zip(POINTS[i], POINTS[i + 1])
    ]

    return {
        "lat": lat,
        "lon": lon,
        "elev_m": water_height + 1.0,  # the antenna is 1 m above the water
        "depth_m": water_depth / 2,  # the sensor hangs halfway down
    }

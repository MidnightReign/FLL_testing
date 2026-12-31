"""River water checker. The board runs this file when it starts.

Over and over:
  1. Read every sensor and find out where we are.
  2. Blink the light. Worse water blinks faster.
  3. After a number of measurements, send a summary for each sensor to the internet.

The other files:
  calculations.py  all the math
  gps.py           where are we? (pretend or real GPS)
  cloud.py         sends data using the Notecard (the internet radio)

To add a sensor, see the SENSORS part below.
"""
import json
import os
import time

import analogio
import board
import digitalio
import notecard

import cloud
import gps
from calculations import RATING_NAMES, describe, fused_rating, look_up, summarize

# ---------- Settings ----------
# These come from settings.toml. The second value is used if one is missing.
PRODUCT = os.getenv("NOTEHUB_PRODUCT_UID")
SENSOR_NAME = os.getenv("SENSOR_NAME")  # a friendly name, such as "Bridge buoy"
WIFI_NAME = os.getenv("WIFI_SSID")
WIFI_PASSWORD = os.getenv("WIFI_PASSWORD")
SECONDS_BETWEEN_MEASUREMENTS = float(os.getenv("POLL_INTERVAL_S", 30))
# The spread needs at least 2 measurements.
MEASUREMENTS_PER_SUMMARY = max(2, int(os.getenv("SAMPLES_PER_BATCH", 10)))
MINUTES_BETWEEN_SYNCS = int(os.getenv("HUB_OUTBOUND_MIN", 5))
SIMULATED_GPS = int(os.getenv("SIMULATED_GPS", 1)) == 1  # 1 = pretend, 0 = real
# How far below the water surface the sensor hangs, in meters. Optional.
SENSOR_DEPTH_M = os.getenv("SENSOR_DEPTH_M")

# Helper function to set values with a fallback to defaults
def setting_range(name, default):
    """Read a range such as "0,10" from settings.toml: (lowest, highest)."""
    low, high = os.getenv(name, default).split(",")
    return float(low), float(high)


# ---------- Turbidity (cloudiness) sensor on pin A2 ----------
# The sensor gives a voltage. Cloudier water gives a LOWER voltage.
# A calibration table turns volts into NTU, the unit for cloudiness.
# Power the sensor from 3.3 V: more than that can damage pin A2.
turbidity_pin = analogio.AnalogIn(board.A2)
ntu_table = []  # [volts, NTU] pairs, lowest volts first. Filled in by main().


def load_table(path):
    """Read the [volts, NTU] pairs from the file, lowest volts first."""
    with open(path) as file:
        return sorted(json.load(file)["points"])


def read_turbidity():
    """The raw reading: a number from 0 (0 volts) to 65535 (3.3 volts)."""
    return float(turbidity_pin.value)


def turbidity_to_ntu(raw):
    volts = raw * turbidity_pin.reference_voltage / 65535
    return look_up(volts, ntu_table)


# ---------- SENSORS ----------
# To add a sensor:
#   1. Write a function that returns one number, like read_turbidity().
#      It can return None when it has no answer.
#   2. Describe the sensor, like "turbidity" below.
#   3. Add it to the SENSORS list.
# "good" and "marginal" are ranges. A number outside both of them is BAD.
# "convert" and "unit" are only needed if the number must be turned into
# another unit. "readings" always starts as an empty list.
turbidity = {
    "kind": "water_turbidity",
    "make": "Seeed Studio",
    "model": "101020752",
    "read": read_turbidity,
    "convert": turbidity_to_ntu,
    "unit": "ntu",
    "good": setting_range("TURBIDITY_GOOD", "0,10"),  # NTU
    "marginal": setting_range("TURBIDITY_MARGINAL", "0,50"),  # NTU
    "readings": [],
}

SENSORS = [turbidity]


# ---------- Main program ----------

# Blink the LED depending on the water quality.  Fast blink is BAAAAAAD
def blink(light, rating):
    """Blink for about 10 seconds: GOOD slow, MARGINAL medium, BAD fast."""
    pause = (1.0, 0.4, 0.05)[rating]  # seconds on, then the same off
    for i in range(int(5 / pause) + 1):
        light.value = True
        time.sleep(pause)
        light.value = False
        time.sleep(pause)

# Get the location (Lat, Lon) and add in the sensor depth
def find_place(card, seconds):
    """Where we are, using the sensor depth from the settings if there is one."""
    place = gps.where_am_i(card, SIMULATED_GPS, seconds)
    if SENSOR_DEPTH_M:
        place["depth_m"] = float(SENSOR_DEPTH_M)
    return place


# The 'main' function is where the program runs
def main():
    # Make sure that we have a Notehub cloud destination configured
    if not PRODUCT:
        raise RuntimeError("Add NOTEHUB_PRODUCT_UID to settings.toml")

    # Set up the LED
    light = digitalio.DigitalInOut(board.LED)
    light.direction = digitalio.Direction.OUTPUT

    # Setup the turbidity calibration table
    ntu_table.extend(load_table("/turbidity_cal.json"))

    # Setup the Notecard (WiFi+Cellular comms)
    card = notecard.OpenI2C(board.I2C(), 0, 0)
    cloud.connect(card, PRODUCT, WIFI_NAME, WIFI_PASSWORD, MINUTES_BETWEEN_SYNCS,
                  SENSOR_NAME)

    # SIMULATED_GPS is a setting that tells the program to use a simulated location or the real GPS reading
    gps.start(card, SIMULATED_GPS)

    places = []  # where we were at each measurement
    summary_number = 0
    started = time.monotonic()  # a stopwatch, in seconds

    # Repeat this code block forever
    while True:
        # Capture the current stopwatch time (seconds)
        measure_time = time.monotonic()

        # Loop through all of the sensors and get the readings
        newest = []  # (sensor, number) pairs from this measurement
        for sensor in SENSORS:
            value = sensor["read"]()
            newest.append((sensor, value))
            if value is not None:  # None means the sensor had no answer
                sensor["readings"].append(value)
            print(describe(sensor, value))

        # The time factor here is for when a simulated location is used.  If the actual GPS is
        # configured to be used then the time will be ignored.
        places.append(find_place(card, measure_time - started))

        # Combine all the sensors into one rating (the worst one wins) and blink it
        rating = fused_rating(newest)
        if rating is not None:  # None means no sensor answered
            print("Combined water rating is", RATING_NAMES[rating])
            blink(light, rating)

        # Summarize each sensor readings into a single message and send it.  Each sensor
        # summary is a message.
        if len(places) == MEASUREMENTS_PER_SUMMARY:
            summary_number += 1
            volts = cloud.voltage(card)
            for sensor in SENSORS:
                if len(sensor["readings"]) > 1:  # the spread needs 2 or more
                    message = summarize(sensor, places, summary_number)
                    if volts is not None:
                        message["voltage"] = round(volts, 2)
                    cloud.send(card, message)
                sensor["readings"].clear()
            places.clear()

        # Wait until it is time for the next measurement.
        used = time.monotonic() - measure_time
        time.sleep(max(0, SECONDS_BETWEEN_MEASUREMENTS - used))


# Tells the microcontroller to run the 'main' function when it starts up
if __name__ == "__main__":  # true when the board runs this file
    main()

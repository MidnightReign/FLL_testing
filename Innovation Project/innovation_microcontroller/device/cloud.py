"""Talking to the Notecard, which sends our data to Notehub over WiFi.

We talk to the Notecard by sending it requests. card is the Notecard.

Out of range, the Notecard saves messages and sends them when it can connect.
"""
FILE = "sensor_stats.qo"  # the list of messages waiting to be sent
MOST_WAITING = 100  # the most the Notecard can hold in one list


def ask(card, request):
    """Send one request, print the answer and return it.

    A problem does not stop the program: the answer is just empty.
    """
    try:
        answer = card.Transaction(request)
    except Exception as problem:
        print("Notecard problem:", problem)
        return {}
    print(request["req"], "->", answer)
    return answer


def connect(card, product, wifi_name, wifi_password, minutes, name=None):
    """Tell the Notecard how to reach the internet, and what we are called."""
    ask(card, {"req": "card.transport", "method": "wifi"})
    if wifi_name:
        ask(card, {"req": "card.wifi", "ssid": wifi_name, "password": wifi_password or ""})
    settings = {"req": "hub.set", "product": product, "mode": "periodic",
                "outbound": minutes, "inbound": 1440}
    if name:
        settings["sn"] = name  # Notehub calls the name a "serial number"
    ask(card, settings)


def voltage(card):
    """The supply voltage the Notecard sees, or None if it cannot say."""
    return ask(card, {"req": "card.voltage"}).get("value")


def send(card, message):
    """Save a message and try to send it now.

    If the list is full, the oldest message is dropped to make room.
    """
    waiting = ask(card, {"req": "file.stats", "file": FILE}).get("changes", 0)
    while waiting >= MOST_WAITING:  # make room for the new message
        ask(card, {"req": "note.changes", "file": FILE, "max": 1, "delete": True})
        waiting -= 1
    # "verify" saves it so that it is not lost if the power goes off.
    ask(card, {"req": "note.add", "file": FILE, "body": message,
               "sync": True, "verify": True})

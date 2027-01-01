import unittest

import _setup  # noqa: F401
import cloud


class FakeCard:
    """Keeps a list of waiting messages, like the Notecard does."""

    def __init__(self):
        self.waiting = []

    def Transaction(self, request):
        if request["req"] == "file.stats":
            return {"changes": len(self.waiting)} if self.waiting else {}
        if request["req"] == "note.changes":
            del self.waiting[0]
        if request["req"] == "note.add":
            self.waiting.append(request["body"])
        return {}


class SaveTests(unittest.TestCase):
    def test_keeps_every_message_when_there_is_room(self):
        card = FakeCard()
        cloud.send(card, 1)
        cloud.send(card, 2)
        self.assertEqual(card.waiting, [1, 2])

    def test_full_list_drops_the_oldest(self):
        card = FakeCard()
        for number in range(1, cloud.MOST_WAITING + 3):
            cloud.send(card, number)
        self.assertEqual(len(card.waiting), cloud.MOST_WAITING)
        self.assertEqual((card.waiting[0], card.waiting[-1]), (3, cloud.MOST_WAITING + 2))


if __name__ == "__main__":
    unittest.main()

"""Collects samples into fixed-size batches."""

MIN_SIZE = 2


class Batcher:
    """A sample is a tuple (value, lat, lon, elev_m, depth_m) from one poll."""

    def __init__(self, size, items=None):
        """items: samples of a partial batch saved before a power-off."""
        self.size = size if size >= MIN_SIZE else MIN_SIZE
        # If the size was lowered since they were saved, keep the newest.
        self._items = list(items or [])[-(self.size - 1):]

    def pending(self):
        """The samples of the unfinished batch."""
        return self._items

    def add(self, sample):
        """Add a sample. Returns the completed list at `size`, else None."""
        self._items.append(sample)
        if len(self._items) >= self.size:
            done = self._items
            self._items = []
            return done
        return None

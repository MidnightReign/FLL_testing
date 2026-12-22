"""Collects samples into fixed-size batches."""

MIN_SIZE = 2


class Batcher:
    """A sample is a tuple (value, lat, lon, elev_m, depth_m) from one poll."""

    def __init__(self, size):
        self.size = size if size >= MIN_SIZE else MIN_SIZE
        self._items = []

    def add(self, sample):
        """Add a sample. Returns the completed list at `size`, else None."""
        self._items.append(sample)
        if len(self._items) >= self.size:
            done = self._items
            self._items = []
            return done
        return None

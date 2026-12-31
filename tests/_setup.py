"""Lets tests on the PC import the device files, with pretend board hardware."""
import importlib.util
import os
import sys
from unittest.mock import MagicMock

DEVICE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "device")
sys.path.insert(0, DEVICE)
for name in ("analogio", "board", "digitalio", "notecard"):
    sys.modules[name] = MagicMock()

# Python already has a module called "code", so load ours under another name.
_spec = importlib.util.spec_from_file_location("main_code", os.path.join(DEVICE, "code.py"))
main_code = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(main_code)

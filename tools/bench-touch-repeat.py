#!/usr/bin/env python3
"""Repeat stationary page taps through evdev, which suppresses unchanged axes.

Bench only: operates the current screen. Use a page-turn zone and restore the
reading position after checking the reader's logged page count.
"""
import argparse
from pathlib import Path
import runpy
import struct
import subprocess
import time

helper = runpy.run_path(str(Path(__file__).with_name("bench-tap.py")))
ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("x", type=int)
ap.add_argument("y", type=int)
ap.add_argument("--count", type=int, default=4)
ap.add_argument("--pause", type=float, default=1.2)
a = ap.parse_args()
rx, ry = helper["raw"](a.x, a.y, "cw90")
ev = helper["ev"]
frames = []
for n in range(a.count):
    down = (ev(3, 47, 0) + ev(3, 57, int(time.time()) % 50000 + n)
            + ev(3, 53, rx) + ev(3, 54, ry) + ev(1, 330, 1) + ev(0, 0, 0))
    up = ev(3, 57, -1) + ev(1, 330, 0) + ev(0, 0, 0)
    frames.extend([(down, 0.08), (up, a.pause)])
payload = b"".join(struct.pack("<H", len(f)) + ("%8.3f" % pause).encode() + f
                   for f, pause in frames)
command = ["ssh", "-i", helper["KEY"], "-o", "StrictHostKeyChecking=no",
           "-o", "UserKnownHostsFile=/dev/null", "-o", "LogLevel=ERROR",
           helper["DEV_HOST"], "sh -c '" + helper["SCRIPT"].replace("'", "'\\''") + "'"]
subprocess.run(command, input=payload, check=True)
print(f"Sent {a.count} stationary taps at {a.x},{a.y}")

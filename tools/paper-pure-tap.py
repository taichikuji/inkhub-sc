#!/usr/bin/env python3
"""Paper Pure bench input only. Tests routing, not physical calibration.

The exact model, node name and 64-bit ABI are checked before any event write.
Coordinates are pixels in the current 1404x1872 portrait screenshot.
"""
import argparse
import os
from pathlib import Path
import struct
import subprocess
import time


def event(kind, code, value):
    return struct.pack("<qqHHi", 0, 0, kind, code, value)


def frames(x, y):
    if not (0 <= x < 1404 and 0 <= y < 1872):
        raise ValueError("point is outside the panel")
    rx, ry = round(x * 1776 / 1403), round(y * 2400 / 1871)
    syn = event(0, 0, 0)
    down = (event(3, 0x2f, 0) + event(3, 0x39, int(time.time()) % 60000)
            + event(3, 0x35, rx) + event(3, 0x36, ry) + event(1, 330, 1) + syn)
    move = event(3, 0x35, min(rx + 1, 1776)) + event(3, 0x36, ry) + syn
    up = event(3, 0x39, -1) + event(1, 330, 0) + syn
    return down, move, up


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("x", type=int)
    parser.add_argument("y", type=int)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    touch = frames(args.x, args.y)
    if args.dry_run:
        for frame in touch:
            print(frame.hex())
        return
    ssh = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10",
           "-o", "UserKnownHostsFile=/private/tmp/inkhub-paper-pure-known-hosts",
           "-i", os.environ.get("LIBRA2_KEY", str(Path.home() / ".ssh/libra2_ed25519")), "root@10.11.99.1"]
    guard = ("test \"$(tr -d '\\000' </proc/device-tree/model)\" = 'reMarkable Tatsu' && "
             "test \"$(uname -m)\" = aarch64 && "
             "test \"$(cat /sys/class/input/event3/device/name)\" = 'Elan touch input'")
    subprocess.run(ssh + [guard], check=True)
    # Keep the cadence on the device, not across three SSH handshakes: network
    # latency otherwise turns a short tap into KOReader's long-press gesture.
    writes = ["dd of=/dev/input/event3 bs=24 count=" + str(len(frame) // 24)
              + " 2>/dev/null" for frame in touch]
    subprocess.run(ssh + ["; sleep 0.08; ".join(writes)],
                   input=b"".join(touch), check=True)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Twenty small authored originals for the sleep-cache rotation/budget probe."""
from pathlib import Path
import sys

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
for n in range(20):
    pixels = bytes((x * 3 + y + n * 11) % 256 for y in range(64) for x in range(64))
    (out / f"round87g-test-{n:02}.pgm").write_bytes(b"P5\n64 64\n255\n" + pixels)
print(out)

#!/usr/bin/env python3
"""Check weekday alignment in a portrait Stats History capture from tools/shot.sh.

Usage: python3 tools/check-stats-calendar.py out/shots/<history>.png
Accepts the 8-bit grey, unfiltered PNG format written by tools/fb2png.py.
This checks the real ARM output, which can differ from the native preview.
"""
import struct
import sys
import zlib
from pathlib import Path


def check(path):
    data = Path(path).read_bytes()
    assert data[:8] == b'\x89PNG\r\n\x1a\n', 'not a PNG'
    offset, compressed = 8, bytearray()
    width = height = 0
    while offset < len(data):
        size = struct.unpack_from('>I', data, offset)[0]
        kind = data[offset + 4:offset + 8]
        payload = data[offset + 8:offset + 8 + size]
        if kind == b'IHDR':
            width, height, depth, colour, compression, filtering, interlace = struct.unpack('>IIBBBBB', payload)
            assert (depth, colour, compression, filtering, interlace) == (8, 0, 0, 0, 0)
        elif kind == b'IDAT':
            compressed.extend(payload)
        offset += size + 12
    assert (width, height) == (1264, 1680), 'use a portrait History capture'
    pixels = zlib.decompress(compressed)
    assert len(pixels) == (width + 1) * height
    assert all(pixels[y * (width + 1)] == 0 for y in range(height)), 'unsupported PNG filter'
    for month in range(3):
        for day in range(7):
            centre = 64 + month * 402 + (day + 0.5) * 47.4
            ink = [x for x in range(int(centre - 18), int(centre + 18))
                   if any(pixels[y * (width + 1) + 1 + x] < 190 for y in range(410, 438))]
            assert ink, f'missing weekday {month}/{day}'
            middle = (ink[0] + ink[-1]) / 2
            assert abs(middle - centre) < 3, f'weekday {month}/{day}: centre {middle}, expected {centre:.1f}'
    print('21 weekday labels centred over their calendar columns')


if __name__ == '__main__':
    check(sys.argv[1])

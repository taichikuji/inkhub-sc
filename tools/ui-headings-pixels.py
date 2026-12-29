#!/usr/bin/env python3
"""Check real software-renderer BMP fixtures for unfilled, visible headings."""
from pathlib import Path
import struct
import sys


def bitmap(path):
    data = path.read_bytes()
    offset = struct.unpack_from('<I', data, 10)[0]
    width, height = struct.unpack_from('<ii', data, 18)
    assert data[:2] == b'BM' and struct.unpack_from('<H', data, 28)[0] == 24
    assert width > 0 and height > 0
    stride = (width * 3 + 3) & ~3
    def pixel(x, y):
        at = offset + (height - 1 - y) * stride + x * 3
        return tuple(data[at:at + 3])
    return width, height, pixel


def main(folder):
    paths = sorted(Path(folder).glob('heading-*.bmp'))
    assert len(paths) == 29, f'expected all 29 fixtures, got {len(paths)}'
    for path in paths:
        w, h, pixel = bitmap(path)
        name = path.stem
        dark = name.endswith('-true')
        if name.startswith('heading-search-'):
            top, inset = 365, 122
        elif name.startswith('heading-statistics-'):
            top, inset = 760, w - 1160
        elif name.startswith(('heading-reader-', 'heading-advanced-', 'heading-margins-')):
            top, inset = 272, 209
        else:
            top, inset = 318, 64
        paper = (0, 0, 0) if dark else (255, 255, 255)
        # The empty right-hand end of the former block must be paper, not grey.
        for y in range(top + 5, top + 35):
            for x in range(w - inset - 35, w - inset - 10):
                assert pixel(x, y) == paper, (path.name, x, y, pixel(x, y))
        # A blank rectangle is not a passing heading: require visible text.
        ink = sum(pixel(x, y) != paper for y in range(top, top + 47)
                  for x in range(75, 500))
        assert ink > 40, (path.name, 'heading has no visible ink')
        if name.startswith('heading-advanced-'):
            for y in range(700, 735):
                for x in range(w - 145, w - 115):
                    assert pixel(x, y) == paper, (path.name, 'preview header still filled', x, y)
        print(f'{path.name}: paper background and visible heading, {w}x{h}')


if __name__ == '__main__':
    main(sys.argv[1])

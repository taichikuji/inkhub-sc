#!/usr/bin/env python3
"""A RAM-safe ASCII atlas using the existing deterministic font rasterizer."""
import importlib.util
import pathlib
import sys

repo = pathlib.Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('splash', repo / 'tools/gen-splash.py')
splash = importlib.util.module_from_spec(spec)
spec.loader.exec_module(splash)
font = splash.TrueType(str(repo / 'mainline/src/libra2-launcher2/libra2-ui/fonts/NotoSans-Regular.ttf'))
canvas = splash.Canvas(64 * 16, 64 * 6)
scale = 32 / splash.cap_height_units(font)
for code in range(32, 127):
    x, y = (code - 32) % 16 * 64, (code - 32) // 16 * 64
    glyph = font.glyph_id(chr(code))
    # Clip each glyph to its cell: tall punctuation must not leak into the
    # previous atlas row and leave stray marks beneath unrelated letters.
    cell = splash.Canvas(64, 64)
    cell.fill(splash.glyph_subpaths(font, glyph, scale, 2, 46))
    for row in range(64):
        start = (y + row) * canvas.w + x
        canvas.px[start:start + 64] = cell.px[row * 64:(row + 1) * 64]
    # First pixel is the advance, not ink. The renderer skips the top row.
    canvas.px[y * canvas.w + x] = min(63, round(font.advance(glyph) * scale) + 2)
splash.write_pgm(sys.argv[1], canvas)

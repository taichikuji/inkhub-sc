#!/usr/bin/env python3
"""Generate the round 3b EPDC test raster for the Libra 2 field sessions.

The round 3 field test (docs/kernel-boot-experiments.md section 17) improvised
this raster over SSH from the transcript; this tool makes it a repeatable
artefact so a bench build and a field session draw the same bytes. It writes
one full framebuffer frame for the mainline EPDC's fbdev route:

    cat testpat.raw > /dev/fb0

Layout, matched to what section 17 measured and round 3b needs to
discriminate (docs/plans/round-3b-grayscale.md):

  - top third: 1-px horizontal lines (alternating black/white rows).
    Exercises the gate-driver axis; a clean band here with a dirty vertical
    band below points away from gate timing.
  - middle third: 1-px vertical lines (alternating black/white columns).
    The section 17 column stripes have a ~5-6 fb-column period along this
    axis; a 1-px grating is the sharpest probe of source-driver/pixel-format
    aliasing.
  - bottom third: 16-step grayscale ramp, left black to right white, levels
    i*17 for i in 0..15 (0x00 to 0xFF). The section 17 luminance profile
    (oscillating ~90-135 of 255, never reaching white) was read off exactly
    such a ramp; 16 steps is one per GC16 gray level.

The geometry is the panel's native mode as the driver reports it ("Mode:
1680 x 1264", section 17) and the format is the fbdev emulation's XRGB8888
(32bpp, /dev/fb0, little endian: bytes B,G,R,X), so one frame is
1680 * 1264 * 4 = 8494080 bytes. Grays are written with R=G=B, which the
driver's own conversion collapses via ITU BT.601 to the same value
(epdc_update.c:353-354).

Usage:
    gen-testpat.py <out.raw> [--width 1680] [--height 1264]

Exits 0 only if the written size is exactly width*height*4.
"""

import argparse
import sys

WIDTH = 1680
HEIGHT = 1264
RAMP_STEPS = 16


def gray_px(v):
    """One XRGB8888 little-endian pixel of gray level v: B, G, R, X."""
    return bytes((v, v, v, 0))


def row_of(width, value_for_x):
    row = bytearray()
    for x in range(width):
        row += gray_px(value_for_x(x))
    return bytes(row)


def build_frame(width, height):
    black_row = row_of(width, lambda x: 0x00)
    white_row = row_of(width, lambda x: 0xFF)
    vlines_row = row_of(width, lambda x: 0x00 if x % 2 == 0 else 0xFF)
    ramp_row = row_of(
        width, lambda x: min(RAMP_STEPS - 1, x * RAMP_STEPS // width) * 17)

    hband_end = height // 3
    vband_end = 2 * height // 3

    frame = bytearray()
    for y in range(height):
        if y < hband_end:
            frame += black_row if y % 2 == 0 else white_row
        elif y < vband_end:
            frame += vlines_row
        else:
            frame += ramp_row
    return bytes(frame)


def build_bands(width, height):
    """DEVIATIONS 110 step 1: 16 full-width horizontal bands, band k at
    gray k*0x11, planting a known per-band from-state in the working
    buffer (the WB stores the written value regardless of what the panel
    optically shows)."""
    frame = bytearray()
    for y in range(height):
        k = min(15, y * 16 // height)
        frame += gray_px(k * 17) * width
    return bytes(frame)


def build_bars(width, height):
    """DEVIATIONS 110 step 2: 16 full-height vertical bars, bar j at gray
    j*0x11. Drawn OVER the bands, one photograph holds the panel's entire
    256-cell (from, to) transfer matrix."""
    row = b"".join(gray_px(min(15, x * 16 // width) * 17)
                   for x in range(width))
    return bytes(row * height)


PATTERNS = {"default": build_frame, "bands": build_bands, "bars": build_bars}


def main():
    ap = argparse.ArgumentParser(
        description="EPDC grayscale/stripe test raster (round 3b)")
    ap.add_argument("out", help="output file (raw XRGB8888 frame)")
    ap.add_argument("--width", type=int, default=WIDTH)
    ap.add_argument("--height", type=int, default=HEIGHT)
    ap.add_argument("--pattern", choices=sorted(PATTERNS), default="default",
                    help="default = round 3b raster; bands/bars = the two "
                         "halves of DEVIATIONS 110's (from,to)-matrix draw")
    args = ap.parse_args()

    frame = PATTERNS[args.pattern](args.width, args.height)
    expected = args.width * args.height * 4
    if len(frame) != expected:
        print(f"FAIL: built {len(frame)} bytes, expected {expected}")
        return 1

    with open(args.out, "wb") as f:
        f.write(frame)
    print(f"wrote {args.out}: {args.width}x{args.height} XRGB8888, "
          f"{expected} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())

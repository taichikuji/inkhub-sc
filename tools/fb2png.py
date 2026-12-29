#!/usr/bin/env python3
"""Turn a raw framebuffer dump from the device into a portrait PNG.

    fb2png.py RAW OUT.png [--width 1680 --height 1264 --stride 6720 --bpp 32]
    [--rotate 0|90|180|270] [--channel 0..3]
    fb2png.py SHOT.pgm OUT.png --pgm

--pgm reads a binary P5 instead of a raw framebuffer: the reMarkable 2's
display owner writes one of those, already one byte a pixel at the panel's
own sixteen levels, so there is nothing to de-interleave and nothing to
turn. Its geometry comes out of the file's own header.

The device's fb0 is 32 bits per pixel in the panel's native landscape
orientation; what the reader sees is that buffer rotated to portrait. One
channel is taken as grey (the panel is grey, so all three carry the same
value). Standard library only: the PNG is written with stored deflate
blocks, so no dependency is needed on a Mac that has never seen pip.
"""
import argparse
import struct
import sys
import zlib


def png_grey(width, height, rows):
    raw = b"".join(b"\x00" + r for r in rows)

    def chunk(kind, data):
        c = kind + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b"")


def read_pgm(data):
    """Width, height and the pixel bytes of a binary P5, or an exit.

    Refuses rather than guessing: a header this does not understand, a
    maxval that is not 255, or a body that is not exactly width by height
    is a truncated or foreign file, and a picture made out of one would
    be a picture of nothing.
    """
    fields = []
    at = 0
    while len(fields) < 4:
        while at < len(data) and data[at:at + 1].isspace():
            at += 1
        if data[at:at + 1] == b"#":
            while at < len(data) and data[at:at + 1] not in (b"\n", b"\r"):
                at += 1
            continue
        start = at
        while at < len(data) and not data[at:at + 1].isspace():
            at += 1
        if at == start:
            sys.exit("fb2png: this is not a binary PGM")
        fields.append(data[start:at])
    at += 1
    if fields[0] != b"P5":
        sys.exit(f"fb2png: expected a binary PGM (P5), found {fields[0]!r}")
    if fields[3] != b"255":
        sys.exit(f"fb2png: expected a maxval of 255, found {fields[3]!r}")
    width, height = int(fields[1]), int(fields[2])
    body = data[at:]
    if len(body) != width * height:
        sys.exit(f"fb2png: {width}x{height} is {width * height} bytes and this one carries "
                 f"{len(body)}")
    return width, height, body


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("raw")
    ap.add_argument("out")
    ap.add_argument("--width", type=int, default=1680)
    ap.add_argument("--height", type=int, default=1264)
    ap.add_argument("--stride", type=int, default=6720)
    ap.add_argument("--bpp", type=int, default=32)
    ap.add_argument("--rotate", type=int, default=270, choices=(0, 90, 180, 270))
    ap.add_argument("--channel", type=int, default=1)
    ap.add_argument("--pgm", action="store_true",
                    help="the input is a binary P5, as remarkable-session --shot writes")
    a = ap.parse_args()
    if a.pgm:
        width, height, body = read_pgm(open(a.raw, "rb").read())
        rows = [body[y * width:(y + 1) * width] for y in range(height)]
        open(a.out, "wb").write(png_grey(width, height, rows))
        print(f"fb2png: {a.out} {width}x{height}")
        return
    data = open(a.raw, "rb").read()
    bpp = a.bpp // 8
    need = a.stride * a.height
    if len(data) < need:
        sys.exit(f"fb2png: {a.raw} is {len(data)} bytes, need {need}")
    grey = []
    for y in range(a.height):
        row = data[y * a.stride : y * a.stride + a.width * bpp]
        grey.append(bytes(row[a.channel::bpp]) if bpp > 1 else bytes(row))
    w, h = a.width, a.height
    if a.rotate == 90:
        # Clockwise: the new row x reads the old column x from bottom to top.
        rows = [bytes(grey[h - 1 - j][i] for j in range(h)) for i in range(w)]
        w, h = h, w
    elif a.rotate == 270:
        rows = [bytes(grey[j][w - 1 - i] for j in range(h)) for i in range(w)]
        w, h = h, w
    elif a.rotate == 180:
        rows = [bytes(reversed(r)) for r in reversed(grey)]
    else:
        rows = grey
    open(a.out, "wb").write(png_grey(w, h, rows))
    print(f"fb2png: {a.out} {w}x{h}")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
#
# gen-fastfetch-logo.py - the splash mark, as thirty columns by sixteen rows of
# text, for fastfetch to print in the terminal.
#
# Round 7i. Run it inside the build container, never on the host:
#
#   docker run --rm -v "$PWD:/repo" -w /repo --entrypoint bash \
#       libra2-linux-build -c 'python3 tools/gen-fastfetch-logo.py --write'
#
# IT DOES NOT DRAW ANYTHING ITSELF
#
# The mark is tools/gen-splash.py's, and this file imports that one rather than
# copying a curve out of it. gen-splash.py's header makes the case: the
# geometry model there is the single source and every output is an export of
# it. A second description of the same ink is a second thing to keep in step,
# and the one that goes stale is always the one nobody is looking at. So the
# candidate letter, the seed, the shapes and the rasteriser all come from
# there, and what is here is only the reduction: greys to characters.
#
# WHY ASCII AND NOT THE SHADE BLOCKS
#
# The obvious rendering is U+2591..U+2593 and U+2588, four levels of grey in
# one column of text. They cannot be used, and the reason was measured rather
# than assumed. The terminal draws from a glyph atlas baked by the launcher's
# build.rs out of Droid Sans Mono, and the face itself has no glyph for any of
# them:
#
#   U+2588 FULL BLOCK          glyph id 0
#   U+2591 LIGHT SHADE         glyph id 0
#   U+2592 MEDIUM SHADE        glyph id 0
#   U+2593 DARK SHADE          glyph id 0
#   U+2580 UPPER HALF BLOCK    glyph id 0
#   U+2584 LOWER HALF BLOCK    glyph id 0
#   U+25A0 BLACK SQUARE        glyph id 0
#
# (--check-face prints that table from the shipped face, so the finding can be
# re-taken rather than believed.) The atlas is narrower still - printable
# ASCII, Latin-1, Y-diaeresis and the euro, which is exactly what the on-screen
# keyboard can type - so even a face that had them would not put them on the
# panel. A character the grid cannot draw is a hole in the picture, so the ramp
# below is ASCII and the logo is checkable against that in tests/38.
#
# THE ASPECT RATIO IS THE CELL'S, NOT THE CHARACTER GRID'S
#
# A terminal cell on this device is 18 px by 36 px, so thirty by sixteen cells
# is 540 px by 576 px - nearly square, but not square, and a square mark
# stretched to fill it would be six percent tall. The mark's own ink box is
# fitted into that pixel box with one scale factor for both axes and centred,
# which leaves a little paper at the sides rather than a distorted splash. The
# cell size is read out of the launcher's build.rs rather than written down
# twice; if that file changes the numbers, this one fails loudly instead of
# quietly producing a logo of the wrong shape.

import argparse
import importlib.util
import os
import re
import sys

# The mark: thirty columns by sixteen rows, which is the block round 7i asks
# for and which leaves the terminal's other 38 columns for the module list.
LOGO_COLS = 30
LOGO_ROWS = 16

# The characters the ramp is built from: the classic ten-level ASCII set.
#
# The ORDER is not taken from this line. Each one is rasterised out of the
# terminal's own face at the terminal's own size and the ramp is sorted by how
# much of a cell it actually inks, because the received order is wrong: a
# hyphen covers 0.0360 of a cell and a colon 0.0366, so " .:-" puts them the
# wrong way round, and a plus covers 0.0761 against an equals sign's 0.0908, so
# "=+" is backwards too. Measured, both of them, by --check-face.
RAMP_CHARS = " .:-=+*#%@"

# The size the terminal's atlas is baked at, from the launcher's build.rs. The
# ramp is measured at it because a face's ink per cell is a property of the
# size it is rasterised at, not of the outline alone.
RAMP_PX = 29.0

# Where the terminal's cell size is defined. Parsed rather than repeated: these
# two numbers decide the shape of the picture.
BUILD_RS = "mainline/src/libra2-launcher2/libra2-ui/build.rs"

# The face the terminal's atlas is baked from, for --check-face.
FACE = "mainline/src/libra2-launcher2/libra2-ui/fonts/DroidSansMono.ttf"

# The characters that would have made a better ramp, and do not exist. See the
# header. --check-face reports on exactly these.
WANTED_BLOCKS = [
    (0x2588, "FULL BLOCK"),
    (0x2591, "LIGHT SHADE"),
    (0x2592, "MEDIUM SHADE"),
    (0x2593, "DARK SHADE"),
    (0x2580, "UPPER HALF BLOCK"),
    (0x2584, "LOWER HALF BLOCK"),
    (0x25A0, "BLACK SQUARE"),
]

# Where the logo ships. The overlay copy is what Buildroot bakes into
# out/rootfs.tar; build-p1-image.sh regenerates it into the staging tree on
# every p1 build for the same reason it regenerates the splash, so an image
# cannot carry a logo older than the tree that built it.
LOGO_PATH = "br2-external/board/kobo/libra2/rootfs-overlay/etc/fastfetch/logo.txt"

GEN_SPLASH = "tools/gen-splash.py"


def load_gen_splash(repo):
    """tools/gen-splash.py, as a module. Its name has a hyphen in it."""
    path = os.path.join(repo, GEN_SPLASH)
    spec = importlib.util.spec_from_file_location("libra2_gen_splash", path)
    if spec is None or spec.loader is None:
        raise RuntimeError("%s could not be loaded as a module" % path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def cell_size(repo):
    """The terminal's cell, in panel pixels, from the launcher's build.rs."""
    path = os.path.join(repo, BUILD_RS)
    with open(path, "r", encoding="utf-8") as f:
        text = f.read()
    out = []
    for name in ("CELL_W", "CELL_H"):
        m = re.search(r"^const %s: usize = (\d+);" % name, text, re.MULTILINE)
        if not m:
            raise ValueError(
                "%s no longer declares %s as a const usize, so the cell size "
                "this logo is shaped by cannot be read" % (path, name)
            )
        out.append(int(m.group(1)))
    w, h = out
    if w <= 0 or h <= 0:
        raise ValueError("%s declares a cell of %dx%d" % (path, w, h))
    return w, h


def mark_canvas(gs, letter):
    """The mark alone - no word - rasterised on the panel-sized field."""
    if letter not in gs.CANDIDATES:
        raise ValueError("no candidate %r; there are %s" % (letter, sorted(gs.CANDIDATES)))
    seed, builder, _ = gs.CANDIDATES[letter]
    subpaths = builder(gs.MARK_CX, gs.MARK_CY, gs.Rng(seed))
    canvas = gs.Canvas(gs.PANEL_W, gs.PANEL_H)
    canvas.fill(subpaths)
    return canvas


# Set from gen-splash when it is loaded; 255 is its value since the splash
# became black ink on a white field.
FIELD = 255


def ink_box(canvas):
    """The smallest rectangle holding every inked pixel: x0, y0, w, h."""
    x0, y0 = canvas.w, canvas.h
    x1, y1 = -1, -1
    for y in range(canvas.h):
        row = canvas.px[y * canvas.w : (y + 1) * canvas.w]
        first = None
        last = None
        for x, v in enumerate(row):
            if v != FIELD:
                if first is None:
                    first = x
                last = x
        if first is None:
            continue
        if y < y0:
            y0 = y
        y1 = y
        if first < x0:
            x0 = first
        if last > x1:
            x1 = last
    if x1 < 0:
        raise ValueError("the mark rendered no ink at all")
    return x0, y0, x1 - x0 + 1, y1 - y0 + 1


def ramp(gs, font, cell_w, cell_h):
    """RAMP_CHARS, sorted by the ink each one actually puts in a cell.

    Returned as a list of (coverage, character), ascending, where coverage is
    the share of an 18x36 cell the glyph fills at the atlas's own size. The
    glyph is rasterised by gen-splash.py's own filler, so the number is the one
    that face produces rather than a designer's impression of it.

    The position it is rasterised at does not matter: what is counted is the
    total ink, and a glyph is the same weight wherever it sits in its cell.
    The canvas is far larger than the cell so nothing can be clipped, which
    would count as lighter ink and quietly reorder the ramp.
    """
    scale = RAMP_PX / font.units_per_em
    out = []
    for ch in RAMP_CHARS:
        gid = font.glyph_id(ch)
        if gid == 0 and ch != " ":
            raise ValueError(
                "%s has no glyph for %r, and the ramp cannot use a character "
                "the terminal cannot draw" % (FACE, ch)
            )
        side = 4 * (cell_w + cell_h)
        canvas = gs.Canvas(side, side)
        subpaths = gs.glyph_subpaths(font, gid, scale, side / 3.0, side * 2.0 / 3.0)
        if subpaths:
            canvas.fill(subpaths)
        # Ink is distance from the field, whichever way round the splash is drawn.
        out.append((sum(abs(v - FIELD) for v in canvas.px) / (cell_w * cell_h * 255.0), ch))
    out.sort()
    if out[0][1] != " ":
        raise ValueError("the lightest character in the ramp is not the space")
    return out


def block(canvas, levels, cols, rows, cell_w, cell_h):
    """The character block: one line per row, every line exactly cols wide."""
    bx, by, bw, bh = ink_box(canvas)

    # The pixel box the block occupies on the panel, and the one scale that
    # fits the mark inside it without changing its shape.
    box_w = cols * cell_w
    box_h = rows * cell_h
    scale = min(box_w / bw, box_h / bh)
    off_x = (box_w - bw * scale) / 2.0
    off_y = (box_h - bh * scale) / 2.0

    lines = []
    for r in range(rows):
        chars = []
        for c in range(cols):
            # This cell, in panel pixels, mapped back onto the mark.
            sx0 = bx + (c * cell_w - off_x) / scale
            sx1 = bx + ((c + 1) * cell_w - off_x) / scale
            sy0 = by + (r * cell_h - off_y) / scale
            sy1 = by + ((r + 1) * cell_h - off_y) / scale

            ix0 = max(bx, int(sx0))
            iy0 = max(by, int(sy0))
            ix1 = min(bx + bw, int(sx1 + 0.5))
            iy1 = min(by + bh, int(sy1 + 0.5))

            if ix1 <= ix0 or iy1 <= iy0:
                chars.append(levels[0][1])
                continue

            total = 0
            for y in range(iy0, iy1):
                base = y * canvas.w
                total += sum(abs(v - FIELD) for v in canvas.px[base + ix0 : base + ix1])
            mean = total / ((ix1 - ix0) * (iy1 - iy0) * 255.0)

            # The cell wants `mean` of its area inked; the character that comes
            # closest to inking that share of it wins. Scaled by the heaviest
            # character in the ramp, because a cell of solid ink has to reach
            # the top of the ramp and the heaviest ASCII character still leaves
            # three quarters of a cell white. Ties go to the earlier character,
            # which is the lighter one.
            target = mean * levels[-1][0]
            best = levels[0]
            for level in levels[1:]:
                if abs(level[0] - target) < abs(best[0] - target):
                    best = level
            chars.append(best[1])
        lines.append("".join(chars))
    return lines


def check_face(repo, gs):
    """What the terminal's face has, and what each ramp character weighs."""
    font = gs.TrueType(os.path.join(repo, FACE))
    cell_w, cell_h = cell_size(repo)
    print("%s, at %g px in a %dx%d cell:" % (FACE, RAMP_PX, cell_w, cell_h))
    missing = 0
    for cp, name in WANTED_BLOCKS:
        gid = font.glyph_id(chr(cp))
        if gid == 0:
            missing += 1
        print("  U+%04X %-18s glyph id %d%s" % (cp, name, gid, "  (missing)" if gid == 0 else ""))
    print(
        "  %d of %d shade or block characters are missing, so the ramp is ASCII"
        % (missing, len(WANTED_BLOCKS))
    )
    print("  the ramp, in the order the measurement puts it in:")
    for coverage, ch in ramp(gs, font, cell_w, cell_h):
        print("    %r inks %.4f of a cell" % (ch, coverage))
    return 0


def main(argv):
    ap = argparse.ArgumentParser(
        description="Render the shipped splash mark as a block of text for fastfetch."
    )
    ap.add_argument(
        "--repo", default=".", help="the repository root (default: the working directory)"
    )
    ap.add_argument(
        "--out",
        metavar="PATH",
        help="write the block to PATH (default: print it, and write nothing)",
    )
    ap.add_argument(
        "--write",
        action="store_true",
        help="write the block to the overlay copy at %s" % LOGO_PATH,
    )
    ap.add_argument(
        "--candidate",
        metavar="LETTER",
        help="override which splash candidate is rendered (default: the shipped one)",
    )
    ap.add_argument("--cols", type=int, default=LOGO_COLS, help="columns (default: %d)" % LOGO_COLS)
    ap.add_argument("--rows", type=int, default=LOGO_ROWS, help="rows (default: %d)" % LOGO_ROWS)
    ap.add_argument(
        "--check-face",
        action="store_true",
        help="report what the terminal's face has for shade and block characters, and exit",
    )
    args = ap.parse_args(argv)

    repo = os.path.abspath(args.repo)
    gs = load_gen_splash(repo)
    # The field the splash is drawn on, so ink is measured as distance from
    # it whichever way round the generator draws (black on white since the
    # ruling of 5 September 2026).
    global FIELD
    FIELD = gs.FIELD

    if args.check_face:
        return check_face(repo, gs)

    if args.cols < 1 or args.rows < 1:
        ap.error("a block of %dx%d has nothing in it" % (args.cols, args.rows))

    cell_w, cell_h = cell_size(repo)
    levels = ramp(gs, gs.TrueType(os.path.join(repo, FACE)), cell_w, cell_h)
    letter = args.candidate or gs.SHIPPED_CANDIDATE
    lines = block(mark_canvas(gs, letter), levels, args.cols, args.rows, cell_w, cell_h)

    text = "".join(line + "\n" for line in lines)

    paths = []
    if args.write:
        paths.append(os.path.join(repo, LOGO_PATH))
    if args.out:
        paths.append(args.out)

    if not paths:
        sys.stdout.write(text)
        return 0

    for path in paths:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="ascii", newline="\n") as f:
            f.write(text)
        print(
            "logo: candidate %s, %dx%d characters, cell %dx%d px -> %s"
            % (letter, args.cols, args.rows, cell_w, cell_h, path)
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

#!/usr/bin/env python3
"""Compare a stock reading page against ours, pixel by pixel and line by line.

Reader round 10, item 3. `docs/plans/reader-round-10-fidelity.md` asks for a
harness that takes a stock screenshot of a page (Kobo's own capture, 1264 by
1680) and our reader's render of the same book at the same position, and says
where the two disagree: line count, baseline pitch, margins, the first and last
word on every line, and a diff image.

WHAT THIS IS NOT. It is not OCR and it never guesses at a letter. A "word" here
is a run of ink columns inside one line's rows with no gap in it wider than the
word-gap threshold, and what is reported is the box, not the text. Two pages
that set the same words at the same places give the same boxes; that is the
whole of the claim.

WHAT IT MEASURES, in order.

 1. Decode. Both files are read with `zlib` and `struct` and nothing else, into
    one byte of grey per pixel. Colour types 0, 2, 3, 4 and 6 are handled at
    bit depths 1, 2, 4, 8 and 16; an interlaced PNG is refused rather than
    guessed at. Colour is flattened to luma the way the survey's own decode
    did it, 0.299 R + 0.587 G + 0.114 B (docs/reader-survey/photos.md 4.0).

 2. Ink. A pixel is ink when its grey level is at or under `--ink` (127 by
    default, which takes the four dark levels of the eight the body text is
    quantised to and leaves the four light ones as paper: photos.md 4.2).

 3. Rules and bands. A row whose ink covers `--rule-frac` of the width (0.90)
    is a RULE: stock's hairlines are one pixel, pure black and full width. Any
    other row with ink in it joins its neighbours into an ink RUN.

 4. The body block. Two signals are asked for each edge and the TIGHTER wins.
    At the top: the last rule ending in the top 40 % of the frame, and the last
    ink run ending inside the top `--head-frac` (10 %), which is the header
    band. At the bottom: the first rule starting after 60 %, and the first ink
    run starting after `--foot-frac` (90 %), the footer band. Both frames the
    survey measured need this. `fb-114501` has hairlines at y 158 and y 1344
    and a top bar above the first. `fb-114418`, bars hidden, has no hairline
    around the text at all but does have a full-width one at y 1663, the book's
    own progress track BELOW the footer caps: taking that as the bottom would
    swallow the footer band as a ninth line.

 5. The lines. Every ink run wholly inside the block is a line. For each one:
    its first and last ink row, its left and right ink column, and its
    BASELINE, taken as the lowest row whose ink count is still at least half
    the line's own peak. Above the baseline sit the x-height and the caps, and
    below it only the descenders, so the count falls off a cliff there.

 6. The words. Inside one line's rows, the columns that carry ink are grouped
    into runs, and two runs join when the gap between them is under the word
    gap: `--word-gap` in pixels, or by default `--word-gap-frac` (0.20) of that
    line's own ink height, never less than 2 px. Stock's body sets a 67 px ink
    height, so the default threshold is 13 px there, well above the letter
    gaps and well under a justified word space.

THE REPORT is plain text on stdout and, with `--report`, in a file as well.
`docs/reader/round-10-fonts.md` section 5 shows one and names every column. An
ink run with one end inside the block and one outside is neither a line nor
chrome, and is named as a WARN rather than dropped in silence: a boundary
landing in the middle of a line is the one way this measurement goes quietly
wrong.

THE DIFF IMAGE, with `--diff`, is an RGB PNG the size of the inputs: black
where both have ink, red where only A has, blue where only B has, white where
neither does. The detected body boundaries are drawn in the outer 24 px of the
margins, green for A and orange for B, so they never sit over the text.

THE VERDICT. Every pixel measure may move by `--tolerance` (2 px) and still
count as the same. Two things may not: the line count and the word counts,
which are compared exactly. Two things are not scored at all: where the top and
the bottom of the block were found, because that is a fact about the chrome
around the text and not about the text. The same page with the bars up and with
them away is bounded by different things and does not move by a pixel
(photos.md 4.2), and this harness says so.

EXIT STATUS. 0 when every scored measure agrees, 1 when the two differ, 2 when
an input could not be read or an argument made no sense. A difference is a
result and not an error, which is why it is 1 and not 2.

Standard library only. This runs in the build container, where pip has never
been run.
"""

import argparse
import os
import struct
import sys
import zlib

REPORT_FORMAT = 1

PNG_MAGIC = b"\x89PNG\r\n\x1a\n"

# Channels per pixel, by PNG colour type. 3 is palette, which is one index.
CHANNELS = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
COLOUR_NAME = {
    0: "greyscale",
    2: "RGB",
    3: "palette",
    4: "greyscale with alpha",
    6: "RGBA",
}
# The bit depths PNG allows for each colour type. A file outside this table is
# refused rather than unpacked at a stride that would be somebody's guess.
DEPTHS = {
    0: (1, 2, 4, 8, 16),
    2: (8, 16),
    3: (1, 2, 4, 8),
    4: (8, 16),
    6: (8, 16),
}


class Loud(Exception):
    """Anything the harness refuses to guess at."""


# ---------------------------------------------------------------------------
# PNG decoding


def _unfilter(data, height, stride, bpp):
    """Undo the five PNG row filters in place, returning the raw scanlines."""
    out = bytearray(height * stride)
    pos = 0
    prev = bytearray(stride)
    for y in range(height):
        ft = data[pos]
        pos += 1
        line = bytearray(data[pos:pos + stride])
        pos += stride
        if len(line) != stride:
            raise Loud("the image data ends %d bytes into row %d of %d"
                       % (len(line), y, height))
        if ft == 0:
            pass
        elif ft == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 0xFF
        elif ft == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif ft == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif ft == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                if pa <= pb and pa <= pc:
                    pr = a
                elif pb <= pc:
                    pr = b
                else:
                    pr = c
                line[i] = (line[i] + pr) & 0xFF
        else:
            raise Loud("row %d uses filter type %d, which PNG does not define"
                       % (y, ft))
        out[y * stride:(y + 1) * stride] = line
        prev = line
    return out


def _expand_bits(line, width, depth):
    """One sample per byte, for the sub-byte bit depths."""
    out = bytearray(width)
    per = 8 // depth
    mask = (1 << depth) - 1
    for x in range(width):
        byte = line[x // per]
        shift = 8 - depth * (x % per + 1)
        out[x] = (byte >> shift) & mask
    return out


def read_png_grey(path):
    """Read a PNG into (width, height, rows, description).

    `rows` is a list of `bytes`, one grey level per pixel. The description is
    for the report, so a reader can see what was actually decoded.
    """
    try:
        with open(path, "rb") as fh:
            blob = fh.read()
    except OSError as exc:
        raise Loud("cannot read %s: %s" % (path, exc))
    if blob[:8] != PNG_MAGIC:
        raise Loud("%s is not a PNG (the signature is wrong)" % path)

    width = height = depth = colour = interlace = None
    palette = None
    trns = None
    idat = []
    pos = 8
    while pos + 8 <= len(blob):
        length = struct.unpack(">I", blob[pos:pos + 4])[0]
        kind = blob[pos + 4:pos + 8]
        body = blob[pos + 8:pos + 8 + length]
        if len(body) != length:
            raise Loud("%s: chunk %r is short" % (path, kind.decode("latin-1")))
        if kind == b"IHDR":
            (width, height, depth, colour, comp, filt,
             interlace) = struct.unpack(">IIBBBBB", body[:13])
            if comp != 0 or filt != 0:
                raise Loud("%s: compression %d filter %d is not PNG"
                           % (path, comp, filt))
        elif kind == b"PLTE":
            palette = body
        elif kind == b"tRNS":
            trns = body
        elif kind == b"IDAT":
            idat.append(body)
        elif kind == b"IEND":
            break
        pos += 12 + length

    if width is None:
        raise Loud("%s has no IHDR" % path)
    if interlace:
        raise Loud("%s is interlaced (Adam7). Save it without interlacing: "
                   "this harness will not guess at a de-interlace." % path)
    if colour not in CHANNELS:
        raise Loud("%s: colour type %d is not a PNG colour type"
                   % (path, colour))
    if depth not in DEPTHS[colour]:
        raise Loud("%s is colour type %d at %d bits, which PNG does not allow "
                   "(that type takes %s)"
                   % (path, colour, depth,
                      " or ".join(str(d) for d in DEPTHS[colour])))
    if colour == 3 and palette is None:
        raise Loud("%s says palette but carries no PLTE" % path)
    if not idat:
        raise Loud("%s has no IDAT" % path)

    try:
        raw = zlib.decompress(b"".join(idat))
    except zlib.error as exc:
        raise Loud("%s: the image data will not inflate: %s" % (path, exc))

    chans = CHANNELS[colour]
    bits = chans * depth
    stride = (width * bits + 7) // 8
    bpp = max(1, bits // 8)
    if len(raw) != height * (stride + 1):
        raise Loud("%s: %d bytes of image data, expected %d"
                   % (path, len(raw), height * (stride + 1)))
    lines = _unfilter(raw, height, stride, bpp)

    # Sixteen bit samples are taken by their high byte: this measures ink, and
    # the low byte cannot move a pixel across the threshold by more than one
    # level in 256.
    step = 2 if depth == 16 else 1
    scale = None
    if depth in (1, 2, 4):
        scale = 255 // ((1 << depth) - 1)

    rows = []
    for y in range(height):
        line = lines[y * stride:(y + 1) * stride]
        if depth in (1, 2, 4):
            samples = _expand_bits(line, width * chans, depth)
        else:
            samples = line
        if colour == 0:
            if scale is not None:
                row = bytes(s * scale for s in samples[:width])
            else:
                row = bytes(samples[0:width * step:step])
        elif colour == 4:
            row = bytes(samples[0:width * 2 * step:2 * step])
        elif colour == 3:
            row = bytearray(width)
            for x in range(width):
                i = samples[x] * 3
                if i + 2 >= len(palette):
                    raise Loud("%s: palette index %d is past the PLTE"
                               % (path, samples[x]))
                r, g, b = palette[i], palette[i + 1], palette[i + 2]
                row[x] = (299 * r + 587 * g + 114 * b) // 1000
            row = bytes(row)
        else:
            per = chans * step
            r = samples[0:width * per:per]
            g = samples[step:width * per:per]
            b = samples[2 * step:width * per:per]
            row = bytes((299 * r[x] + 587 * g[x] + 114 * b[x]) // 1000
                        for x in range(width))
        rows.append(row)

    if trns is not None and colour == 3:
        # A palette entry that is fully transparent is paper, not ink. Nothing
        # in the reader draws one, but a fixture could.
        clear = {i for i, a in enumerate(trns) if a == 0}
        if clear:
            fixed = []
            for y in range(height):
                line = lines[y * stride:(y + 1) * stride]
                idx = (_expand_bits(line, width, depth)
                       if depth in (1, 2, 4) else line[:width])
                row = bytearray(rows[y])
                for x in range(width):
                    if idx[x] in clear:
                        row[x] = 255
                fixed.append(bytes(row))
            rows = fixed

    desc = "%s %d bit" % (COLOUR_NAME[colour], depth)
    return width, height, rows, desc


# ---------------------------------------------------------------------------
# Measuring


class Word(object):
    def __init__(self, x0, x1, y0, y1):
        self.x0, self.x1, self.y0, self.y1 = x0, x1, y0, y1

    @property
    def width(self):
        return self.x1 - self.x0 + 1

    def box(self):
        return "%d-%d" % (self.x0, self.x1)


class Line(object):
    def __init__(self, y0, y1):
        self.y0, self.y1 = y0, y1
        self.baseline = y1
        self.x0 = self.x1 = 0
        self.ink = 0
        self.word_gap = 0
        self.words = []

    @property
    def height(self):
        return self.y1 - self.y0 + 1


class Page(object):
    def __init__(self, path):
        self.path = path
        self.width = self.height = 0
        self.desc = ""
        self.top = self.bottom = 0
        self.top_from = self.bottom_from = "nothing"
        self.lines = []
        self.rules = []
        self.straddles = []

    @property
    def first_ink(self):
        return self.lines[0].y0 if self.lines else -1

    @property
    def last_ink(self):
        return self.lines[-1].y1 if self.lines else -1

    @property
    def left(self):
        return min(ln.x0 for ln in self.lines) if self.lines else -1

    @property
    def right(self):
        return max(ln.x1 for ln in self.lines) if self.lines else -1

    @property
    def left_margin(self):
        return self.left if self.lines else -1

    @property
    def right_margin(self):
        return self.width - 1 - self.right if self.lines else -1

    @property
    def word_count(self):
        return sum(len(ln.words) for ln in self.lines)

    @property
    def pitches(self):
        return [self.lines[i + 1].baseline - self.lines[i].baseline
                for i in range(len(self.lines) - 1)]

    @property
    def pitch(self):
        return median(self.pitches)

    @property
    def ink_height(self):
        return median([ln.height for ln in self.lines])


def median(values):
    if not values:
        return -1
    s = sorted(values)
    n = len(s)
    if n % 2:
        return s[n // 2]
    # An even count gives the lower middle rather than an average: every number
    # this harness prints is a pixel row that exists in the frame.
    return s[n // 2 - 1]


def _runs(flags):
    """Index runs of truth in a list of booleans, as (start, end) inclusive."""
    out = []
    start = None
    for i, on in enumerate(flags):
        if on and start is None:
            start = i
        elif not on and start is not None:
            out.append((start, i - 1))
            start = None
    if start is not None:
        out.append((start, len(flags) - 1))
    return out


def measure(path, frame, opt):
    """Measure one decoded frame. `frame` is what read_png_grey returned.

    The decode is done by the caller, before this, so that two frames of
    different geometries can be refused for being different geometries rather
    than for whatever the smaller one then fails at.
    """
    width, height, rows, desc = frame
    if width < 8 or height < 8:
        raise Loud("%s is %d by %d, which is too small to measure"
                   % (path, width, height))

    # One byte per pixel, 1 for ink and 0 for paper. bytes.translate and
    # bytes.count are the whole of the inner loop: a 1264 by 1680 frame is
    # 2.1 million pixels and a per-pixel Python loop over it is not the shape
    # of a tool anyone will run ten times a page.
    table = bytes(1 if level <= opt.ink else 0 for level in range(256))
    masks = [row.translate(table) for row in rows]
    counts = [m.count(1) for m in masks]

    page = Page(path)
    page.width, page.height, page.desc = width, height, desc

    rule_min = int(round(opt.rule_frac * width))
    page.rules = _runs([c >= rule_min for c in counts])
    # Rule rows are left out of the ink runs: a hairline is not a band of text,
    # and a run of one full-width row would otherwise offer itself as the
    # header band and tie with the hairline it is.
    runs = _runs([0 < c < rule_min for c in counts])

    head_zone = int(round(opt.head_frac * height))
    foot_zone = int(round(opt.foot_frac * height))

    # Both signals are asked, and the TIGHTER of the two wins. Neither alone is
    # enough. With the bars shown (`fb-114501`) the hairlines are the boundary
    # and the header band is the top bar, well above it. With the bars hidden
    # (`fb-114418`) there are no hairlines around the text at all, but there IS
    # a full-width one at y 1663: the book's own progress track, below the
    # footer caps. Taking the hairline there would pull the footer band into
    # the body as a ninth line of sixteen "words".
    tops = []
    top_rules = [r for r in page.rules if r[1] < 0.40 * height]
    if top_rules:
        tops.append((top_rules[-1][1] + 1,
                     "the hairline at y %d" % top_rules[-1][1]))
    head = [r for r in runs if r[1] < head_zone]
    if head:
        tops.append((head[-1][1] + 1,
                     "the header band, rows %d to %d" % head[-1]))
    if tops:
        # The rule is first in the list, so it wins a tie with the band.
        page.top, page.top_from = max(tops, key=lambda t: t[0])
    else:
        page.top = 0
        page.top_from = "the top of the frame (no hairline, no header band)"

    bottoms = []
    foot_rules = [r for r in page.rules if r[0] > 0.60 * height]
    if foot_rules:
        bottoms.append((foot_rules[0][0] - 1,
                        "the hairline at y %d" % foot_rules[0][0]))
    foot = [r for r in runs if r[0] > foot_zone]
    if foot:
        bottoms.append((foot[0][0] - 1,
                        "the footer band, rows %d to %d" % foot[0]))
    if bottoms:
        page.bottom, page.bottom_from = min(bottoms, key=lambda t: t[0])
    else:
        page.bottom = height - 1
        page.bottom_from = "the bottom of the frame (no hairline, no footer band)"

    if page.bottom <= page.top:
        raise Loud("%s: the body block came out empty (top %d, bottom %d). "
                   "%s above, %s below." % (path, page.top, page.bottom,
                                            page.top_from, page.bottom_from))

    for y0, y1 in runs:
        if y1 < page.top or y0 > page.bottom:
            continue
        if y0 < page.top or y1 > page.bottom:
            # An ink run with one end inside the block and one outside is not
            # a line and not chrome. It is counted and named rather than
            # dropped, because a boundary landing in the middle of a line is
            # the one way this measurement goes quietly wrong.
            page.straddles.append((y0, y1))
            continue
        line = Line(y0, y1)
        line.ink = sum(counts[y0:y1 + 1])

        peak = max(counts[y0:y1 + 1])
        half = peak / 2.0
        line.baseline = y1
        for y in range(y1, y0 - 1, -1):
            if counts[y] >= half:
                line.baseline = y
                break

        # Columns carrying ink anywhere in the line, ORed row by row. The
        # integers are byte strings in disguise: every byte is 0 or 1, so a
        # bitwise or over the whole width is one CPython operation.
        acc = 0
        for y in range(y0, y1 + 1):
            acc |= int.from_bytes(masks[y], "big")
        cols = acc.to_bytes(width, "big")
        col_runs = _runs([c != 0 for c in cols])
        if not col_runs:
            continue
        line.x0, line.x1 = col_runs[0][0], col_runs[-1][1]

        gap = opt.word_gap
        if gap is None:
            gap = max(2, int(round(opt.word_gap_frac * line.height)))
        line.word_gap = gap

        merged = [list(col_runs[0])]
        for a, b in col_runs[1:]:
            if a - merged[-1][1] - 1 < gap:
                merged[-1][1] = b
            else:
                merged.append([a, b])

        for a, b in merged:
            wy0, wy1 = y1, y0
            for y in range(y0, y1 + 1):
                if masks[y][a:b + 1].count(1):
                    if y < wy0:
                        wy0 = y
                    wy1 = y
            line.words.append(Word(a, b, wy0, wy1))
        page.lines.append(line)

    if not page.lines:
        raise Loud("%s: no lines of body text between rows %d and %d. "
                   "Is this a chapter opening or a cover page?"
                   % (path, page.top, page.bottom))
    return page, masks


# ---------------------------------------------------------------------------
# The diff image

# code 0 neither, 1 B only, 2 A only, 3 both.
DIFF_COLOURS = {
    0: (255, 255, 255),
    1: (40, 80, 220),
    2: (220, 40, 40),
    3: (0, 0, 0),
}
GUIDE_A = (0, 140, 60)
GUIDE_B = (230, 120, 0)
GUIDE_PX = 24


def _chunk(kind, body):
    return (struct.pack(">I", len(body)) + kind + body
            + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF))


def write_diff(path, width, height, masks_a, masks_b, page_a, page_b):
    ink_a = bytes(2 if i else 0 for i in range(256))
    ink_b = bytes(1 if i else 0 for i in range(256))
    chan = []
    for c in range(3):
        chan.append(bytes(DIFF_COLOURS.get(v, (255, 255, 255))[c]
                          for v in range(256)))

    guides = {}
    for y, colour, side in ((page_a.top, GUIDE_A, "left"),
                            (page_a.bottom, GUIDE_A, "left"),
                            (page_b.top, GUIDE_B, "right"),
                            (page_b.bottom, GUIDE_B, "right")):
        if 0 <= y < height:
            guides.setdefault(y, []).append((colour, side))

    out = bytearray()
    for y in range(height):
        a = int.from_bytes(masks_a[y].translate(ink_a), "big")
        b = int.from_bytes(masks_b[y].translate(ink_b), "big")
        codes = (a + b).to_bytes(width, "big")
        row = bytearray(3 * width)
        row[0::3] = codes.translate(chan[0])
        row[1::3] = codes.translate(chan[1])
        row[2::3] = codes.translate(chan[2])
        for colour, side in guides.get(y, ()):
            span = (range(0, min(GUIDE_PX, width)) if side == "left"
                    else range(max(0, width - GUIDE_PX), width))
            for x in span:
                row[3 * x], row[3 * x + 1], row[3 * x + 2] = colour
        out.append(0)
        out += row

    png = bytearray(PNG_MAGIC)
    png += _chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    png += _chunk(b"IDAT", zlib.compress(bytes(out), 9))
    png += _chunk(b"IEND", b"")
    with open(path, "wb") as fh:
        fh.write(bytes(png))
    return len(png)


# ---------------------------------------------------------------------------
# The report


def _diffline(name, a, b, tol, note=""):
    d = b - a
    flag = "" if abs(d) <= tol else "  DIFF"
    tail = ("   %s" % note) if note else ""
    return "  %-22s %8s %8s %8s%s%s" % (name, a, b, "%+d" % d, flag, tail)


# Which block measures count towards the verdict, and how far each may move.
#
# The two BOUNDARIES are shown and not scored. Where the block was found is a
# fact about the chrome around it: the same page with the bars up and with them
# away puts the block between different things (a hairline against a header
# band) while the text on it does not move by a pixel, which is what
# photos.md 4.2 measured and what this harness must report as no difference.
# A body that really has moved says so in the ink rows and the extents.
#
# The two COUNTS are scored at zero: eight lines against nine is not a nine
# that drifted two pixels, and neither is four words against five.
BLOCK_SCORE = {
    "top boundary": None,
    "bottom boundary": None,
    "line count": 0,
    "word count": 0,
}


def report(page_a, page_b, opt):
    out = []
    w = out.append
    w("reader-compare %d" % REPORT_FORMAT)
    w("")
    w("  A (stock)  %s" % page_a.path)
    w("             %d by %d, %s" % (page_a.width, page_a.height, page_a.desc))
    w("  B (ours)   %s" % page_b.path)
    w("             %d by %d, %s" % (page_b.width, page_b.height, page_b.desc))
    gap = ("%d px" % opt.word_gap if opt.word_gap is not None
           else "%.2f of the line's ink height, never under 2 px"
                % opt.word_gap_frac)
    w("  settings   ink at or under %d, a rule is %.0f%% of the width,"
      % (opt.ink, 100 * opt.rule_frac))
    w("             header zone %.0f%%, footer zone %.0f%%, word gap %s,"
      % (100 * opt.head_frac, 100 * opt.foot_frac, gap))
    w("             tolerance %d px" % opt.tolerance)
    w("")
    w("== the body block ==")
    w("")
    w("  A top    %s" % page_a.top_from)
    w("  A bottom %s" % page_a.bottom_from)
    w("  B top    %s" % page_b.top_from)
    w("  B bottom %s" % page_b.bottom_from)
    for tag, page in (("A", page_a), ("B", page_b)):
        for y0, y1 in page.straddles:
            w("  %s WARN   rows %d to %d cross the block boundary and were "
              "left out of the count" % (tag, y0, y1))
    w("")
    w("  %-22s %8s %8s %8s" % ("measure", "A", "B", "diff"))
    rows = [
        ("top boundary", page_a.top, page_b.top, ""),
        ("bottom boundary", page_a.bottom, page_b.bottom, ""),
        ("line count", len(page_a.lines), len(page_b.lines), ""),
        ("word count", page_a.word_count, page_b.word_count,
         "every line's boxes added up"),
        ("first ink row", page_a.first_ink, page_b.first_ink, ""),
        ("last ink row", page_a.last_ink, page_b.last_ink, ""),
        ("left ink extent", page_a.left, page_b.left, ""),
        ("right ink extent", page_a.right, page_b.right, ""),
        ("left margin", page_a.left_margin, page_b.left_margin, ""),
        ("right margin", page_a.right_margin, page_b.right_margin, ""),
        ("baseline pitch", page_a.pitch, page_b.pitch,
         "median of %d and %d gaps" % (len(page_a.pitches),
                                       len(page_b.pitches))),
        ("line ink height", page_a.ink_height, page_b.ink_height, "median"),
    ]
    differences = 0
    for name, a, b, note in rows:
        tol = BLOCK_SCORE.get(name, opt.tolerance)
        if tol is None:
            w(_diffline(name, a, b, max(abs(b - a), 0),
                        (note + "; " if note else "")
                        + "not scored, the chrome decides this"))
            continue
        line = _diffline(name, a, b, tol, note)
        if "DIFF" in line:
            differences += 1
        w(line)

    w("")
    w("  A pitches  %s" % (" ".join(str(p) for p in page_a.pitches) or "none"))
    w("  B pitches  %s" % (" ".join(str(p) for p in page_b.pitches) or "none"))
    w("")
    w("== the lines ==")
    w("")
    w("  n    rows          base   ink x         words  first        last")
    n = max(len(page_a.lines), len(page_b.lines))
    line_diffs = 0
    for i in range(n):
        la = page_a.lines[i] if i < len(page_a.lines) else None
        lb = page_b.lines[i] if i < len(page_b.lines) else None
        for tag, ln in (("A", la), ("B", lb)):
            if ln is None:
                w("  %-3d%s  %s" % (i + 1, tag, "no line here"))
                continue
            first = ln.words[0].box() if ln.words else "none"
            last = ln.words[-1].box() if ln.words else "none"
            w("  %-3d%s  %-13s %-6d %-13s %-6d %-12s %s"
              % (i + 1, tag, "%d-%d" % (ln.y0, ln.y1), ln.baseline,
                 "%d-%d" % (ln.x0, ln.x1), len(ln.words), first, last))
        if la is None or lb is None:
            line_diffs += 1
            w("       line %d is in only one of the two" % (i + 1))
            continue
        deltas = [
            ("top", lb.y0 - la.y0),
            ("base", lb.baseline - la.baseline),
            ("bottom", lb.y1 - la.y1),
            ("left", lb.x0 - la.x0),
            ("right", lb.x1 - la.x1),
            ("words", len(lb.words) - len(la.words)),
            ("first", lb.words[0].x0 - la.words[0].x0 if la.words and lb.words
             else 0),
            ("last", lb.words[-1].x1 - la.words[-1].x1 if la.words and lb.words
             else 0),
        ]
        bad = [k for k, v in deltas
               if abs(v) > (0 if k == "words" else opt.tolerance)]
        if bad:
            line_diffs += 1
            w("       diff: %s   DIFF on %s"
              % ("  ".join("%s %+d" % (k, v) for k, v in deltas),
                 ", ".join(bad)))
        else:
            w("       same within %d px" % opt.tolerance)
    w("")
    w("== the words ==")
    w("")
    for tag, page in (("A", page_a), ("B", page_b)):
        for i, ln in enumerate(page.lines):
            w("  %-3d%s  gap %-3d  ink %-6d  %s"
              % (i + 1, tag, ln.word_gap, ln.ink,
                 " ".join(wd.box() for wd in ln.words) or "none"))
    w("")
    w("== the verdict ==")
    w("")
    w("  %d lines in A, %d in B" % (len(page_a.lines), len(page_b.lines)))
    w("  %d block measures differ, %d lines differ" % (differences, line_diffs))
    same = differences == 0 and line_diffs == 0
    w("  %s" % ("SAME within %d px" % opt.tolerance if same
                else "DIFFERENT"))
    return "\n".join(out) + "\n", same


# ---------------------------------------------------------------------------


def build_parser():
    p = argparse.ArgumentParser(
        prog="reader-compare.py",
        description="Compare a stock reading page against our render of it.",
        formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--stock", required=True, metavar="A.png",
                   help="the stock screenshot (Kobo's own capture)")
    p.add_argument("--ours", required=True, metavar="B.png",
                   help="our render of the same book at the same position")
    p.add_argument("--report", metavar="FILE",
                   help="write the text report here as well as to stdout")
    p.add_argument("--diff", metavar="FILE.png",
                   help="write the diff image here")
    p.add_argument("--ink", type=int, default=127, metavar="LEVEL",
                   help="a pixel at or under this grey level is ink (127)")
    p.add_argument("--rule-frac", type=float, default=0.90, metavar="F",
                   help="a row is a hairline at this share of the width (0.90)")
    p.add_argument("--head-frac", type=float, default=0.10, metavar="F",
                   help="the header band ends inside this share of the height")
    p.add_argument("--foot-frac", type=float, default=0.90, metavar="F",
                   help="the footer band starts after this share of the height")
    p.add_argument("--word-gap", type=int, default=None, metavar="PX",
                   help="a gap this wide or wider splits two words")
    p.add_argument("--word-gap-frac", type=float, default=0.20, metavar="F",
                   help="or that gap as a share of the line's ink height (0.20)")
    p.add_argument("--tolerance", type=int, default=2, metavar="PX",
                   help="how far a measure may move and still count as the "
                        "same (2)")
    p.add_argument("--quiet", action="store_true",
                   help="write the report to --report only, not to stdout")
    return p


def main(argv):
    opt = build_parser().parse_args(argv)
    if not 0.0 < opt.rule_frac <= 1.0:
        raise Loud("--rule-frac is a share of the width, so 0 < f <= 1")
    for name, value in (("--head-frac", opt.head_frac),
                        ("--foot-frac", opt.foot_frac)):
        if not 0.0 < value < 1.0:
            raise Loud("%s is a share of the height, so 0 < f < 1" % name)
    if opt.head_frac >= opt.foot_frac:
        raise Loud("--head-frac %.2f is not above --foot-frac %.2f"
                   % (opt.head_frac, opt.foot_frac))
    if not 0 <= opt.ink <= 255:
        raise Loud("--ink is a grey level, so 0 to 255")
    if opt.word_gap is not None and opt.word_gap < 1:
        raise Loud("--word-gap is a pixel count, so 1 or more")
    if opt.word_gap is None and opt.word_gap_frac <= 0:
        raise Loud("--word-gap-frac is a share of the line's height, so > 0")
    if opt.tolerance < 0:
        raise Loud("--tolerance is a pixel count, so 0 or more")

    frame_a = read_png_grey(opt.stock)
    frame_b = read_png_grey(opt.ours)
    if frame_a[:2] != frame_b[:2]:
        raise Loud("the two frames are different sizes: %s is %d by %d and "
                   "%s is %d by %d. A comparison of different geometries "
                   "would be a comparison of nothing."
                   % (opt.stock, frame_a[0], frame_a[1],
                      opt.ours, frame_b[0], frame_b[1]))
    page_a, masks_a = measure(opt.stock, frame_a, opt)
    page_b, masks_b = measure(opt.ours, frame_b, opt)

    text, same = report(page_a, page_b, opt)
    if not opt.quiet:
        sys.stdout.write(text)
    if opt.report:
        parent = os.path.dirname(os.path.abspath(opt.report))
        if parent and not os.path.isdir(parent):
            os.makedirs(parent)
        with open(opt.report, "w") as fh:
            fh.write(text)
    if opt.diff:
        parent = os.path.dirname(os.path.abspath(opt.diff))
        if parent and not os.path.isdir(parent):
            os.makedirs(parent)
        size = write_diff(opt.diff, page_a.width, page_a.height,
                          masks_a, masks_b, page_a, page_b)
        if not opt.quiet:
            sys.stdout.write("\n  diff image %s, %d bytes\n"
                             % (opt.diff, size))
    return 0 if same else 1


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except Loud as err:
        sys.stderr.write("reader-compare: %s\n" % err)
        sys.exit(2)

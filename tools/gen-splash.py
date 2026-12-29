#!/usr/bin/env python3
#
# gen-splash.py - the splash: three procedural ink marks, the SVG they
# are described by, the PNG previews a human looks at, and the two files the
# device draws from.
#
# Round 17a added the second of those two. --asset writes the binary PGM
# libra2-splash reads at boot and on every halt; --asset-png writes the SAME
# canvas as an 8-bit greyscale PNG, because KOReader now owns sleep inside a
# book and its sleep screen wants an image file it can open. Both come off one
# compose+render, so the mark on the sleeping panel and the mark inside a book
# are the same mark by construction rather than by a promise.
#
# Round 17c added --caption, and with it the two other faces of this one
# picture. The sleep face and the powered-off face ARE the splash with one word
# under the name: the caption is set in the same serif at half the name's cap
# height, one name-gap below its baseline, and the whole group is re-centred
# with it, so a captioned face differs from the plain one in that word and in a
# 47 px lift and in nothing else. The generator takes any caption; the two the
# image installs are English words in the p1 build script, because the product
# name is the os-name file's alone and "Sleeping" is not the product's name.
#
# Round 7c. Run it inside the build container, never on the host:
#
#   docker run --rm -v "$PWD:/repo" -w /repo --entrypoint bash \
#       libra2-linux-build -c 'python3 tools/gen-splash.py --all'
#
# WHY IT IS PURE STANDARD LIBRARY
#
# The build container carries python3 and zlib and nothing else that draws:
# no rsvg-convert, no ImageMagick, no Pillow, no fontTools, and no network to
# fetch them with. Adding any of those would mean a Dockerfile change and a
# rebuild of the image for every person who checks the tree out, and it would
# put the byte-identity this round is tested on at the mercy of a rasteriser
# version: a librsvg point release that changes one antialiasing coefficient
# turns "the asset regenerates identically" into a red suite and a mystery.
#
# So the geometry model here is the single source, and both outputs are
# EXPORTS of it: the SVG writes the curves out, and the scanline filler in
# this file rasterises the same curves. There is no SVG parser here and there
# never should be - the SVG is a description of the model, not an input to it.
#
# DETERMINISM
#
# Every coordinate is quantised to 1/1000 px at construction, before it
# reaches either exporter, so a one-ulp difference in a libm sin() cannot walk
# into the output. The random numbers come from a xorshift32 written out
# below rather than from the random module, whose stream is a promise about a
# Python version rather than about this file.
#
# THE NAME LIVES IN ONE FILE AND IT IS NOT THIS ONE
#
# The word under the mark is read from the rootfs overlay's
# usr/share/libra2-linux/os-name, which is the same file the device reads.
# Nothing here hardcodes it. Changing the product name is editing that file
# and re-running this script.

import argparse
import math
import os
import struct
import sys
import zlib

# ---------------------------------------------------------------------------
# The panel, and the shape of the composition
# ---------------------------------------------------------------------------

# The logical portrait surface, which is what the launcher renders into and
# what the reader sees. The framebuffer itself reports landscape 1680x1264 and
# the turn is applied on the device, by libra2-splash, using the same rotation
# rule fb.rs uses. Nothing in this file knows about the panel's own axes.
PANEL_W = 1264
PANEL_H = 1680

# "the mark and the word together take about a third of the panel height".
# 1680 / 3 = 560, which is spent as: the mark's box, the gap, the cap height of
# the word. The group is then centred on both axes, so these three numbers and
# the panel size are the whole layout.
# The owner's ruling of 2026-09-03: the mark was huge on the glass, so it is
# drawn at a quarter of its designed size. The candidates below still build
# the mark at the size their comments describe, and compose() scales every
# subpath about the mark's centre by MARK_SCALE afterwards, so the ratios the
# candidates argue for are untouched and only the footprint changes. The box
# the layout reserves for it shrinks with it, which is what keeps the group
# centred with the word sitting the same distance under the mark.
MARK_SCALE = 0.25
MARK_BOX = int(400 * MARK_SCALE)
GAP = 72
# And the word at half its designed cap height, the same ruling: 88 was
# right beside a 400 px mark and shouts beside a 100 px one.
CAP_HEIGHT = 44
# Round 17c: the caption, at half the name's cap height. 22 px beside a 44 px
# name reads as a caption at arm's length rather than as a second title, and
# half is a ratio rather than a number that looked right at one size: the
# owner's ruling of 2026-09-03 halved the name and quartered the mark, and
# anything derived from them has to move when they move again.
CAPTION_HEIGHT = CAP_HEIGHT // 2
GROUP_H = MARK_BOX + GAP + CAP_HEIGHT

MARK_CX = PANEL_W / 2.0


def group_layout(captioned):
    """Where the mark's centre and the baselines land, captioned or not.

    The stack is mark, gap, name, and on a captioned face another gap and the
    caption, and the WHOLE stack is centred on the panel. So the caption does
    not hang off the bottom of the plain composition: adding it lifts the mark
    and the name by half of what it adds, (GAP + CAPTION_HEIGHT) / 2 = 47 px,
    and that lift is the only difference between the three faces the image
    installs besides the word itself.

    The gaps are measured the same way throughout: from the bottom of the
    thing above to the CAP TOP of the line below it, which is why each
    baseline sits its own cap height further down again.
    """
    height = GROUP_H
    if captioned:
        height += GAP + CAPTION_HEIGHT
    top = (PANEL_H - height) / 2.0
    mark_cy = top + MARK_BOX / 2.0
    baseline = top + MARK_BOX + GAP + CAP_HEIGHT
    caption_baseline = baseline + GAP + CAPTION_HEIGHT if captioned else None
    return mark_cy, baseline, caption_baseline


# The plain face's geometry, which is what it always was: these two names are
# group_layout's own answer for a face with no caption, written once so no
# reader has to hold two copies of the arithmetic in their head.
MARK_CY, BASELINE_Y, _ = group_layout(False)


def set_panel(w, h):
    """Compose for a panel of another size.

    The reMarkable 2 has no controller until the InkHub session's software
    TCON is up, so the session draws this splash itself as its first frame
    (libra2-launcher/examples/remarkable-session.rs). Its panel is 1404x1872
    and the Kobo's is 1264x1680, and a picture of the wrong panel is refused
    rather than stretched.

    Nothing about the composition changes: the mark and the word are built at
    the sizes the candidates argue for and the whole group is centred, so the
    only thing a different panel moves is where the centre is. Every derived
    number is recomputed here rather than left as whatever the import-time
    values were, which is the whole reason this is a function and not four
    assignments at the call site.
    """
    global PANEL_W, PANEL_H, MARK_CX, MARK_CY, BASELINE_Y
    PANEL_W, PANEL_H = w, h
    MARK_CX = PANEL_W / 2.0
    MARK_CY, BASELINE_Y, _ = group_layout(False)


def parse_panel(text):
    """`WxH`, as a pair. Anything else is a refusal with a reason."""
    parts = text.lower().split("x")
    if len(parts) != 2:
        raise ValueError("a panel is WxH, for example 1404x1872")
    w, h = (int(p) for p in parts)
    if w < 64 or h < 64 or w > 4096 or h > 4096:
        raise ValueError("a panel of %dx%d is not a panel this composes for" % (w, h))
    return w, h

# A little, and no more: 8% of the em opens the word up at this size without
# turning it into an acronym.
TRACKING_EM = 0.08

# Black on white, the way a page reads (ruling of 5 September 2026; it was
# white on black from round 7c until then): 255 is the white field, 0 is the
# ink of the mark. The EPDC drives 16 grey levels and the
# antialiasing between these two is what makes the content-derived waveform
# resolve to GC16 rather than DU. See docs/plans/round-7c-splash.md and the
# header of libra2-splash.c.
INK = 0
FIELD = 255

# The candidate the image ships. THIS IS THE OWNER'S CHOICE AND THIS LINE IS
# WHERE IT LIVES: the p1 builder generates the asset with no candidate
# argument, so changing this letter changes what the device draws and nothing
# else has to be told.
SHIPPED_CANDIDATE = "d"

# The two captioned faces the image installs beside the plain one, as
# suffix and word, for --all's benefit only. THE BUILD SCRIPT PASSES THESE
# WORDS ITSELF (scripts/in-container/build-p1-image.sh): the generator will
# set any caption, and this table is here so a person running --all sees the
# three faces a reader will actually meet rather than having to guess the
# arguments. tests/36-splash.sh holds the two lists against each other, so
# the duplication cannot go quietly stale.
#
# The suffixes are the asset names: splash-off.pgm and splash-sleep.pgm.
PREVIEW_CAPTIONS = (("off", "Powered off"), ("sleep", "Sleeping"))

# The launcher's serif face, which is the point: the word under the mark is
# set in the same face the UI it introduces is set in. Theme.face-serif is
# "Noto Serif" (mainline/src/libra2-launcher2/libra2-ui/ui/theme.slint), and this is the
# file the crate ships for it.
FONT_PATH = "mainline/src/libra2-launcher2/libra2-ui/fonts/NotoSerif-Regular.ttf"

# The one place the product name lives, on the device and here.
NAME_FILE = "br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"

# Where the outputs go. The previews are for people; the asset is for the
# device and is generated into the image at build time rather than committed.
SVG_DIR = "docs/design/splash"
PREVIEW_DIR = "out/preview"

# Sub-scanlines per pixel row in the filler. Four gives 4 x 256 levels of
# vertical resolution against exact horizontal coverage, which is more than
# the panel's sixteen greys can show.
SUBSAMPLES = 4

# Flattening steps per curve segment. Fixed rather than adaptive: an adaptive
# subdivision would make the output depend on a tolerance comparison, which is
# one more thing that could drift.
CURVE_STEPS = 16

# Quantisation applied to every coordinate as it is built. 1/1000 px is far
# finer than the quarter-pixel the filler can resolve and far coarser than any
# libm difference.
QUANT = 1000.0


def q(v):
    """Quantise one coordinate. Every point in this file goes through here."""
    return round(v * QUANT) / QUANT


# ---------------------------------------------------------------------------
# Random numbers we own
# ---------------------------------------------------------------------------


class Rng:
    """xorshift32.

    Written out rather than imported so the stream is a property of this file.
    Marsaglia's (13, 17, 5) triple, 32-bit, seeded non-zero.
    """

    def __init__(self, seed):
        self.s = seed & 0xFFFFFFFF
        if self.s == 0:
            self.s = 0x9E3779B9

    def next_u32(self):
        x = self.s
        x ^= (x << 13) & 0xFFFFFFFF
        x ^= x >> 17
        x ^= (x << 5) & 0xFFFFFFFF
        self.s = x
        return x

    def unit(self):
        """A float in [0, 1)."""
        return self.next_u32() / 4294967296.0

    def between(self, lo, hi):
        return lo + (hi - lo) * self.unit()

    def signed(self):
        """A float in [-1, 1)."""
        return self.unit() * 2.0 - 1.0


# ---------------------------------------------------------------------------
# Paths
# ---------------------------------------------------------------------------
#
# A path is a list of subpaths. A subpath is a start point plus a list of
# segments, each one of:
#
#   ("L", (x, y))                  line to
#   ("Q", (cx, cy), (x, y))        quadratic, which is what TrueType speaks
#   ("C", (c1x, c1y), (c2x, c2y), (x, y))   cubic, which is what curves here
#
# Every subpath is closed. Filling is non-zero winding, which is what makes a
# droplet drawn as "a circle plus a tail" fill as their union rather than
# cancelling where they overlap.


def closed_smooth(points):
    """A closed subpath through `points`, smoothed.

    Catmull-Rom converted to cubic Beziers with the standard 1/6 tangent, so
    the curve passes through every sampled point and the seam at the end of
    the loop is no different from any other joint.
    """
    n = len(points)
    if n < 3:
        raise ValueError("a closed smooth path needs at least three points")
    segs = []
    for i in range(n):
        p0 = points[(i - 1) % n]
        p1 = points[i]
        p2 = points[(i + 1) % n]
        p3 = points[(i + 2) % n]
        c1 = (q(p1[0] + (p2[0] - p0[0]) / 6.0), q(p1[1] + (p2[1] - p0[1]) / 6.0))
        c2 = (q(p2[0] - (p3[0] - p1[0]) / 6.0), q(p2[1] - (p3[1] - p1[1]) / 6.0))
        segs.append(("C", c1, c2, p2))
    return (points[0], segs)


def closed_poly(points):
    """A closed subpath through `points` with straight sides."""
    return (points[0], [("L", p) for p in points[1:]])


# The circle constant: the control-point offset that makes four cubics a
# circle to within 0.02%.
KAPPA = 0.5522847498307936


def circle(cx, cy, r):
    """One circle as four cubics, wound clockwise in screen coordinates."""
    k = r * KAPPA
    p = [
        (q(cx), q(cy - r)),
        (q(cx + r), q(cy)),
        (q(cx), q(cy + r)),
        (q(cx - r), q(cy)),
    ]
    segs = [
        ("C", (q(cx + k), q(cy - r)), (q(cx + r), q(cy - k)), p[1]),
        ("C", (q(cx + r), q(cy + k)), (q(cx + k), q(cy + r)), p[2]),
        ("C", (q(cx - k), q(cy + r)), (q(cx - r), q(cy + k)), p[3]),
        ("C", (q(cx - r), q(cy - k)), (q(cx - k), q(cy - r)), p[0]),
    ]
    return (p[0], segs)


def flatten(subpath):
    """One subpath as a closed polygon of quantised points."""
    start, segs = subpath
    pts = [start]
    cur = start
    for seg in segs:
        if seg[0] == "L":
            pts.append(seg[1])
            cur = seg[1]
        elif seg[0] == "Q":
            c, e = seg[1], seg[2]
            for i in range(1, CURVE_STEPS + 1):
                t = i / CURVE_STEPS
                u = 1.0 - t
                x = u * u * cur[0] + 2 * u * t * c[0] + t * t * e[0]
                y = u * u * cur[1] + 2 * u * t * c[1] + t * t * e[1]
                pts.append((q(x), q(y)))
            cur = e
        elif seg[0] == "C":
            c1, c2, e = seg[1], seg[2], seg[3]
            for i in range(1, CURVE_STEPS + 1):
                t = i / CURVE_STEPS
                u = 1.0 - t
                x = (
                    u * u * u * cur[0]
                    + 3 * u * u * t * c1[0]
                    + 3 * u * t * t * c2[0]
                    + t * t * t * e[0]
                )
                y = (
                    u * u * u * cur[1]
                    + 3 * u * u * t * c1[1]
                    + 3 * u * t * t * c2[1]
                    + t * t * t * e[1]
                )
                pts.append((q(x), q(y)))
            cur = e
        else:
            raise ValueError("unknown segment type " + repr(seg[0]))
    return pts


def fmt(v):
    """One coordinate as SVG text: three decimals, no trailing noise."""
    s = "%.3f" % v
    if "." in s:
        s = s.rstrip("0").rstrip(".")
    return "-0" if s == "-0" else s


def subpath_to_svg(subpath):
    start, segs = subpath
    out = ["M%s %s" % (fmt(start[0]), fmt(start[1]))]
    for seg in segs:
        if seg[0] == "L":
            out.append("L%s %s" % (fmt(seg[1][0]), fmt(seg[1][1])))
        elif seg[0] == "Q":
            out.append(
                "Q%s %s %s %s"
                % (fmt(seg[1][0]), fmt(seg[1][1]), fmt(seg[2][0]), fmt(seg[2][1]))
            )
        else:
            out.append(
                "C%s %s %s %s %s %s"
                % (
                    fmt(seg[1][0]),
                    fmt(seg[1][1]),
                    fmt(seg[2][0]),
                    fmt(seg[2][1]),
                    fmt(seg[3][0]),
                    fmt(seg[3][1]),
                )
            )
    out.append("Z")
    return "".join(out)


# ---------------------------------------------------------------------------
# The rasteriser
# ---------------------------------------------------------------------------


class Canvas:
    """An 8-bit grey raster, ink on a field, filled by scanline coverage."""

    def __init__(self, w, h, field=FIELD):
        self.w = w
        self.h = h
        self.px = bytearray([field]) * (w * h)

    def fill(self, subpaths, value=INK):
        """Fill a set of closed subpaths, non-zero winding, antialiased.

        An active edge table keyed by sub-scanline: an edge is only looked at
        on the rows it actually crosses, which is what keeps a picture with
        twenty thousand edges inside a few seconds of Python.
        """
        polys = [flatten(sp) for sp in subpaths]

        # Build the edge list. Each edge is (y_top, y_bottom, x_at_y_top,
        # dx/dy, winding). Horizontal edges contribute nothing to a crossing
        # count and are dropped.
        edges = []
        ymin = self.h
        ymax = 0
        for poly in polys:
            n = len(poly)
            for i in range(n):
                x0, y0 = poly[i]
                x1, y1 = poly[(i + 1) % n]
                if y0 == y1:
                    continue
                if y0 < y1:
                    edges.append((y0, y1, x0, (x1 - x0) / (y1 - y0), 1))
                else:
                    edges.append((y1, y0, x1, (x0 - x1) / (y0 - y1), -1))
                if y0 < ymin:
                    ymin = y0
                if y1 < ymin:
                    ymin = y1
                if y0 > ymax:
                    ymax = y0
                if y1 > ymax:
                    ymax = y1
        if not edges:
            return

        row0 = max(0, int(math.floor(ymin)))
        row1 = min(self.h - 1, int(math.ceil(ymax)))
        if row1 < row0:
            return

        # Bucket every edge by the first sub-scanline it can cross, so the
        # sweep below never rescans the whole list.
        step = 1.0 / SUBSAMPLES
        first_sub = row0 * SUBSAMPLES
        last_sub = (row1 + 1) * SUBSAMPLES - 1
        buckets = {}
        for e in edges:
            # The first sub-scanline whose sample sits at or below the top of
            # this edge, which is ceil, NOT floor plus one: those two agree
            # everywhere except when the expression lands exactly on an
            # integer, and that case is a vertex sitting exactly on a sample
            # line. There, floor-plus-one admits the outgoing edge a
            # sub-scanline late while the incoming one has already retired,
            # the winding count never returns to zero, and the row fills from
            # the leftmost crossing to the rightmost as one pale band. It
            # showed up as a grey seam straight through the mark.
            s = int(math.ceil(e[0] * SUBSAMPLES - 0.5))
            if s < first_sub:
                s = first_sub
            if s > last_sub:
                continue
            buckets.setdefault(s, []).append(e)

        cov = [0.0] * self.w
        active = []
        px = self.px
        w = self.w
        share = 1.0 / SUBSAMPLES

        for row in range(row0, row1 + 1):
            for i in range(self.w):
                cov[i] = 0.0
            any_cov = False
            for sub in range(SUBSAMPLES):
                si = row * SUBSAMPLES + sub
                y = (si + 0.5) * step
                new = buckets.pop(si, None)
                if new:
                    active.extend(new)
                if not active:
                    continue
                # Retire edges this sub-scanline has passed.
                active = [e for e in active if e[1] > y]
                xs = []
                for e in active:
                    if e[0] <= y:
                        xs.append((e[2] + (y - e[0]) * e[3], e[4]))
                if not xs:
                    continue
                xs.sort()
                wind = 0
                spanx = 0.0
                for x, d in xs:
                    if wind == 0:
                        spanx = x
                    wind += d
                    if wind == 0 and x > spanx:
                        any_cov = True
                        self._span(cov, spanx, x, share)
            if not any_cov:
                continue
            base = row * w
            for i in range(w):
                c = cov[i]
                if c <= 0.0:
                    continue
                if c > 1.0:
                    c = 1.0
                # Coverage moves the pixel from the field towards the ink,
                # and overlapping subpaths fill as their union: the pixel
                # keeps whichever of its value and the new one is nearer
                # the ink. That was a max on a black field; on a white field
                # it is a min, and this reads the direction off the values.
                v = int(FIELD + (value - FIELD) * c + 0.5)
                cur = px[base + i]
                if (value < FIELD and v < cur) or (value > FIELD and v > cur):
                    px[base + i] = v

    def _span(self, cov, x0, x1, share):
        """Add one sub-scanline span's exact horizontal coverage."""
        if x1 <= 0.0 or x0 >= self.w:
            return
        if x0 < 0.0:
            x0 = 0.0
        if x1 > self.w:
            x1 = float(self.w)
        i0 = int(x0)
        i1 = int(x1)
        if i0 == i1:
            cov[i0] += (x1 - x0) * share
            return
        cov[i0] += (i0 + 1 - x0) * share
        for i in range(i0 + 1, i1):
            cov[i] += share
        if i1 < self.w:
            cov[i1] += (x1 - i1) * share

    def crop(self, x0, y0, w, h):
        out = Canvas(w, h)
        for y in range(h):
            src = (y0 + y) * self.w + x0
            out.px[y * w : (y + 1) * w] = self.px[src : src + w]
        return out


def write_png(path, canvas):
    """An 8-bit greyscale PNG. zlib is in the container; the rest is format."""

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    raw = bytearray()
    w = canvas.w
    for y in range(canvas.h):
        raw.append(0)  # filter type 0, none: the compressor does the work
        raw += canvas.px[y * w : (y + 1) * w]
    body = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", canvas.w, canvas.h, 8, 0, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(body)


def write_pgm(path, canvas):
    """The device asset: binary netpbm greymap.

    Self-describing on purpose. A headerless raw would put the dimensions in
    the reader's head, and the reader is a C program on the other side of a
    flash: a file whose first line says what it is can be checked rather than
    assumed, and libra2-splash refuses anything that does not match the panel.
    """
    with open(path, "wb") as f:
        f.write(b"P5\n%d %d\n255\n" % (canvas.w, canvas.h))
        f.write(bytes(canvas.px))


# ---------------------------------------------------------------------------
# TrueType: enough of it to get outlines out of the face the launcher ships
# ---------------------------------------------------------------------------


class TrueType:
    """The read-only slice of TrueType this file needs, and no more.

    head, hhea, hmtx, cmap format 4, loca and glyf simple outlines. Anything
    outside that raises rather than guessing, because a wrong guess here is a
    wordmark that is subtly the wrong shape and nobody notices until it is on
    a device.
    """

    def __init__(self, path):
        with open(path, "rb") as f:
            self.data = f.read()
        d = self.data
        if d[:4] != b"\x00\x01\x00\x00":
            raise ValueError("%s is not a TrueType outline font" % path)
        (count,) = struct.unpack(">H", d[4:6])
        self.tables = {}
        for i in range(count):
            off = 12 + 16 * i
            tag = d[off : off + 4]
            start, length = struct.unpack(">II", d[off + 8 : off + 16])
            self.tables[tag] = (start, length)
        for need in (b"head", b"hhea", b"hmtx", b"cmap", b"loca", b"glyf", b"maxp"):
            if need not in self.tables:
                raise ValueError("%s has no %s table" % (path, need.decode()))

        head = self.tables[b"head"][0]
        (self.units_per_em,) = struct.unpack(">H", d[head + 18 : head + 20])
        (self.index_to_loc,) = struct.unpack(">h", d[head + 50 : head + 52])
        maxp = self.tables[b"maxp"][0]
        (self.num_glyphs,) = struct.unpack(">H", d[maxp + 4 : maxp + 6])
        hhea = self.tables[b"hhea"][0]
        (self.num_hmetrics,) = struct.unpack(">H", d[hhea + 34 : hhea + 36])
        self._load_loca()
        self._load_cmap()

    def _load_loca(self):
        start, length = self.tables[b"loca"]
        d = self.data
        n = self.num_glyphs + 1
        if self.index_to_loc == 0:
            vals = struct.unpack(">%dH" % n, d[start : start + 2 * n])
            self.loca = [v * 2 for v in vals]
        elif self.index_to_loc == 1:
            self.loca = list(struct.unpack(">%dI" % n, d[start : start + 4 * n]))
        else:
            raise ValueError("indexToLocFormat is %d" % self.index_to_loc)

    def _load_cmap(self):
        d = self.data
        start = self.tables[b"cmap"][0]
        (n,) = struct.unpack(">H", d[start + 2 : start + 4])
        sub = None
        for i in range(n):
            off = start + 4 + 8 * i
            plat, enc, sub_off = struct.unpack(">HHI", d[off : off + 8])
            if (plat, enc) in ((3, 1), (3, 10), (0, 3), (0, 4)):
                sub = start + sub_off
                break
        if sub is None:
            raise ValueError("no unicode cmap subtable")
        (fmtnum,) = struct.unpack(">H", d[sub : sub + 2])
        if fmtnum != 4:
            raise ValueError("cmap subtable is format %d, not 4" % fmtnum)
        (seg2,) = struct.unpack(">H", d[sub + 6 : sub + 8])
        seg = seg2 // 2
        ends = struct.unpack(">%dH" % seg, d[sub + 14 : sub + 14 + seg2])
        s = sub + 16 + seg2
        starts = struct.unpack(">%dH" % seg, d[s : s + seg2])
        s += seg2
        deltas = struct.unpack(">%dh" % seg, d[s : s + seg2])
        s += seg2
        range_off_at = s
        range_offs = struct.unpack(">%dH" % seg, d[s : s + seg2])
        self._cmap = (ends, starts, deltas, range_offs, range_off_at)

    def glyph_id(self, ch):
        ends, starts, deltas, range_offs, range_off_at = self._cmap
        code = ord(ch)
        for i, end in enumerate(ends):
            if code > end:
                continue
            if code < starts[i]:
                return 0
            if range_offs[i] == 0:
                return (code + deltas[i]) & 0xFFFF
            addr = range_off_at + 2 * i + range_offs[i] + 2 * (code - starts[i])
            (gid,) = struct.unpack(">H", self.data[addr : addr + 2])
            if gid == 0:
                return 0
            return (gid + deltas[i]) & 0xFFFF
        return 0

    def advance(self, gid):
        start = self.tables[b"hmtx"][0]
        i = min(gid, self.num_hmetrics - 1)
        (adv,) = struct.unpack(">H", self.data[start + 4 * i : start + 4 * i + 2])
        return adv

    def outline(self, gid):
        """One glyph as a list of closed subpaths in font units, y up.

        Returns [] for a glyph with no outline, which is what a space is.
        """
        glyf = self.tables[b"glyf"][0]
        off, end = self.loca[gid], self.loca[gid + 1]
        if end <= off:
            return []
        d = self.data
        base = glyf + off
        (ncont,) = struct.unpack(">h", d[base : base + 2])
        if ncont < 0:
            raise ValueError(
                "glyph %d is composite; this reader handles simple glyphs only, "
                "which is all the product name needs" % gid
            )
        p = base + 10
        end_pts = struct.unpack(">%dH" % ncont, d[p : p + 2 * ncont])
        p += 2 * ncont
        (ilen,) = struct.unpack(">H", d[p : p + 2])
        p += 2 + ilen
        npts = end_pts[-1] + 1

        flags = []
        while len(flags) < npts:
            f = d[p]
            p += 1
            flags.append(f)
            if f & 8:
                r = d[p]
                p += 1
                flags.extend([f] * r)
        flags = flags[:npts]

        xs = []
        v = 0
        for f in flags:
            if f & 2:
                dx = d[p]
                p += 1
                v += dx if f & 16 else -dx
            elif not (f & 16):
                (dx,) = struct.unpack(">h", d[p : p + 2])
                p += 2
                v += dx
            xs.append(v)
        ys = []
        v = 0
        for f in flags:
            if f & 4:
                dy = d[p]
                p += 1
                v += dy if f & 32 else -dy
            elif not (f & 32):
                (dy,) = struct.unpack(">h", d[p : p + 2])
                p += 2
                v += dy
            ys.append(v)

        contours = []
        start = 0
        for e in end_pts:
            pts = [(xs[i], ys[i], bool(flags[i] & 1)) for i in range(start, e + 1)]
            start = e + 1
            if pts:
                contours.append(pts)
        return contours


def glyph_subpaths(font, gid, scale, ox, oy):
    """One glyph's contours as subpaths in panel coordinates, y down.

    TrueType contours are quadratic B-splines: consecutive off-curve points
    imply an on-curve midpoint between them. That implied point is the one
    thing a naive reader gets wrong, so it is handled explicitly.
    """
    out = []
    for pts in font.outline(gid):
        # Rotate so the contour starts on an on-curve point, inventing the
        # implied midpoint when a contour is entirely off-curve.
        n = len(pts)
        first_on = next((i for i, p in enumerate(pts) if p[2]), None)
        if first_on is None:
            x0 = (pts[0][0] + pts[-1][0]) / 2.0
            y0 = (pts[0][1] + pts[-1][1]) / 2.0
            seq = [(x0, y0, True)] + list(pts)
        else:
            seq = list(pts[first_on:]) + list(pts[:first_on])
        n = len(seq)

        def mapped(px, py):
            return (q(ox + px * scale), q(oy - py * scale))

        start = mapped(seq[0][0], seq[0][1])
        segs = []
        cur_ctrl = None
        for i in range(1, n + 1):
            px, py, on = seq[i % n]
            if on:
                if cur_ctrl is None:
                    segs.append(("L", mapped(px, py)))
                else:
                    segs.append(("Q", mapped(*cur_ctrl), mapped(px, py)))
                    cur_ctrl = None
            else:
                if cur_ctrl is not None:
                    mid = ((cur_ctrl[0] + px) / 2.0, (cur_ctrl[1] + py) / 2.0)
                    segs.append(("Q", mapped(*cur_ctrl), mapped(*mid)))
                cur_ctrl = (px, py)
        if cur_ctrl is not None:
            segs.append(("Q", mapped(*cur_ctrl), start))
        out.append((start, segs))
    return out


def cap_height_units(font):
    """The cap height, measured off the H rather than read off a table.

    OS/2's sCapHeight is optional and version-dependent; the top of the H is
    neither. Measured from the outline, so it is the same number the raster
    will actually produce.
    """
    gid = font.glyph_id("H")
    if gid == 0:
        raise ValueError("the font has no H, which cannot be right")
    top = None
    for contour in font.outline(gid):
        for _, y, _ in contour:
            if top is None or y > top:
                top = y
    if top is None:
        raise ValueError("the H has no outline")
    return top


def word_subpaths(font, word, cap_px, cx, baseline):
    """The word, set at `cap_px` cap height, centred on `cx`, on `baseline`."""
    scale = cap_px / cap_height_units(font)
    track = TRACKING_EM * font.units_per_em * scale

    gids = [font.glyph_id(ch) for ch in word]
    for ch, gid in zip(word, gids):
        if gid == 0:
            raise ValueError(
                "the font has no glyph for %r, so %r cannot be set in it" % (ch, word)
            )
    advances = [font.advance(g) * scale for g in gids]
    # The trailing letter-space is not part of the word, so it is not centred
    # with it. Leaving it in shifts every tracked word half a space left.
    width = sum(advances) + track * (len(gids) - 1)
    pen = cx - width / 2.0

    subpaths = []
    for gid, adv in zip(gids, advances):
        subpaths.extend(glyph_subpaths(font, gid, scale, pen, baseline))
        pen += adv + track
    return subpaths


# ---------------------------------------------------------------------------
# The marks
# ---------------------------------------------------------------------------


def blob(cx, cy, rx, ry, lobes, jitter, n, rng, bumps=0):
    """A closed irregular blob, on an ellipse of radii rx and ry.

    Three things move the edge, and all three are needed:

      `lobes`, a list of (frequency, amplitude), is the slow shape. A few low
      harmonics is what separates ink that fell from a shape that was drawn
      with a compass.

      `bumps` is the count of LOCAL swellings and pinches, each a narrow
      gaussian at its own angle, half of them negative. This is the one that
      makes it read as ink. Harmonics alone give a smooth egg however many of
      them there are, because every feature they can make is the same width
      as every other; a real pool of ink has a bulge here and a pinch there
      and long calm stretches between them.

      `jitter` is the last per-sample wobble, which stops the other two
      reading as a pattern.

    The two radii are separate because a pool that has landed and spread is
    wider than it is tall, and forcing it round is the difference between ink
    and a planet.
    """
    phases = [rng.between(0.0, 2.0 * math.pi) for _ in lobes]
    bump_list = []
    for i in range(bumps):
        bump_list.append(
            (
                rng.between(0.0, 2.0 * math.pi),
                rng.between(0.12, 0.42),
                rng.between(0.05, 0.17) * (1.0 if i % 2 == 0 else -1.0),
            )
        )
    pts = []
    for i in range(n):
        th = 2.0 * math.pi * i / n
        rad = 1.0
        for (freq, amp), ph in zip(lobes, phases):
            rad += amp * math.sin(freq * th + ph)
        for centre, width, amp in bump_list:
            d = th - centre
            # The nearest way round the circle, so a bump at 0.05 rad is not
            # torn in half by the seam at 2 pi.
            while d > math.pi:
                d -= 2.0 * math.pi
            while d < -math.pi:
                d += 2.0 * math.pi
            rad += amp * math.exp(-((d / width) ** 2))
        rad += jitter * rng.signed()
        pts.append((q(cx + rad * rx * math.cos(th)), q(cy + rad * ry * math.sin(th))))
    return closed_smooth(pts)


def tendril(bx, by, angle, length, head_r, base_w, bend=0.0):
    """Ink thrown from (bx, by): a tapering curved tail ending in a drop.

    THE TAPER RUNS THE RIGHT WAY ROUND, which is the whole shape. The tail is
    at its widest where it leaves the ink, `base_w`, and narrows to the neck of
    the drop at the far end. The first version of this had it reversed, wide at
    the head and pointed at the base, and every tendril came out looking like a
    dressmaker's pin.

    IT IS ALSO CURVED, and that matters as much. Straight sides read as a
    drawn triangle: a crown of them looks like a tiara rather than like ink.
    `bend` is how far the centre line bows sideways at its midpoint, in
    pixels, and the width falls off as a power of the distance travelled so
    the tail thins fast near the ink and slowly near the drop.

    Two subpaths, joined by non-zero winding: the head circle and the tail
    outline overlap and are wound the same way, so the fill is their union
    with no seam. Drawing it as one outline would mean solving the tangents
    between a circle and a curved band for every drop, and getting that
    slightly wrong looks like a printing error.
    """
    ux, uy = math.cos(angle), math.sin(angle)
    nx, ny = -uy, ux
    hx = bx + ux * length
    hy = by + uy * length
    head = circle(hx, hy, head_r)
    if length <= 0.0 or base_w <= 0.0:
        return [head]

    # The centre line: a quadratic from base to head, bowed by `bend`.
    cxp = bx + ux * (length / 2.0) + nx * bend
    cyp = by + uy * (length / 2.0) + ny * bend
    neck = head_r * 0.72

    steps = 12
    left = []
    right = []
    for i in range(steps + 1):
        t = i / steps
        u = 1.0 - t
        px = u * u * bx + 2 * u * t * cxp + t * t * hx
        py = u * u * by + 2 * u * t * cyp + t * t * hy
        # The tangent, so the width is measured across the curve rather than
        # across the straight line between its ends.
        tx = 2 * u * (cxp - bx) + 2 * t * (hx - cxp)
        ty = 2 * u * (cyp - by) + 2 * t * (hy - cyp)
        tl = math.hypot(tx, ty)
        if tl == 0.0:
            tx, ty, tl = ux, uy, 1.0
        wx, wy = -ty / tl, tx / tl
        w = base_w * (1.0 - t) ** 1.5 + neck * t
        left.append((q(px + wx * w), q(py + wy * w)))
        right.append((q(px - wx * w), q(py - wy * w)))
    # WINDING. The tail is built left side forward, right side back, which
    # comes out with the OPPOSITE sense to `circle`. Non-zero winding then
    # SUBTRACTS the overlap instead of joining it, and the bigger the head the
    # more it takes: candidate c's drop rendered with a black triangle punched
    # out of its bulb. Reversing the closed polygon flips its sense, and the
    # construction is rotationally symmetric, so one unconditional reverse is
    # correct at every angle.
    right.reverse()
    poly = left + right
    poly.reverse()
    return [head, closed_poly(poly)]


# ---------------------------------------------------------------------------
# Thrown ink: the shapes candidate d is built from
# ---------------------------------------------------------------------------
#
# The panel is the constraint that shapes all three of these. At 1264 px across
# a 7.8 inch panel the pitch is about 0.13 mm, the EPDC drives sixteen grey
# levels, and a white line one pixel wide on a black field comes back after a
# GC16 as a faint grey smear rather than as a line. So nothing here is allowed
# to be thinner than MIN_FEATURE_PX, and the numbers in mark_d are chosen so
# that the taper reaches that floor rather than passing through it.

# The narrowest thing this file will draw. Wider than the 1 px the reference
# tapers to, because 1 px does not survive the waveform.
MIN_FEATURE_PX = 2.5

# The smallest speck, as a diameter. Below this a dot is a grey pixel rather
# than a mark.
MIN_SPECK_DIAMETER = 3.0


def ribbon(bx, by, angle, length, w0, w1, bend=0.0, t0=0.0, t1=1.0):
    """A tapering curved band from (bx, by), as one closed subpath.

    The centre line is a quadratic bowed sideways by `bend` at its midpoint;
    the HALF width runs from w0 at the root to w1 at the tip, linearly in the
    curve parameter. `t0` and `t1` cut a span out of it, which is how a streak
    is broken into dashes: the dashes are pieces of one ribbon rather than
    separate shapes, so they keep the parent's taper and curve and land exactly
    on its centre line.

    Wound to match `circle` and `blob`, so non-zero winding unions rather than
    subtracts where a streak overlaps the core. Getting that backwards punched
    a black wedge out of candidate c's drop the first time, which is why it is
    said again here.
    """
    ux, uy = math.cos(angle), math.sin(angle)
    hx = bx + ux * length
    hy = by + uy * length
    cxp = bx + ux * (length / 2.0) - uy * bend
    cyp = by + uy * (length / 2.0) + ux * bend

    steps = 14
    left = []
    right = []
    for i in range(steps + 1):
        t = t0 + (t1 - t0) * (i / steps)
        u = 1.0 - t
        px = u * u * bx + 2 * u * t * cxp + t * t * hx
        py = u * u * by + 2 * u * t * cyp + t * t * hy
        tx = 2 * u * (cxp - bx) + 2 * t * (hx - cxp)
        ty = 2 * u * (cyp - by) + 2 * t * (hy - cyp)
        tl = math.hypot(tx, ty)
        if tl == 0.0:
            tx, ty, tl = ux, uy, 1.0
        wx, wy = -ty / tl, tx / tl
        w = w0 + (w1 - w0) * t
        if w < MIN_FEATURE_PX / 2.0:
            w = MIN_FEATURE_PX / 2.0
        left.append((q(px + wx * w), q(py + wy * w)))
        right.append((q(px - wx * w), q(py - wy * w)))
    right.reverse()
    poly = left + right
    poly.reverse()
    return closed_poly(poly)


def streak(bx, by, angle, length, root_w, tip_w, bend, dashes, rng):
    """One radiating streak, solid or broken into dashes near its end.

    `dashes` is how many pieces the OUTER part is cut into. 0 is a solid
    streak. The break always starts past the halfway point, because a streak
    that comes apart at the root reads as two streaks rather than as one that
    ran out of ink.

    The gaps are held to GAP_MIN px along the centre line: a shorter gap closes
    up on the glass and the dashes read as a smudge.
    """
    if dashes <= 0:
        return [ribbon(bx, by, angle, length, root_w / 2.0, tip_w / 2.0, bend)]

    gap_min = 7.0
    solid_to = rng.between(0.52, 0.68)
    pieces = [(0.0, solid_to)]
    remaining = 1.0 - solid_to
    gap_t = gap_min / length
    # Each dash and each gap gets an equal share of what is left. If the
    # streak is too short to carry that many visible gaps, it stays solid
    # rather than turning into a row of specks.
    slots = dashes * 2 - 1
    if remaining / slots < gap_t:
        return [ribbon(bx, by, angle, length, root_w / 2.0, tip_w / 2.0, bend)]
    span = remaining / slots
    t = solid_to
    for i in range(dashes - 1):
        t += span  # the gap
        pieces.append((t, t + span))
        t += span
    return [
        ribbon(bx, by, angle, length, root_w / 2.0, tip_w / 2.0, bend, a, b)
        for a, b in pieces
    ]


def specks(cx, cy, count, r_lo, r_hi, size_lo, size_hi, min_sep, rng, avoid=(), y_max=None):
    """A dusting, with nothing closer than `min_sep` to anything else.

    Rejection sampling with a bounded number of attempts, and it RAISES rather
    than returning fewer if it cannot place them all: a dusting that quietly
    came out at half strength because the annulus was too small is exactly the
    kind of thing that gets shipped and then puzzled over.

    `avoid` is a list of (x, y, radius) the specks must also clear, which is
    how they are kept off the core and out of the drops. `y_max` is a floor
    they may not cross, which is how they are kept out of the word: an
    annulus wide enough to reach the outermost drops also reaches down into
    the name's cap height, and a speck sitting between the letters reads as a
    printing fault rather than as ink.
    """
    if size_lo < MIN_SPECK_DIAMETER / 2.0:
        raise ValueError(
            "a speck of radius %.2f is under the %.1f px the panel can show"
            % (size_lo, MIN_SPECK_DIAMETER)
        )
    placed = []
    out = []
    for _ in range(count):
        for attempt in range(200):
            th = rng.between(0.0, 2.0 * math.pi)
            rad = r_lo + (r_hi - r_lo) * math.sqrt(rng.unit())
            size = rng.between(size_lo, size_hi)
            x = cx + rad * math.cos(th)
            y = cy + rad * math.sin(th)
            if y_max is not None and y + size > y_max:
                continue
            clear = True
            for px, py, pr in placed:
                if math.hypot(x - px, y - py) < size + pr + min_sep:
                    clear = False
                    break
            if clear:
                for ax, ay, ar in avoid:
                    if math.hypot(x - ax, y - ay) < size + ar + min_sep:
                        clear = False
                        break
            if clear:
                placed.append((x, y, size))
                out.append(circle(x, y, size))
                break
        else:
            raise ValueError(
                "could not place %d specks between r=%.0f and r=%.0f with %.0f px "
                "of clearance; widen the annulus or ask for fewer"
                % (count, r_lo, r_hi, min_sep)
            )
    return out


def spatter(cx, cy, count, r_lo, r_hi, size_lo, size_hi, rng):
    """Fine spatter on an annulus, sized small and unevenly."""
    out = []
    for _ in range(count):
        th = rng.between(0.0, 2.0 * math.pi)
        # sqrt keeps the dots evenly spread over the area rather than piling
        # them up against the inner edge.
        t = math.sqrt(rng.unit())
        rad = r_lo + (r_hi - r_lo) * t
        size = rng.between(size_lo, size_hi)
        out.append(circle(cx + rad * math.cos(th), cy + rad * math.sin(th), size))
    return out


def mark_a(cx, cy, rng):
    """Calm: one settled pool, two runs off its edge, three drops, a dusting.

    The quiet one. Everything is close in, the edge moves slowly, and the only
    motion left in it is the ink still running off the bottom.
    """
    parts = [
        blob(
            cx,
            cy - 18.0,
            100.0,
            90.0,
            [(2, 0.075), (3, 0.055), (5, 0.032), (8, 0.02), (13, 0.011)],
            0.014,
            160,
            rng,
            bumps=11,
        )
    ]
    # Two runs, leaving the pool where it is lowest. Short and heavy: this
    # mark is ink that has nearly stopped moving, not ink in flight. Both
    # start inside the pool so the pair reads as one body of ink.
    parts.extend(tendril(cx - 40.0, cy + 26.0, 1.80, 92.0, 12.0, 30.0, 7.0))
    parts.extend(tendril(cx + 26.0, cy + 30.0, 1.34, 62.0, 7.5, 24.0, -5.0))
    for angle, dist, r in ((-1.02, 152.0, 15.0), (2.02, 148.0, 9.0), (3.30, 158.0, 7.0)):
        parts.append(
            blob(
                cx + math.cos(angle) * dist,
                cy + math.sin(angle) * dist,
                r,
                r * 0.92,
                [(2, 0.09), (3, 0.05)],
                0.03,
                28,
                rng,
                bumps=2,
            )
        )
    parts.extend(spatter(cx, cy - 8.0, 26, 120.0, 176.0, 1.3, 3.4, rng))
    return parts


def mark_b(cx, cy, rng):
    """Energetic: thrown ink, six tendrils, and spatter that went everywhere."""
    parts = [
        blob(
            cx,
            cy,
            96.0,
            89.0,
            [(3, 0.11), (5, 0.09), (8, 0.05), (13, 0.028)],
            0.04,
            140,
            rng,
            bumps=9,
        )
    ]
    # Six tendrils at uneven angles, each ending in a drop. The angles are
    # drawn once and sorted so the mark cannot come out with two spikes on top
    # of each other. Each one starts INSIDE the ink and runs outward, so the
    # tail's wide end is buried and the drop is what shows.
    angles = sorted(rng.between(0.0, 2.0 * math.pi) for _ in range(6))
    for a in angles:
        reach = rng.between(150.0, 194.0)
        start = rng.between(34.0, 52.0)
        parts.extend(
            tendril(
                cx + math.cos(a) * start,
                cy + math.sin(a) * start,
                a,
                reach - start,
                rng.between(5.0, 9.5),
                rng.between(11.0, 18.0),
                rng.between(-20.0, 20.0),
            )
        )
    for _ in range(7):
        a = rng.between(0.0, 2.0 * math.pi)
        d = rng.between(112.0, 180.0)
        r = rng.between(4.0, 10.0)
        parts.append(
            blob(
                cx + math.cos(a) * d,
                cy + math.sin(a) * d,
                r,
                r * 0.9,
                [(2, 0.12), (3, 0.07)],
                0.04,
                24,
                rng,
                bumps=2,
            )
        )
    parts.extend(spatter(cx, cy, 96, 104.0, 192.0, 1.2, 4.6, rng))
    return parts


def mark_c(cx, cy, rng):
    """A drop landing: the drop, the surface, and the instant they meet.

    The only one of the three that is a MOMENT rather than a shape, and it is
    built to be read top to bottom in one go: the ink drop coming down, the
    pool spreading under it, and the few flecks the contact has just thrown
    sideways.

    An earlier version of this was a ring of evenly spaced spikes around a
    pool. It rendered as a tiara. Regular spacing is what did it: an impact
    crown in life is neither even nor symmetrical, and the eye reads evenness
    as ornament long before it reads it as physics.
    """
    tip_y = cy - 176.0
    bulb_y = cy - 24.0
    bulb_r = 84.0
    # The drop itself: a bulb of ink, and the taper that runs up from it to a
    # point. The taper is a power curve rather than the straight tangent
    # lines that a convex hull of point-and-circle would give, because
    # straight sides make a cone and a cone is not a drop: the width has to
    # open slowly at the tip and fast at the shoulder.
    #
    # The bulb is a blob rather than a circle for the same reason. A perfect
    # circle that size stops being ink and becomes a balloon.
    drop_steps = 28
    left = []
    right = []
    for i in range(drop_steps + 1):
        t = i / drop_steps
        y = tip_y + (bulb_y - tip_y) * t
        w = bulb_r * (t ** 1.7)
        left.append((q(cx - w), q(y)))
        right.append((q(cx + w), q(y)))
    # Reversed for the same reason the tendril tail is: this loop comes out
    # with the opposite sense to a blob, and non-zero winding would then
    # subtract the taper from the bulb instead of joining them. It did, once,
    # and the drop came out with a black triangle punched through it.
    right.reverse()
    taper = left + right
    taper.reverse()
    parts = [
        blob(
            cx,
            bulb_y,
            bulb_r,
            bulb_r * 0.98,
            [(2, 0.028), (3, 0.018), (5, 0.011)],
            0.008,
            110,
            rng,
            bumps=4,
        ),
        closed_poly(taper),
    ]
    # The surface it is landing on: wide, shallow, and reaching up to meet the
    # bulb, so the two touch rather than sit near one another.
    pool_y = cy + 96.0
    parts.append(
        blob(
            cx,
            pool_y,
            148.0,
            34.0,
            [(2, 0.05), (3, 0.035), (5, 0.02)],
            0.02,
            110,
            rng,
            bumps=5,
        )
    )
    # The flecks the contact has just thrown. They leave the WATERLINE, either
    # side of the bulb, and go outwards and up: low and fast, the way ink
    # actually leaves an impact. An earlier version had them rising from
    # behind the drop, which read as whiskers.
    #
    # Three on one side and two on the other, at different heights and
    # lengths. A matched pair either way round reads as a pair of arms, and
    # the whole reason candidate c's first draft failed was symmetry.
    #
    # Each is (side, degrees above the horizontal, where it leaves, how far
    # it got, head radius).
    for side, deg, out, length, head in (
        (-1, 22.0, 112.0, 62.0, 6.5),
        (-1, 47.0, 96.0, 34.0, 4.5),
        (1, 31.0, 104.0, 46.0, 5.5),
    ):
        rad = math.radians(deg)
        angle = math.atan2(-math.sin(rad), side * math.cos(rad))
        bx = cx + side * out
        by = cy + 74.0 - out * 0.12
        parts.extend(
            tendril(bx, by, angle, length * rng.between(0.92, 1.08), head, 12.0, side * 6.0)
        )
    parts.extend(spatter(cx, cy + 16.0, 24, 116.0, 158.0, 1.1, 2.8, rng))
    return parts


def mark_d(cx, cy, rng):
    """Thrown ink, from the owner's reference: a dense ragged core, streaks
    flying up and to the right, drops left behind on the lower left.

    The whole thing reads as motion from lower left to upper right, and every
    part of it is built to say so: the streaks are longest in that direction,
    the satellite drops are all on the other side, and the core's own edge is
    a ring of short stubby spikes rather than a smooth pool.

    ONE PROPORTION OF THE REFERENCE COULD NOT BE HONOURED, and it is worth
    knowing which before reading the numbers. The reference has a core about a
    sixth of the panel width across (211 px here) with streaks running out to
    three core diameters (633 px). Those two together span roughly 1,470 px on
    a 1,680 px panel, which leaves no panel for the name and nothing like "a
    third of the panel height" for the pair. The RATIOS are what make it read
    as that splatter, so the ratios are kept and the core is scaled down: 128
    px across, about a tenth of the panel width, with the longest streaks at
    2.3 core diameters. DEVIATIONS 241 has the arithmetic.
    """
    core_r = 78.0
    core_d = core_r * 2.0

    # The core. Fast harmonics and eleven local bumps give it a ragged outline
    # before a single spike is added, so the spikes sit on something uneven
    # rather than on a circle.
    parts = [
        blob(
            cx,
            cy,
            core_r,
            core_r * 0.94,
            [(3, 0.075), (5, 0.06), (8, 0.045), (13, 0.03), (21, 0.018)],
            0.035,
            168,
            rng,
            bumps=11,
        )
    ]

    # The stubby spikes all round the rim: SHORT, wide-based and blunt. These
    # are what stop the core reading as a pool, and their length is the whole
    # difference between a ragged edge and a sea urchin. The first version had
    # them reaching half a core radius past the rim and the core disappeared
    # into its own rays.
    #
    # They start well inside the body, so the join is buried and only the part
    # past the rim shows.
    # Unevenly, and that is the point twice over: a fifth of the positions get
    # no spike at all, so parts of the rim stay smooth, and the lengths come
    # from a squared draw so most are stubs and a few stand out. Evenly spaced
    # spikes of even length are a dandelion.
    spikes = 34
    for i in range(spikes):
        if rng.unit() < 0.20:
            continue
        a = 2.0 * math.pi * i / spikes + rng.between(-0.16, 0.16)
        past_rim = 2.0 + 20.0 * rng.unit() ** 2
        parts.append(
            ribbon(
                cx + math.cos(a) * core_r * 0.74,
                cy + math.sin(a) * core_r * 0.74,
                a,
                core_r * 0.26 + past_rim,
                rng.between(8.0, 19.0),
                MIN_FEATURE_PX / 2.0 + rng.between(0.0, 1.8),
                rng.between(-3.5, 3.5),
            )
        )

    # The streaks, by sector. Written as a table rather than sampled from one
    # distribution because the BIAS is the subject: the longest go up and to
    # the right, a good number go down and down-right, and almost nothing goes
    # left. Angles are screen angles, so -pi/2 is up and +pi/2 is down.
    #
    # Lengths are in core diameters, the reference's own unit, and are
    # measured to the tip from the core centre.
    #
    #   sector           from    to    n   shortest  longest
    for lo, hi, n, len_lo, len_hi in (
        (-1.95, -1.28, 4, 0.55, 1.00),  # up
        (-1.28, -0.24, 9, 0.80, 1.55),  # up and right: the long ones
        (-0.24, 0.32, 5, 0.45, 0.90),  # right
        (0.32, 1.02, 8, 0.45, 0.85),  # down and right
        (1.02, 1.78, 6, 0.32, 0.62),  # down
        (1.90, 4.35, 3, 0.28, 0.48),  # the rest of the circle, sparse
    ):
        # Angles drawn at random within the sector and then sorted, rather
        # than spaced evenly with jitter. Random angles CLUMP, and clumping is
        # what ink does; even spacing with a wobble is a sunburst with a
        # wobble, which is what this looked like before.
        angles = sorted(rng.between(lo, hi) for _ in range(n))
        for a in angles:
            # Squared draw: most streaks are short and a few carry, which is
            # the difference between a splatter and a fan.
            reach = core_r + (len_lo + (len_hi - len_lo) * rng.unit() ** 2) * core_d
            # Roots at DIFFERENT depths, and offset sideways off the axis.
            # Streaks that all radiate from one point are a starburst, which
            # is what this looked like before: ink leaves the rim at the place
            # it happens to leave, not from the middle.
            root = core_r * rng.between(0.50, 0.94)
            off = rng.between(-0.20, 0.20) * core_r
            length = reach - root
            # A third of them break into dashes near the end, which is what
            # ink does when a streak runs out.
            dashes = 0
            if rng.unit() < 0.42:
                dashes = 2 if rng.unit() < 0.6 else 3
            parts.extend(
                streak(
                    cx + math.cos(a) * root - math.sin(a) * off,
                    cy + math.sin(a) * root + math.cos(a) * off,
                    a,
                    length,
                    rng.between(4.0, 8.0),
                    MIN_FEATURE_PX,
                    length * rng.between(-0.15, 0.15),
                    dashes,
                    rng,
                )
            )

    # The drops, all on the other side. Clean circles, as the reference asks:
    # a drop that has landed and stopped has a smooth edge, and it is the
    # contrast with the ragged core that makes both read.
    #
    #   angle  distance  radius  tail
    drops = (
        (2.42, 104.0, 7.0, 0),
        (3.28, 112.0, 11.0, 0),
        (2.02, 128.0, 6.0, 0),
        (2.86, 148.0, 21.0, 1),
        (3.86, 142.0, 9.0, 0),
        (2.24, 176.0, 13.0, 0),
        (3.44, 186.0, 30.0, 0),
        (2.66, 214.0, 16.0, 1),
        (4.06, 196.0, 8.0, 0),
        (3.06, 246.0, 35.0, 0),
        (2.36, 252.0, 10.0, 0),
        (3.68, 262.0, 14.0, 0),
        (2.94, 292.0, 12.0, 0),
    )
    drop_avoid = []
    for a, dist, r, tail in drops:
        x = cx + math.cos(a) * dist
        y = cy + math.sin(a) * dist
        parts.append(circle(x, y, r))
        drop_avoid.append((x, y, r))
        if tail:
            # One tiny tail, pointing back the way the drop came: outward,
            # away from the core.
            parts.append(
                ribbon(x, y, a, r * 1.8, r * 0.20, MIN_FEATURE_PX / 2.0, r * 0.25)
            )

    # And the dusting: sparse, between and beyond, nothing touching anything.
    # It clears the core and every drop, and refuses rather than thinning out
    # if it cannot.
    parts.extend(
        specks(
            cx,
            cy,
            26,
            core_r + 30.0,
            310.0,
            1.7,
            3.2,
            7.0,
            rng,
            avoid=[(cx, cy, core_r + 14.0)] + drop_avoid,
            # Clear of the word by a comfortable margin. The mark's own
            # streaks are held off it by the sector table's short downward
            # lengths; the dusting needs saying separately because its
            # annulus is wider than any streak.
            #
            # Stated against the mark's own centre rather than the panel's
            # BASELINE_Y, and that is round 17c's doing: on a captioned face
            # the mark and the name both sit 47 px higher, so a guard pinned
            # to the plain layout would clip the dusting differently on the
            # three faces and they would stop being one picture. The two
            # forms are equal for the plain face by construction, because the
            # cap top of the name is always MARK_BOX / 2 + GAP below cy.
            y_max=cy + MARK_BOX / 2.0 + GAP - 24.0,
        )
    )
    return parts


# The three candidates: letter, seed, builder, and the one line that says what
# it is for whoever is choosing.
CANDIDATES = {
    "a": (0x5EED_0A17, mark_a, "calm: one settled pool, three drops, a light dusting"),
    "b": (0x5EED_0B29, mark_b, "energetic: thrown ink, six tendrils, dense spatter"),
    "c": (0x5EED_0C3B, mark_c, "a drop landing: pool, crown of drops, the wave running out"),
    "d": (
        0x5EED_0D4D,
        mark_d,
        "thrown ink, from the owner's reference: ragged core, streaks up and "
        "to the right, drops left behind on the lower left",
    ),
}


# ---------------------------------------------------------------------------
# Composition
# ---------------------------------------------------------------------------


def read_name(repo):
    """The product name, from the one file that holds it."""
    path = os.path.join(repo, NAME_FILE)
    with open(path, "r", encoding="utf-8") as f:
        raw = f.read()
    name = raw.strip()
    if not name:
        raise ValueError("%s is empty; the product has to be called something" % path)
    if "\n" in name:
        raise ValueError("%s holds more than one line" % path)
    return name


def scale_subpaths(subpaths, cx, cy, factor):
    """Every point of every subpath moved towards (cx, cy) by `factor`.

    The candidates build the mark at its designed size, where their comments
    and the speck guard make sense; the footprint on the glass is decided here
    and only here, so no candidate has to know what size it is shown at.
    """
    if factor == 1.0:
        return subpaths

    def pt(p):
        return (q(cx + (p[0] - cx) * factor), q(cy + (p[1] - cy) * factor))

    out = []
    for start, segs in subpaths:
        out.append((pt(start), [(seg[0],) + tuple(pt(p) for p in seg[1:]) for seg in segs]))
    return out


def check_caption(text):
    """The caption argument, or None, refused loudly rather than trimmed.

    One line, with something on it. A caption carrying a newline would be set
    as one run of glyphs with a box in the middle of it, and an empty one
    would write a file whose name promises a word it does not carry.
    """
    if text is None:
        return None
    if "\n" in text or "\r" in text:
        raise ValueError("a caption is one line; %r is not" % text)
    if not text.strip():
        raise ValueError("--caption was given nothing to set")
    return text


def compose(repo, letter, caption=None):
    """Every subpath of one face: mark, name, and the caption if there is one.

    The caption is this file's whole answer to "the sleep face and the
    powered-off face": one word or two under the name, and the same three
    curves above it either way.
    """
    if letter not in CANDIDATES:
        raise ValueError("no candidate %r; there are %s" % (letter, sorted(CANDIDATES)))
    caption = check_caption(caption)
    seed, builder, _ = CANDIDATES[letter]
    rng = Rng(seed)
    mark_cy, baseline, caption_baseline = group_layout(caption is not None)
    mark = scale_subpaths(builder(MARK_CX, mark_cy, rng), MARK_CX, mark_cy, MARK_SCALE)
    font = TrueType(os.path.join(repo, FONT_PATH))
    word = word_subpaths(font, read_name(repo), CAP_HEIGHT, MARK_CX, baseline)
    line = []
    if caption is not None:
        # On the mark's axis, like the name, and set by the same routine: same
        # face, same tracking, half the cap height.
        line = word_subpaths(font, caption, CAPTION_HEIGHT, MARK_CX, caption_baseline)
    return mark, word, line


def render(mark, word, caption=()):
    canvas = Canvas(PANEL_W, PANEL_H)
    canvas.fill(mark)
    canvas.fill(word)
    if caption:
        canvas.fill(caption)
    return canvas


def svg_text(letter, name, mark, word, caption=(), caption_text=None):
    _, _, description = CANDIDATES[letter]
    titled = "%s splash, candidate %s" % (name, letter)
    if caption_text is not None:
        titled = "%s, captioned %s" % (titled, caption_text)
    lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" '
        'viewBox="0 0 %d %d">' % (PANEL_W, PANEL_H, PANEL_W, PANEL_H),
        "<title>%s</title>" % titled,
        "<desc>%s. Generated by tools/gen-splash.py; edit that, not this. "
        "The word is set in Noto Serif, the launcher's serif face, and is "
        "carried as outlines so this file needs no font installed."
        "</desc>" % description,
        '<rect width="%d" height="%d" fill="#ffffff"/>' % (PANEL_W, PANEL_H),
        '<g fill="#000000" fill-rule="nonzero">',
        '<path id="mark" d="%s"/>' % " ".join(subpath_to_svg(sp) for sp in mark),
        '<path id="name" d="%s"/>' % " ".join(subpath_to_svg(sp) for sp in word),
    ]
    if caption:
        lines.append(
            '<path id="caption" d="%s"/>'
            % " ".join(subpath_to_svg(sp) for sp in caption)
        )
    lines += [
        "</g>",
        "</svg>",
        "",
    ]
    return "\n".join(lines)


def mark_crop(canvas):
    """A MARK_BOX square centred on the mark, for looking at it up close."""
    x0 = int(MARK_CX - MARK_BOX / 2)
    y0 = int(MARK_CY - MARK_BOX / 2)
    return canvas.crop(x0, y0, MARK_BOX, MARK_BOX)


# ---------------------------------------------------------------------------
# The chooser's frame: two tiles and the sentence under them
# ---------------------------------------------------------------------------
#
# Round 2, deliverable 1 of the reMarkable 2 port. A finger held on the glass
# at power-on no longer selects stock by itself: it asks, on the glass, which
# system to start, and stock is what happens when nobody answers. The program
# that drives this picture is libra2-launcher's remarkable-boot-chooser
# example, exec'd by tools/remarkable-boot-touch and handed the path of the
# file this writes.
#
# WHY IT IS THE SAME GENERATOR. The picture IS the question, so it is composed
# for the panel it will be asked on exactly as the splash is (--panel WxH,
# every number derived from the panel), in the same face, in the same ink on
# the same white field. A second tool would be a second set of answers to all
# of that.
#
# AND THE GEOMETRY IS THE HIT TEST, which is the one thing about this asset
# that is not merely a picture. The chooser decides which tile a lift landed
# in from the same two numbers this lays out with: the split at the panel's
# midline and the band under the pair. They are held against each other by
# tests/36-splash.sh and by the chooser's own tests, because a drift between
# them is a tap that starts the other system.

# The top tile and the bottom tile, in that order. The mirror this board
# applies is on the y axis (inkhub_platform::REMARKABLE2), which is the axis
# the hit test uses, so the tiles are stacked rather than side by side on
# purpose: a mirror that went wrong shows up as the other system starting,
# which is loud and recoverable by another held finger.
CHOOSER_TOP = "InkHub"
CHOOSER_BOTTOM = "reMarkable"

# THE LIFT IS IN THE WORDS BECAUSE IT IS IN THE RULE. The chooser opens the
# touch node AFTER this frame is on the glass, so the contact that was already
# down when the question was drawn delivers it no down event and can never
# answer it. An owner who slides from the hold straight onto a tile gets the
# bound rather than the tile he touched, and this line is what tells him.
CHOOSER_LINE = "lift your finger, then tap one"

# The tile names at twice the splash's cap height: a word to be read and aimed
# at from a hand's length above the glass rather than a caption under a mark.
# The sentence under the pair is set at the splash's own name height, which is
# the smallest size on this panel anything of ours has asked to be read at.
CHOOSER_NAME_HEIGHT = CAP_HEIGHT * 2


def chooser_layout():
    """The two tiles, the band under them, and where the words sit.

    Every number comes from the panel: the split is its midline, the band is
    the strip below the pair that carries the sentence, and the two rules are
    inset from the edges by the same margin. A different board moves all of
    them together and changes nothing else about the frame.

    A tile is (x0, y0, x1, y1) with y1 exclusive, in the panel's own frame.
    Everything outside both of them, which is the band and nothing else, is
    where a tap answers nothing at all.
    """
    split = PANEL_H // 2
    # The sentence, with a gap above and below it: the same GAP the splash
    # sets between the mark and the name.
    band = 2 * GAP + CAP_HEIGHT
    return {
        "split": split,
        "band": band,
        "margin": PANEL_W // 12,
        # A hairline at this panel: 3 px at 1872 and never thinner than 2, so
        # the division survives on a board smaller than this one.
        "rule": max(2, PANEL_H // 624),
        "tiles": ((0, 0, PANEL_W, split), (0, split, PANEL_W, PANEL_H - band)),
        # The cap box of the sentence centred in the band: its top is one gap
        # below the band, so its baseline is one gap above the panel's foot.
        "line_baseline": PANEL_H - GAP,
    }


def horizontal_rule(x0, x1, y, thickness):
    """One horizontal rule, centred on `y`, as a closed rectangle."""
    half = thickness / 2.0
    return closed_poly([
        (q(x0), q(y - half)),
        (q(x1), q(y - half)),
        (q(x1), q(y + half)),
        (q(x0), q(y + half)),
    ])


def compose_chooser(repo):
    """The chooser's three groups: the two names, the sentence, the two rules."""
    layout = chooser_layout()
    font = TrueType(os.path.join(repo, FONT_PATH))
    names = []
    for word, tile in zip((CHOOSER_TOP, CHOOSER_BOTTOM), layout["tiles"]):
        x0, y0, x1, y1 = tile
        # The cap box centred in the tile, so the name is where the thumb
        # goes rather than where a title would sit.
        baseline = (y0 + y1) / 2.0 + CHOOSER_NAME_HEIGHT / 2.0
        names.extend(word_subpaths(font, word, CHOOSER_NAME_HEIGHT, (x0 + x1) / 2.0, baseline))
    line = word_subpaths(font, CHOOSER_LINE, CAP_HEIGHT, PANEL_W / 2.0,
                         layout["line_baseline"])
    rules = [
        horizontal_rule(layout["margin"], PANEL_W - layout["margin"], y, layout["rule"])
        for y in (layout["split"], PANEL_H - layout["band"])
    ]
    return names, line, rules


def render_chooser(names, line, rules):
    canvas = Canvas(PANEL_W, PANEL_H)
    canvas.fill(names)
    canvas.fill(line)
    canvas.fill(rules)
    return canvas


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------


def main(argv):
    ap = argparse.ArgumentParser(
        description="Generate the splash: SVG, previews and the device asset."
    )
    ap.add_argument(
        "--repo", default=".", help="the repository root (default: the working directory)"
    )
    ap.add_argument(
        "--all",
        action="store_true",
        help="write the SVGs and the previews for all three candidates",
    )
    ap.add_argument(
        "--asset",
        metavar="PATH",
        help="write the shipped candidate's grey raster to PATH as a binary PGM",
    )
    ap.add_argument(
        "--asset-png",
        metavar="PATH",
        help="write the same shipped candidate to PATH as an 8-bit greyscale PNG",
    )
    ap.add_argument(
        "--chooser-asset",
        metavar="PATH",
        help="write the reMarkable 2 boot chooser's frame to PATH as a binary "
        "PGM: two tiles, InkHub above and reMarkable below",
    )
    ap.add_argument(
        "--caption",
        metavar="TEXT",
        help="one line set under the name, at half its cap height (round 17c: "
        "the sleep and powered-off faces)",
    )
    ap.add_argument(
        "--candidate",
        metavar="LETTER",
        help="override which candidate --asset writes (default: %s)" % SHIPPED_CANDIDATE,
    )
    ap.add_argument(
        "--print-shipped",
        action="store_true",
        help="print the candidate letter the image ships and exit",
    )
    ap.add_argument(
        "--panel",
        metavar="WxH",
        help="compose for a panel of this size instead of the Kobo's %dx%d "
        "(the reMarkable panels are 1404x1872)" % (PANEL_W, PANEL_H),
    )
    args = ap.parse_args(argv)

    # THE PANEL FIRST, before anything is composed or measured: every number
    # below is derived from it.
    if args.panel:
        try:
            set_panel(*parse_panel(args.panel))
        except ValueError as e:
            ap.error("--panel %s: %s" % (args.panel, e))

    if args.print_shipped:
        print(SHIPPED_CANDIDATE)
        return 0

    if not args.all and not args.asset and not args.asset_png and not args.chooser_asset:
        ap.error(
            "nothing to do: pass --all, --asset PATH, --asset-png PATH, "
            "--chooser-asset PATH, or --print-shipped"
        )

    # The chooser's frame carries its own two words and has no mark under
    # which a caption could go. A caption asked for with it would be dropped
    # in silence, which is the one thing --caption is checked for below.
    if args.caption is not None and args.chooser_asset and not (args.asset or args.asset_png):
        ap.error("--caption sets the word under the splash's mark; the chooser has no mark")

    # A caption with nothing to write it to would be silently dropped, and the
    # thing it would be dropped from is the one file the device draws.
    if args.caption is not None and not (args.asset or args.asset_png):
        ap.error(
            "--caption sets the word on --asset/--asset-png; --all renders its "
            "own two captions"
        )

    repo = os.path.abspath(args.repo)

    if args.all:
        svg_dir = os.path.join(repo, SVG_DIR)
        prev_dir = os.path.join(repo, PREVIEW_DIR)
        os.makedirs(svg_dir, exist_ok=True)
        os.makedirs(prev_dir, exist_ok=True)
        name = read_name(repo)
        for letter in sorted(CANDIDATES):
            mark, word, _ = compose(repo, letter)
            svg_path = os.path.join(svg_dir, "splash-%s.svg" % letter)
            with open(svg_path, "w", encoding="utf-8") as f:
                f.write(svg_text(letter, name, mark, word))
            canvas = render(mark, word)
            write_png(os.path.join(prev_dir, "splash-%s.png" % letter), canvas)
            write_png(os.path.join(prev_dir, "splash-%s-mark.png" % letter), mark_crop(canvas))
            print(
                "candidate %s: %s, %s, %s"
                % (
                    letter,
                    os.path.relpath(svg_path, repo),
                    os.path.join(PREVIEW_DIR, "splash-%s.png" % letter),
                    os.path.join(PREVIEW_DIR, "splash-%s-mark.png" % letter),
                )
            )

        # And the shipped candidate's other two faces, beside its plain one.
        # Three pictures of one composition: whoever is choosing sees what the
        # reader sees at boot, asleep and switched off, and can hold them
        # against each other rather than against a description of a caption.
        # No mark crop for these: the mark is the plain one, 47 px higher.
        for suffix, caption in PREVIEW_CAPTIONS:
            mark, word, line = compose(repo, SHIPPED_CANDIDATE, caption)
            stem = "splash-%s-%s" % (SHIPPED_CANDIDATE, suffix)
            svg_path = os.path.join(svg_dir, "%s.svg" % stem)
            with open(svg_path, "w", encoding="utf-8") as f:
                f.write(
                    svg_text(
                        SHIPPED_CANDIDATE, name, mark, word, line, caption_text=caption
                    )
                )
            write_png(
                os.path.join(prev_dir, "%s.png" % stem), render(mark, word, line)
            )
            print(
                "candidate %s captioned %r: %s, %s"
                % (
                    SHIPPED_CANDIDATE,
                    caption,
                    os.path.relpath(svg_path, repo),
                    os.path.join(PREVIEW_DIR, "%s.png" % stem),
                )
            )

    if args.chooser_asset:
        names, line, rules = compose_chooser(repo)
        canvas = render_chooser(names, line, rules)
        write_pgm(args.chooser_asset, canvas)
        layout = chooser_layout()
        print(
            "chooser asset: %r above %r, %dx%d grey, split %d, band %d, %d bytes -> %s"
            % (
                CHOOSER_TOP,
                CHOOSER_BOTTOM,
                canvas.w,
                canvas.h,
                layout["split"],
                layout["band"],
                os.path.getsize(args.chooser_asset),
                args.chooser_asset,
            )
        )

    if args.asset or args.asset_png:
        # Composed and rendered ONCE even when both outputs are asked for. The
        # two files are exports of one canvas, so the mark on the sleeping
        # panel and the mark inside a book cannot come out different.
        letter = args.candidate or SHIPPED_CANDIDATE
        mark, word, line = compose(repo, letter, args.caption)
        canvas = render(mark, word, line)
        said = "candidate %s" % letter
        if args.caption is not None:
            said = "%s captioned %r" % (said, args.caption)
        if args.asset:
            write_pgm(args.asset, canvas)
            print(
                "asset: %s, %dx%d grey, %d bytes -> %s"
                % (said, canvas.w, canvas.h, os.path.getsize(args.asset), args.asset)
            )
        if args.asset_png:
            write_png(args.asset_png, canvas)
            print(
                "asset png: %s, %dx%d grey, %d bytes -> %s"
                % (
                    said,
                    canvas.w,
                    canvas.h,
                    os.path.getsize(args.asset_png),
                    args.asset_png,
                )
            )

    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

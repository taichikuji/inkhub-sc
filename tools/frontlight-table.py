#!/usr/bin/env python3
"""frontlight-table.py - decode Kobo's frontlight lookup table and emit it as source.

The vendor kernel loads an NTX firmware item from the raw slot at sector 1030
and hands it to its frontlight driver. Nickel writes a percent 1..100 and a
colour index 0..10; the table turns that pair into two LED driver codes. Our
launcher mapped percent to code LINEARLY instead, which is 2.5x too bright at
5% and 30% too dim at 100% (DEVIATIONS 230). This tool is how the real numbers
get into our tree: decoded from a captured image, never typed.

WHAT IT READS. One 512-byte sector, by default 1030 of a raw-slot image such
as backups/5a-20260831/raw-front.img. The sector opens with "{NTXFW-->" and a
list of model names, then a chain of item headers, each 56 bytes:

    +0   magic   ff fc 5c c5 5c c5 cf ff
    +8   marker  78 56 34 12   (the same marker tools/ntx-bin-header.py writes)
    +12  type    u32
    +16  size    u32, payload bytes
    +20  name    36 bytes, NUL padded

followed immediately by the payload. Two items matter:

    type 0x10  "E70K14E00_2fl_hdr_220110_1"  16 bytes, first u32 = 11 colours
    type 0x11  "E70K14E00_2fl_tab_220110_1"  11,484 bytes = 11 x 1,044

and each 1,044-byte colour row is:

    +0    name    "T0".."T10", NUL padded to 36 bytes
    +36   channel A codes    u16[100], indexed by percent - 1
    +236  channel A fscal    u8[100]
    +336  channel B codes    u16[100]
    +536  channel B fscal    u8[100]
    +636  u32[100] this tool does not interpret, then two zero words

WHICH CHANNEL IS WHICH. Channel A is the WARM string, FL1, the AW99703 at
0x36 on i2c bus 0. Two things in the table say so and they agree with the two
independent readings already in the tree (DEVIATIONS 223's eyeball
observation, and patch 0002's wiring): B is zero for every percent at colour
0 and A is zero for every percent at colour 10, so colour 0 is one channel
alone and colour 10 the other; and the u32 field at +636, which rises with
percent and is the only per-row quantity that differs between the two
extremes, is LOWEST at colour 0 and highest at colour 10, which is the way
round an amber string and a white one differ in light per unit of current.
Neither is a colourimeter. Both point the same way, and the same way as
everything else in the tree.

Subcommands:

    check   decode and verify the structure, print what was found
    show    print one colour row as a table of percent, A, B
    rust    write the table as Rust source for the launcher crate
    lua     write the table as a Lua module for KOReader

Stdlib only. Reads plain files; refuses block and character devices, the same
rule tools/ubootenv.sh and tools/ntx-bin-header.py keep, because pointing a
decoder at /dev/mmcblk0 is one typo away from pointing a writer at it.
"""

import argparse
import hashlib
import os
import stat
import struct
import sys

SECTOR = 512
DEFAULT_SECTOR = 1030

CATALOGUE_MAGIC = b"{NTXFW-->"
ITEM_MAGIC = bytes([0xFF, 0xFC, 0x5C, 0xC5, 0x5C, 0xC5, 0xCF, 0xFF])
ITEM_MARKER = bytes([0x78, 0x56, 0x34, 0x12])
ITEM_HEADER = 56
ITEM_NAME_LEN = 36

HDR_TYPE = 0x10
HDR_NAME = "E70K14E00_2fl_hdr_220110_1"
HDR_SIZE = 16

TAB_TYPE = 0x11
TAB_NAME = "E70K14E00_2fl_tab_220110_1"
TAB_SIZE = 11484

COLOURS = 11
PERCENTS = 100
ROW = 1044
OFF_A_CODE = 36
OFF_A_FSCAL = 236
OFF_B_CODE = 336
OFF_B_FSCAL = 536
OFF_TAIL = 636

# The AW99703 registers its backlight class device with this max_brightness
# (leds_aw99703.h MAX_BRIGHTNESS), and the table's codes are codes in that
# space. Nothing that consumes the table may assume a device reports it; this
# is the scale the NUMBERS are in, not the scale any particular node has.
CODE_MAX = 2047


def die(msg, code=1):
    print("frontlight-table: %s" % msg, file=sys.stderr)
    sys.exit(code)


def refuse_devices(path):
    try:
        mode = os.stat(path).st_mode
    except FileNotFoundError:
        die("%s does not exist" % path)
    if stat.S_ISBLK(mode) or stat.S_ISCHR(mode):
        die("refusing to read device node %s; this tool reads plain files only"
            % path)


def read_region(path, sector, length):
    """The catalogue sector and everything the largest item can reach."""
    refuse_devices(path)
    with open(path, "rb") as f:
        f.seek(sector * SECTOR)
        data = f.read(length)
    if len(data) < length:
        die("%s ends %d bytes into the region at sector %d; the table needs %d"
            % (path, len(data), sector, length))
    return data


def sha256_of(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def items(data):
    """Walk the item chain, yielding (offset, type, size, name, payload_off)."""
    if not data.startswith(CATALOGUE_MAGIC):
        die("no %s at the start of the sector; this is not an NTX firmware "
            "catalogue" % CATALOGUE_MAGIC.decode())
    off = data.find(ITEM_MAGIC)
    if off < 0:
        die("no item magic %s anywhere in the sector" % ITEM_MAGIC.hex())
    while off >= 0 and off + ITEM_HEADER <= len(data):
        if data[off:off + 8] != ITEM_MAGIC:
            break
        marker = data[off + 8:off + 12]
        if marker != ITEM_MARKER:
            die("item at +%d carries marker %s, not %s"
                % (off, marker.hex(), ITEM_MARKER.hex()))
        kind, size = struct.unpack_from("<II", data, off + 12)
        raw = data[off + 20:off + 20 + ITEM_NAME_LEN]
        name = raw.split(b"\0", 1)[0].decode("ascii", "replace")
        payload = off + ITEM_HEADER
        yield off, kind, size, name, payload
        off = payload + size


def find_item(data, want_type, want_name, want_size):
    for off, kind, size, name, payload in items(data):
        if kind != want_type:
            continue
        if name != want_name:
            die("the type 0x%02x item is named %r, not %r - this image is not "
                "the E70K14 (Libra 2) firmware this tool decodes"
                % (want_type, name, want_name))
        if size != want_size:
            die("item %r says %d bytes, not the %d this layout describes"
                % (name, size, want_size))
        return off, payload
    die("no type 0x%02x item in the catalogue at this sector" % want_type)


def decode(path, sector):
    """Return the whole table, verified, as a dict."""
    # The catalogue sector plus the largest item the chain can reach. Read
    # generously and check what came back rather than seeking twice.
    data = read_region(path, sector, SECTOR + TAB_SIZE + ITEM_HEADER * 4)

    _, hdr_payload = find_item(data, HDR_TYPE, HDR_NAME, HDR_SIZE)
    colours = struct.unpack_from("<I", data, hdr_payload)[0]
    if colours != COLOURS:
        die("the header item says %d colours; this layout is %d"
            % (colours, COLOURS))

    tab_off, payload = find_item(data, TAB_TYPE, TAB_NAME, TAB_SIZE)
    if TAB_SIZE != COLOURS * ROW:
        die("%d bytes is not %d colours of %d" % (TAB_SIZE, COLOURS, ROW))

    rows = []
    for c in range(COLOURS):
        base = payload + c * ROW
        raw = data[base:base + OFF_A_CODE]
        name = raw.split(b"\0", 1)[0].decode("ascii", "replace")
        if name != "T%d" % c:
            die("colour row %d is named %r, not 'T%d'" % (c, name, c))
        if any(raw[len(name):]):
            die("colour row %d has rubbish after its name" % c)
        a = list(struct.unpack_from("<%dH" % PERCENTS, data, base + OFF_A_CODE))
        af = list(struct.unpack_from("<%dB" % PERCENTS, data, base + OFF_A_FSCAL))
        b = list(struct.unpack_from("<%dH" % PERCENTS, data, base + OFF_B_CODE))
        bf = list(struct.unpack_from("<%dB" % PERCENTS, data, base + OFF_B_FSCAL))
        tail = struct.unpack_from("<%dI" % (PERCENTS + 2), data, base + OFF_TAIL)
        for chan, codes in (("A", a), ("B", b)):
            if max(codes) > CODE_MAX:
                die("colour %d channel %s reaches code %d, past the part's %d"
                    % (c, chan, max(codes), CODE_MAX))
            if any(codes[i] > codes[i + 1] for i in range(PERCENTS - 1)):
                die("colour %d channel %s is not monotonic in percent" % (c, chan))
        if tail[PERCENTS:] != (0, 0):
            die("colour %d does not end in the two zero words this layout "
                "expects" % c)
        rows.append({"name": name, "a": a, "b": b, "af": af, "bf": bf,
                     "tail": list(tail[:PERCENTS])})

    # The identity check, stated in the module docstring and asserted here so
    # a different image cannot quietly swap the two columns.
    if any(rows[0]["b"]):
        die("channel B is not silent at colour 0, so colour 0 is not one "
            "string alone and this is not the layout described")
    if any(rows[COLOURS - 1]["a"]):
        die("channel A is not silent at colour %d" % (COLOURS - 1))
    if rows[0]["tail"][-1] >= rows[COLOURS - 1]["tail"][-1]:
        die("the +636 field is not lower at colour 0 than at colour %d, so "
            "the warm/cool orientation this tool assumes is not supported by "
            "this image" % (COLOURS - 1))

    return {
        "path": path,
        "sha256": sha256_of(path),
        "sector": sector,
        "item_offset": tab_off,
        "rows": rows,
    }


# ---------------------------------------------------------------- provenance

def provenance(t, comment, how):
    """The header every emitted file carries, one comment marker per line."""
    rel = os.path.basename(t["path"])
    # RUSTDOC COMPILES AN INDENTED BLOCK IN A DOC COMMENT AS RUST. Round 50
    # made the launcher's modules a library, and a library's doc comments are
    # run by `cargo test`, so the two indented tables below are fenced as text
    # in the Rust output. The Lua patch has no such reader and takes them bare.
    rust = comment == "//!"

    def fenced(*rows):
        """An indented table, fenced as text where rustdoc would read it."""
        return (["```text"] + list(rows) + ["```"]) if rust else list(rows)

    lines = [
        "GENERATED FILE - do not edit. Regenerate with:",
        "",
    ] + fenced(
        "    tools/frontlight-table.py %s IMAGE OUT" % how,
    ) + [
        "",
        "Kobo's own frontlight lookup table, decoded from a captured raw-slot",
        'image. NTX firmware item "%s", type 0x%02x, %d bytes,' % (TAB_NAME, TAB_TYPE, TAB_SIZE),
        "%d colours x %d percents x two channels." % (COLOURS, PERCENTS),
        "",
    ] + fenced(
        "    source   %s" % rel,
        "    sha256   %s" % t["sha256"],
        "    sector   %d" % t["sector"],
        "    item at  +%d of that sector" % t["item_offset"],
    ) + [
        "",
        "Channel A is the WARM string (FL1, 0-0036) and channel B the COOL one",
        "(FL2, 1-0036): B is silent at colour 0 and A at colour 10, and the",
        "table's own +636 field is lowest at colour 0. See DEVIATIONS 223 and",
        "230, and the header of tools/frontlight-table.py.",
        "",
        "tests/73-frontlight-table.sh regenerates this from the backup and",
        "diffs it, so these numbers carry their provenance rather than their",
        "author's word.",
    ]
    return "\n".join(("%s %s" % (comment, ln)).rstrip() for ln in lines)


def wrap(values, per_line, width):
    out = []
    for i in range(0, len(values), per_line):
        chunk = values[i:i + per_line]
        out.append("    " + " ".join("%*d," % (width, v) for v in chunk))
    return out


# ---------------------------------------------------------------------- rust

def emit_rust(t):
    L = [provenance(t, "//!", "rust"), ""]
    L.append("// Not everything here has a consumer, and that is deliberate: the")
    L.append("// full-scale current fields and the item's own identity are part of")
    L.append("// the measurement. Dropping them would make the next reader decode")
    L.append("// the image again to find out whether they were ever there.")
    L.append("#![allow(dead_code)]")
    L.append("")
    L.append("/// Colour rows, warmest first: 0 is the warm string alone and")
    L.append("/// %d the cool one alone." % (COLOURS - 1))
    L.append("pub const COLOURS: usize = %d;" % COLOURS)
    L.append("")
    L.append("/// Percent steps. Index `p - 1` holds percent `p`, so there is")
    L.append("/// no row for 0: zero percent is the light off, not a code.")
    L.append("pub const PERCENTS: usize = %d;" % PERCENTS)
    L.append("")
    L.append("/// The code space these numbers are in: the AW99703's own")
    L.append("/// max_brightness. NOT an assumption about any node's max.")
    L.append("pub const CODE_MAX: u16 = %d;" % CODE_MAX)
    L.append("")
    L.append("/// The image these numbers came out of, for the log line that")
    L.append("/// says where the panel's curve is from.")
    L.append('pub const SOURCE: &str = "%s";' % os.path.basename(t["path"]))
    L.append('pub const SOURCE_SHA256: &str = "%s";' % t["sha256"])
    L.append("pub const SOURCE_SECTOR: u64 = %d;" % t["sector"])
    L.append('pub const ITEM_NAME: &str = "%s";' % TAB_NAME)
    L.append("pub const ITEM_TYPE: u32 = 0x%02x;" % TAB_TYPE)
    L.append("pub const ITEM_SIZE: u32 = %d;" % TAB_SIZE)
    L.append("")

    def array(name, doc, key, ty, width):
        L.append(doc)
        L.append("pub const %s: [[%s; PERCENTS]; COLOURS] = [" % (name, ty))
        for c, row in enumerate(t["rows"]):
            L.append("    // colour %d (%s)" % (c, row["name"]))
            L.append("    [")
            for line in wrap(row[key], 10, width):
                L.append("    " + line)
            L.append("    ],")
        L.append("];")
        L.append("")

    array("WARM_CODE",
          "/// The warm channel's code, [colour][percent - 1].",
          "a", "u16", 4)
    array("COOL_CODE",
          "/// The cool channel's code, [colour][percent - 1].",
          "b", "u16", 4)
    array("WARM_FSCAL",
          "/// The warm channel's full-scale current field, [colour][percent - 1].\n"
          "///\n"
          "/// Non-zero only at colours 0..=3, where the warm string is doing all\n"
          "/// the work at low codes. Our driver takes bl-fscal-led from the device\n"
          "/// tree at probe and exposes no sysfs for LEDCUR, so NOTHING READS THIS\n"
          "/// YET. It is carried because it is part of the measurement and because\n"
          "/// leaving it out would make the next reader re-decode the image to find\n"
          "/// out whether it was there. See DEVIATIONS 233.",
          "af", "u8", 3)
    array("COOL_FSCAL",
          "/// The cool channel's full-scale current field, [colour][percent - 1].\n"
          "/// Non-zero only at colours 8..=10. See WARM_FSCAL.",
          "bf", "u8", 3)
    return "\n".join(L) + "\n"


# ----------------------------------------------------------------------- lua

def emit_lua(t):
    L = [provenance(t, "--", "lua-patch"), ""]
    L.append("-- Consumed by frontend/device/sysfs_light.lua's table arrangement,")
    L.append("-- which patch 0008 adds, and named by KoboIo in device.lua.")
    L.append("--")
    L.append("-- warm[colour + 1][percent] and cool[colour + 1][percent]: Lua")
    L.append("-- indexes from 1, so colour c is row c + 1 and percent p is p.")
    L.append("")
    L.append("return {")
    L.append("    colours = %d," % COLOURS)
    L.append("    percents = %d," % PERCENTS)
    L.append("    code_max = %d," % CODE_MAX)
    L.append('    source = "%s",' % os.path.basename(t["path"]))
    L.append('    sha256 = "%s",' % t["sha256"])
    for key, name in (("a", "warm"), ("b", "cool")):
        L.append("    %s = {" % name)
        for c, row in enumerate(t["rows"]):
            L.append("        -- colour %d (%s)" % (c, row["name"]))
            L.append("        {")
            for line in wrap(row[key], 10, 4):
                L.append("        " + line)
            L.append("        },")
        L.append("    },")
    L.append("}")
    return "\n".join(L) + "\n"


# ------------------------------------------------------------------ commands

def cmd_check(args):
    t = decode(args.image, args.sector)
    print("frontlight-table: %s" % args.image)
    print("  sha256   %s" % t["sha256"])
    print("  sector   %d, item at +%d" % (t["sector"], t["item_offset"]))
    print('  item     "%s" type 0x%02x size %d' % (TAB_NAME, TAB_TYPE, TAB_SIZE))
    print("  layout   %d colours x %d percents, rows of %d bytes"
          % (COLOURS, PERCENTS, ROW))
    for c, row in enumerate(t["rows"]):
        print("  %-4s warm %4d..%4d  cool %4d..%4d  fscal %d/%d  sum@100 %d"
              % (row["name"], row["a"][0], row["a"][-1],
                 row["b"][0], row["b"][-1],
                 max(row["af"]), max(row["bf"]),
                 row["a"][-1] + row["b"][-1]))
    return 0


def cmd_show(args):
    t = decode(args.image, args.sector)
    row = t["rows"][args.colour]
    print("colour %d (%s): percent, warm, cool, sum" % (args.colour, row["name"]))
    for p in range(1, PERCENTS + 1):
        a, b = row["a"][p - 1], row["b"][p - 1]
        print("  %3d %5d %5d %5d" % (p, a, b, a + b))
    return 0


def write_out(path, text):
    with open(path, "w", encoding="ascii") as f:
        f.write(text)
    print("frontlight-table: wrote %s (%d bytes)" % (path, len(text)))


def cmd_rust(args):
    write_out(args.out, emit_rust(decode(args.image, args.sector)))
    return 0


def cmd_lua(args):
    write_out(args.out, emit_lua(decode(args.image, args.sector)))
    return 0


# The path the Lua module takes inside the KOReader tree, and the patch that
# creates it. mainline/apps/koreader/patches/0008 adds the code that reads it;
# this is only the numbers.
LUA_PATH = "frontend/device/kobo/frontlight_table_e70k14.lua"

PATCH_HEADER = """The frontlight lookup table, as a Lua module.

GENERATED. Regenerate with:

    tools/frontlight-table.py lua-patch backups/5a-20260831/raw-front.img \\
        mainline/apps/koreader/patches/0009-kobo-frontlight-table-e70k14.patch

Kobo's own table, decoded from the raw slot of a Gate 0 backup by
tools/frontlight-table.py, which is also where its layout and its
provenance are written down. The launcher compiles the same numbers in
from src/frontlight_table.rs, generated by the same tool from the same
image in the same run.

Patch 0008 adds the arrangement in sysfs_light.lua that reads this, and
patch 0002 points KoboIo at it. Nothing here is hand-edited;
tests/73-frontlight-table.sh regenerates both outputs and diffs them.
"""


def cmd_lua_patch(args):
    body = emit_lua(decode(args.image, args.sector))
    lines = body.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    out = [PATCH_HEADER, "--- /dev/null", "+++ b/%s" % LUA_PATH,
           "@@ -0,0 +1,%d @@" % len(lines)]
    out.extend("+" + ln for ln in lines)
    write_out(args.out, "\n".join(out) + "\n")
    return 0


def main():
    ap = argparse.ArgumentParser(
        prog="frontlight-table.py",
        description="decode Kobo's frontlight lookup table and emit it as source")
    ap.add_argument("--sector", type=int, default=DEFAULT_SECTOR,
                    help="sector holding the NTX catalogue (default %d)"
                         % DEFAULT_SECTOR)
    sub = ap.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("check", help="decode and verify, print what was found")
    p.add_argument("image")
    p.set_defaults(fn=cmd_check)

    p = sub.add_parser("show", help="print one colour row")
    p.add_argument("image")
    p.add_argument("colour", type=int, choices=range(COLOURS))
    p.set_defaults(fn=cmd_show)

    p = sub.add_parser("rust", help="write the table as Rust source")
    p.add_argument("image")
    p.add_argument("out")
    p.set_defaults(fn=cmd_rust)

    p = sub.add_parser("lua", help="write the table as a Lua module")
    p.add_argument("image")
    p.add_argument("out")
    p.set_defaults(fn=cmd_lua)

    p = sub.add_parser("lua-patch",
                       help="write the Lua module as a KOReader patch")
    p.add_argument("image")
    p.add_argument("out")
    p.set_defaults(fn=cmd_lua_patch)

    args = ap.parse_args()
    return args.fn(args)


if __name__ == "__main__":
    sys.exit(main())

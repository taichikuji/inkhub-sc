#!/usr/bin/env python3
"""ntx-bin-header.py - build and check NTX raw-slot header sectors.

Every raw slot NTX U-Boot sizes at boot is preceded by one 512-byte
header sector. The format, read out of _load_ntx_bin_header
(vendor/src/boot/board/freescale/common/ntx_comm.c:578-598):

  offset 496  magic          ff f5 af ff   (gszNtxBinMagicA, ntx_comm.c:93,
                                            checked at :588-589)
  offset 504  payload size   u32, little endian, bytes
                                            (read at :591, "pbMagic+8")

Offsets 500-503 carry 78 56 34 12 in both header sectors captured off
the device (out/recon/wf-hdr.bin, out/recon/hwcfg-hdr.bin). The loader
never reads those bytes, but every known-good example has them, so
`wrap` writes them and `verify` reports them without judging. All other
bytes are zero in the captured examples and are written as zero.

Which slots need one is not this tool's business (the DTB slot requires
it on every stock boot, ntx_comm.c:1566-1589; the kernel slot's is
ignored on the Kobo branch, :1267-1271 - see
docs/standalone-boot.md section 1.4). This tool only makes the bytes
right.

Usage:
  ntx-bin-header.py wrap PAYLOAD HEADER_OUT     write the 512-byte header
                                                sector for PAYLOAD
  ntx-bin-header.py verify HEADER [PAYLOAD]     check magic; print the size
                                                word; if PAYLOAD given, check
                                                the size word equals its size
  ntx-bin-header.py selftest [RECON_DIR]        re-derive the two captured
                                                header sectors byte for byte
                                                (default dir: out/recon
                                                relative to the repo root)

Exit status: 0 on success, 1 on any check failure, 2 on usage errors.
Stdlib only. Writes plain files; refuses block/character devices, same
rule as tools/ubootenv.sh.
"""

import os
import stat
import struct
import sys

SECTOR = 512
MAGIC_OFF = 496
MAGIC = bytes([0xFF, 0xF5, 0xAF, 0xFF])
MARKER_OFF = 500
MARKER = bytes([0x78, 0x56, 0x34, 0x12])
SIZE_OFF = 504  # MAGIC_OFF + 8, ntx_comm.c:591

# The captured examples the selftest is pinned to: (filename, payload
# size the size word must read). wf: out/recon/waveform.bin is 2126905
# bytes (DEVIATIONS item 100); hwcfg: the 110-byte record.
CAPTURED = (
    ("wf-hdr.bin", 2126905),
    ("hwcfg-hdr.bin", 110),
)


def die(msg, code=1):
    print("ntx-bin-header: %s" % msg, file=sys.stderr)
    sys.exit(code)


def refuse_devices(path):
    try:
        mode = os.stat(path).st_mode
    except FileNotFoundError:
        return
    if stat.S_ISBLK(mode) or stat.S_ISCHR(mode):
        die("refusing to touch device node %s; this tool writes plain "
            "files only" % path)


def build_header(payload_size):
    if payload_size <= 0:
        die("payload is empty; a zero size word would make U-Boot "
            "load nothing")
    if payload_size > 0xFFFFFFFF:
        die("payload size %d does not fit the u32 size word" % payload_size)
    hdr = bytearray(SECTOR)
    hdr[MAGIC_OFF:MAGIC_OFF + 4] = MAGIC
    hdr[MARKER_OFF:MARKER_OFF + 4] = MARKER
    hdr[SIZE_OFF:SIZE_OFF + 4] = struct.pack("<I", payload_size)
    return bytes(hdr)


def read_header(path):
    refuse_devices(path)
    with open(path, "rb") as f:
        data = f.read(SECTOR + 1)
    if len(data) < SECTOR:
        die("%s is %d bytes; a header sector is exactly %d"
            % (path, len(data), SECTOR))
    if len(data) > SECTOR:
        die("%s is larger than one sector; pass exactly the header "
            "sector" % path)
    return data


def cmd_wrap(argv):
    if len(argv) != 2:
        die("wrap needs PAYLOAD and HEADER_OUT", 2)
    payload, out = argv
    refuse_devices(payload)
    refuse_devices(out)
    size = os.path.getsize(payload)
    hdr = build_header(size)
    with open(out, "wb") as f:
        f.write(hdr)
    print("wrote %s: header sector for %s (%d bytes)" % (out, payload, size))
    return 0


def cmd_verify(argv):
    if len(argv) not in (1, 2):
        die("verify needs HEADER and optionally PAYLOAD", 2)
    data = read_header(argv[0])
    if data[MAGIC_OFF:MAGIC_OFF + 4] != MAGIC:
        die("%s: no NTX bin magic at offset %d (found %s)"
            % (argv[0], MAGIC_OFF, data[MAGIC_OFF:MAGIC_OFF + 4].hex()))
    size = struct.unpack("<I", data[SIZE_OFF:SIZE_OFF + 4])[0]
    marker = data[MARKER_OFF:MARKER_OFF + 4]
    marker_note = ("marker %s" % marker.hex()
                   + ("" if marker == MARKER else " (differs from captured examples)"))
    print("%s: magic ok, size word %d, %s" % (argv[0], size, marker_note))
    if len(argv) == 2:
        refuse_devices(argv[1])
        actual = os.path.getsize(argv[1])
        if actual != size:
            die("size word %d != payload %s size %d" % (size, argv[1], actual))
        print("payload size matches")
    return 0


def cmd_selftest(argv):
    if len(argv) > 1:
        die("selftest takes at most RECON_DIR", 2)
    if argv:
        recon = argv[0]
    else:
        repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        recon = os.path.join(repo, "out", "recon")
    failures = 0
    for name, size in CAPTURED:
        path = os.path.join(recon, name)
        if not os.path.exists(path):
            die("captured header %s is missing; the selftest cannot pass "
                "without it (bench-only recon artifact)" % path)
        captured = read_header(path)
        rebuilt = build_header(size)
        if rebuilt == captured:
            print("ok    %s: rebuilt byte-for-byte from size %d" % (name, size))
        else:
            failures += 1
            diffs = [i for i in range(SECTOR) if rebuilt[i] != captured[i]]
            print("FAIL  %s: %d differing bytes at offsets %s"
                  % (name, len(diffs), diffs[:8]), file=sys.stderr)
    return 1 if failures else 0


def main():
    if len(sys.argv) < 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    cmd, argv = sys.argv[1], sys.argv[2:]
    if cmd == "wrap":
        return cmd_wrap(argv)
    if cmd == "verify":
        return cmd_verify(argv)
    if cmd == "selftest":
        return cmd_selftest(argv)
    die("unknown command %r" % cmd, 2)


if __name__ == "__main__":
    sys.exit(main())

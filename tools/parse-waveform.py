#!/usr/bin/env python3
"""Parse and validate the Libra 2's NTX waveform blob for the mainline EPDC.

The blob (out/recon/waveform.bin, dumped from raw card sectors 14336+) is what
the vendor U-Boot loads into RAM and hands to the vendor kernel via
waveform_p=/waveform_sz= (ntx_comm.c _load_boot_waveform, fake_s1d13522.c
waveform_p_setup). The vendor kernel wraps that RAM region in a fake
struct firmware { data = blob, size = waveform_sz } (mxc_epdc_v2_fb.c:7366-7374
and :4429-4435) and feeds it to mxc_epdc_fb_fw_handler, which parses it as a
struct mxcfb_waveform_data_file: a 48-byte header, trc+2 temperature-range
bytes, then waveform data (mxc_epdc_v2_fb.c:7601-7625).

The mainline mxc-epdc driver (drivers/gpu/drm/mxc-epdc/epdc_waveform.c:127,
mxc_epdc_prepare_waveform) consumes the identical layout from
request_firmware("imx/epdc/epdc.fw"), so the correct epdc.fw is the container
byte for byte. This tool proves that on the actual bytes: it decodes every
header field either driver reads, walks the internal offset tables, and fails
loudly if anything is out of bounds or inconsistent.

Checks, and where each expectation comes from:
  - header field extraction: struct waveform_data_header
    (mxc_epdc_v2_fb.c:487-512; the mainline copy in epdc_waveform.c:13-37 is
    identical except the vendor's awf byte is reserved0_0 there)
  - wv_data_offs = 48 + (trc+1) + 1 and buffer size arithmetic:
    epdc_waveform.c:159-160 / mxc_epdc_v2_fb.c:7624-7625
  - the advance-waveform offsets (awf per mxc_epdc_v2_fb.c:7654-7738): the
    per-mode table, per-temperature chunk offsets, and the avc/acd/xwi
    regions must all land inside the container
  - the XWI trailer: length byte + string + 8-bit additive checksum, which is
    the convention the proprietary eink_processing2 blob enforces (the vendor
    prints "Extra Waveform Data checksum error" when it fails,
    mxc_epdc_v2_fb.c:7767)
  - 4-bit vs 5-bit buffer format from luts & 0xC (epdc_waveform.c:176-180)

The header's wi0 ("checksum") and wi1 ("filesize") words are decoded and
printed but NOT used as validity gates: nothing in the vendor chain reads
them (they only appear in dev_dbg dumps, mxc_epdc_v2_fb.c:1694-1695), the
U-Boot loader sizes the blob from the NTX bin trailer sector instead
(ntx_comm.c:578-597), and on this device wi1 = 380369 while every internal
offset is only consistent with the full 2126905-byte container.

Usage:
    parse-waveform.py <waveform.bin> [--write-fw <epdc.fw>]

Exits 0 only if every structural check passes.
"""

import argparse
import struct
import sys

HDR_SIZE = 48


def fail(msg):
    print(f"FAIL: {msg}")
    sys.exit(1)


def check(cond, ok_msg, bad_msg):
    if not cond:
        fail(bad_msg)
    print(f"  ok: {ok_msg}")


def u64(buf, off):
    return struct.unpack_from("<Q", buf, off)[0]


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("blob", help="waveform container (e.g. out/recon/waveform.bin)")
    ap.add_argument("--write-fw", metavar="PATH",
                    help="write the validated epdc.fw byte range to PATH")
    args = ap.parse_args()

    with open(args.blob, "rb") as f:
        d = f.read()

    print(f"container: {args.blob}, {len(d)} bytes")
    if len(d) < HDR_SIZE + 3:
        fail("too small to hold a waveform_data_file header")

    # -- header (struct waveform_data_header, little-endian) ------------------
    wi = struct.unpack_from("<7I", d, 0)
    xwia = int.from_bytes(d[28:31], "little")
    cs1 = d[31]
    wmta = int.from_bytes(d[32:35], "little")
    fvsn = d[35]
    luts, mc, trc, awf, eb, sb = d[36], d[37], d[38], d[39], d[40], d[41]
    cs2 = d[47]

    print("header:")
    print(f"  wi0 (checksum)   0x{wi[0]:08x}   [printed by dev_dbg only; not validated by any consumer]")
    print(f"  wi1 (filesize)   {wi[1]}   [ditto; container is {len(d)} bytes]")
    print(f"  wi2 (serial)     {wi[2]}")
    print(f"  wi3..wi6         0x{wi[3]:08x} 0x{wi[4]:08x} 0x{wi[5]:08x} 0x{wi[6]:08x}")
    print(f"  xwia             {xwia}    cs1 0x{cs1:02x}")
    print(f"  wmta             {wmta}    fvsn {fvsn}")
    print(f"  luts             0x{luts:02x}")
    print(f"  mc               {mc}  -> {mc + 1} waveform modes")
    print(f"  trc              {trc}  -> {trc + 1} temperature ranges")
    print(f"  awf              {awf}    eb 0x{eb:02x}  sb 0x{sb:02x}  cs2 0x{cs2:02x}")

    # -- what the mainline driver computes from this --------------------------
    trt_entries = trc + 1
    wv_data_offs = HDR_SIZE + trt_entries + 1
    wbuf_size = len(d) - wv_data_offs
    trt = list(d[HDR_SIZE:HDR_SIZE + trt_entries])
    upper = d[HDR_SIZE + trt_entries]
    print("temperature range table (deg C lower bounds):")
    print(f"  {trt} upper bound {upper}")
    check(trt == sorted(trt) and trt[0] >= 0 and upper > trt[-1],
          "TRT is monotonic with a sane upper bound",
          f"TRT not monotonic/sane: {trt} upper {upper}")

    print(f"wv_data_offs = 48 + {trt_entries} + 1 = {wv_data_offs}")
    print(f"waveform_buffer_size (mainline: size - wv_data_offs) = {wbuf_size}")

    fmt5 = (luts & 0xC) == 0x4
    print(f"buffer pixel format (luts & 0xC): "
          f"{'0x4 -> 5-bit (EPDC_FORMAT_BUF_PIXEL_FORMAT_P5N)' if fmt5 else f'0x{luts & 0xC:x} -> 4-bit (P4N)'}")

    # -- the waveform data area's own offset tables ---------------------------
    wv = d[wv_data_offs:]
    wmc = mc + 1
    mode_offs = [u64(wv, 8 * i) for i in range(wmc)]
    print(f"per-mode table offsets: {mode_offs}")
    check(mode_offs[0] > 8 * wmc,
          f"first mode offset {mode_offs[0]} > {8 * wmc}: 64-bit offset layout "
          "(the vendor's 'advance waveform' test, mxc_epdc_v2_fb.c:7648)",
          f"first mode offset {mode_offs[0]} <= {8 * wmc}; not the layout the vendor kernel saw")

    # awf selects how many extra u64s follow the mode table
    # (mxc_epdc_v2_fb.c:7654-7738)
    check(awf <= 3, f"awf {awf} is a defined advance-waveform flag value",
          f"awf {awf} is outside the vendor driver's 0..3 switch")
    avc = acd = magic = xwi_off = None
    extra = 8 * wmc
    if awf == 1:
        avc = u64(wv, extra)
        if xwia:
            xwi_off = u64(wv, extra + 8)
    elif awf == 2:
        acd = u64(wv, extra)
        magic = u64(wv, extra + 8)
        if xwia:
            xwi_off = u64(wv, extra + 16)
    elif awf == 3:
        avc = u64(wv, extra)
        acd = u64(wv, extra + 8)
        magic = u64(wv, extra + 16)
        if xwia:
            xwi_off = u64(wv, extra + 24)
    elif xwia:
        xwi_off = u64(wv, extra)

    wf_end = min(x for x in (avc, acd, xwi_off, len(wv)) if x is not None)
    print(f"advance-waveform regions (offsets within the {len(wv)}-byte data area):")
    print(f"  waveform proper ends at {wf_end}"
          f"  vcd @ {avc} ({(acd or xwi_off or len(wv)) - avc if avc is not None else 0} bytes)"
          f"  acd @ {acd}  magic 0x{magic:x}  xwi @ {xwi_off} ({len(wv) - xwi_off if xwi_off else 0} bytes)"
          if awf == 3 else f"  wf_end {wf_end} avc {avc} acd {acd} xwi {xwi_off}")
    for name, off in (("avc", avc), ("acd", acd), ("xwi", xwi_off)):
        if off is not None:
            check(8 * wmc < off <= len(wv),
                  f"{name} offset {off} lies inside the data area",
                  f"{name} offset {off} outside the data area (size {len(wv)})")
    if avc is not None and acd is not None and xwi_off is not None:
        check(avc < acd < xwi_off,
              "vcd < acd < xwi ordering holds",
              f"region ordering broken: {avc} {acd} {xwi_off}")

    # every per-mode table holds trt_entries u64 chunk offsets, and every
    # chunk must live inside the waveform proper
    lo = mode_offs[-1] + 8 * trt_entries
    nbad = 0
    for i, mo in enumerate(mode_offs):
        for t in range(trt_entries):
            chunk = u64(wv, mo + 8 * t)
            if not (lo <= chunk < wf_end):
                print(f"  BAD: mode {i} temp {t} chunk offset {chunk} outside [{lo}, {wf_end})")
                nbad += 1
    check(nbad == 0,
          f"all {wmc}x{trt_entries} per-temperature chunk offsets fall inside "
          f"the waveform proper [{lo}, {wf_end})",
          f"{nbad} chunk offsets out of bounds")

    # -- XWI trailer: length byte + string + additive checksum ----------------
    if xwi_off is not None:
        xwi = wv[xwi_off:]
        slen = xwi[0]
        if len(xwi) < slen + 2:
            fail(f"xwi region too short: {len(xwi)} bytes for string of {slen}")
        s = xwi[1:1 + slen]
        cs = xwi[1 + slen]
        calc = (slen + sum(s)) & 0xFF
        print(f"xwi string ({slen} bytes): {s.decode('ascii', 'replace')}")
        check(calc == cs,
              f"xwi checksum 0x{cs:02x} matches additive sum 0x{calc:02x}",
              f"xwi checksum mismatch: stored 0x{cs:02x} computed 0x{calc:02x}")

    print("RESULT: the container is one self-consistent mxcfb_waveform_data_file;")
    print(f"        epdc.fw = all {len(d)} bytes, unmodified.")

    if args.write_fw:
        with open(args.write_fw, "wb") as f:
            f.write(d)
        print(f"wrote {args.write_fw} ({len(d)} bytes)")

    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Simulate the EPDC's waveform-LUT indexing against the two measured field sessions.

Round 3c (docs/plans/round-3c-lut-simulation.md). The panel measured two
broken transfer functions (docs/kernel-boot-experiments.md sections 17 and
18); this tool predicts what each candidate pixel-value-to-LUT-index
convention would have produced from the actual LUT data in the waveform
container, and reports which convention (if any) reproduces BOTH.

Container structure (shared with tools/parse-waveform.py, imported below;
DEVIATIONS 100): 48-byte header + TRT + waveform data area; per-mode table
of u64 offsets at data[8*i], per-temperature u64 chunk offsets at each
mode table.

Chunk structure (established in this round, measured on the blob itself --
see the round 3c DEVIATIONS entries for the derivation):
  - u64 frame count N, then N frames of 512 bytes each
  - each 512-byte frame is 1024 nibbles, low nibble of each byte first
    (nibble order proven by the DU mode's zero diagonal at (0,0)/(15,15))
  - the frame content is periodic mod 256 nibbles: a 256-nibble 16x16
    matrix replicated 4x (sole exception: nibble 255 of the middle two
    copies is zeroed in some frames)
  - matrix index = to4*16 + from4 (axis orientation proven by the DU mode:
    row to=0 drives value 1, row to=15 drives value 2, diagonal corners 0)
  - entry values use the low 2 bits: 0 = hold, 1 = drive to black,
    2 = drive to white (proven by INIT's uniform flash sequence and DU's
    row semantics)

Working-buffer field placement, as mainline programs it (epdc_hw.c:210-221,
decoded via NXP's own epdc_v2_regs.h:245-267 WB_FIELD bit semantics --
USAGE [15:13] 5=CP/6=NP, FROM [12:8], TO [7:4], LEN [3:0]).  The LEN
nibble's encoding is NOT settled by any public authority (see the round 3c
DEVIATIONS entries), so BOTH readings are swept:
  - LEN = length-1 (the tiling-consistent reading: fields exactly pack the
    pixel pair, no gaps):
      P4N: CP at WB[3:0] len 4, NP at WB[7:4] len 4
      P5N: CP at WB[4:0] len 5, NP at WB[9:5] len 5
  - LEN literal (the lit_* conventions: 3-bit fields under P4N's
    0xa003/0xc443, 4-bit under P5N's 0xa004/0xc554, hardware keeping the
    pixel's MSBs -- np = byte>>5 under P4N, byte>>4 under P5N; this is the
    only reading that produces section 18's measured bit-4-ignored pairing
    by construction)

Driver byte conversions the sessions ran (epdc_update.c):
  - section 18 / P4N leg: byte = gray & 0xF0        (:361)
  - section 17 / P5N leg: byte = (gray >> 2) | 0xC0 (:385)

Usage:
    simulate-epdc-lut.py <waveform.bin> [--mode M] [--temp T]
                         [--convention NAME] [--from-byte 0xFF]
                         [--step 1.1] [--all-temps] [--verdict] [--fit]
                         [--predict-wb [--wb-field1 V --wb-field2 V]]

With --verdict (the round 3c deliverable) it sweeps every convention over
modes 0-9 and temp indices 9 and 10 (both sessions ran at 28-32 C; TRT
lower bounds put them in ranges 27-30 / 30-33) and applies the criterion
fixed in advance by the spec: a convention wins only if it reproduces
BOTH section 18's pairing + dark/light sequence AND section 17's
compressed-dark non-monotonic profile, each under some single
(mode, temp) choice.  Exit code 0 always (reporting tool); the verdict is
in the output.

With --fit (the round 3f deliverable) it sweeps the FETCH-PATH model
space against the four section-20 pinned-mode matrices plus section 18's
ramp; see the "Round 3f fetch-path model fit" section below for the model
space and the criterion, both fixed in advance by
docs/plans/round-3f-fetch-model.md.

With --predict-wb (the round 3g deliverable) it prints the
PRE-REGISTERED DU-pinned matrix predictions for the round-3g WB_FIELD
legs, one per plausible WB-entry bit-layout reading; see the "Round 3g
WB_FIELD leg predictions" section below.  --wb-field1/--wb-field2 add
a custom leg (e.g. the POR values once the field session reads them).

With --fit-fields (the round 3h deliverable) it fits the WB_FIELD
SEMANTICS against the section-21 probes, with the register values as
KNOWN inputs; see the "Round 3h WB_FIELD semantics fit" section below
for the family enumeration and the criterion, both fixed in advance by
docs/plans/round-3h-field-encoding.md.
"""

import argparse
import importlib.util
import os
import sys

# Reuse the round-100 parser's primitives instead of forking them.
_PW_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        "parse-waveform.py")
_spec = importlib.util.spec_from_file_location("parse_waveform", _PW_PATH)
_pw = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_pw)
u64 = _pw.u64
HDR_SIZE = _pw.HDR_SIZE

FRAME_BYTES = 512
FRAME_NIBBLES = 1024

# Measured section 18 table (kernel-boot-experiments.md section 18), one
# luminance per working-buffer high nibble 0x0..0xF, /255:
MEAS_S18 = [67.6, 73.8, 152.3, 152.5, 158.9, 158.6, 79.7, 85.8,
            136.0, 136.0, 89.5, 89.2, 175.0, 173.7, 83.9, 81.4]
# Section 17 is qualitative (no per-bar table in the doc): compressed,
# dark, non-monotonic, oscillating ~90-135/255, "white" fills at mid-gray.


class Container:
    def __init__(self, path):
        with open(path, "rb") as f:
            d = f.read()
        trc = d[38]
        self.mc = d[37]
        self.nmodes = self.mc + 1
        self.ntemps = trc + 1
        wv_data_offs = HDR_SIZE + self.ntemps + 1
        self.wv = d[wv_data_offs:]
        self.mode_offs = [u64(self.wv, 8 * i) for i in range(self.nmodes)]

    def frames(self, mode, temp):
        """List of 512-byte frames for (mode, temp)."""
        off = u64(self.wv, self.mode_offs[mode] + 8 * temp)
        n = u64(self.wv, off)
        return [self.wv[off + 8 + FRAME_BYTES * f:
                        off + 8 + FRAME_BYTES * (f + 1)] for f in range(n)]


def nibble(frame, idx):
    """Nibble idx (0..1023) of a frame, low nibble of each byte first."""
    b = frame[idx >> 1]
    return (b & 0xF) if (idx & 1) == 0 else (b >> 4)


# --------------------------------------------------------------------------
# Indexing conventions.
#
# Each convention maps (fmt, to_byte, from_byte) -> nibble address 0..1023
# into the 512-byte frame.  fmt is "P4N" or "P5N" and selects the
# WB_FIELD-programmed extraction of the driver's 8-bit buffer byte:
#   P4N: np = byte >> 4 (4 bits)   P5N: np = byte >> 3 (5 bits)
# The 16x16 matrix lives at addresses 0..255 (replicated); a convention
# reaches entry (to4, from4) of the true matrix iff its address mod 256
# equals to4*16 + from4.
# --------------------------------------------------------------------------

def _fields(fmt, to_byte, from_byte):
    if fmt == "P4N":
        return (to_byte >> 4) & 0xF, (from_byte >> 4) & 0xF, 4
    return (to_byte >> 3) & 0x1F, (from_byte >> 3) & 0x1F, 5


def _rev(v, width):
    r = 0
    for i in range(width):
        if v & (1 << i):
            r |= 1 << (width - 1 - i)
    return r


def _wb(fmt, np, cp):
    """Assemble the 16-bit WB entry as mainline's WB_FIELD writes place it."""
    if fmt == "P4N":
        return ((np & 0xF) << 4) | (cp & 0xF)       # NP [7:4], CP [3:0]
    return ((np & 0x1F) << 5) | (cp & 0x1F)         # NP [9:5], CP [4:0]


def conv_np16_cp(fmt, tb, fb):
    np, cp, _ = _fields(fmt, tb, fb)
    return (((np & 0xF) << 4) | (cp & 0xF)) & 1023


def conv_cp16_np(fmt, tb, fb):
    np, cp, _ = _fields(fmt, tb, fb)
    return (((cp & 0xF) << 4) | (np & 0xF)) & 1023


def conv_np32_cp(fmt, tb, fb):
    np, cp, _ = _fields(fmt, tb, fb)
    return ((np << 5) | cp) & 1023


def conv_cp32_np(fmt, tb, fb):
    np, cp, _ = _fields(fmt, tb, fb)
    return ((cp << 5) | np) & 1023


def conv_fixedslot_np32(fmt, tb, fb):
    # Hardware ignores WB_FIELD for LUT addressing and always reads
    # NP=WB[4:0], CP=WB[9:5] (the P5N slots); addr = np<<5 | cp.
    np, cp, _ = _fields(fmt, tb, fb)
    wb = _wb(fmt, np, cp)
    np_r, cp_r = wb & 0x1F, (wb >> 5) & 0x1F
    return ((np_r << 5) | cp_r) & 1023


def conv_fixedslot_cp32(fmt, tb, fb):
    np, cp, _ = _fields(fmt, tb, fb)
    wb = _wb(fmt, np, cp)
    np_r, cp_r = wb & 0x1F, (wb >> 5) & 0x1F
    return ((cp_r << 5) | np_r) & 1023


def conv_always5_np32(fmt, tb, fb):
    # Hardware always extracts bits 7:3 of the buffer byte (P5N-style)
    # regardless of EPDC_FORMAT.
    return (((tb >> 3) << 5) | (fb >> 3)) & 1023


def conv_always5_cp32(fmt, tb, fb):
    return (((fb >> 3) << 5) | (tb >> 3)) & 1023


def conv_np16_cp_rev(fmt, tb, fb):
    np, cp, w = _fields(fmt, tb, fb)
    return ((_rev(np, w) & 0xF) << 4 | (cp & 0xF)) & 1023


def conv_rev_np32_cp(fmt, tb, fb):
    np, cp, w = _fields(fmt, tb, fb)
    return ((_rev(np, w) << 5) | cp) & 1023


def conv_stride2(fmt, tb, fb):
    np, cp, _ = _fields(fmt, tb, fb)
    return ((((np & 0xF) << 4) | (cp & 0xF)) << 1) & 1023


def conv_stride2_odd(fmt, tb, fb):
    np, cp, _ = _fields(fmt, tb, fb)
    return (((((np & 0xF) << 4) | (cp & 0xF)) << 1) | 1) & 1023


def conv_np_half_16(fmt, tb, fb):
    # NP loses its LSB before 16x16 indexing (bit 4 of the byte ignored).
    np, cp, _ = _fields(fmt, tb, fb)
    return (((np >> 1) & 0xF) << 4 | (cp & 0xF)) & 1023


def conv_scale31_np32(fmt, tb, fb):
    # P4N value scaled 15->31 (BUF_PIXEL_SCALE-style) then 5-bit indexing.
    np, cp, w = _fields(fmt, tb, fb)
    if w == 4:
        np = (np * 31 + 7) // 15
        cp = (cp * 31 + 7) // 15
    return ((np << 5) | cp) & 1023


def conv_scale31_cp32(fmt, tb, fb):
    np, cp, w = _fields(fmt, tb, fb)
    if w == 4:
        np = (np * 31 + 7) // 15
        cp = (cp * 31 + 7) // 15
    return ((cp << 5) | np) & 1023


# --------------------------------------------------------------------------
# The literal-LEN family (round 3c completion). The WB_FIELD LEN nibble read
# LITERALLY instead of as length-1: P4N's 0xa003/0xc443 (epdc_hw.c:218-220)
# then configure THREE-bit CP/NP fields and P5N's 0xa004/0xc554 (:213-215)
# FOUR-bit ones.  The hardware keeps the pixel's MSBs, so under P4N the
# effective next-pixel value is the top 3 bits of the 4-bit pixel
# (np3 = nibble >> 1 = byte >> 5): 16 grays collapse into 8 adjacent pairs
# -- precisely section 18's measured "bit 4 of the byte is ignored".  Under
# P5N the effective value is the top 4 of the 5-bit pixel (byte >> 4), which
# with the driver's (gray >> 2) | 0xC0 conversion pins the index to rows
# 0xC-0xF -- a compressed 4-level output, section 17's shape.  The variants
# differ in how the narrow value is mapped onto the 16-row matrix.
# --------------------------------------------------------------------------

def _lit_fields(fmt, tb, fb):
    """LEN taken literally: 3-bit fields under P4N, 4-bit under P5N,
    keeping the pixel's most significant bits."""
    if fmt == "P4N":
        return (tb >> 5) & 0x7, (fb >> 5) & 0x7, 3
    return (tb >> 4) & 0xF, (fb >> 4) & 0xF, 4


def conv_lit_x2(fmt, tb, fb):
    # 3-bit value walks even rows/cols 0,2,..,14 of the 16x16 matrix.
    np, cp, w = _lit_fields(fmt, tb, fb)
    if w == 3:
        np, cp = np * 2, cp * 2
    return (((np & 0xF) << 4) | (cp & 0xF)) & 1023


def conv_lit_x2p1(fmt, tb, fb):
    # 3-bit value walks odd rows/cols 1,3,..,15.
    np, cp, w = _lit_fields(fmt, tb, fb)
    if w == 3:
        np, cp = np * 2 + 1, cp * 2 + 1
    return (((np & 0xF) << 4) | (cp & 0xF)) & 1023


def conv_lit_8row(fmt, tb, fb):
    # 3-bit value reads rows/cols 0..7 directly (an 8-row read).
    np, cp, _ = _lit_fields(fmt, tb, fb)
    return (((np & 0xF) << 4) | (cp & 0xF)) & 1023


def conv_lit_x2_cp4(fmt, tb, fb):
    # rows via the literal-LEN x2 walk, but the from-state column keeps
    # its full 4 bits (WB written before the narrow fields applied).
    np, _, w = _lit_fields(fmt, tb, fb)
    if w == 3:
        np *= 2
    fb4 = 0xF if fb == 0xFF else (fb >> 4) & 0xF
    return (((np & 0xF) << 4) | fb4) & 1023


# Adding a convention is a one-liner here.
CONVENTIONS = [
    ("np16_cp        (matrix-correct: to4*16+from4)", conv_np16_cp),
    ("cp16_np        (transposed 16x16)", conv_cp16_np),
    ("np32_cp        (5-bit row stride, np high)", conv_np32_cp),
    ("cp32_np        (5-bit row stride, cp high)", conv_cp32_np),
    ("fixedslot_np32 (LUT reads WB[4:0]/WB[9:5] regardless of WB_FIELD)", conv_fixedslot_np32),
    ("fixedslot_cp32 (ditto, cp high)", conv_fixedslot_cp32),
    ("always5_np32   (byte>>3 extraction regardless of EPDC_FORMAT)", conv_always5_np32),
    ("always5_cp32   (ditto, cp high)", conv_always5_cp32),
    ("np16_cp_rev    (bit-reversed np, 16x16)", conv_np16_cp_rev),
    ("rev_np32_cp    (bit-reversed np, stride 32)", conv_rev_np32_cp),
    ("stride2        (16x16 address doubled)", conv_stride2),
    ("stride2_odd    (16x16 address doubled + 1)", conv_stride2_odd),
    ("np_half_16     (np>>1, 16x16)", conv_np_half_16),
    ("scale31_np32   (4-bit scaled x31/15, stride 32)", conv_scale31_np32),
    ("scale31_cp32   (ditto, cp high)", conv_scale31_cp32),
    ("lit_x2         (literal LEN: 3-bit np/cp x2, even rows)", conv_lit_x2),
    ("lit_x2p1       (literal LEN: 3-bit np/cp x2+1, odd rows)", conv_lit_x2p1),
    ("lit_8row       (literal LEN: 3-bit np/cp, rows 0..7)", conv_lit_8row),
    ("lit_x2_cp4     (literal LEN rows x2, 4-bit from column)", conv_lit_x2_cp4),
]


# --------------------------------------------------------------------------
# Crude EPD physics: saturating integrator over the drive sequence.
# 0=hold, 1=towards black, 2=towards white; state clamped to [0, 15].
# The model is nonlinear-blind, so predictions are ANCHOR-NORMALISED per
# (mode, temp): the 16 correctly-addressed cells (to, from=15) are by
# construction designed to land on gray 0..15; interpolating through those
# anchors maps integrator space onto designed-gray space.
# --------------------------------------------------------------------------

def integrate(frames, addr, start, step):
    s = start
    for fr in frames:
        v = nibble(fr, addr) & 3
        if v == 1:
            s -= step
        elif v == 2:
            s += step
        s = max(0.0, min(15.0, s))
    return s


class Predictor:
    def __init__(self, frames, start=15.0, step=1.1):
        self.frames = frames
        self.start = start
        self.step = step
        # anchors: integrator finals for the designed (to, from=15) cells
        anch = [integrate(frames, (to << 4) | 15, 15.0, step)
                for to in range(16)]
        # monotone envelope for interpolation (the integrator may misorder
        # neighbours; sort value/target pairs by value)
        self.pairs = sorted(zip(anch, range(16)))

    def raw(self, addr):
        return integrate(self.frames, addr, self.start, self.step)

    def gray(self, addr):
        """Predicted designed-gray 0..15 via anchor interpolation."""
        v = self.raw(addr)
        pairs = self.pairs
        if v <= pairs[0][0]:
            return float(pairs[0][1])
        if v >= pairs[-1][0]:
            return float(pairs[-1][1])
        for (v0, g0), (v1, g1) in zip(pairs, pairs[1:]):
            if v0 <= v <= v1:
                if v1 == v0:
                    return (g0 + g1) / 2.0
                return g0 + (g1 - g0) * (v - v0) / (v1 - v0)
        return float(pairs[-1][1])


# --------------------------------------------------------------------------
# Session definitions and verdict checks (criterion fixed in advance by the
# round 3c spec).
# --------------------------------------------------------------------------

def s18_bytes():
    """P4N leg: 16 bars, fb gray n*0x11, wb byte = gray & 0xF0."""
    return [(n * 0x11) & 0xF0 for n in range(16)]


def s17_bytes():
    """P5N leg: 16-step ramp, wb byte = (gray >> 2) | 0xC0."""
    return [(((n * 0x11) >> 2) | 0xC0) & 0xFF for n in range(16)]


DARK_LIGHT_S18 = "dlldldld"      # measured pair sequence, section 18
PAIR_EPS = 0.45                  # measured pairs equal within 0.3/17 gray
DL_THRESHOLD = 6.6               # gray units: measured darks <=89.5/17=5.3,
                                 # lights >=136/17=8.0; midpoint ~6.6


def check_s18(pred16):
    """(pairing_ok, sequence_ok, pair_values)"""
    pairs = []
    pairing = True
    for k in range(8):
        a, b = pred16[2 * k], pred16[2 * k + 1]
        if abs(a - b) > PAIR_EPS:
            pairing = False
        pairs.append((a + b) / 2.0)
    seq = "".join("d" if p < DL_THRESHOLD else "l" for p in pairs)
    distinct = (max(pairs) - min(pairs)) > 1.5
    return pairing, (seq == DARK_LIGHT_S18) and distinct, pairs, seq


def check_s17(pred16):
    """(compressed_dark_ok, nonmono_ok). Measured: oscillating ~90-135/255
    (gray ~5.3-7.9), never near white, white input lands mid-gray."""
    mono = all(b >= a - 1e-9 for a, b in zip(pred16, pred16[1:]))
    nonmono = not mono
    never_white = max(pred16) <= 11.0
    never_black = min(pred16) >= 1.0
    white_at_mid = 3.5 <= pred16[15] <= 10.5
    return (never_white and never_black and white_at_mid), nonmono


def run_session(cont, mode, temp, conv_fn, fmt, tbytes, from_byte, step):
    frames = cont.frames(mode, temp)
    pred = Predictor(frames, start=15.0, step=step)
    if from_byte == "self":
        # the raster drawn over its own previous (scrambled) rendering:
        # WB already holds each bar's own np value
        return [pred.gray(conv_fn(fmt, tb, tb)) for tb in tbytes]
    return [pred.gray(conv_fn(fmt, tb, from_byte)) for tb in tbytes]


def _fbs(fb):
    return fb if fb == "self" else "0x%02X" % fb


def verdict(cont, temps, step, verbose=False):
    # INIT FIXNP=0xFF, white redrawn via the P4N conversion, or the raster
    # over its own previous rendering ("self")
    s18_from = [0xFF, 0xF0, "self"]
    s17_from = [0xFF, 0xC0, "self"]  # white / black via P5N conversion / self
    results = []
    for name, fn in CONVENTIONS:
        best18 = best17 = None
        near18 = []
        for mode in range(cont.nmodes):
            for temp in temps:
                for fb in s18_from:
                    p = run_session(cont, mode, temp, fn, "P4N",
                                    s18_bytes(), fb, step)
                    pairing, seqok, pairs, seq = check_s18(p)
                    if pairing and seqok and best18 is None:
                        best18 = (mode, temp, fb, pairs)
                    elif pairing and not seqok:
                        near18.append((mode, temp, fb, seq))
                for fb in s17_from:
                    p = run_session(cont, mode, temp, fn, "P5N",
                                    s17_bytes(), fb, step)
                    cdark, nonmono = check_s17(p)
                    if cdark and nonmono and best17 is None:
                        best17 = (mode, temp, fb, p)
        results.append((name, best18, best17, near18))

    print("=" * 76)
    print("VERDICT SWEEP  (temps %s, step %.2f)" %
          (list(temps), step))
    print("criterion (fixed in advance, round-3c spec): a convention wins only")
    print("if it reproduces BOTH s18 pairing+[%s] AND s17 compressed-dark" %
          DARK_LIGHT_S18)
    print("non-monotonic, each under some single (mode, temp) choice")
    print("=" * 76)
    winners = []
    for name, b18, b17, n18 in results:
        s18s = ("PASS m%d t%d from=%s" % (b18[0], b18[1], _fbs(b18[2]))) \
            if b18 else "fail"
        s17s = ("PASS m%d t%d from=%s" % (b17[0], b17[1], _fbs(b17[2]))) \
            if b17 else "fail"
        both = b18 and b17
        if both:
            winners.append((name, b18, b17))
        print("%-64s  s18: %-22s s17: %-22s%s" %
              (name, s18s, s17s, "  <== BOTH" if both else ""))
        if verbose and n18:
            for (m, t, fb, seq) in n18[:4]:
                print("      near-miss s18 (pairing ok, seq %s wanted %s) "
                      "m%d t%d from=%s" % (seq, DARK_LIGHT_S18, m, t, _fbs(fb)))
    print("-" * 76)
    if not winners:
        print("VERDICT: NO CONVENTION reproduces both sessions. Per the spec")
        print("this is the finding; do not pick a least-bad fit.")
    elif len(winners) == 1:
        name, b18, b17 = winners[0]
        print("VERDICT: unambiguous winner: %s" % name.split()[0])
        print("  s18 leg: mode %d temp %d from-byte %s, pair grays:" %
              (b18[0], b18[1], _fbs(b18[2])))
        print("    %s" % [round(x, 1) for x in b18[3]])
        print("  s17 leg: mode %d temp %d from-byte %s, ramp grays:" %
              (b17[0], b17[1], _fbs(b17[2])))
        print("    %s" % [round(x, 1) for x in b17[3]])
    else:
        print("VERDICT: AMBIGUOUS - %d conventions pass both sessions:" %
              len(winners))
        for name, _, _ in winners:
            print("  %s" % name)
        print("Per the spec, ambiguity means no driver patch this round.")
    return winners


# ==========================================================================
# Round 3f fetch-path model fit (docs/plans/round-3f-fetch-model.md).
#
# The evidence to fit: the four section-20 pinned-mode (from, to) matrices
# (modes 1/2/3/8, buf_fmt=4, panel 27-29 C -> TRT indices 9-10) plus
# section 18's P4N ramp (pairing + [d,l,l,d,l,d,l,d]; that session ran
# AUTO, which section 20 leg 1 proved ~= pinned mode 2).  All matrices are
# transcribed verbatim from docs/kernel-boot-experiments.md section 20
# ("#" = dark at the printed mid-range threshold, rows = designed to
# nibble 0-15 top to bottom, cols = designed from nibble 0-15).
#
# Model space, data-driven (each axis cites its motivation):
#
#   base delta      A constant the hardware adds to (or subtracts from)
#                   EPDC_WVADDR before all table/data reads.  The round-3f
#                   WVADDR trace (DEVIATIONS, round 3f entries) proved the
#                   shipped vendor device hands WVADDR a 512-sector-aligned
#                   RAM address + 63 -- byte-exact file layout -- and
#                   renders correctly, so 0 is the expected winner; 8 and
#                   63 are swept as cheap falsifiers.
#   table walk      How (mode, temp) resolves to a chunk offset: two-level
#                   with u64 or u32 entries at either level (the file is
#                   u64/u64; the hardware assuming u32 is section 20's
#                   open question), mode/temp swapped two-level, and flat
#                   single-level (mode*ntemps+temp or temp*nmodes+mode)
#                   in both widths.
#   count skip      Whether frame 0 starts at chunk+8 (the file's u64
#                   frame-count header, item 107), chunk+0 (hardware does
#                   not know about the header) or chunk+16 (hardware skips
#                   a header the file does not carry).  The frame COUNT is
#                   always read from the file's u64 (clamped to 1..67): no
#                   other source for it exists in either driver.
#   frame stride    512 (item 107), 1024, 256, 528.  A 512+16 "vcd
#                   interleave" variant is included as 528 for
#                   completeness, but the vcd tail is NOT per-frame data:
#                   it is 16 bytes per (mode, temp) chunk -- vendor size
#                   check wfm_mode_count*(trc+1)*16 == vcd region size,
#                   mxc_epdc_v2_adwbf.c:164-169, struct epd_vc_data
#                   mxc_epdc_v2_fb.c:1737-1747, and 10*14*16 = 2240 is
#                   exactly the measured vcd region (item 100).
#   in-frame map    addr = major*rowstride + minor, rowstride 16 or 32
#                   (the LUT RAM's 5-bit geometry), order (np,cp) or
#                   (cp,np), each 4-bit designed value placed in its slot
#                   as v, v<<1 or (v<<1)|1 (4-bit-in-5-bit placement), and
#                   the address counted in nibbles or in BYTES (a byte-
#                   unit address overshoots the frame and produces exactly
#                   the to-proportional frame-boundary crossings the DU
#                   diagonal demands).
#   pairing layer   np_eff in {np, np & ~1, np >> 1} composed on the to
#                   axis BEFORE placement -- the section-18 2x2 pairing
#                   lives in working-buffer construction (WB_FIELD LEN,
#                   item 108), mode-independent, so it is a separate
#                   factor from the fetch (spec: fit it as such).
#
# Addresses that leave the chunk read the container LINEARLY (chunks are
# packed with zero gaps -- verified on the blob: every chunk's
# 8 + 512*N extent exactly reaches the next chunk offset), so mis-stride
# families naturally bleed into neighbouring chunks; reads outside the
# data area count as hold.  Nibble values are masked & 3; the undefined
# value 3 counts as hold (the temp-9/10 data area only uses 0/1/2,
# item 107, but mis-addressed reads can land anywhere).
#
# Prediction model per (fit-model, mode): the field procedure was INIT
# (flash to white, WB := 0xFF), 16 horizontal from-bands, then 16
# vertical to-bars, all under one pinned mode.  Pass 1 integrates each
# band update (np=from, cp=0xF, optical start 15.0); pass 2 integrates
# the bar update (np=to, cp=from, optical start = pass 1's result).
# A cell predicts dark iff the final integrator state < 7.5 (mid-scale;
# the integrator is the round-3c one -- crude, acknowledged, and unable
# to manufacture spatial structure).  Section 18 is one update after
# INIT: cells (np=n, cp=0xF) from 15.0, checked with the round-3c
# pairing/sequence tests on raw integrator values.
#
# Criterion FIXED IN ADVANCE (round-3f spec): a model wins only if ONE
# shared parameter set (only the mode number varies) reproduces >= 95%
# of cells (>= 244/256) in EACH of the four section-20 matrices AND
# section 18's pairing + dark/light sequence.  For honesty the all-light
# / all-dark baselines are printed with the result: measured mode 8 is
# only 14 cells from all-light (242/256), so a 244 bar sits just 2 cells
# above the trivial predictor there.
# ==========================================================================

MEAS_S20 = {
    2: ["...............#",
        "...............#",
        "...............#",
        "...............#",
        "................",
        "................",
        "................",
        "................",
        "#..#............",
        "#..#............",
        "#.#............#",
        "#.#...........##",
        "............#..#",
        "............#.##",
        "#..............#",
        "#..............#"],
    8: ["....#...........",
        "....#...........",
        "#.....#......#..",
        "#.....#......#..",
        "............##..",
        "............##..",
        "................",
        "................",
        "................",
        "................",
        "................",
        "................",
        "............#...",
        "............#...",
        "................",
        "................"],
    1: ["###############.",
        "###############.",
        "##########......",
        "#######.........",
        "######..........",
        "#########.......",
        "###########.....",
        "###########.....",
        "############....",
        "############....",
        "############....",
        "#############...",
        "##############..",
        "###############.",
        "################",
        "################"],
    3: ["#......##.....##",
        "#......##.....##",
        "#.....#........#",
        "#.....#........#",
        ".......#.#..#..#",
        ".......#.#..#..#",
        "....#...........",
        "#...#...........",
        "#..##...........",
        "#..##...........",
        ".........#.....#",
        ".........#.....#",
        "....#..........#",
        "....#..........#",
        "#..............#",
        "#..............#"],
}

FIT_MODES = (1, 2, 3, 8)          # the four pinned-mode matrices
FIT_S18_MODE = 2                  # section 18 ran AUTO ~= mode 2 (s20 leg 1)
FIT_CELL_BAR = 244                # >= 95% of 256, fixed in advance
FIT_DARK_THRESHOLD = 7.5          # integrator mid-scale
FIT_MAX_FRAMES = 67               # largest real chunk (INIT, item 107)
FIT_NEARMISS_DU = 215             # full-eval band; a winner needs >= 244


def _meas_bits(mode):
    """Measured matrix as 16 ints, bit f set = (to=row, from=f) is dark."""
    rows = []
    for line in MEAS_S20[mode]:
        v = 0
        for f, ch in enumerate(line):
            if ch == '#':
                v |= 1 << f
        rows.append(v)
    return rows


# ---- chunk resolution layer ----------------------------------------------

def _rd(buf, off, width):
    if off < 0 or off + width > len(buf):
        return None
    return int.from_bytes(buf[off:off + width], "little")


def _mk_tables(nmodes, ntemps):
    """(name, fn(buf, mode, temp) -> chunk offset or None) variants."""
    def two_level(mw, tw):
        def fn(buf, m, t):
            mo = _rd(buf, mw * m, mw)
            if mo is None:
                return None
            return _rd(buf, mo + tw * t, tw)
        return fn

    def two_level_swapped(mw, tw):
        def fn(buf, m, t):
            to = _rd(buf, mw * t, mw)
            if to is None:
                return None
            return _rd(buf, to + tw * m, tw)
        return fn

    def flat(w, temp_major):
        def fn(buf, m, t):
            idx = (t * nmodes + m) if temp_major else (m * ntemps + t)
            return _rd(buf, w * idx, w)
        return fn

    return [
        ("m8t8", two_level(8, 8)),      # the file's own semantics
        ("m4t8", two_level(4, 8)),
        ("m8t4", two_level(8, 4)),
        ("m4t4", two_level(4, 4)),
        ("t8m8", two_level_swapped(8, 8)),
        ("flat8", flat(8, False)),
        ("flat4", flat(4, False)),
        ("flat8s", flat(8, True)),
        ("flat4s", flat(4, True)),
    ]


# ---- in-frame address maps -----------------------------------------------

_PAIRINGS = [("np", lambda v: v),
             ("np&~1", lambda v: v & ~1),
             ("np>>1", lambda v: v >> 1)]
_PLACES = [("x1", lambda v: v),
           ("x2", lambda v: v << 1),
           ("x2p1", lambda v: (v << 1) | 1)]


def _mk_amaps():
    """Deduplicated in-frame maps: name -> tuple of 256 nibble addresses,
    indexed to*16 + from.

    Two families:
      1. Placement family (round 3c heritage): np/cp placed in their slots
         directly, x2 or x2+1 (4-bit-in-5-bit placement), pairing layer on
         np, rowstride 16/32, either axis major, nibble or byte units.
      2. WB-entry misalignment family (round 3f, motivated by the WVADDR
         trace): the internal-WB path is the ONE layer the working vendor
         configuration never exercises (vendor runs WB_EXTERNAL16 and
         never writes WB_FIELD1/2, item 104), and NXP's header leaves the
         WB_FIELD LEN encoding ambiguous (item 108).  If the entry WRITER
         places np/cp at one bit position and the LUT-address READER
         extracts at another, the extracted values become bit MIXTURES of
         to and from -- to-from coupling of exactly the kind the DU
         diagonal demands, and 2x2 to-pairing emerges wherever the reader
         drops np's LSB.  Model: entry e = (pairing(np) << wshift) | cp
         for wshift 4/5, reader np_r = (e >> fnp) & (2^lnp - 1),
         cp_r = (e >> fcp) & (2^lcp - 1), addr = (np_r*rowstride + cp_r)
         * unit.
    """
    seen = {}
    order = []
    for pname, pfn in _PAIRINGS:
        for npname, npfn in _PLACES:
            for cpname, cpfn in _PLACES:
                for rowstride in (16, 32):
                    for major_np in (True, False):
                        for unit in (1, 2):
                            addrs = []
                            for to in range(16):
                                np_v = npfn(pfn(to))
                                for fr in range(16):
                                    cp_v = cpfn(fr)
                                    maj, mnr = ((np_v, cp_v) if major_np
                                                else (cp_v, np_v))
                                    addrs.append(
                                        (maj * rowstride + mnr) * unit)
                            key = tuple(addrs)
                            if key in seen:
                                continue
                            name = "%s.np%s.cp%s.rs%d.%s.%s" % (
                                "npmaj" if major_np else "cpmaj",
                                npname, cpname, rowstride, pname,
                                "nib" if unit == 1 else "byte")
                            seen[key] = name
                            order.append((name, key))
    # WB-entry misalignment family
    for pname, pfn in _PAIRINGS:
        for wshift in (4, 5):
            for fnp in (3, 4, 5, 8):
                for lnp in (3, 4, 5):
                    for fcp in (0, 1):
                        for lcp in (3, 4, 5):
                            for rowstride in (16, 32):
                                for unit in (1, 2):
                                    npmask = (1 << lnp) - 1
                                    cpmask = (1 << lcp) - 1
                                    addrs = []
                                    for to in range(16):
                                        for fr in range(16):
                                            e = (pfn(to) << wshift) | fr
                                            np_r = (e >> fnp) & npmask
                                            cp_r = (e >> fcp) & cpmask
                                            addrs.append(
                                                (np_r * rowstride + cp_r)
                                                * unit)
                                    key = tuple(addrs)
                                    if key in seen:
                                        continue
                                    name = ("wb.w%d.f%d/%d.c%d/%d.rs%d."
                                            "%s.%s" %
                                            (wshift, fnp, lnp, fcp, lcp,
                                             rowstride, pname,
                                             "nib" if unit == 1
                                             else "byte"))
                                    seen[key] = name
                                    order.append((name, key))
    return order


# ---- the integrator over linear container memory -------------------------
#
# The integration is memoized per (mode-region, address, start state): the
# drive-value sequence at an address is a pure function of the container
# bytes, and different in-frame maps hit the same addresses constantly.
# _RegionInteg caches both the sequences and the integration results;
# semantics are identical to a direct per-cell walk.

class _RegionInteg:
    def __init__(self, buf, off, nfr, skip, stride_b, step):
        self.buf = buf
        self.base_nib = (off + skip) * 2
        self.stride_nib = stride_b * 2
        self.nfr = nfr
        self.step = step
        self._seq = {}
        self._res = {}

    def seq(self, addr):
        s = self._seq.get(addr)
        if s is None:
            buf = self.buf
            lim = len(buf) * 2
            vals = []
            p = self.base_nib + addr
            for _ in range(self.nfr):
                if 0 <= p < lim:
                    b = buf[p >> 1]
                    v = ((b & 0xF) if (p & 1) == 0 else (b >> 4)) & 3
                    vals.append(v if v < 3 else 0)
                else:
                    vals.append(0)
                p += self.stride_nib
            s = tuple(vals)
            self._seq[addr] = s
        return s

    def run(self, addr, start):
        key = (addr, start)
        r = self._res.get(key)
        if r is None:
            s = start
            step = self.step
            for v in self.seq(addr):
                if v == 1:
                    s -= step
                    if s < 0.0:
                        s = 0.0
                elif v == 2:
                    s += step
                    if s > 15.0:
                        s = 15.0
            r = s
            self._res[key] = r
        return r


def _eval_mode_matrix(region, amap):
    """Predicted dark-bit rows for one (model, mode)."""
    s1 = [region.run(amap[k * 16 + 15], 15.0) for k in range(16)]
    rows = []
    for to in range(16):
        v = 0
        for fr in range(16):
            s = region.run(amap[to * 16 + fr], s1[fr])
            if s < FIT_DARK_THRESHOLD:
                v |= 1 << fr
        rows.append(v)
    return rows


def _score(pred_rows, meas_rows):
    match = 0
    for p, m in zip(pred_rows, meas_rows):
        match += 16 - bin(p ^ m).count("1")
    return match


def _eval_s18(region, amap):
    """(pairing_ok, seq_ok, seq) on raw integrator values, mode 2 cells
    (np=n, cp=0xF) from INIT white."""
    sv = [region.run(amap[n * 16 + 15], 15.0) for n in range(16)]
    pairs = []
    pairing = True
    for k in range(8):
        a, b = sv[2 * k], sv[2 * k + 1]
        if abs(a - b) > PAIR_EPS:
            pairing = False
        pairs.append((a + b) / 2.0)
    seq = "".join("d" if p < FIT_DARK_THRESHOLD else "l" for p in pairs)
    distinct = (max(pairs) - min(pairs)) > 1.5
    return pairing, (seq == DARK_LIGHT_S18) and distinct, seq


def _grid_str(rows):
    return ["".join("#" if r & (1 << f) else "." for f in range(16))
            for r in rows]


def _print_diff(mode, pred_rows):
    meas = _meas_bits(mode)
    print("      mode %d       measured          predicted         diff"
          % mode)
    for to in range(16):
        m, p = meas[to], pred_rows[to]
        d = "".join("X" if (m ^ p) & (1 << f) else "." for f in range(16))
        print("      to=%2d       %s  %s  %s" %
              (to, _grid_str([m])[0], _grid_str([p])[0], d))


def fit(cont, step, verbose=False):
    wv = cont.wv
    nmodes, ntemps = cont.nmodes, cont.ntemps
    meas = {m: _meas_bits(m) for m in FIT_MODES}
    baselines = {m: (sum(16 - bin(r).count("1") for r in meas[m]),
                     sum(bin(r).count("1") for r in meas[m]))
                 for m in FIT_MODES}

    tables = _mk_tables(nmodes, ntemps)
    amaps = _mk_amaps()

    # chunk-layer candidates, deduplicated by resolved (offset, count) set
    chunk_layers = {}   # key -> (label, buf, {mode: (off, nfr)})
    for delta in (0, 8, 63):
        buf = wv[delta:] if delta else wv
        for tname, tfn in tables:
            for temp in (9, 10):
                res = {}
                ok = True
                for m in set(FIT_MODES) | {FIT_S18_MODE}:
                    off = tfn(buf, m, temp)
                    if off is None or off + 8 > len(buf):
                        ok = False
                        break
                    n = _rd(buf, off, 8)
                    res[m] = (off, max(1, min(FIT_MAX_FRAMES, n)))
                if not ok:
                    continue
                key = (delta,) + tuple(sorted(res.items()))
                label = "d%d.%s.t%d" % (delta, tname, temp)
                if key not in chunk_layers:
                    chunk_layers[key] = (label, buf, res)

    n_models = len(chunk_layers) * 3 * 4 * len(amaps)
    print("=" * 76)
    print("ROUND 3f FETCH-MODEL FIT  (criterion fixed in advance: >= %d/256"
          % FIT_CELL_BAR)
    print("cells in EACH of modes %s AND s18 pairing+[%s], one shared"
          % (list(FIT_MODES), DARK_LIGHT_S18))
    print("parameter set, only the mode number varying)")
    print("chunk layers %d (dedup of %d), in-frame maps %d (dedup of 1944),"
          % (len(chunk_layers), len(tables) * 3 * 2, len(amaps)))
    print("skip x stride 12 -> %d models, integrator step %.2f" %
          (n_models, step))
    for m in FIT_MODES:
        light, dark = baselines[m]
        print("  mode %d baselines: all-light %d/256, all-dark %d/256" %
              (m, light, dark))
    print("=" * 76)

    results = []      # (min4, sum4, label..., scores, s18)
    winners = []
    best_du = -1
    ref_result = None
    n_done = 0
    for (label, buf, res) in chunk_layers.values():
        for skip in (8, 0, 16):
            for stride in (512, 1024, 256, 528):
                regions = {m: _RegionInteg(buf, res[m][0], res[m][1],
                                           skip, stride, step)
                           for m in set(FIT_MODES) | {FIT_S18_MODE}}
                for aname, amap in amaps:
                    n_done += 1
                    du_rows = _eval_mode_matrix(regions[1], amap)
                    du_score = _score(du_rows, meas[1])
                    if du_score > best_du:
                        best_du = du_score
                    is_ref = (label == "d0.m8t8.t9" and skip == 8 and
                              stride == 512 and
                              aname == "npmaj.npx1.cpx1.rs16.np.nib")
                    if du_score < FIT_NEARMISS_DU and not is_ref:
                        continue
                    scores = {1: du_score}
                    preds = {1: du_rows}
                    for m in (2, 3, 8):
                        preds[m] = _eval_mode_matrix(regions[m], amap)
                        scores[m] = _score(preds[m], meas[m])
                    pairing, seqok, seq = _eval_s18(regions[FIT_S18_MODE],
                                                    amap)
                    entry = (min(scores.values()), sum(scores.values()),
                             label, skip, stride, aname, scores,
                             pairing, seqok, seq, preds)
                    results.append(entry)
                    if is_ref:
                        ref_result = entry
                    if (all(scores[m] >= FIT_CELL_BAR for m in FIT_MODES)
                            and pairing and seqok):
                        winners.append(entry)

    print("models evaluated: %d, full-evaluated: %d, best DU score: %d/256"
          % (n_done, len(results), best_du))

    if ref_result:
        _, _, label, skip, stride, aname, scores, pairing, seqok, seq, _ \
            = ref_result
        print("\nreference (file semantics, item 107): %s skip=%d "
              "stride=%d %s" % (label, skip, stride, aname))
        print("  scores %s  s18 pairing=%s seq=%s (want %s)" %
              ({m: scores[m] for m in FIT_MODES}, pairing, seq,
               DARK_LIGHT_S18))

    results.sort(key=lambda e: (-e[0], -e[1]))
    print("\ntop near-misses (ranked by worst-of-four, then sum):")
    print("%-18s %-4s %-6s %-34s %-4s %-4s %-4s %-4s %s" %
          ("chunk-layer", "skip", "stride", "in-frame map",
           "m1", "m2", "m3", "m8", "s18"))
    for e in results[:15]:
        _, _, label, skip, stride, aname, scores, pairing, seqok, seq, _ = e
        print("%-18s %-4d %-6d %-34s %-4d %-4d %-4d %-4d %s%s/%s" %
              (label, skip, stride, aname, scores[1], scores[2],
               scores[3], scores[8],
               "P" if pairing else "f", "P" if seqok else "f", seq))
    if verbose and results:
        for e in results[:3]:
            _, _, label, skip, stride, aname, scores, _, _, _, preds = e
            print("\n  cell diffs for %s skip=%d stride=%d %s:" %
                  (label, skip, stride, aname))
            for m in FIT_MODES:
                _print_diff(m, preds[m])

    print("-" * 76)
    if not winners:
        print("FIT VERDICT: NO MODEL passes the criterion. Per the spec this")
        print("is the finding; the discriminating field measurement is the")
        print("next step (see DEVIATIONS, round 3f) -- do not pick a")
        print("least-bad fit.")
    elif len(winners) == 1:
        _, _, label, skip, stride, aname, scores, _, _, seq, preds \
            = winners[0]
        print("FIT VERDICT: unambiguous winner:")
        print("  %s skip=%d stride=%d %s" % (label, skip, stride, aname))
        print("  scores %s, s18 seq %s" %
              ({m: scores[m] for m in FIT_MODES}, seq))
        for m in FIT_MODES:
            _print_diff(m, preds[m])
    else:
        print("FIT VERDICT: AMBIGUOUS - %d models pass:" % len(winners))
        for e in winners[:20]:
            _, _, label, skip, stride, aname, scores, _, _, _, _ = e
            print("  %s skip=%d stride=%d %s %s" %
                  (label, skip, stride, aname,
                   {m: scores[m] for m in FIT_MODES}))
        print("Per the spec, ambiguity means no driver patch this round.")
    return winners


# ==========================================================================
# Round 3g WB_FIELD leg predictions (docs/plans/round-3g-wb-field.md).
#
# The 0004 instrument lets the field session write chosen values into
# EPDC_WB_FIELD1 (CP) and EPDC_WB_FIELD2 (NP).  This mode PRE-REGISTERS
# the predicted DU-pinned (from, to) matrix, computed from the container
# bytes, for every plausible reading of the WB-entry bit layout under
# each leg's register values -- so the field photos are judged against
# predictions printed before the session, not post-hoc fits.
#
# Register decode (vendor epdc_v2_regs.h:245-267, the only authority):
# USAGE [15:13] (5 = CP, 6 = NP; anything else = field not used),
# FROM [12:8], TO [7:4], LEN [3:0].  The enumeration axes, each forced
# by a real ambiguity and nothing else (DEVIATIONS item 108 and the
# round-3g entries):
#
#   LEN encoding      length-minus-one (m1) vs literal (lit) -- item
#                     108's open question, the round's target.
#   which side the    The 0004 knob changes WB_FIELD1/2 while
#   override reaches  EPDC_FORMAT still says P4N, so the entry WRITER
#                     (the internal-WB update datapath) and the entry
#                     READER (the LUT address generator) may disagree:
#                       coh = both follow the programmed fields
#                             (addr = np_field << TO_np | cp_field
#                             << TO_cp, the TO nibble read as the LUT
#                             address bit position -- the only reading
#                             under which today's P4N values produce
#                             item 107's to4*16+from4 exactly);
#                       rdr = reader follows the programmed fields,
#                             writer stays at the P4N-format default
#                             entry (np at [7:4], cp at [3:0]);
#                       wrt = writer follows the programmed fields,
#                             reader stays at the P4N default extract.
#   width adaptation  A 4-bit designed value meeting a field of another
#                     width: lsb (bit 0 to bit 0; widening keeps the
#                     value, truncation keeps LOW bits) vs msb (top bit
#                     to top bit; widening doubles, truncation keeps
#                     HIGH bits -- item 108's byte>>5 behaviour).
#
# The USAGE gate is applied as decoded: a field whose USAGE is not its
# expected CP/NP code contributes nothing to the address (the 0x0000
# POR-zero contingency leg decodes as USAGE=0 NOT_USED on both fields,
# so every reading predicts a constant address there).
#
# Prediction model per reading: the fit()'s two-pass integrator over
# the real DU chunk bytes (mode 1; bands from INIT white, then bars),
# dark iff final state < FIT_DARK_THRESHOLD.  Addresses are used
# as-is into the 1024-nibble frame (mask & 1023); the mod-256 matrix
# periodicity (item 107) is only assumed by the secondary
# measured-leg-1 remap tables, never by the container-byte grids.
# ==========================================================================

WB_LEGS = [
    ("leg1 control (today's P4N values)", 0xa003, 0xc443),
    ("leg2 P5N values over 4-bit data", 0xa004, 0xc554),
    ("leg3 zero contingency (if PORs read 0)", 0x0000, 0x0000),
]


def _wbf_decode(val, minus1):
    usage = (val >> 13) & 0x7
    frm = (val >> 8) & 0x1F
    to = (val >> 4) & 0xF
    ln = val & 0xF
    return usage, frm, to, (ln + 1) if minus1 else ln


def _wbf_place(v, width, msb):
    """A 4-bit designed value into a width-bit field."""
    if width >= 4:
        return (v << (width - 4)) if msb else v
    return (v >> (4 - width)) if msb else (v & ((1 << width) - 1))


def _wb_amap(f1, f2, minus1, family, msb):
    """256-entry address map (index to*16+from) for one reading."""
    u1, from1, to1, w1 = _wbf_decode(f1, minus1)   # F1 = CP field
    u2, from2, to2, w2 = _wbf_decode(f2, minus1)   # F2 = NP field
    cp_used, np_used = (u1 == 5), (u2 == 6)
    m1, m2 = (1 << w1) - 1, (1 << w2) - 1
    amap = []
    for to in range(16):
        for fr in range(16):
            if family == "rdr":
                e = (to << 4) | fr               # P4N-format default entry
                np_c = ((e >> from2) & m2) << to2 if np_used else 0
                cp_c = ((e >> from1) & m1) << to1 if cp_used else 0
            elif family == "coh":
                np_c = (_wbf_place(to, w2, msb) & m2) << to2 \
                    if np_used else 0
                cp_c = (_wbf_place(fr, w1, msb) & m1) << to1 \
                    if cp_used else 0
            else:                                # "wrt"
                e = 0
                if np_used:
                    e |= (_wbf_place(to, w2, msb) & m2) << from2
                if cp_used:
                    e |= (_wbf_place(fr, w1, msb) & m1) << from1
                np_c = ((e >> 4) & 0xF) << 4
                cp_c = e & 0xF
            amap.append((np_c | cp_c) & 1023)
    return tuple(amap)


def _wb_readings(f1, f2):
    """Deduplicated (names, amap) groups over the enumeration axes."""
    groups = {}
    order = []
    for minus1 in (True, False):
        len_tag = "m1" if minus1 else "lit"
        for family in ("coh", "rdr", "wrt"):
            aligns = ((False, "lsb"), (True, "msb")) \
                if family != "rdr" else ((False, ""),)
            for msb, atag in aligns:
                name = ".".join(t for t in (len_tag, family, atag) if t)
                amap = _wb_amap(f1, f2, minus1, family, msb)
                if amap in groups:
                    groups[amap].append(name)
                else:
                    groups[amap] = [name]
                    order.append(amap)
    return [(groups[a], a) for a in order]


def _wb_factorize(amap):
    """(rowmap, colmap) with amap % 256 == rowmap[to]*16 + colmap[from],
    or None.  Relies on the mod-256 matrix periodicity (item 107)."""
    rowmap, colmap = [], None
    for to in range(16):
        rows = {(amap[to * 16 + fr] % 256) >> 4 for fr in range(16)}
        cols = [(amap[to * 16 + fr] % 256) & 0xF for fr in range(16)]
        if len(rows) != 1:
            return None
        rowmap.append(rows.pop())
        if colmap is None:
            colmap = cols
        elif cols != colmap:
            return None
    return rowmap, colmap


def _wb_predict_grid(frames, amap, step):
    """Two-pass (bands from INIT white, then bars) dark-bit rows."""
    s1 = [integrate(frames, amap[fr * 16 + 15], 15.0, step)
          for fr in range(16)]
    rows = []
    for to in range(16):
        v = 0
        for fr in range(16):
            s = integrate(frames, amap[to * 16 + fr], s1[fr], step)
            if s < FIT_DARK_THRESHOLD:
                v |= 1 << fr
        rows.append(v)
    return rows


def predict_wb(cont, temp, step, extra=None):
    legs = list(WB_LEGS)
    if extra is not None:
        legs.append(("custom (POR values from the field dmesg)",
                     extra[0], extra[1]))
    frames = cont.frames(1, temp)
    meas1 = MEAS_S20[1]
    print("=" * 76)
    print("ROUND 3g PRE-REGISTERED WB_FIELD LEG PREDICTIONS")
    print("DU chunk (mode 1) temp index %d, integrator step %.2f, dark iff"
          % (temp, step))
    print("final state < %.1f; grids: rows = designed to 0-15, cols ="
          % FIT_DARK_THRESHOLD)
    print("designed from 0-15, '#' = predicted dark. Session recipe per")
    print("DEVIATIONS 120: buf_fmt=4 force_wv_mode=1, INIT, bands, bars.")
    print("=" * 76)
    for label, f1, f2 in legs:
        print("\nLEG: %s  WB_FIELD1=0x%04x WB_FIELD2=0x%04x"
              % (label, f1, f2))
        for minus1, tag in ((True, "LEN=length-1"), (False, "LEN=literal")):
            u1, fr1, to1, w1 = _wbf_decode(f1, minus1)
            u2, fr2, to2, w2 = _wbf_decode(f2, minus1)
            print("  %s decode: F1 USAGE=%d%s FROM=%d TO=%d width=%d | "
                  "F2 USAGE=%d%s FROM=%d TO=%d width=%d"
                  % (tag, u1, "(CP)" if u1 == 5 else "(not CP: unused)",
                     fr1, to1, w1,
                     u2, "(NP)" if u2 == 6 else "(not NP: unused)",
                     fr2, to2, w2))
        for names, amap in _wb_readings(f1, f2):
            fact = _wb_factorize(amap)
            print("\n  reading %s" % " = ".join(names))
            if fact:
                rowmap, colmap = fact
                print("    matrix relabel (mod-256 periodicity): "
                      "to -> %s" % rowmap)
                print("                                         "
                      "from -> %s" % colmap)
            else:
                print("    no (row, col) factorisation; see the grid")
            grid = _wb_predict_grid(frames, amap, step)
            lines = _grid_str(grid)
            if fact:
                remap = [
                    "".join(meas1[rowmap[to]][colmap[fr]]
                            for fr in range(16))
                    for to in range(16)]
                print("    predicted from container | measured-leg-1 remap")
                for to in range(16):
                    print("      to=%2d  %s | %s"
                          % (to, lines[to], remap[to]))
            else:
                print("    predicted from container")
                for to in range(16):
                    print("      to=%2d  %s" % (to, lines[to]))
    print("\n" + "-" * 76)
    print("DISCRIMINATION SUMMARY (leg 2 vs leg 1, per model family):")
    for family in ("coh", "rdr", "wrt"):
        line = []
        for minus1, tag in ((True, "m1"), (False, "lit")):
            a1 = _wb_amap(0xa003, 0xc443, minus1, family, False)
            a2 = _wb_amap(0xa004, 0xc554, minus1, family, False)
            f2m = _wb_factorize(a2)
            desc = "leg2%s" % ("=leg1" if a2 == a1 else
                               (" rows->%s" % f2m[0] if f2m
                                else " unfactored"))
            line.append("%s: %s" % (tag, desc))
        print("  %s   %s" % (family, "; ".join(line)))
    print("The two LEN readings are distinguished wherever the m1 and lit")
    print("columns differ for the family the hardware implements; every")
    print("family also predicts leg2 != leg1 under at least one reading,")
    print("so an unchanged leg 2 is itself a verdict (rdr + length-1).")
    return 0


# ==========================================================================
# Round 3h WB_FIELD semantics fit (docs/plans/round-3h-field-encoding.md).
#
# Section 21 turned the WB_FIELD encoding into a triangulation problem
# with the register values as KNOWN inputs: four DU-pinned probes under
# known FIELD1/FIELD2 (two structured, two all-hold) plus the section-20
# c443 DU matrix, and the alive/dead law "engine drives iff FROM ==
# LEN+1, dead when LEN >= FROM" (c444 4/4 and c464 4/6/4 both dead, TO
# irrelevant to the death).  This mode enumerates candidate semantics
# FAMILIES and scores each against the measured grids, computed from the
# real DU chunk bytes at each session's own TRT index (STRICT: the
# section-20 catalogue is index 9, the section-21 legs are index 10,
# never mixed).
#
# The enumeration axes, each cited to what motivates it:
#
#   span rule  How FROM/LEN define the field's bit span in the 16-bit WB
#              entry.  NXP's header gives the field positions
#              (epdc_v2_regs.h:245-267: USAGE [15:13] 5=CP 6=NP, FROM
#              [12:8], TO [7:4], LEN [3:0]) but not their semantics.
#       dnA    [FROM-1 : FROM-1-LEN], width LEN+1, spanning DOWNWARD
#              from below FROM.  Motivation: FROM==LEN+1 makes the span
#              end exactly at bit 0, and LEN>=FROM underflows (bottom
#              < 0): the measured alive/dead law falls out
#              STRUCTURALLY.  The round-3h spec's lead family.
#       dnB    [FROM : FROM-LEN], width LEN+1 (the spec's second
#              downward variant).  Law check: c444's FROM=4/LEN=4 spans
#              [4:0], a VALID field: dnB predicts c444 alive, the
#              measurement says dead.  Enumerated, fails (d).
#       dnC    [FROM-1 : FROM-LEN], width LEN.  Motivation: the only
#              rule under which FIELD3's POR LEN=0 is a zero-width
#              disabled field and the vendor's LEN=1 a one-bit PTS
#              enable (mxc_epdc_v2_fb.c:2429-2441).  Law check: c444
#              spans [3:0], valid: predicts alive, measured dead.
#              Enumerated, fails (d).
#       endA   [FROM-1 : LEN], LEN as END position, width FROM-LEN.
#              Motivation: the round-3g outcome named LEN-as-end
#              readings as survivors of the law (width <= 0 exactly
#              when LEN >= FROM: structural death).
#       endA2  [FROM : LEN+1], the end-exclusive variant, width
#              FROM-LEN.  Same structural-law property.
#       upA    [FROM+LEN : FROM], the item-108 length-minus-one UPWARD
#              reading (DEVIATIONS 108's tiling argument; the reading
#              every pre-3g model assumed).  Law check: c444 spans
#              [8:4], valid: predicts alive (it was the
#              "literal-corrected" P4N guess), measured DEAD.  The
#              reference the law already falsified; enumerated for the
#              record.
#
#   writer     Where the UPD byte (gray & 0xF0 under buf_fmt=4,
#              epdc_update.c:361) lands in the 16-bit WB entry, item
#              108's open placement question, part of the fit:
#       cohmsb/cohlsbB/cohlsbG  the writer follows the NP field span
#              (coherent engine), with the item-124 width adaptations:
#              msb = byte top-aligned into the span, lsbB = byte
#              low-bits, lsbG = the 4-bit gray low-aligned.
#       byte70  entry = byte at [7:0] (the P4N-format default entry of
#              item 124's "rdr" family: writer fixed, reader follows
#              the registers).
#       byte158 entry = byte at [15:8] (the other byte lane of a
#              16-bit entry fed an 8-bit pixel).
#       ext16   entry = gray at [11:8]: the vendor's own external16
#              WB entry layout, read off the PXP WFE-A fetch masks
#              (pxp_dma_v3.c:2122-2129: D_MASK0 0xf "fetch CP" =
#              entry[3:0], D_MASK1 0xf00 "fetch NP" = entry[11:8]);
#              the ONLY WB entry format proven on working silicon
#              (item 104: the vendor never runs the internal engine).
#
#   TO         TO as the field's LUT-address bit position (addr |=
#              value << TO, item 124's reading, the only one under
#              which the OLD upward decode reproduced to4*16+from4),
#              vs TO as writeback placement only, with the address
#              stride fixed by LUT RAM geometry (<< 4 = 16-wide rows,
#              << 5 = 32-wide rows).  c464 proved TO irrelevant to the
#              DEATH; what it does when alive is exactly this axis.
#
#   cp source  Under every law-compatible span rule FIELD1 (CP,
#              FROM=0) is structurally DEAD in ALL probes (any
#              downward/width rule underflows at FROM=0), so the
#              from-axis can only enter the address via the OLD
#              entry.  Axis: no cp term at all (from-structure rides
#              purely on pass-1 optical state), cp extracted from
#              FIELD1's span when alive (law-breaking rules only,
#              placed << FIELD1.TO), or cp = the OLD entry's NP-span
#              value placed at bit 0 (the internal engine keeping the
#              current state in the NP slot and presenting it as CP,
#              the item-107 layout's cp position).
#
#   combine    The spec's "TO as placement vs TO as second operand"
#              axis.  "or" = each field's value placed independently
#              (addr = np << shift | cp term).  The subtractive
#              forms read the pair as OPERANDS of address arithmetic:
#              "sub"/"subr" = the (cp-np)/(np-cp) difference, masked
#              to the field width, placed at the NP shift; "satsub" =
#              a saturating difference in the row slot with the
#              wrapped difference in the column slot.  Motivation:
#              the section-20 DU diagonal ("dark region necks down
#              ... and widens monotonically": the signature of
#              to-from address arithmetic, docs section 20 item 4),
#              and DU physics itself (to==from = hold = a zero
#              difference).  The subtractive forms require a cp
#              source and are skipped under cp-none.
#
#   FIELD3     Never written by mainline, powers on 0x6880 = USAGE 3
#              (EPDC_WB_FIELD_USAGE_PARTIAL, epdc_v2_regs.h:257, NOT
#              the PTS usage 7 the vendor writes for advanced
#              waveforms), FROM 8, TO 8, LEN 0.  Axis: the live POR
#              field participates in the address (its span per the
#              same rule, placed << its TO=8) or does not.  Note the
#              structural blind spot, printed with the result: a
#              contribution at address bit 8 shifts whole 256-nibble
#              matrix replicas, which the mod-256 frame periodicity
#              (item 107) makes almost invisible: this data cannot
#              convict or acquit FIELD3, and the sweep quantifies
#              that.
#
#   CP/NP overlap and priority (spec item): under every law-compatible
#   rule CP is dead in all four probes, so no measured datapoint ever
#   creates an overlap: the axis collapses to nothing fittable and is
#   recorded as such rather than swept.
#
# Prediction per family and probe: the round-3f two-pass procedure
# (INIT to white, 16 from-bands, 16 to-bars) over the real DU chunk at
# the probe's own temp index, round-3c integrator, dark iff final
# < 7.5.  Engine-dead probes predict no drive at all (bands AND bars
# inactive, the measured "uniform mid-gray, no optical activity").
#
# Criterion FIXED IN ADVANCE (round-3h spec): one shared semantics must
# reproduce (a) the c554 leg at >= 90% of confident cells (231/256; the
# house extraction carries no don't-care mask, so all 256 count)
# INCLUDING its perfect 2x2 to-row pairing and the from-cols-8/12
# verticals as PREDICTED properties, (b) the c443 catalogue's DU
# matrices index-matched at >= 90% each (section 20 leg 3 against the
# index-9 chunk, section 21 leg 1 against index 10), (c) both flat
# probes as all-hold, and (d) the alive/dead law as a structural
# consequence of the span rule, not a special case.  Near-misses are
# reported as per-datapoint cell diffs.
# ==========================================================================

# Section 21 leg 1: c443 control at TRT index 10 (30-31 C), IMG_2579.
MEAS_3H_C443_T10 = [
    "#####...........",
    "####............",
    "###.............",
    "#...###.........",
    "....######......",
    "....######......",
    ".#########......",
    "###########.....",
    "###########.....",
    "############....",
    "#############...",
    "##############..",
    "###############.",
    "###############.",
    "################",
    "################"]

# Section 21 leg 2: c554 at TRT index 10, IMG_2580.  Perfect 128/128
# to-row pairing; from-cols 8 and 12 dark at every to; row-pairs 6-7
# and 14-15 carry the extra structure.
MEAS_3H_C554_T10 = [
    "........#...#...",
    "........#...#...",
    "........#...#...",
    "........#...#...",
    "........#...#...",
    "........#...#...",
    ".###.####...#...",
    ".###.####...#...",
    "........#...#...",
    "........#...#...",
    "........#...#...",
    "........#...#...",
    "........#...#...",
    "........#...#...",
    ".###.####...#...",
    ".###.####...#..."]

FS_PROBES = [
    # (name, field1, field2, temp, measured grid or "flat")
    ("c443@t9",  0xa003, 0xc443, 9,  None),   # grid = MEAS_S20[1]
    ("c443@t10", 0xa003, 0xc443, 10, None),   # grid = MEAS_3H_C443_T10
    ("c554@t10", 0xa004, 0xc554, 10, None),   # grid = MEAS_3H_C554_T10
    ("c444@t10", 0xa004, 0xc444, 10, "flat"),
    ("c464@t10", 0xa004, 0xc464, 10, "flat"),
]

FS_CELL_BAR = 231          # >= 90% of 256, fixed in advance
FS_FIELD3_POR = 0x6880     # USAGE 3 (PARTIAL) / FROM 8 / TO 8 / LEN 0

FS_SPAN_RULES = [
    # (name, top(frm,len), bot(frm,len), law_structural)
    ("dnA",   lambda f, l: f - 1,     lambda f, l: f - 1 - l, True),
    ("dnB",   lambda f, l: f,         lambda f, l: f - l,     False),
    ("dnC",   lambda f, l: f - 1,     lambda f, l: f - l,     False),
    ("endA",  lambda f, l: f - 1,     lambda f, l: l,         True),
    ("endA2", lambda f, l: f,         lambda f, l: l + 1,     True),
    ("upA",   lambda f, l: f + l,     lambda f, l: f,         False),
]

FS_WRITERS = ("cohmsb", "cohlsbB", "cohlsbG", "byte70", "byte158", "ext16")
FS_TOSEMS = ("toreg", "fix16", "fix32")
FS_CPSRCS = ("none", "f1", "np0")
FS_COMBINES = ("or", "sub", "subr", "satsub")


def _fs_span(rule_idx, frm, ln):
    """(top, bot) of the field span, or None if structurally dead."""
    _, topf, botf, _ = FS_SPAN_RULES[rule_idx]
    top, bot = topf(frm, ln), botf(frm, ln)
    if top < bot or bot < 0 or top > 15:
        return None
    return top, bot


def _fs_entry(writer, byte, span):
    """The 16-bit WB entry the writer builds from the 8-bit UPD byte."""
    if writer == "byte70":
        return byte & 0xFF
    if writer == "byte158":
        return (byte << 8) & 0xFFFF
    if writer == "ext16":
        return ((byte >> 4) << 8) & 0xFFFF
    if span is None:
        return 0
    top, bot = span
    w = top - bot + 1
    if writer == "cohmsb":
        v = (byte >> (8 - w)) if w <= 8 else (byte << (w - 8))
    elif writer == "cohlsbB":
        v = byte & ((1 << w) - 1)
    else:                                    # cohlsbG
        v = (byte >> 4) & ((1 << w) - 1)
    return (v << bot) & 0xFFFF


def _fs_extract(entry, span):
    top, bot = span
    return (entry >> bot) & ((1 << (top - bot + 1)) - 1)


def _fs_amap(rule_idx, writer, tosem, cpsrc, comb, pts, f1, f2):
    """Address maps for one (family, register pair), or None if the
    engine is dead (NP field invalid).  Returns (a1[16], a2[256]):
    pass-1 band addresses by from-gray, pass-2 addresses by to*16+from.
    """
    u1, u2 = (f1 >> 13) & 7, (f2 >> 13) & 7
    frm1, ln1 = (f1 >> 8) & 0x1F, f1 & 0xF
    frm2, ln2 = (f2 >> 8) & 0x1F, f2 & 0xF
    to1, to2 = (f1 >> 4) & 0xF, (f2 >> 4) & 0xF
    span2 = _fs_span(rule_idx, frm2, ln2) if u2 == 6 else None
    if span2 is None:
        return None                          # NP dead: engine all-hold
    span1 = _fs_span(rule_idx, frm1, ln1) if u1 == 5 else None
    span3 = _fs_span(rule_idx, (FS_FIELD3_POR >> 8) & 0x1F,
                     FS_FIELD3_POR & 0xF) if pts else None
    to3 = (FS_FIELD3_POR >> 4) & 0xF
    npshift = {"toreg": to2, "fix16": 4, "fix32": 5}[tosem]
    wmask = (1 << (span2[0] - span2[1] + 1)) - 1

    def addr(np_byte, old_byte):
        e = _fs_entry(writer, np_byte, span2)
        npv = _fs_extract(e, span2)
        cpv = None
        if cpsrc != "none":
            eo = _fs_entry(writer, old_byte, span2)
            if cpsrc == "f1":
                cpv = _fs_extract(eo, span1) if span1 is not None else 0
            else:                            # np0: old NP slot as CP
                cpv = _fs_extract(eo, span2)
        if comb == "or":
            a = npv << npshift
            if cpv is not None:
                a |= cpv << (to1 if cpsrc == "f1" else 0)
        elif comb == "sub":
            a = ((cpv - npv) & wmask) << npshift
        elif comb == "subr":
            a = ((npv - cpv) & wmask) << npshift
        else:                                # satsub
            a = (min(max(cpv - npv, 0), 15) << 4) | ((cpv - npv - 1) & 15)
        if span3 is not None:
            a |= _fs_extract(e, span3) << to3
        return a & 1023

    a1 = [addr(v << 4, 0xFF) for v in range(16)]       # bands after INIT
    a2 = [addr(t << 4, fr << 4)
          for t in range(16) for fr in range(16)]      # bars over bands
    return tuple(a1), tuple(a2)


class _FsInteg:
    """Memoized round-3c integrator over one DU chunk's frames."""

    def __init__(self, frames, step):
        self.frames = frames
        self.step = step
        self._res = {}

    def run(self, addr, start):
        key = (addr, start)
        r = self._res.get(key)
        if r is None:
            r = integrate(self.frames, addr, start, self.step)
            self._res[key] = r
        return r


def _fs_predict(integ, amap):
    """Two-pass predicted dark-bit rows (and pass-1 states)."""
    a1, a2 = amap
    s1 = [integ.run(a1[fr], 15.0) for fr in range(16)]
    rows = []
    for to in range(16):
        v = 0
        for fr in range(16):
            if integ.run(a2[to * 16 + fr], s1[fr]) < FIT_DARK_THRESHOLD:
                v |= 1 << fr
        rows.append(v)
    return rows, s1


def _fs_grid_bits(grid):
    rows = []
    for line in grid:
        v = 0
        for f, ch in enumerate(line):
            if ch == '#':
                v |= 1 << f
        rows.append(v)
    return rows


def _fs_pairing(rows):
    return all(rows[2 * k] == rows[2 * k + 1] for k in range(8))


def _fs_verts(rows):
    return all(r & (1 << 8) and r & (1 << 12) for r in rows)


def _fs_diff(meas_rows, pred_rows):
    print("      to    measured          predicted         diff")
    for to in range(16):
        m, p = meas_rows[to], pred_rows[to]
        d = "".join("X" if (m ^ p) & (1 << f) else "." for f in range(16))
        print("      %2d    %s  %s  %s"
              % (to, _grid_str([m])[0], _grid_str([p])[0], d))


def fit_fields(cont, step, verbose=False):
    meas = {
        "c443@t9": _fs_grid_bits(MEAS_S20[1]),
        "c443@t10": _fs_grid_bits(MEAS_3H_C443_T10),
        "c554@t10": _fs_grid_bits(MEAS_3H_C554_T10),
    }
    integs = {t: _FsInteg(cont.frames(1, t), step) for t in (9, 10)}

    print("=" * 76)
    print("ROUND 3h WB_FIELD SEMANTICS FIT  (integrator step %.2f)" % step)
    print("register values are KNOWN inputs (section 21); the semantics")
    print("family is the free variable.  Criterion fixed in advance:")
    print("(a) c554@t10 >= %d/256 AND predicted perfect 2x2 to-pairing"
          % FS_CELL_BAR)
    print("    AND predicted from-cols 8/12 dark at every to")
    print("(b) c443@t9 >= %d/256 AND c443@t10 >= %d/256 (own temp chunks)"
          % (FS_CELL_BAR, FS_CELL_BAR))
    print("(c) c444/c464 predicted all-hold  (d) alive/dead law structural")
    print("=" * 76)
    print("span rules: %s (law-structural: %s)" %
          (", ".join(n for n, _, _, _ in FS_SPAN_RULES),
           ", ".join(n for n, _, _, law in FS_SPAN_RULES if law)))
    print("writers %s x TO %s x cp %s x combine %s x FIELD3 {off,on}" %
          (list(FS_WRITERS), list(FS_TOSEMS), list(FS_CPSRCS),
           list(FS_COMBINES)))

    # The DU chunk's behavior map, printed because every verdict below
    # reduces to it: from-white and from-black finals per matrix address.
    for t in (9, 10):
        fr = cont.frames(1, t)
        print("\nDU chunk t%d behavior (rows=addr>>4, cols=addr&15):  "
              "'.'=hold, B=blackens" % t)
        print("white, W=whitens black, b/w=partial from white/black")
        for r in range(16):
            line = ""
            for c in range(16):
                hi = integrate(fr, r * 16 + c, 15.0, step)
                lo = integrate(fr, r * 16 + c, 0.0, step)
                if hi >= 12 and lo <= 3:
                    line += "."
                elif hi < FIT_DARK_THRESHOLD and lo < FIT_DARK_THRESHOLD:
                    line += "B"
                elif hi >= FIT_DARK_THRESHOLD and lo >= FIT_DARK_THRESHOLD:
                    line += "W"
                elif hi < 12:
                    line += "b"
                else:
                    line += "w"
            print("  %2d %s" % (r, line))

    # enumerate, dedup by full address-map signature
    groups = {}
    order = []
    n_raw = 0
    for ri, (rname, _, _, law) in enumerate(FS_SPAN_RULES):
        for writer in FS_WRITERS:
            for tosem in FS_TOSEMS:
                for cpsrc in FS_CPSRCS:
                    for comb in FS_COMBINES:
                        if comb != "or" and cpsrc == "none":
                            continue     # subtractive forms need a cp
                        for pts in (False, True):
                            n_raw += 1
                            sig = []
                            amaps = {}
                            for pname, f1, f2, temp, flat in FS_PROBES:
                                am = _fs_amap(ri, writer, tosem, cpsrc,
                                              comb, pts, f1, f2)
                                amaps[pname] = am
                                sig.append((pname, am))
                            sig = (law,) + tuple(sig)
                            name = "%s.%s.%s.cp-%s.%s%s" % (
                                rname, writer, tosem, cpsrc, comb,
                                ".pts" if pts else "")
                            if sig in groups:
                                groups[sig][0].append(name)
                            else:
                                groups[sig] = ([name], law, amaps)
                                order.append(sig)

    print("\nfamilies: %d distinct address maps (dedup of %d raw)" %
          (len(order), n_raw))

    results = []
    winners = []
    for sig in order:
        names, law, amaps = groups[sig]
        scores = {}
        preds = {}
        flats = {}
        for pname, f1, f2, temp, flat in FS_PROBES:
            am = amaps[pname]
            if flat == "flat":
                if am is None:
                    flats[pname] = "dead"    # structural all-hold
                else:
                    rows, s1 = _fs_predict(integs[temp], am)
                    quiet = (all(s == 15.0 for s in s1)
                             and all(r == 0 for r in rows))
                    flats[pname] = "quiet" if quiet else "DRIVES"
                continue
            if am is None:
                rows = [0] * 16              # dead: nothing drawn
            else:
                rows, _ = _fs_predict(integs[temp], am)
            preds[pname] = rows
            scores[pname] = _score(rows, meas[pname])
        pair_ok = _fs_pairing(preds["c554@t10"])
        vert_ok = _fs_verts(preds["c554@t10"])
        flat_ok = all(v in ("dead", "quiet") for v in flats.values())
        wins = (law and flat_ok and pair_ok and vert_ok
                and all(scores[p] >= FS_CELL_BAR for p in scores))
        entry = (min(scores.values()), sum(scores.values()), names, law,
                 scores, pair_ok, vert_ok, flats, preds, wins)
        results.append(entry)
        if wins:
            winners.append(entry)

    results.sort(key=lambda e: (-e[0], -e[1]))
    print("\ntop families, ranked by worst score then sum (bar %d, %d"
          % (FS_CELL_BAR, len(results)))
    print("families total; families below the top 40 score strictly worse):")
    print("%-40s %-5s %-5s %-5s %-5s %-5s %-5s %s" %
          ("family (first name of group)", "t9", "t10", "c554", "pair",
           "verts", "flats", "law"))
    for e in results[:40]:
        _, _, names, law, scores, pair_ok, vert_ok, flats, _, wins = e
        print("%-40s %-5d %-5d %-5d %-5s %-5s %-5s %-3s%s" %
              (names[0], scores["c443@t9"], scores["c443@t10"],
               scores["c554@t10"], "ok" if pair_ok else "NO",
               "ok" if vert_ok else "NO",
               "ok" if all(v in ("dead", "quiet")
                           for v in flats.values()) else "NO",
               "ok" if law else "NO",
               "  <== WINNER" if wins else ""))
    print("\nsub-criterion census over all %d families:" % len(results))
    print("  best c443@t9 anywhere: %d/256 (bar %d)" %
          (max(e[4]["c443@t9"] for e in results), FS_CELL_BAR))
    print("  best c443@t10 anywhere: %d/256" %
          max(e[4]["c443@t10"] for e in results))
    print("  best c554@t10 anywhere: %d/256" %
          max(e[4]["c554@t10"] for e in results))
    print("  families with predicted c554 perfect pairing: %d" %
          sum(1 for e in results if e[5]))
    print("  families with predicted from-cols-8/12 verticals: %d" %
          sum(1 for e in results if e[6]))
    print("  families passing the flats: %d, law-structural: %d" %
          (sum(1 for e in results
               if all(v in ("dead", "quiet") for v in e[7].values())),
           sum(1 for e in results if e[3])))
    if verbose:
        for e in results[:3]:
            _, _, names, _, scores, _, _, _, preds, _ = e
            print("\n  cell diffs for %s:" % names[0])
            for pname in ("c443@t9", "c443@t10", "c554@t10"):
                print("    %s (%d/256):" % (pname, scores[pname]))
                _fs_diff(meas[pname], preds[pname])

    print("-" * 76)
    print("FIELD3 blind spot check: 'pts' variants that merged with their")
    print("pts-less twin (identical address maps mod the frame) are the")
    print("mod-256-replication argument made computable; distinct-but-")
    print("equal-scoring pts variants confirm this data cannot decide")
    print("FIELD3 participation.")
    if not winners:
        print("FIT-FIELDS VERDICT: NO family passes the criterion. Per the")
        print("spec this is the finding; the next discriminating legs are")
        print("designed in DEVIATIONS (round 3h) -- do not pick a")
        print("least-bad fit.")
    elif len(winners) == 1:
        _, _, names, _, scores, _, _, _, preds, _ = winners[0]
        print("FIT-FIELDS VERDICT: unambiguous winner: %s" % names[0])
        print("  (aliases: %s)" % ", ".join(names))
        print("  scores %s" % scores)
        for pname in ("c443@t9", "c443@t10", "c554@t10"):
            print("  %s:" % pname)
            _fs_diff(meas[pname], preds[pname])
    else:
        print("FIT-FIELDS VERDICT: AMBIGUOUS - %d families pass:"
              % len(winners))
        for e in winners:
            print("  %s  %s" % (e[2][0], e[4]))
        print("Per the spec, ambiguity means the discriminator is designed")
        print("and the round STOPS.")
    return winners


# ==========================================================================
# Round 3i next-leg predictions (round 3h deliverable 4: no family won,
# so the round ends with the discriminating leg set, pre-registered).
#
# The legs, each one DU-pinned draw under buf_fmt=4 force_wv_mode=1,
# rmmod between legs as field-proven:
#
#   leg 1  BARS ONLY over INIT white, default registers (c443).  No
#          bands pass: every pixel's pre-update state is the KNOWN
#          INIT white, so the 16 bars read out addr(np, cp=white)
#          directly and the two-pass confound (pass-1 optical state
#          vs pass-2 cp participation) that limited every 3h fit is
#          REMOVED.  One photo = 16 bar shades.
#   leg 2  wb_field2=0xc543 (NP 5/4/3, FROM == LEN+2), bands+bars.
#          Alive under all three law-structural span rules but with
#          DIFFERENT windows (dnA [4:1] 4-bit, endA [4:3] 2-bit,
#          endA2 [5:4] 2-bit): the span-rule discriminator.  And it
#          probes the law itself PAST the boundary: every structural
#          rule predicts alive (bottom above bit 0); if c543 is DEAD
#          the law sharpens to "the field must END at bit 0", killing
#          all three rules at once.
#   leg 3  wb_field1=0xa221 (CP 2/2/1, FROM == LEN+1, the first CP
#          value that is ALIVE under the law), wb_field2=0xc443,
#          bands+bars.  Every law-structural rule says FIELD1 FROM=0
#          has been structurally dead in every configuration mainline
#          ever programmed; this is the first probe that gives CP a
#          valid field, and any new from-axis structure in pass 2 is
#          CP participation observed directly.
#   leg 4  wb_field3=0x0000, FIELD1/2 default, bands+bars.  NEEDS A
#          wb_field3 PARAM ADDED TO THE 0004 INSTRUMENT (follow-up:
#          same ternary pattern at a NEW write site: mainline never
#          writes WB_FIELD3, so the override writes it explicitly
#          after the FIELD1/2 writes at epdc_hw.c:210-221; the POR
#          readback already prints it).  Pre-registered prediction
#          shared by EVERY enumerated family: NO change vs the c443
#          control: a FIELD3 address contribution lands at bit 8
#          (its TO), which shifts whole 256-nibble matrix replicas
#          and is invisible under the item-107 frame periodicity.
#          ANY visible change therefore falsifies the whole 3h model
#          space at a stroke and names the POR PARTIAL field
#          (USAGE 3, epdc_v2_regs.h:257) as non-address machinery.
# ==========================================================================

FS_3I_LEGS = [
    ("leg1 bars-only control", 0xa003, 0xc443, False),
    ("leg2 wb_field2=0xc543 span discriminator", 0xa003, 0xc543, True),
    ("leg3 wb_field1=0xa221 CP-alive probe", 0xa221, 0xc443, True),
]


def predict_3i(cont, temp, step):
    integ = _FsInteg(cont.frames(1, temp), step)
    law_rules = [i for i, (_, _, _, law) in enumerate(FS_SPAN_RULES)
                 if law]
    print("=" * 76)
    print("ROUND 3i PRE-REGISTERED LEG PREDICTIONS  (DU chunk temp index"
          " %d," % temp)
    print("step %.2f; re-run with --temp for the session's own TRT index)"
          % step)
    print("Surviving (law-structural) span rules only: %s" %
          ", ".join(FS_SPAN_RULES[i][0] for i in law_rules))
    print("leg 4 (wb_field3=0, needs the 0004 wb_field3 follow-up) is a")
    print("statement, not a table: EVERY family predicts it identical to")
    print("the c443 control (see the header comment).")
    print("=" * 76)
    for label, f1, f2, two_pass in FS_3I_LEGS:
        print("\nLEG: %s  WB_FIELD1=0x%04x WB_FIELD2=0x%04x"
              % (label, f1, f2))
        for i in law_rules:
            rname = FS_SPAN_RULES[i][0]
            s2 = _fs_span(i, (f2 >> 8) & 0x1F, f2 & 0xF)
            s1 = _fs_span(i, (f1 >> 8) & 0x1F, f1 & 0xF)
            print("  %s: NP span %s, CP span %s" %
                  (rname,
                   "[%d:%d]" % s2 if s2 else "DEAD",
                   "[%d:%d]" % s1 if s1 else "DEAD"))
        groups = {}
        order = []
        for ri in law_rules:
            for writer in FS_WRITERS:
                for tosem in FS_TOSEMS:
                    for cpsrc in FS_CPSRCS:
                        for comb in ("or", "satsub"):
                            if comb != "or" and cpsrc == "none":
                                continue
                            am = _fs_amap(ri, writer, tosem, cpsrc,
                                          comb, False, f1, f2)
                            name = "%s.%s.%s.cp-%s.%s" % (
                                FS_SPAN_RULES[ri][0], writer, tosem,
                                cpsrc, comb)
                            if am is None:
                                key = "DEAD"
                                pred = None
                            elif two_pass:
                                rows, _ = _fs_predict(integ, am)
                                key = tuple(rows)
                                pred = rows
                            else:
                                bar = "".join(
                                    "#" if integ.run(am[0][v], 15.0)
                                    < FIT_DARK_THRESHOLD else "."
                                    for v in range(16))
                                key = bar
                                pred = bar
                            if key in groups:
                                groups[key][0].append(name)
                            else:
                                groups[key] = ([name], pred)
                                order.append(key)
        print("  %d distinct predictions from the surviving families:"
              % len(order))
        for key in order:
            names, pred = groups[key]
            shown = names if len(names) <= 3 else names[:3] + [
                "(+%d more)" % (len(names) - 3)]
            if key == "DEAD":
                print("    all-hold (engine dead)  <- %s"
                      % ", ".join(shown))
            elif not two_pass:
                print("    bars %s  <- %s" % (pred, ", ".join(shown)))
            else:
                print("    matrix  <- %s" % ", ".join(shown))
                for to in range(16):
                    print("      to=%2d  %s"
                          % (to, _grid_str([pred[to]])[0]))
    return 0


def main():
    ap = argparse.ArgumentParser(
        description=__doc__.splitlines()[0],
        formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("blob", help="waveform container (out/recon/waveform.bin)")
    ap.add_argument("--mode", type=int, default=2,
                    help="waveform mode index (default 2 = GC16 slot)")
    ap.add_argument("--temp", type=int, default=None,
                    help="temperature range index (default 10 = 30-33C; "
                         "--predict-wb defaults to 9 = 27-30C, the "
                         "field-session range)")
    ap.add_argument("--from-byte", type=lambda s: int(s, 0), default=0xFF,
                    help="working-buffer byte of the pre-update state")
    ap.add_argument("--convention", default=None,
                    help="single convention name (first token of the list)")
    ap.add_argument("--step", type=float, default=1.1,
                    help="integrator step per driven frame (default 1.1)")
    ap.add_argument("--all-temps", action="store_true",
                    help="sweep all 14 temperature ranges, not just 9-10")
    ap.add_argument("--verdict", action="store_true",
                    help="run the full round-3c verdict sweep")
    ap.add_argument("--fit", action="store_true",
                    help="run the round-3f fetch-path model fit")
    ap.add_argument("--fit-fields", action="store_true",
                    help="run the round-3h WB_FIELD semantics fit "
                         "(register values known, semantics free)")
    ap.add_argument("--predict-3i", action="store_true",
                    help="print the round-3i pre-registered next-leg "
                         "predictions (the 3h fit found no winner)")
    ap.add_argument("--predict-wb", action="store_true",
                    help="print the round-3g pre-registered WB_FIELD leg "
                         "predictions (DU-pinned matrices per bit-layout "
                         "reading)")
    ap.add_argument("--wb-field1", type=lambda s: int(s, 0), default=None,
                    help="with --predict-wb: add a custom leg with this "
                         "EPDC_WB_FIELD1 value (e.g. the POR readback)")
    ap.add_argument("--wb-field2", type=lambda s: int(s, 0), default=None,
                    help="with --predict-wb: EPDC_WB_FIELD2 for the "
                         "custom leg")
    ap.add_argument("--verbose", action="store_true",
                    help="print near-misses in the verdict/fit sweeps")
    args = ap.parse_args()

    cont = Container(args.blob)
    temps = range(cont.ntemps) if args.all_temps else (9, 10)

    if args.predict_wb:
        extra = None
        if (args.wb_field1 is None) != (args.wb_field2 is None):
            print("--wb-field1 and --wb-field2 must be given together")
            return 1
        if args.wb_field1 is not None:
            if not (0 <= args.wb_field1 <= 0xFFFF
                    and 0 <= args.wb_field2 <= 0xFFFF):
                print("--wb-field1/--wb-field2 must be 0x0000-0xFFFF")
                return 1
            extra = (args.wb_field1, args.wb_field2)
        return predict_wb(cont,
                          args.temp if args.temp is not None else 9,
                          args.step, extra)

    if args.fit_fields:
        fit_fields(cont, args.step, args.verbose)
        return 0

    if args.predict_3i:
        return predict_3i(cont,
                          args.temp if args.temp is not None else 10,
                          args.step)

    if args.fit:
        fit(cont, args.step, args.verbose)
        return 0

    if args.verdict:
        verdict(cont, temps, args.step, args.verbose)
        return 0

    # single-shot mode: print both sessions' predictions for one
    # (convention, mode, temp, from-byte)
    temp = args.temp if args.temp is not None else 10
    todo = [c for c in CONVENTIONS
            if args.convention is None or
            c[0].split()[0] == args.convention]
    if not todo:
        print("unknown convention %r; available:" % args.convention)
        for name, _ in CONVENTIONS:
            print("  %s" % name.split()[0])
        return 1
    for name, fn in todo:
        p18 = run_session(cont, args.mode, temp, fn, "P4N",
                          s18_bytes(), args.from_byte, args.step)
        p17 = run_session(cont, args.mode, temp, fn, "P5N",
                          s17_bytes(), 0xFF, args.step)
        pairing, seqok, pairs, seq = check_s18(p18)
        cdark, nonmono = check_s17(p17)
        print("%s  (mode %d temp %d from 0x%02X)" %
              (name, args.mode, temp, args.from_byte))
        print("  s18 P4N bars: %s" % [round(x, 1) for x in p18])
        print("    pairing=%s seq=%s (want %s) -> %s" %
              (pairing, seq, DARK_LIGHT_S18,
               "match" if pairing and seqok else "no"))
        print("  s17 P5N ramp: %s" % [round(x, 1) for x in p17])
        print("    compressed-dark=%s nonmono=%s" % (cdark, nonmono))
    return 0


if __name__ == "__main__":
    sys.exit(main())

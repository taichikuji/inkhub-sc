#!/usr/bin/env python3
"""latency-report.py - round 6a-1's post-processor: capture dir -> baseline table.

Input: a directory produced by tools/latency-probe.sh, containing per
scenario NAME in {a, b, c}:

  NAME.trace        dmesg lines carrying "epdc-trace: STAGE t=NS ..."
                    (patch 0010; t is ktime_get_ns, CLOCK_MONOTONIC)
  NAME.input-touch  "stamp SEC.USEC DEV key CODE VALUE" / "... mt VALUE"
  NAME.input-keys   lines from libra2-input stamp, which issued
                    EVIOCSCLOCKID(CLOCK_MONOTONIC) - the SAME clock.

Output (stdout): the DEVIATIONS-ready markdown baseline table. Per
interaction, the deltas the round 6a spec names:

  ev->damage   input event to the driver's damage entry: userspace
               draw + the fbdev deferred-io flush wait (50 ms constant,
               drm_fbdev_ttm.c:216) + commit
  dmg->submit  queue + external-WB build (build cost separately when
               the build-start/end lines are present)
  sub->drive   EPDC_UPD_CTRL write to the LUT-complete IRQ: panel drive
  ev->drive    the number the thumb feels

plus waveform mode, update mode and rect per update, and the count of
updates the interaction caused (full-screen redraw stacks show up
here). Python stdlib only.
"""

import os
import re
import sys

SCENARIOS = [
    ("a", "launcher-nav: five launcher selection moves, >= 3 s apart"),
    ("b", "koreader-tap: five taps on the top menu area (asymmetric target)"),
    ("c", "koreader-page: five forward page turns, menu closed"),
]

# Interaction-starting input events: BTN_TOUCH down, page keys down,
# power key down. MT tracking-id down (!= -1) is the fallback when a
# stream carries no BTN_TOUCH.
START_KEYS = {330, 193, 194, 116}
DEBOUNCE_S = 1.0     # two starts closer than this are one interaction
WINDOW_S = 5.0       # how far past the event the pipeline may answer

WV_NAMES = {0: "INIT", 1: "DU", 2: "GC16", 3: "GL16", 4: "GLR16",
            6: "A2", 7: "DU4", 8: "GCK16", 9: "GLKW16", 257: "AUTO"}

TRACE_RE = re.compile(
    r"epdc-trace: (damage|build-start|build-end|submit|drive-complete)"
    r" t=(\d+)(.*)")
RECT_RE = re.compile(r"rect=(-?\d+),(-?\d+) (\d+)x(\d+)")
WV_RE = re.compile(r"wv=(\d+)")
MODE_RE = re.compile(r"mode=0x([0-9a-fA-F]+)")
STAMP_RE = re.compile(
    r"^stamp (\d+)\.(\d+) \S+ (key (\d+) (-?\d+)|mt (-?\d+))$")


def parse_trace(path):
    """-> list of (t_seconds, stage, extras-dict), time-sorted."""
    out = []
    if not os.path.exists(path):
        return out
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            m = TRACE_RE.search(line)
            if not m:
                continue
            stage, t_ns, rest = m.group(1), int(m.group(2)), m.group(3)
            extras = {}
            rm = RECT_RE.search(rest)
            if rm:
                extras["rect"] = "%sx%s" % (rm.group(3), rm.group(4))
            wm = WV_RE.search(rest)
            if wm:
                extras["wv"] = int(wm.group(1))
            mm = MODE_RE.search(rest)
            if mm:
                extras["mode"] = int(mm.group(1), 16)
            out.append((t_ns / 1e9, stage, extras))
    out.sort(key=lambda r: r[0])
    return out


def parse_starts(paths):
    """-> sorted, debounced interaction-start times (seconds, mono)."""
    starts = []
    for path in paths:
        if not os.path.exists(path):
            continue
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                m = STAMP_RE.match(line.strip())
                if not m:
                    continue
                t = int(m.group(1)) + int(m.group(2)) / 1e6
                if m.group(4) is not None:      # key CODE VALUE
                    if int(m.group(4)) in START_KEYS and \
                            int(m.group(5)) == 1:
                        starts.append(t)
                elif int(m.group(6)) != -1:     # mt VALUE, down
                    starts.append(t)
    starts.sort()
    out = []
    for t in starts:
        if not out or t - out[-1] >= DEBOUNCE_S:
            out.append(t)
    return out


def fmt_ms(a, b):
    if a is None or b is None:
        return "--"
    return "%.1f" % ((b - a) * 1e3)


def analyse(starts, trace):
    """-> list of per-interaction row dicts."""
    rows = []
    for i, ev in enumerate(starts):
        end = ev + WINDOW_S
        if i + 1 < len(starts):
            end = min(end, starts[i + 1])
        window = [r for r in trace if ev < r[0] <= end]
        row = {"ev": ev, "damage": None, "submit": None, "drive": None,
               "b_start": None, "b_end": None, "rect": "--", "wv": "--",
               "mode": "--", "n_upd": 0}
        for t, stage, ex in window:
            if stage == "damage":
                if row["damage"] is None:
                    row["damage"] = t
                    row["rect"] = ex.get("rect", "--")
            elif stage == "build-start" and row["b_start"] is None:
                row["b_start"] = t
            elif stage == "build-end" and row["b_end"] is None:
                row["b_end"] = t
            elif stage == "submit":
                row["n_upd"] += 1
                if row["submit"] is None:
                    row["submit"] = t
                    wv = ex.get("wv")
                    if wv is not None:
                        row["wv"] = WV_NAMES.get(wv, str(wv))
                    mode = ex.get("mode")
                    if mode is not None:
                        row["mode"] = ("FULL" if mode else "PARTIAL")
            elif stage == "drive-complete":
                if row["submit"] is not None and row["drive"] is None:
                    row["drive"] = t
        rows.append(row)
    return rows


def emit(name, blurb, rows):
    print("### Scenario %s (%s)" % (name, blurb))
    print()
    if not rows:
        print("no interactions captured.")
        print()
        return
    print("| # | event t (s) | ev->damage ms | dmg->submit ms | "
          "build ms | sub->drive ms | ev->drive ms | wv | mode | "
          "rect | updates |")
    print("|---|---|---|---|---|---|---|---|---|---|---|")
    for i, r in enumerate(rows, 1):
        print("| %d | %.6f | %s | %s | %s | %s | %s | %s | %s | %s | %d |"
              % (i, r["ev"],
                 fmt_ms(r["ev"], r["damage"]),
                 fmt_ms(r["damage"], r["submit"]),
                 fmt_ms(r["b_start"], r["b_end"]),
                 fmt_ms(r["submit"], r["drive"]),
                 fmt_ms(r["ev"], r["drive"]),
                 r["wv"], r["mode"], r["rect"], r["n_upd"]))
    print()


def main():
    if len(sys.argv) != 2 or not os.path.isdir(sys.argv[1]):
        print("usage: latency-report.py CAPTURE_DIR", file=sys.stderr)
        return 2
    d = sys.argv[1]
    print("## Round 6a-1 baseline table")
    print()
    print("Capture: %s. All timestamps CLOCK_MONOTONIC; ev->damage" % d)
    print("includes the 50 ms fbdev deferred-io flush delay")
    print("(drm_fbdev_ttm.c:216) on every mmap draw.")
    print()
    seen = False
    for name, blurb in SCENARIOS:
        trace = parse_trace(os.path.join(d, name + ".trace"))
        starts = parse_starts(
            [os.path.join(d, name + ".input-touch"),
             os.path.join(d, name + ".input-keys")])
        if not trace and not starts:
            continue
        seen = True
        emit(name, blurb, analyse(starts, trace))
    if not seen:
        print("no scenario captures found in %s." % d)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

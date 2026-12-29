#!/usr/bin/env python3
"""page-turn-report.py - turn a page-turn-probe.sh capture into the stage table.

Round 7d. The probe (tools/page-turn-probe.sh) runs on the device and brings
back a directory; this reads it on the bench and prints the table every round
7d deliverable is argued from. Same shape as the one in DEVIATIONS 231, so a
before and an after sit side by side.

The clocks. Every trace line carries t=<ns> from ktime_get_ns, which is
CLOCK_MONOTONIC. /proc/uptime is ktime_get_boottime, which is the same clock
plus time spent suspended; this device does not suspend during a probe run
(autosuspend is neutered, DEVIATIONS 172), so the two are the same number and
the press marks and the trace can be subtracted from one another. If a run
ever does suspend mid-capture the press-to-damage column goes wildly negative,
which is the check.

Stages, from the 0010 instrument's five lines plus 0013's levels line:

    press  -> damage           KOReader draws, and the ioctl arrives
    damage -> levels           the RGB to Y4 conversion, on the CPU
    levels -> build-start      the queue gap
    build-start -> build-end   the working-buffer build, on the CPU
    submit -> drive-complete   the panel drive
    press  -> drive-complete   press to glass

Usage:
    python3 tools/page-turn-report.py CAPTURE_DIR [CAPTURE_DIR ...]

With more than one directory it prints each table and then a comparison of
the medians, which is what a "before and after" reads off.
"""

import os
import re
import sys

TRACE = re.compile(
    r"epdc-trace:\s+(?P<kind>[a-z-]+)\s+t=(?P<t>\d+)(?P<rest>.*)$"
)
RECT = re.compile(r"rect=(?P<x>-?\d+),(?P<y>-?\d+)\s+(?P<w>\d+)x(?P<h>\d+)")
WV = re.compile(r"\bwv=(?P<wv>\d+)")
MODE = re.compile(r"\bmode=(?P<mode>0x[0-9a-fA-F]+)")
MASK = re.compile(r"\bmask=(?P<mask>0x[0-9a-fA-F]+)")

# The order the driver emits them in, one update.
SEQUENCE = ["damage", "levels", "build-start", "build-end", "submit",
            "drive-complete"]


def read_lines(path):
    if not os.path.exists(path):
        return []
    with open(path, "r", errors="replace") as fh:
        return fh.read().splitlines()


def parse_trace(path):
    """Return a list of dicts, one per epdc-trace line, in file order."""
    events = []
    for line in read_lines(path):
        m = TRACE.search(line)
        if not m:
            continue
        ev = {"kind": m.group("kind"), "t": int(m.group("t")),
              "line": line.strip()}
        rest = m.group("rest")
        r = RECT.search(rest)
        if r:
            ev["rect"] = (int(r.group("x")), int(r.group("y")),
                          int(r.group("w")), int(r.group("h")))
        w = WV.search(rest)
        if w:
            ev["wv"] = int(w.group("wv"))
        mo = MODE.search(rest)
        if mo:
            ev["mode"] = int(mo.group("mode"), 16)
        mk = MASK.search(rest)
        if mk:
            ev["mask"] = int(mk.group("mask"), 16)
        events.append(ev)
    return events


def parse_marks(path):
    """Return (t0, [(direction, n, before_ns, after_ns), ...], legacy).

    The round 7d probe writes "dir n before after", the two uptime reads that
    bracket the injection. The ad-hoc harness that produced the DEVIATIONS 231
    capture wrote "dir n uptime idle" instead, whose second column is the idle
    counter and is therefore always SMALLER. That is the tell, and it is
    checked rather than assumed: reading an idle counter as a press time would
    silently produce a table of nonsense. A legacy capture is still readable,
    with the single mark used for both ends of the bracket.
    """
    t0 = None
    marks = []
    legacy = False
    for line in read_lines(path):
        parts = line.split()
        if not parts:
            continue
        if parts[0] == "T0" and len(parts) >= 2:
            t0 = float(parts[1])
            continue
        if len(parts) >= 4 and parts[0] in ("fwd", "back"):
            before = float(parts[2])
            after = float(parts[3])
            if after < before:
                legacy = True
                after = before
            marks.append((parts[0], int(parts[1]),
                          int(round(before * 1e9)),
                          int(round(after * 1e9))))
    return t0, marks, legacy


def parse_env(path):
    env = {}
    for line in read_lines(path):
        if ":" in line:
            k, _, v = line.partition(":")
            env[k.strip()] = v.strip()
    return env


def parse_time_in_state(path):
    out = {}
    for line in read_lines(path):
        parts = line.split()
        if len(parts) == 2 and parts[0].isdigit() and parts[1].isdigit():
            out[int(parts[0])] = int(parts[1])
    return out


def collect_updates(events, press_ns, limit_ns):
    """Every update whose damage line falls between this press and limit_ns.

    limit_ns is the NEXT press, so a turn is never credited with the next
    turn's work. Stage lines after limit_ns are still read, because the last
    update of a turn can still be driving when the next key goes down; only
    the damage line has to land inside the window.

    Returns a list of dicts keyed by stage name. An update is complete when
    all six stage lines have been seen; a trailing partial one (the capture
    ended mid-drive) is returned too, with the missing keys absent, so it is
    visible rather than dropped.
    """
    updates = []
    current = None
    for ev in events:
        if ev["t"] < press_ns:
            continue
        if ev["kind"] == "damage" and ev["t"] >= limit_ns:
            break
        if ev["kind"] == "damage":
            if current:
                updates.append(current)
            current = {"damage": ev}
            continue
        if current is None:
            continue
        if ev["kind"] in SEQUENCE and ev["kind"] not in current:
            current[ev["kind"]] = ev
        if ev["kind"] == "drive-complete":
            updates.append(current)
            current = None
    if current:
        updates.append(current)
    return updates


def ms(a, b):
    if a is None or b is None:
        return None
    return (b - a) / 1e6


def stage_times(upd, press_ns):
    """The six stage durations for one update, in ms, None where unknown."""
    def t(name):
        ev = upd.get(name)
        return ev["t"] if ev else None

    return {
        "press to damage": ms(press_ns, t("damage")),
        "convert to levels": ms(t("damage"), t("levels")),
        "queue gap": ms(t("levels"), t("build-start")),
        "working buffer build": ms(t("build-start"), t("build-end")),
        "panel drive": ms(t("submit"), t("drive-complete")),
        "press to glass": ms(press_ns, t("drive-complete")),
    }


STAGES = ["press to damage", "convert to levels", "queue gap",
          "working buffer build", "panel drive", "press to glass"]


def median(values):
    vals = sorted(v for v in values if v is not None)
    if not vals:
        return None
    n = len(vals)
    if n % 2:
        return vals[n // 2]
    return (vals[n // 2 - 1] + vals[n // 2]) / 2.0


def fmt(v, width=8):
    if v is None:
        return "-".rjust(width)
    return ("%.1f" % v).rjust(width)


def report(path, out=sys.stdout):
    """Print one capture's table. Returns the per-stage medians."""
    env = parse_env(os.path.join(path, "env"))
    events = parse_trace(os.path.join(path, "trace.log"))
    t0, marks, legacy = parse_marks(os.path.join(path, "marks"))

    print("=" * 78, file=out)
    print("capture: %s" % path, file=out)
    if not env.get("app"):
        # Captures from before reader round 3 have no app line and are all
        # KOReader's, which is worth saying rather than leaving blank.
        print("  %-10s %s" % ("app:", "koreader (a capture from before --app)"),
              file=out)
    # "app" first: from reader round 3 there are two readers on this device
    # and the whole point of the two tables is telling them apart.
    # "cache" is round 38's: which of the three legs this capture is, and a
    # capture from before that round simply has no such line.
    for key in ("app", "label", "cache", "when", "governor", "cur_freq", "book",
                "turns", "version", "uname"):
        if env.get(key):
            print("  %-10s %s" % (key + ":", env[key]), file=out)

    before = parse_time_in_state(os.path.join(path, "cpufreq-before"))
    after = parse_time_in_state(os.path.join(path, "cpufreq-after"))
    if before and after:
        delta = {k: after.get(k, 0) - before.get(k, 0) for k in after}
        total = sum(delta.values())
        if total > 0:
            share = ", ".join(
                "%d MHz %.0f%%" % (k // 1000, 100.0 * v / total)
                for k, v in sorted(delta.items()) if v > 0)
            print("  cpufreq:   %s (over the run)" % share, file=out)

    # Anything before T0 belongs to an earlier session still sitting in the
    # kernel ring buffer: the probe captures dmesg whole rather than clearing
    # it, so a previous run's trace lines arrive with this one's. Dropping
    # them here keeps the ring intact for whoever else wants to read it.
    if t0 is not None:
        t0_ns = int(round(t0 * 1e9))
        events = [e for e in events if e["t"] >= t0_ns]

    if not marks:
        print("  NO MARKS: the capture has no injected turns", file=out)
        return {}
    if not events:
        print("  NO TRACE LINES: was update_trace armed?", file=out)
        return {}

    if legacy:
        print("  LEGACY MARKS: this capture predates the bracketed press "
              "mark, so its press column has no width recorded with it.",
              file=out)
    else:
        brackets = [(a - b) / 1e6 for _, _, b, a in marks]
        print("  press bracket: max %.1f ms, median %.1f ms (the width of the"
              " uptime read around each injection)"
              % (max(brackets), median(brackets)), file=out)
    print(file=out)

    header = ("  turn   wv  mode        rect" +
              "".join(s.rjust(10)[:10].rjust(10) for s in
                      ["press>dmg", "convert", "queue", "build",
                       "drive", "to glass"]))
    print(header, file=out)
    print("  " + "-" * (len(header) - 2), file=out)

    per_stage = {s: [] for s in STAGES}
    for i, (direction, n, b_ns, a_ns) in enumerate(marks):
        press_ns = (b_ns + a_ns) // 2
        # The window closes at the next press, or five seconds on the last
        # turn (the probe waits one full gap after it, so five is inside
        # the capture and outside any plausible single turn).
        if i + 1 < len(marks):
            limit_ns = marks[i + 1][2]
        else:
            limit_ns = press_ns + 5_000_000_000
        updates = collect_updates(events, press_ns, limit_ns)
        if not updates:
            print("  %-4s%-2d  no update followed this press"
                  % (direction, n), file=out)
            continue
        for idx, upd in enumerate(updates[:2]):
            times = stage_times(upd, press_ns)
            submit = upd.get("submit")
            wv = submit.get("wv") if submit else None
            mode = submit.get("mode") if submit else None
            rect = upd.get("build-start", upd.get("damage", {})).get("rect")
            rect_s = ("%dx%d@%d,%d" % (rect[2], rect[3], rect[0], rect[1])
                      if rect else "-")
            name = "%s%d" % (direction, n) if idx == 0 else "  +%d" % idx
            print("  %-6s %-3s %-5s %-12s%s"
                  % (name,
                     wv if wv is not None else "-",
                     ("full" if mode == 1 else "part") if mode is not None
                     else "-",
                     rect_s,
                     "".join(fmt(times[s], 10) for s in
                             ["press to damage", "convert to levels",
                              "queue gap", "working buffer build",
                              "panel drive", "press to glass"])),
                  file=out)
            if idx == 0:
                for s in STAGES:
                    per_stage[s].append(times[s])

    print(file=out)
    print("  stage                    min    median       max   n", file=out)
    print("  " + "-" * 52, file=out)
    medians = {}
    for s in STAGES:
        vals = [v for v in per_stage[s] if v is not None]
        medians[s] = median(vals)
        if not vals:
            print("  %-22s %s" % (s, "no samples"), file=out)
            continue
        print("  %-22s %8.1f  %8.1f  %8.1f  %2d"
              % (s, min(vals), medians[s], max(vals), len(vals)), file=out)
    print(file=out)
    return medians


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    all_medians = []
    for path in argv[1:]:
        if not os.path.isdir(path):
            print("no such capture directory: %s" % path, file=sys.stderr)
            return 1
        all_medians.append((path, report(path)))

    if len(all_medians) > 1:
        print("=" * 78)
        print("medians, ms")
        names = [os.path.basename(p.rstrip("/")) for p, _ in all_medians]
        print("  %-22s%s" % ("stage", "".join(n.rjust(14)[-14:]
                                              for n in names)))
        print("  " + "-" * (22 + 14 * len(names)))
        for s in STAGES:
            row = "".join(fmt(m.get(s), 14) for _, m in all_medians)
            print("  %-22s%s" % (s, row))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

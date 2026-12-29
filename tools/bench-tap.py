#!/usr/bin/env python3
# bench-tap.py - a finger on the bench's glass, from the Air.
#
# Writes a protocol B touch sequence to the device's touch node over ssh:
# a landing, two one pixel moves and a lift, one input frame per write with
# a short pause between, which is what the reader's tap recognition needs.
# A landing and a lift in ONE write, or a lift swallowed by a `head -c`
# reading past its count, is a tap the launcher accepts and the reader
# ignores (7 September 2026, the whole of an evening).
#
# Coordinates are LOGICAL portrait pixels (1264x1680), as the screenshots
# show them. The panel is 1680x1264 and the touch axes 1700x1300, mirrored
# on X and then turned, which is libra2-ui/src/zones.rs's arithmetic and
# fb.rs's Rotation::touch_to_logical, run backwards here.
#
# Usage: tools/bench-tap.py X Y [--rot cw90|cw270] [--hold SECONDS]
#        (cw90 is portrait-right, the bench's usual; --hold makes a long press)
import argparse, struct, subprocess, sys, time

KEY = "~/.ssh/libra2_ed25519"

# The two boards, as inkhub-platform's profiles have them. Kobo: the panel is
# 1680x1264 landscape-native, touch axes 1700x1300, mirrored on X, then turned
# to portrait. reMarkable 1: portrait-native 1404x1872, cyttsp5 axes 768x1024,
# mirrored on both axes, no turn.
DEVICES = {
    "kobo": dict(host="root@192.168.2.2", node="/dev/input/event2", xres=1680, yres=1264, xmax=1700, ymax=1300, mirror_x=True, mirror_y=False, portrait=False),
    "rm1": dict(host="root@10.11.99.1", node="/dev/input/event2", xres=1404, yres=1872, xmax=767, ymax=1023, mirror_x=True, mirror_y=True, portrait=True),
}

def raw(lx, ly, rot, d):
    xres, yres = d["xres"], d["yres"]
    if d["portrait"]:
        fx, fy = lx, ly
    elif rot == "cw90":
        fx, fy = xres - 1 - (xres - 1 - ly), lx  # unmirror after the turn
        fx = ly
    else:
        fx, fy = xres - 1 - ly, yres - 1 - lx
    if d["portrait"]:
        if d["mirror_x"]: fx = xres - 1 - fx
        if d["mirror_y"]: fy = yres - 1 - fy
    return round(fx * d["xmax"] / (xres - 1)), round(fy * d["ymax"] / (yres - 1))

def ev(t, c, v):
    return struct.pack("<IIHHi", 0, 0, t, c, v)

def frames(rx, ry, hold):
    tid = int(time.time()) % 60000
    down = (ev(3, 47, 0) + ev(3, 57, tid) + ev(3, 53, rx) + ev(3, 54, ry)
            + ev(1, 330, 1) + ev(3, 0, rx) + ev(3, 1, ry) + ev(0, 0, 0))
    m1 = ev(3, 53, rx + 1) + ev(3, 0, rx + 1) + ev(0, 0, 0)
    m2 = ev(3, 54, ry + 1) + ev(3, 1, ry + 1) + ev(0, 0, 0)
    up = ev(3, 57, -1) + ev(1, 330, 0) + ev(0, 0, 0)
    return [(down, 0.05), (m1, 0.05), (m2, hold), (up, 0)]

SCRIPT = """while :; do
  n=$(dd bs=6 count=1 2>/dev/null)
  [ -n "$n" ] || break
  p=$(dd bs=8 count=1 2>/dev/null | tr -d '[:space:]')
  dd bs="$n" count=1 of=%s 2>/dev/null
  sleep "$p"
done""" % "%s"

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("x", type=int); ap.add_argument("y", type=int)
    ap.add_argument("--rot", default="cw90", choices=["cw90", "cw270"])
    ap.add_argument("--hold", type=float, default=0.05)
    ap.add_argument("--device", default="kobo", choices=sorted(DEVICES))
    a = ap.parse_args()
    d = DEVICES[a.device]
    rx, ry = raw(a.x, a.y, a.rot, d)
    # Six ASCII digits of length, then eight of pause: busybox od differs
    # between the two boards, dd of fixed widths does not.
    payload = b"".join(("%06d" % len(f)).encode() + ("%8.3f" % pause).encode() + f
                       for f, pause in frames(rx, ry, a.hold))
    script = SCRIPT % d["node"]
    cmd = ["ssh", "-i", KEY, "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null",
           "-o", "LogLevel=ERROR", "-o", "ConnectTimeout=5", d["host"], "sh -c '%s'" % script.replace("'", "'\\''")]
    r = subprocess.run(cmd, input=payload)
    print(f"{a.device}: tap at logical ({a.x},{a.y}) -> raw ({rx},{ry}), hold {a.hold}s, ssh rc {r.returncode}")
    sys.exit(r.returncode)

if __name__ == "__main__":
    main()

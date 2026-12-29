#!/usr/bin/env python3
# remarkable2-tap.py - a finger on the reMarkable 2's glass, from the Air.
#
# tools/bench-tap.py's shape, for this board only. It writes a protocol B
# touch sequence to /dev/input/event2 over ssh: a landing, two one pixel
# moves and a lift, ONE input frame per write with a short pause between,
# which is what the reader's tap recognition needs. A landing and a lift
# in one write is a tap the launcher accepts and the reader ignores
# (7 September 2026, the whole of an evening, recorded in bench-tap.py).
#
# COORDINATES ARE PANEL PIXELS AS A SCREENSHOT SHOWS THEM: x 0..1403,
# y 0..1871. The panel is portrait-native and the touch node reports the
# panel's own size, so nothing is scaled and nothing is turned. One thing
# only is done to the number: the y mirror. inkhub-platform's REMARKABLE2
# profile has mirror_x false and mirror_y TRUE (inkhub-platform/src/lib.rs,
# the REMARKABLE2 InputProfile), so a point meant for panel row y is
# written to the node as 1871 minus y.
#
# The controller is a Parade pt_mt: EV_ABS with ABS_MT_SLOT,
# ABS_MT_TRACKING_ID, ABS_MT_POSITION_X and ABS_MT_POSITION_Y closed by
# SYN_REPORT, and NO BTN_TOUCH (docs/ports/remarkable-2.md, the input node
# inventory of 16 September 2026). A frame that carried BTN_TOUCH would be
# a frame this controller never sends, so none is written here.
#
# Usage:
#   tools/remarkable2-tap.py X Y [--hold SECONDS] [--swipe X2 Y2]
#                                [--key PATH] [--host root@10.11.99.1]
#                                [--dry-run]
#
# --dry-run prints the frames as hex and writes nothing, on the Air, with
# no tablet in the room.
import argparse
import struct
import subprocess
import sys
import time

KEY = "~/.ssh/libra2_ed25519"
HOST = "root@10.11.99.1"
NODE = "/dev/input/event2"

# The panel, and the axes the node reports, which are the same numbers.
XMAX, YMAX = 1403, 1871
MIRROR_X, MIRROR_Y = False, True

EV_SYN, EV_ABS = 0x00, 0x03
SYN_REPORT = 0x00
ABS_MT_SLOT, ABS_MT_POSITION_X = 0x2f, 0x35
ABS_MT_POSITION_Y, ABS_MT_TRACKING_ID = 0x36, 0x39

# The pauses bench-tap.py uses, in seconds: between the landing and the
# first move, between the two moves, and then the hold before the lift.
STEP_PAUSE = 0.05
SWIPE_STEPS = 10


def mirror(x, y):
    """Panel pixels as a screenshot shows them, to the node's own axes."""
    rx = XMAX - x if MIRROR_X else x
    ry = YMAX - y if MIRROR_Y else y
    return rx, ry


def ev(t, c, v):
    """One struct input_event, 32-bit ARM: two 32-bit words of time, then
    type u16, code u16, value i32. Sixteen bytes."""
    return struct.pack("<IIHHi", 0, 0, t, c, v)


def down_frame(rx, ry, tid):
    return (ev(EV_ABS, ABS_MT_SLOT, 0)
            + ev(EV_ABS, ABS_MT_TRACKING_ID, tid)
            + ev(EV_ABS, ABS_MT_POSITION_X, rx)
            + ev(EV_ABS, ABS_MT_POSITION_Y, ry)
            + ev(EV_SYN, SYN_REPORT, 0))


def move_frame(rx, ry):
    return (ev(EV_ABS, ABS_MT_POSITION_X, rx)
            + ev(EV_ABS, ABS_MT_POSITION_Y, ry)
            + ev(EV_SYN, SYN_REPORT, 0))


def up_frame():
    return ev(EV_ABS, ABS_MT_TRACKING_ID, -1) + ev(EV_SYN, SYN_REPORT, 0)


def tracking_id(now=None):
    return int(now if now is not None else time.time()) % 60000


def tap_frames(rx, ry, hold, tid):
    """A landing, two one pixel moves and a lift, each with its pause."""
    return [
        (down_frame(rx, ry, tid), STEP_PAUSE),
        (move_frame(rx + 1, ry), STEP_PAUSE),
        (move_frame(rx + 1, ry + 1), hold),
        (up_frame(), 0.0),
    ]


def swipe_frames(rx, ry, rx2, ry2, hold, tid, steps=SWIPE_STEPS):
    """A landing, ten interpolated moves and a lift. The last move is the
    end point exactly, so a drag arrives where it was aimed."""
    frames = [(down_frame(rx, ry, tid), STEP_PAUSE)]
    for step in range(1, steps + 1):
        x = round(rx + (rx2 - rx) * step / steps)
        y = round(ry + (ry2 - ry) * step / steps)
        pause = hold if step == steps else STEP_PAUSE
        frames.append((move_frame(x, y), pause))
    frames.append((up_frame(), 0.0))
    return frames


# Six ASCII digits of length, then eight of pause: busybox od differs
# between boards, dd of fixed widths does not. bench-tap.py's receiver,
# unchanged.
SCRIPT = """while :; do
  n=$(dd bs=6 count=1 2>/dev/null)
  [ -n "$n" ] || break
  p=$(dd bs=8 count=1 2>/dev/null | tr -d '[:space:]')
  dd bs="$n" count=1 of=%s 2>/dev/null
  sleep "$p"
done"""


def payload(frames):
    return b"".join(("%06d" % len(f)).encode() + ("%8.3f" % pause).encode() + f
                    for f, pause in frames)


def ssh_command(key, host, node):
    script = (SCRIPT % node).replace("'", "'\\''")
    return ["ssh", "-i", key, "-o", "BatchMode=yes",
            "-o", "StrictHostKeyChecking=no",
            "-o", "UserKnownHostsFile=/dev/null", "-o", "LogLevel=ERROR",
            "-o", "ConnectTimeout=20", host, "sh -c '%s'" % script]


def parse_args(argv):
    ap = argparse.ArgumentParser(
        description="Tap the reMarkable 2's glass, in panel pixels.")
    ap.add_argument("x", type=int)
    ap.add_argument("y", type=int)
    ap.add_argument("--hold", type=float, default=STEP_PAUSE,
                    help="seconds to hold before the lift; a long press")
    ap.add_argument("--swipe", nargs=2, type=int, metavar=("X2", "Y2"),
                    help="drag to this point in ten steps")
    ap.add_argument("--key", default=KEY)
    ap.add_argument("--host", default=HOST)
    ap.add_argument("--node", default=NODE)
    ap.add_argument("--dry-run", action="store_true",
                    help="print the frames as hex and write nothing")
    a = ap.parse_args(argv)
    for name, value, limit in (("x", a.x, XMAX), ("y", a.y, YMAX)):
        if not 0 <= value <= limit:
            ap.error("%s is %d, outside the panel's 0..%d" % (name, value, limit))
    if a.swipe:
        for name, value, limit in (("swipe x2", a.swipe[0], XMAX),
                                   ("swipe y2", a.swipe[1], YMAX)):
            if not 0 <= value <= limit:
                ap.error("%s is %d, outside the panel's 0..%d" % (name, value, limit))
    if a.hold < 0:
        ap.error("--hold is %r, which is not a length of time" % a.hold)
    return a


def build(a, tid=None):
    """The frames this invocation would write, and the line that says so."""
    tid = tracking_id() if tid is None else tid
    rx, ry = mirror(a.x, a.y)
    if a.swipe:
        rx2, ry2 = mirror(a.swipe[0], a.swipe[1])
        frames = swipe_frames(rx, ry, rx2, ry2, a.hold, tid)
        what = "swipe (%d,%d) -> (%d,%d) panel, (%d,%d) -> (%d,%d) node" % (
            a.x, a.y, a.swipe[0], a.swipe[1], rx, ry, rx2, ry2)
    else:
        frames = tap_frames(rx, ry, a.hold, tid)
        what = "tap (%d,%d) panel, (%d,%d) node" % (a.x, a.y, rx, ry)
    return frames, "%s, hold %.3fs, id %d" % (what, a.hold, tid)


def main(argv=None):
    a = parse_args(sys.argv[1:] if argv is None else argv)
    frames, what = build(a)
    if a.dry_run:
        print("rm2-tap: %s (dry run, nothing written)" % what)
        for index, (frame, pause) in enumerate(frames):
            print("  frame %d, pause %.3fs: %s" % (index, pause, frame.hex()))
        return 0
    r = subprocess.run(ssh_command(a.key, a.host, a.node), input=payload(frames))
    print("rm2-tap: %s, ssh rc %d" % (what, r.returncode))
    return r.returncode


if __name__ == "__main__":
    sys.exit(main())

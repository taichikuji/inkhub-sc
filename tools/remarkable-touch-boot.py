#!/usr/bin/env python3
"""Read a boot capture of the touch node against the session's own journal.

WHAT THIS ANSWERS. "Initial 2 short taps on My Apps after your install did not
register. The third did." A session is not a witness to that on its own: it
opens the touch node, throws that client away and opens another one, and an
evdev client only ever sees what arrived after its own open. So there are two
records here and neither trusts the other.

  the capture   bin/remarkable-touch-capture, started by the session as its
                very first act, before the splash and before the session has
                opened anything. One line per raw input_event record, stamped
                on CLOCK_MONOTONIC in milliseconds.

  the journal   journalctl -u inkhub -b, which carries the session's own
                stamps on the same clock: every open of the node, the first
                frame that reached the glass, the first raw record the
                session's own Input read, the first event its decoder made,
                and the first press it handed Slint.

What comes out is one row per contact: when the finger landed, where, how long
it stayed, whether the session had the node open at the time, and what the
session did with it.

  tools/remarkable-touch-boot.py CAPTURE JOURNAL
  tools/remarkable-touch-boot.py --from root@10.11.99.1

THE --from FORM IS READ ONLY. It runs `cat` on the capture and `journalctl` on
the tablet and writes nothing there. It never touches the Parade controller's
sysfs directory, where reading a verb-named attribute performs it.
"""
import argparse
import pathlib
import subprocess
import sys

# The evdev constants this file needs, by their kernel numbers, because a
# capture is numbers and nothing else.
EV_SYN, EV_KEY, EV_ABS = 0x00, 0x01, 0x03
SYN_REPORT, SYN_DROPPED = 0, 3
BTN_TOUCH = 0x14a
ABS_MT_SLOT = 0x2f
ABS_MT_POSITION_X = 0x35
ABS_MT_POSITION_Y = 0x36
ABS_MT_TRACKING_ID = 0x39

# The one open the session makes and never reads from.
#
# `remarkable-session.rs` opens the node before the UI is built, polls that
# client NEVER, and drops it after ui.show() and the PIN gate; everything the
# kernel queued for it goes with it (docs/ports/remarkable-2.md, round 6). A
# contact that landed in that window therefore had no reader at all, and
# calling it "the session had the node open" put the one verdict the bench is
# hunting for on the one case the record already explains.
DISCARDED_OPEN = "before the UI is built"


class Record:
    """One raw input_event line of the capture."""

    __slots__ = ("ms", "type", "code", "value")

    def __init__(self, ms, type_, code, value):
        self.ms, self.type, self.code, self.value = ms, type_, code, value

    def __repr__(self):
        return "Record(%d, %d, %d, %d)" % (self.ms, self.type, self.code, self.value)


class Contact:
    """One finger, from the record that named it to the record that let it go.

    `up` is None for a contact that never lifted inside the capture, which is
    a real answer and not a gap: the capture is bounded and a finger can be on
    the glass when it stops.
    """

    __slots__ = ("slot", "down", "up", "x", "y", "moves", "dropped", "fresh")

    def __init__(self, slot, down, x, y):
        self.slot, self.down, self.x, self.y = slot, down, x, y
        self.up, self.moves, self.dropped = None, 0, False
        # True until the report that created it closes: the axes that arrive
        # in that report are where the finger LANDED and not a movement of it.
        self.fresh = True

    @property
    def duration(self):
        return None if self.up is None else self.up - self.down

    def __repr__(self):
        return "Contact(slot=%d, down=%d, up=%s, x=%s, y=%s, moves=%d)" % (
            self.slot, self.down, self.up, self.x, self.y, self.moves)


def parse_capture(text):
    """Every record of a capture, in order.

    Comment lines (the header the capture writes) and blank lines are skipped;
    anything else that is not four whole numbers is a corrupt capture and says
    so rather than being stepped over, because a capture read wrongly would
    answer the bench's question with a number nobody could check.
    """
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) != 4:
            raise ValueError("capture line %d is not 'ms type code value': %r" % (n, line))
        try:
            ms, type_, code, value = (int(p) for p in parts)
        except ValueError:
            raise ValueError("capture line %d is not four whole numbers: %r" % (n, line))
        out.append(Record(ms, type_, code, value))
    return out


def contacts(records):
    """The contacts a protocol B stream describes.

    THE SHAPE IS THE ONE THIS CONTROLLER SPEAKS, read off the node on 16
    September: ABS_MT_SLOT, ABS_MT_TRACKING_ID, ABS_MT_POSITION_X and
    ABS_MT_POSITION_Y, closed by SYN_REPORT, and NO BTN_TOUCH. A tracking id
    of -1 is the lift. BTN_TOUCH is still read if a capture carries one,
    because the same tool has to be readable on the reMarkable 1, but nothing
    here depends on it.

    A slot's coordinates carry over: protocol B reports only what changed, so
    a finger that lands where the last one left reports a tracking id and no
    position at all. That is not a contact with no position, it is a contact
    at the position the slot already held, and reading it any other way is the
    fault this whole exercise is about.
    """
    live = {}
    axes = {}
    slot = 0
    out = []
    for r in records:
        if r.type == EV_ABS and r.code == ABS_MT_SLOT:
            slot = r.value
        elif r.type == EV_ABS and r.code == ABS_MT_POSITION_X:
            axes.setdefault(slot, [None, None])[0] = r.value
        elif r.type == EV_ABS and r.code == ABS_MT_POSITION_Y:
            axes.setdefault(slot, [None, None])[1] = r.value
        elif r.type == EV_ABS and r.code == ABS_MT_TRACKING_ID:
            if r.value >= 0:
                x, y = axes.get(slot, [None, None])
                contact = Contact(slot, r.ms, x, y)
                live[slot] = contact
                out.append(contact)
            elif slot in live:
                live.pop(slot).up = r.ms
        elif r.type == EV_KEY and r.code == BTN_TOUCH and r.value == 0:
            for contact in live.values():
                contact.up = r.ms
            live.clear()
        elif r.type == EV_SYN and r.code == SYN_DROPPED:
            for contact in live.values():
                contact.dropped = True
        elif r.type == EV_SYN and r.code == SYN_REPORT:
            for s_, contact in live.items():
                x, y = axes.get(s_, [None, None])
                if contact.fresh:
                    # The landing. Whatever the slot holds now is where the
                    # finger is: the axes sent in this report if it sent any,
                    # and the ones the slot already held if it did not, which
                    # is protocol B reporting only what changed.
                    contact.x, contact.y = x, y
                    contact.fresh = False
                elif (x, y) != (contact.x, contact.y):
                    contact.moves += 1
                    contact.x, contact.y = x, y
    return out


class Session:
    """What the journal says the session did, on the capture's own clock."""

    def __init__(self):
        self.opens = []          # [(ms, why)]
        self.capture_started = None
        self.first_frame = None  # (ms, screen)
        self.first_raw = None    # (ms, type, code, value)
        self.first_event = None  # (ms, text)
        self.first_press = None  # (ms, x, y, screen)

    def open_at(self, ms):
        """The open the session was READING THROUGH at `ms`, or None.

        None means no client of ours was reading the node then: the state
        every boot begins in, the state the drop before the PIN gate puts it
        back into for as long as that gate takes, and the whole of the UI
        build, because the client open across it is never polled. See
        [`DISCARDED_OPEN`] and `discarded_at`.
        """
        seen = None
        for at, why in self.opens:
            if at <= ms:
                seen = None if why == DISCARDED_OPEN else (at, why)
        return seen

    def discarded_at(self, ms):
        """The open that is never read from, when it is the one in force.

        A contact here was recorded by the kernel for a client that reads
        nothing and is thrown away, which is a different answer from nobody
        having the node and a different answer again from the session having
        read it and done nothing.
        """
        seen = None
        for at, why in self.opens:
            if at <= ms:
                seen = (at, why) if why == DISCARDED_OPEN else None
        return seen

    def reopened_between(self, start, end):
        """Every open that happened while a contact was in flight.

        A contact that straddles one is a contact whose landing the session
        never saw and whose lift it may have seen alone, which is exactly the
        shape of a tap that does nothing.
        """
        if end is None:
            end = start
        return [(at, why) for at, why in self.opens if start < at <= end]


def parse_journal(text):
    """The session's own stamps, off journalctl -u inkhub -b.

    Only the lines this tool needs are read, and each of them is anchored on
    the words the session prints rather than on a position in the line: a
    journal carries a timestamp, a host and a unit tag in front of everything,
    and how many fields that is depends on how it was fetched.
    """
    s = Session()
    for line in text.splitlines():
        if "remarkable-session: touch: the node was opened at " in line:
            rest = line.split("the node was opened at ", 1)[1]
            ms = int(rest.split(" ms", 1)[0])
            why = rest.split("(", 1)[1].rsplit(")", 1)[0] if "(" in rest else ""
            s.opens.append((ms, why))
        elif "remarkable-session: the boot capture of " in line:
            rest = line.split(" started at ", 1)[1]
            s.capture_started = int(rest.split(" ms", 1)[0])
        elif "remarkable-session: the first frame was on the glass at " in line:
            rest = line.split("on the glass at ", 1)[1]
            ms = int(rest.split(" ms", 1)[0])
            screen = rest.split("(", 1)[1].rsplit(")", 1)[0] if "(" in rest else ""
            s.first_frame = (ms, screen)
        elif "the first raw record this session read was " in line:
            rest = line.split("read was ", 1)[1]
            words = rest.replace(" ms", "").split()
            # type N code N value N at N
            s.first_raw = (int(words[7]), int(words[1]), int(words[3]), int(words[5]))
        elif "the first event this session decoded was " in line:
            rest = line.split("decoded was ", 1)[1]
            at = int(rest.rsplit(" at ", 1)[1].split(" ms", 1)[0])
            s.first_event = (at, rest.rsplit(" at ", 1)[0].strip())
        elif "the first press this session dispatched was at " in line:
            rest = line.split("dispatched was at ", 1)[1]
            where, rest = rest.split(" on screen ", 1)
            x, y = (float(v) for v in where.split(","))
            screen, rest = rest.split(" at ", 1)
            at = int(rest.split(" ms", 1)[0])
            s.first_press = (at, x, y, screen)
    s.opens.sort()
    # A JOURNAL THAT DID NOT PARSE IS NOT A SESSION THAT DID NOTHING. Every
    # line above is matched on the session's own words, so a reworded line, a
    # rotated journal or the wrong unit leaves this empty - and an empty
    # Session makes `timeline` print THE SESSION HAD NO CLIENT ON THE NODE
    # against every contact in the capture, which is exactly the shape of the
    # answer the bench is hunting for. So it refuses instead of answering.
    if not s.opens and s.capture_started is None and s.first_frame is None \
            and s.first_raw is None and s.first_event is None and s.first_press is None:
        raise ValueError(
            "this journal carries none of the session's stamps. It is the wrong journal, "
            "or the session's own lines have been reworded and this parser has not: check "
            "it against `journalctl -u inkhub -b` on the tablet")
    return s


# How long after a finger landed a press may still be credited to it when
# the session dispatched it after the lift and before the next finger.
LATE_PRESS_MS = 2000


def timeline(records, session):
    """The report, line by line, as a list of strings."""
    found = contacts(records)
    out = []
    if session.capture_started is not None:
        out.append("the capture started at %d ms" % session.capture_started)
    for at, why in session.opens:
        out.append("the session opened the node at %d ms (%s)" % (at, why))
    if session.first_frame:
        out.append("the first frame was on the glass at %d ms (%s)"
                   % session.first_frame)
    if session.first_raw:
        out.append("the session's first raw record: type %d code %d value %d at %d ms"
                   % (session.first_raw[1], session.first_raw[2],
                      session.first_raw[3], session.first_raw[0]))
    if session.first_event:
        out.append("the session's first decoded event: %s at %d ms"
                   % (session.first_event[1], session.first_event[0]))
    if session.first_press:
        out.append("the session's first press: %.0f,%.0f on %s at %d ms"
                   % (session.first_press[1], session.first_press[2],
                      session.first_press[3], session.first_press[0]))
    out.append("")
    out.append("%d contact%s in the capture" % (len(found), "" if len(found) == 1 else "s"))
    for n, c in enumerate(found, 1):
        # A press the session dispatched after this finger had lifted still
        # belongs to this contact when no later finger had landed yet: the
        # session reads the node when its loop comes round, and on the
        # first Home pass that was 300 ms after the landing (17 September
        # 2026, 16:08), with the tap taken all the same.
        next_down = found[n].down if n < len(found) else None
        where = "unknown position" if c.x is None or c.y is None else "%d,%d" % (c.x, c.y)
        how_long = "never lifted inside the capture" if c.duration is None \
            else "%d ms" % c.duration
        open_then = session.open_at(c.down)
        discarded = session.discarded_at(c.down)
        if discarded is not None:
            verdict = ("THE SESSION HAD OPENED THE NODE AT %d ms (%s) AND NEVER READ THAT "
                       "CLIENT: its whole backlog went with the drop" % discarded)
        elif open_then is None:
            verdict = "THE SESSION HAD NO CLIENT ON THE NODE"
        else:
            verdict = "the session had the node open (%s, since %d ms)" % (
                open_then[1], open_then[0])
        straddled = session.reopened_between(c.down, c.up)
        out.append("contact %d: landed at %d ms at %s, %s, %d move%s, %s"
                   % (n, c.down, where, how_long, c.moves,
                      "" if c.moves == 1 else "s", verdict))
        if c.dropped:
            out.append("    the kernel reported SYN_DROPPED inside this contact")
        for at, why in straddled:
            out.append("    THE NODE WAS REOPENED AT %d ms INSIDE THIS CONTACT (%s): its "
                       "landing was on the client that was thrown away" % (at, why))
        did = []
        if session.first_raw and c.down <= session.first_raw[0] <= (c.up or session.first_raw[0]):
            did.append("read its first raw record here")
        if session.first_event and c.down <= session.first_event[0] <= (c.up or session.first_event[0]):
            did.append("decoded its first event here (%s)" % session.first_event[1])
        pressed_here = False
        if session.first_press:
            at = session.first_press[0]
            if c.down <= at <= (c.up or at):
                pressed_here = True
                did.append("dispatched its first press here, on %s" % session.first_press[3])
            elif c.up is not None and at > c.up and (next_down is None or at < next_down) \
                    and at - c.down <= LATE_PRESS_MS:
                pressed_here = True
                did.append("dispatched its first press for this contact %d ms after the "
                           "finger had lifted, on %s (read late, taken all the same)"
                           % (at - c.up, session.first_press[3]))
        for line in did:
            out.append("    the session " + line)
        if open_then is not None and not straddled and not pressed_here \
                and session.first_press and c.down < session.first_press[0]:
            out.append("    the session had the node open and dispatched no press for it")
    return out


def ssh_command(host, key):
    """The ssh invocation, with the bench key when there is one."""
    cmd = ["ssh", "-o", "BatchMode=yes"]
    if key:
        cmd += ["-i", key]
    return cmd + [host]


def default_key():
    """The bench key the deploy script uses, if it is on this machine."""
    key = pathlib.Path.home() / ".ssh" / "libra2_ed25519"
    return str(key) if key.is_file() else None


def fetch(host, key=None):
    """The two records off the tablet, read only.

    Two commands and both of them read: `cat` on a file under /run and
    `journalctl` on this boot. Nothing is started, stopped, selected or
    written, and no path under the touch controller's own sysfs directory is
    named at all.
    """
    capture = subprocess.run(
        ssh_command(host, key) + ["cat /run/inkhub-startup/touch-boot.txt"],
        capture_output=True, text=True, check=False)
    if capture.returncode != 0:
        raise SystemExit("could not read the capture from %s: %s"
                         % (host, capture.stderr.strip()))
    journal = subprocess.run(
        ssh_command(host, key) + ["journalctl -u inkhub -b --no-pager"],
        capture_output=True, text=True, check=False)
    if journal.returncode != 0:
        raise SystemExit("could not read the journal from %s: %s"
                         % (host, journal.stderr.strip()))
    return capture.stdout, journal.stdout


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__,
                                formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("capture", nargs="?", help="the capture file")
    p.add_argument("journal", nargs="?", help="journalctl -u inkhub -b, saved")
    p.add_argument("--from", dest="host",
                   help="read both off the tablet over ssh, read only")
    p.add_argument("--key", default=default_key(),
                   help="the ssh key for --from (default: ~/.ssh/libra2_ed25519 when present)")
    args = p.parse_args(argv)
    if args.host:
        capture_text, journal_text = fetch(args.host, args.key)
    elif args.capture and args.journal:
        capture_text = open(args.capture, encoding="utf-8", errors="replace").read()
        journal_text = open(args.journal, encoding="utf-8", errors="replace").read()
    else:
        p.error("give a capture and a journal, or --from HOST")
    # A CAPTURE OR A JOURNAL THAT WILL NOT PARSE IS A REFUSAL, not a traceback
    # and not a report with holes in it: the bench reads this output as an
    # answer, so it has to be an answer or nothing.
    try:
        records = parse_capture(capture_text)
        session = parse_journal(journal_text)
    except ValueError as error:
        raise SystemExit("remarkable-touch-boot: %s" % error)
    for line in timeline(records, session):
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main())

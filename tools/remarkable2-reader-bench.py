#!/usr/bin/env python3
"""Turn a journal from the reMarkable 2 bench into the five-book table.

    tools/remarkable2-reader-bench.py JOURNAL.txt [--title 'a heading']

Nothing here is timed and nothing here is instrumented. Every number is a
line the reader already prints, read back out of the journal over the
cable, so the table can sit beside the reMarkable 1's own without either
of them having been measured by a different clock:

    open   libra2-reader: first frame on the glass N ms after the tap
    turn   libra2-reader: page P, turn T, N ms to render and blit ...
    split  ... (engine E, greys G, composite C, blit B, owner O)
    font   libra2-reader: laid out again at N px, ..., N ms
           libra2-reader: reflow storage: ...; resident=NKB
    panel  inkhub-platform-linux: swtcon: open on ...; phases Du N Gc16 N ...

The split is the reader performance round's own addition to the turn
line: the same total, with the five spans it is made of. A journal taken
before that round carries the old tail and is read exactly as it was,
which is why the split is its own pattern over the tail rather than a
wider turn pattern that an old line would fail.

Which book a run belongs to comes from the session's own line, printed
just before it spawns the reader and carrying the path it was asked for
(`opening()` in libra2-launcher/examples/remarkable-session.rs); a
journal with no such line is reported as such rather than guessed at.
Individual runs, not statistical benchmarks: the caveat the reMarkable
1's own table used is kept, and it is printed with the table.
"""
import argparse
import os
import re
import sys
from collections import namedtuple

# THE ANCHOR IS THE SESSION'S OWN PREFIX, AND IT IS CASE SENSITIVE.
# A loose `opening (.+)` matched the reader's own
# "... laid out to 812 pages in 4512 ms, opening at the beginning" and
# named every book "at the beginning", while a resumed open matched
# nothing at all and was merged into the book before it. The line below
# is printed by nothing else in the tree.
OPENING = re.compile(r"remarkable-session: opening (?P<book>\S.*?)\s*$")
OPEN_TAP = re.compile(r"libra2-reader: first frame on the glass (?P<ms>\d+) ms after the tap")
OPEN_START = re.compile(r"libra2-reader: first frame on the glass (?P<ms>\d+) ms after start")
TURN = re.compile(
    r"libra2-reader: page (?P<page>\d+), turn (?P<turn>\d+), (?P<ms>\d+) ms to render and blit"
    r"(?P<tail>.*)$")
# THE FIVE SPANS, AND THE OLD TAIL IS STILL A TAIL. This is matched
# against the turn line's tail and nothing is required of it: a journal
# from before the reader performance round has "(214 ms of it the
# engine)" there and comes out with no split, which is what "not in this
# journal" means below rather than a parse failure.
SPLIT = re.compile(
    r"\(engine (?P<engine>\d+), greys (?P<greys>\d+), composite (?P<composite>\d+), "
    r"blit (?P<blit>\d+), owner (?P<owner>\d+)\)")
# The five, in the order the work happens, which is the order the reader
# prints them and the order this table's columns are in.
SPANS = ("engine", "greys", "composite", "blit", "owner")
FONT = re.compile(r"libra2-reader: laid out again at (?P<px>\d+) px,.*?, (?P<ms>\d+) ms\s*$")
RESIDENT = re.compile(r"libra2-reader: reflow storage:.*resident=(?P<kb>\d+)KB")
# THE PANEL'S OWN DRIVE, OFF THE OPEN LINE, and not a number written in here.
# The adapter prices every mode the waveform pack carries at the temperature
# the panel opened on, in the pack's own table order, so a board, a pack or a
# temperature that prices them differently prices them differently here too.
# The footer used to say "the panel's 46 phases at 11.76 ms" whatever the
# journal said, and 46 was one session's Gc16 at one temperature.
PHASES = re.compile(
    r"phases (?P<counts>[A-Za-z][A-Za-z0-9]* \d+(?: [A-Za-z][A-Za-z0-9]* \d+)*)\s*$")
# One phase of that drive. It is the panel's own pan rate and not anything this
# port chose: vsync publishes a slot a tick and the tick is the LCDIF's.
PHASE_MS = 11.76
# What the open line said, and how many of them the journal carried.
Phases = namedtuple("Phases", "modes lines disagree")


class Run:
    """One opening of one book, and everything the reader said about it."""

    def __init__(self, book):
        self.book = book
        # The table wants a name and the journal carries a path. The
        # whole path stays in `book` so a run can still be traced back.
        self.label = os.path.basename(book.rstrip("/")) or book
        self.opens = []          # ms to the first frame, in order
        self.turns = []          # (page, turn, ms, flashed)
        self.splits = []         # (flashed, {span: ms}) for the turns that carry one
        self.fonts = []          # (px, ms, resident_kb or None)
        self.resident = None

    def empty(self):
        return not (self.opens or self.turns or self.fonts)


def parse(text):
    """Every run in a journal, in the order the journal has them."""
    runs = []
    current = Run("(no opening line in this journal)")
    for line in text.splitlines():
        opening = OPENING.search(line)
        if opening:
            book = opening.group("book").strip()
            # THE COLD OPEN AND THE WARM OPEN OF ONE BOOK ARE ONE ROW.
            # Gate 12 takes each book twice, cold then warm, and the
            # table has a column for each; but every tap prints its own
            # opening line, so a new run per line put the warm number in
            # a second row and left the "Open, warm" column reading "not
            # taken" on every row of the record. Consecutive opens of the
            # same path are therefore the same run. A different book
            # between them starts a new one, so opening A, B, A is three
            # rows and not two, which is what the operator did.
            if current.book == book:
                continue
            if not current.empty():
                runs.append(current)
            current = Run(book)
            continue
        resident = RESIDENT.search(line)
        if resident:
            current.resident = int(resident.group("kb"))
            continue
        tap = OPEN_TAP.search(line)
        if tap:
            current.opens.append(int(tap.group("ms")))
            continue
        start = OPEN_START.search(line)
        if start:
            current.opens.append(int(start.group("ms")))
            continue
        turn = TURN.search(line)
        if turn:
            flashed = "flashed" in turn.group("tail")
            current.turns.append((int(turn.group("page")), int(turn.group("turn")),
                                  int(turn.group("ms")), flashed))
            split = SPLIT.search(turn.group("tail"))
            if split:
                current.splits.append(
                    (flashed, {span: int(split.group(span)) for span in SPANS}))
            continue
        font = FONT.search(line)
        if font:
            current.fonts.append((int(font.group("px")), int(font.group("ms")), current.resident))
    if not current.empty():
        runs.append(current)
    return runs


def phases(text):
    """What the panel's own drive costs, off this journal's open line.

    `None` when the journal carries no such line, which is what "not in
    this journal" means everywhere else in here: a number nobody
    measured is not printed as though somebody had.

    The LAST open line is the one priced. A journal can carry several
    sessions and the counts are read at the temperature the panel opened
    on, so two opens hours apart can disagree honestly; when they do, the
    caption says how many there were and that the last one is the one in
    the table.
    """
    found = []
    for line in text.splitlines():
        match = PHASES.search(line)
        if match:
            found.append(match.group("counts"))
    if not found:
        return None
    words = found[-1].split()
    modes = [(name, int(count)) for name, count in zip(words[0::2], words[1::2])]
    return Phases(modes, len(found), len(set(found)) > 1)


def summary(values):
    """Min, median and max of a list, or None when it is empty."""
    if not values:
        return None
    ordered = sorted(values)
    middle = len(ordered) // 2
    median = ordered[middle] if len(ordered) % 2 else (ordered[middle - 1] + ordered[middle]) // 2
    return (ordered[0], median, ordered[-1])


def table(runs, title=None, panel=None):
    """The record, as markdown, with every missing number said out loud.

    `panel` is [`phases`]'s answer for the same journal, or None.
    """
    out = []
    if title:
        out.append(f"### {title}")
        out.append("")
    out.append("| Book | Open, cold | Open, warm | Turn min/median/max | Flash turns |")
    out.append("|---|---|---|---|---|")
    for run in runs:
        cold = f"{run.opens[0]} ms" if run.opens else "NOT IN THIS JOURNAL"
        warm = f"{run.opens[1]} ms" if len(run.opens) > 1 else "not taken"
        plain = summary([ms for (_, _, ms, flashed) in run.turns if not flashed])
        flashes = [ms for (_, _, ms, flashed) in run.turns if flashed]
        turns = f"{plain[0]}/{plain[1]}/{plain[2]} ms" if plain else "NOT IN THIS JOURNAL"
        flash = ", ".join(f"{ms} ms" for ms in flashes) if flashes else "none"
        out.append(f"| {run.label} | {cold} | {warm} | {turns} | {flash} |")
    fonts = [(run, entry) for run in runs for entry in run.fonts]
    out.append("")
    if fonts:
        out.append("| Book | Font change | Time | Resident |")
        out.append("|---|---|---|---|")
        for run, (px, ms, kb) in fonts:
            resident = f"{kb} kB" if kb is not None else "not in this journal"
            out.append(f"| {run.label} | to {px} px | {ms} ms | {resident} |")
    else:
        out.append("No font change in this journal.")
    out.append("")
    out.extend(where_the_time_went(runs, panel))
    out.append("")
    out.append("These are individual runs, not statistical benchmarks: the caveat the "
               "reMarkable 1's own table used, kept.")
    return "\n".join(out)


def where_the_time_went(runs, panel=None):
    """The five spans of the plain turns, per book, min/median/max each.

    The flash turns are left out for the reason the turn column leaves
    them out: a GC16 full is a different drive and mixing it in would
    hide the cadence. A journal from before the reader performance round
    carries no split at all and says so in one line.

    `panel` is the open line's own phase counts, which price what the
    panel does AFTER the five spans end.
    """
    rows = [(run, split) for run in runs for (flashed, split) in run.splits if not flashed]
    if not rows:
        return ["No turn in this journal carries the five spans, so this is a journal "
                "from before the reader performance round."]
    out = ["| Book | " + " | ".join(f"{span} min/median/max" for span in SPANS) + " |",
           "|---|" + "---|" * len(SPANS)]
    for run in runs:
        mine = [split for (flashed, split) in run.splits if not flashed]
        if not mine:
            continue
        cells = []
        for span in SPANS:
            low, mid, high = summary([split[span] for split in mine])
            cells.append(f"{low}/{mid}/{high}")
        out.append(f"| {run.label} | " + " | ".join(cells) + " |")
    out.append("")
    out.extend(the_panel_after_them(panel))
    return out


def the_panel_after_them(panel):
    """What the panel does once the five spans have ended, priced off the
    journal's own open line.

    This used to read "the panel's 46 phases at 11.76 ms" whatever the
    journal said. Forty-six was one session's Gc16 at one temperature: a
    page turn is Du, a flash is Gc16, and both counts move with the
    temperature the panel opened on. The adapter prints every mode the
    pack carries at that temperature, so the price list is in the
    journal beside the turns and nothing here has to remember it.
    """
    head = ("Milliseconds, and the five are the reader's own software: the panel's own "
            "drive starts when owner ends. ")
    if panel is None:
        return [head + "Its phase counts are not in this journal - the open line's "
                "`phases Du N Gc16 N ...` is what carries them - so this table does not "
                "price it."]
    out = [head + f"This journal's open line prices it, at {PHASE_MS} ms a phase:", "",
           "| Mode | Phases | The drive |", "|---|---|---|"]
    for name, count in panel.modes:
        # Truncated towards the nearest whole millisecond, and a mode the
        # pack has no waveform for at that temperature reads 0 in the
        # line itself: it is not a drive of no time, it is not a drive.
        drive = (f"{int(count * PHASE_MS + 0.5)} ms" if count
                 else "not in the pack at this temperature")
        out.append(f"| {name} | {count} | {drive} |")
    if panel.disagree:
        out.append("")
        out.append(f"This journal carries {panel.lines} open lines and they do not all say "
                   "the same counts, which is what two sessions at two temperatures look "
                   "like; the last one is the one priced above.")
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("journal")
    ap.add_argument("--title", default=None)
    a = ap.parse_args()
    text = open(a.journal, encoding="utf-8", errors="replace").read()
    runs = parse(text)
    if not runs:
        sys.exit("rm2-reader-bench: this journal carries none of the reader's own lines")
    print(table(runs, a.title, phases(text)))


if __name__ == "__main__":
    main()

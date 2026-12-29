#!/usr/bin/env python3
"""Off-device tests for the reMarkable 2's bench tooling.

Two things, neither of which needs a tablet:

  - `tools/fb2png.py --pgm`, which is how a screenshot taken over the
    cable becomes a PNG on the Air (there is no python3 on the tablet).
  - `tools/remarkable2-reader-bench.py`, which parses the reader's own
    lines out of a journal and prints the five-book table.

No wall-clock assertion anywhere in here: every number is a number the
reader printed, and the fixtures below are text.

    python3 tools/remarkable2-bench-test.py
"""
import importlib.util
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

TOOLS = Path(__file__).resolve().parent


def load(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), TOOLS / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


fb2png = load("fb2png")
bench = load("remarkable2-reader-bench")


def png_pixels(data):
    """Width, height and the grey bytes of an 8-bit greyscale PNG."""
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    at = 8
    width = height = None
    body = b""
    while at < len(data):
        length = struct.unpack(">I", data[at:at + 4])[0]
        kind = data[at + 4:at + 8]
        payload = data[at + 8:at + 8 + length]
        if kind == b"IHDR":
            width, height, depth, colour = struct.unpack(">IIBB", payload[:10])
            assert (depth, colour) == (8, 0), (depth, colour)
        elif kind == b"IDAT":
            body += payload
        at += 12 + length
    raw = zlib.decompress(body)
    rows = []
    stride = width + 1
    for y in range(height):
        assert raw[y * stride] == 0, "only the None filter is written"
        rows.append(raw[y * stride + 1:(y + 1) * stride])
    return width, height, rows


class Pgm(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def shot(self, width, height, pixels, header=None):
        path = self.dir / "shot.pgm"
        head = header if header is not None else f"P5\n{width} {height}\n255\n".encode()
        path.write_bytes(head + bytes(pixels))
        return path

    def test_a_shot_becomes_a_png_pixel_for_pixel(self):
        # The sixteen levels the panel is actually driven to, as the
        # display owner writes them: step times seventeen.
        pixels = [step * 17 for step in range(16)] * 2
        raw = self.shot(16, 2, pixels)
        out = self.dir / "shot.png"
        result = subprocess.run([sys.executable, str(TOOLS / "fb2png.py"),
                                 str(raw), str(out), "--pgm"], text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("16x2", result.stdout)
        width, height, rows = png_pixels(out.read_bytes())
        self.assertEqual((width, height), (16, 2))
        self.assertEqual(list(rows[0]), pixels[:16])
        self.assertEqual(list(rows[1]), pixels[16:])
        self.assertEqual(rows[0][0], 0, "the black end")
        self.assertEqual(rows[0][15], 255, "the white end")

    def test_the_geometry_comes_out_of_the_files_own_header(self):
        raw = self.shot(4, 3, [7] * 12)
        width, height, body = fb2png.read_pgm(raw.read_bytes())
        self.assertEqual((width, height, len(body)), (4, 3, 12))

    def test_a_comment_and_odd_whitespace_in_the_header_are_read(self):
        header = b"P5\n# written by remarkable-session --shot\n4   3\n255\n"
        raw = self.shot(4, 3, [1] * 12, header=header)
        self.assertEqual(fb2png.read_pgm(raw.read_bytes())[:2], (4, 3))

    def test_a_truncated_or_foreign_file_is_refused_rather_than_guessed_at(self):
        for header, pixels in [
            (b"P6\n4 3\n255\n", [0] * 12),          # a colour PPM
            (b"P5\n4 3\n65535\n", [0] * 12),        # sixteen bits a pixel
            (b"P5\n4 3\n255\n", [0] * 11),          # one byte short
            (b"P5\n4 3\n255\n", [0] * 13),          # one byte long
            (b"not a netpbm at all", []),
        ]:
            raw = self.shot(4, 3, pixels, header=header)
            out = self.dir / "refused.png"
            result = subprocess.run([sys.executable, str(TOOLS / "fb2png.py"),
                                     str(raw), str(out), "--pgm"],
                                    text=True, capture_output=True)
            self.assertNotEqual(result.returncode, 0, header)
            self.assertFalse(out.exists(), header)


# THE FIXTURES BELOW ARE THE TREE'S OWN LINE SHAPES, not invented ones.
# The first draft of this file fabricated an "Opening <book>" line that
# nothing printed, so the parser passed its tests and would have produced
# a plausible single-row table off a real journal with four books
# silently dropped. Every literal here is copied from the code that
# prints it:
#
#   session   libra2-launcher/examples/remarkable-session.rs, `opening`
#   reader    libra2-reader/src/app.rs, the first-frame, turn, layout and
#             reflow-storage lines
#   panel     inkhub-platform-linux/src/swtcon.rs, the open line and the
#             `phases_line` that ends it
BOOKS = "/home/root/inkhub-dev/books"
TAP = ("libra2-reader: first frame on the glass {} ms after the tap, and 12 ms after this "
       "reader was pre-opened")


def opening(name):
    """What the session prints just before it spawns the reader."""
    return f"remarkable-session: opening {BOOKS}/{name}"


# The seven the pack carries, in the pack's own table order, as session s5
# read them at 20 C: a page turn is Du and a flash is Gc16.
AT_20C = "Du 31 Gc16 55 Gl16 55 Gc16Regal 55 Gl16Regal 55 A2 15 Du4 35"


def opened(counts=AT_20C, celsius=20, table=5):
    """What the display adapter prints when it opens the panel."""
    return ("inkhub-platform-linux: swtcon: open on /dev/fb0 with "
            f"/usr/share/inkhub/rm2.wbf ({celsius} C, table {table}); 1404x1872, "
            f"phases {counts}")


def laid_out(name, pages, ms, resumed=False):
    """What the reader prints once the book is open. IT CONTAINS THE WORD
    "opening", which is why the parser's anchor is the session's prefix
    and not a loose match."""
    tail = "resuming where it was left" if resumed else "opening at the beginning"
    return f"libra2-reader: {BOOKS}/{name} laid out to {pages} pages in {ms} ms, {tail}"


class ReaderBench(unittest.TestCase):
    def journal(self, *lines):
        return "\n".join(lines) + "\n"

    def test_the_three_line_shapes_are_read_and_the_book_named(self):
        text = self.journal(
            opening("Pride and Prejudice - Jane Austen.epub"),
            laid_out("Pride and Prejudice - Jane Austen.epub", 812, 4200),
            TAP.format(4512),
            "libra2-reader: page 1, turn 1, 214 ms to render and blit (180 ms of it the engine)",
            "libra2-reader: page 2, turn 2, 702 ms to render and blit (flashed, every 6 pages)",
            "libra2-reader: reflow storage: 31ms, 4 writes, 9 reads; resident=184320KB",
            "libra2-reader: laid out again at 58 px, leading 140 %, page rows 10 to 20 (tall box), page 3 of 400, 5673 ms",
        )
        runs = bench.parse(text)
        self.assertEqual(len(runs), 1)
        run = runs[0]
        self.assertEqual(run.book, f"{BOOKS}/Pride and Prejudice - Jane Austen.epub")
        self.assertEqual(run.label, "Pride and Prejudice - Jane Austen.epub")
        self.assertEqual(run.opens, [4512])
        self.assertEqual(run.turns, [(1, 1, 214, False), (2, 2, 702, True)])
        self.assertEqual(run.fonts, [(58, 5673, 184320)])
        rendered = bench.table(runs)
        self.assertIn("| Pride and Prejudice - Jane Austen.epub | 4512 ms |", rendered)
        self.assertIn("214/214/214 ms", rendered)
        self.assertIn("| 702 ms |", rendered)
        self.assertIn("to 58 px | 5673 ms | 184320 kB |", rendered)
        self.assertIn("individual runs, not statistical benchmarks", rendered)

    def test_the_readers_own_opening_line_never_starts_a_run(self):
        # The defect this file was written against. "laid out to 812
        # pages in 4200 ms, opening at the beginning" matched the old
        # anchor and named the book "at the beginning"; the resumed
        # spelling matched nothing and merged that book into the one
        # before it. Five books in, five rows out, each named.
        names = [
            "Pride and Prejudice - Jane Austen.epub",
            "Make Something Wonderful - Steve Jobs.epub",
            "What If_ 2_ Additional Serious Scientific - Randall Munroe;.epub",
            "Investment Banks, Hedge Funds, and Private - David P. Stowell.epub",
            "Renegades_ Born in the USA - Barack Obama.epub",
        ]
        lines = []
        for index, name in enumerate(names):
            lines.append(opening(name))
            lines.append(laid_out(name, 400 + index, 1000 + index, resumed=index % 2 == 1))
            lines.append(TAP.format(1500 + index))
            lines.append(
                f"libra2-reader: page 1, turn 1, {200 + index} ms to render and blit "
                "(x ms of it the engine)")
        runs = bench.parse(self.journal(*lines))
        self.assertEqual([run.label for run in runs], names)
        self.assertEqual([run.opens for run in runs], [[1500 + i] for i in range(5)])
        self.assertEqual([len(run.turns) for run in runs], [1] * 5)

    def test_a_flash_turn_is_listed_apart_from_the_plain_ones(self):
        # A GC16 full is 55 phases against DU's 31, so mixing them into
        # one median would hide the cadence rather than measure it.
        text = self.journal(
            opening("What If_ 2_ Additional Serious Scientific - Randall Munroe;.epub"),
            *[f"libra2-reader: page {p}, turn {p}, {200 + p} ms to render and blit (x ms of it the engine)"
              for p in range(1, 6)],
            "libra2-reader: page 6, turn 6, 733 ms to render and blit (flashed, image transition)",
        )
        runs = bench.parse(text)
        plain = [ms for (_, _, ms, flashed) in runs[0].turns if not flashed]
        self.assertEqual(plain, [201, 202, 203, 204, 205])
        self.assertEqual(bench.summary(plain), (201, 203, 205))
        self.assertIn("| 733 ms |", bench.table(runs))

    def test_the_five_spans_are_read_off_the_new_turn_tail(self):
        # The reader performance round's own line. The total is parsed
        # exactly as it was; the tail now says where it went.
        book = "Pride and Prejudice - Jane Austen.epub"
        text = self.journal(
            opening(book),
            "libra2-reader: page 1, turn 1, 254 ms to render and blit "
            "(engine 26, greys 71, composite 68, blit 42, owner 44)",
            "libra2-reader: page 2, turn 2, 268 ms to render and blit "
            "(engine 30, greys 73, composite 70, blit 44, owner 48)",
            "libra2-reader: page 3, turn 3, 702 ms to render and blit (flashed, every 6 pages) "
            "(engine 28, greys 72, composite 69, blit 43, owner 488)",
        )
        runs = bench.parse(text)
        self.assertEqual(len(runs), 1)
        run = runs[0]
        self.assertEqual([ms for (_, _, ms, _) in run.turns], [254, 268, 702])
        self.assertEqual([flashed for (_, _, _, flashed) in run.turns], [False, False, True])
        self.assertEqual([flashed for (flashed, _) in run.splits], [False, False, True])
        self.assertEqual(run.splits[0][1],
                         {"engine": 26, "greys": 71, "composite": 68, "blit": 42, "owner": 44})
        rendered = bench.table(runs)
        self.assertIn("254/261/268 ms", rendered, "the total column is unchanged")
        self.assertIn("| 702 ms |", rendered, "the flash is still listed apart")
        # The flash turn is out of the spans table for the same reason it
        # is out of the turn median: 26/28/30 would include it.
        self.assertIn("| 26/28/30 | 71/72/73 | 68/69/70 | 42/43/44 | 44/46/48 |", rendered)
        self.assertIn("engine min/median/max", rendered)

    def test_the_panels_own_drive_is_priced_off_the_open_line(self):
        # THE FOOTER USED TO SAY 46 PHASES WHATEVER THE JOURNAL SAID.
        # Forty-six was one session's Gc16 at one temperature; the open
        # line carries every mode the pack has at the temperature the
        # panel opened on, so the price list comes off the journal.
        book = "Pride and Prejudice - Jane Austen.epub"
        text = self.journal(
            opened(),
            opening(book),
            "libra2-reader: page 1, turn 1, 195 ms to render and blit "
            "(engine 12, greys 21, composite 5, blit 8, owner 99)",
        )
        panel = bench.phases(text)
        self.assertEqual(panel.modes[0], ("Du", 31))
        self.assertEqual(dict(panel.modes)["Gc16"], 55)
        self.assertEqual(panel.lines, 1)
        self.assertFalse(panel.disagree)
        rendered = bench.table(bench.parse(text), None, panel)
        self.assertIn("at 11.76 ms a phase", rendered)
        self.assertIn("| Du | 31 | 365 ms |", rendered, "a page turn's own drive")
        self.assertIn("| Gc16 | 55 | 647 ms |", rendered, "and a flash's")
        self.assertIn("| A2 | 15 | 176 ms |", rendered)
        self.assertNotIn("46 phases", rendered)

    def test_a_mode_the_pack_has_no_waveform_for_is_not_a_drive_of_no_time(self):
        text = self.journal(
            opened("Du 31 Gc16 46 Gl16 46 Gc16Regal 0 Gl16Regal 0 A2 12 Du4 0"),
            opening("Make Something Wonderful - Steve Jobs.epub"),
            "libra2-reader: page 1, turn 1, 254 ms to render and blit "
            "(engine 26, greys 71, composite 68, blit 42, owner 44)",
        )
        rendered = bench.table(bench.parse(text), None, bench.phases(text))
        self.assertIn("| Gc16Regal | 0 | not in the pack at this temperature |", rendered)
        self.assertIn("| Gc16 | 46 | 541 ms |", rendered)

    def test_a_journal_with_no_open_line_says_so_rather_than_inventing_one(self):
        book = "Renegades_ Born in the USA - Barack Obama.epub"
        text = self.journal(
            opening(book),
            "libra2-reader: page 1, turn 1, 195 ms to render and blit "
            "(engine 12, greys 21, composite 5, blit 8, owner 99)",
        )
        self.assertIsNone(bench.phases(text))
        rendered = bench.table(bench.parse(text), None, bench.phases(text))
        self.assertIn("phase counts are not in this journal", rendered)
        self.assertNotIn("| Du |", rendered)
        # And the old sentence's number is gone whichever way the journal
        # falls: nothing here remembers a phase count.
        self.assertNotIn("46 phases", rendered)

    def test_two_opens_at_two_temperatures_price_the_last_one(self):
        book = "Investment Banks, Hedge Funds, and Private - David P. Stowell.epub"
        text = self.journal(
            opened("Du 35 Gc16 62 Gl16 62 Gc16Regal 62 Gl16Regal 62 A2 17 Du4 39", celsius=14),
            opening(book),
            "libra2-reader: page 1, turn 1, 195 ms to render and blit "
            "(engine 12, greys 21, composite 5, blit 8, owner 99)",
            opened(),
            opening(book),
            "libra2-reader: page 2, turn 2, 151 ms to render and blit "
            "(engine 6, greys 20, composite 4, blit 7, owner 94)",
        )
        panel = bench.phases(text)
        self.assertEqual(panel.lines, 2)
        self.assertTrue(panel.disagree)
        self.assertEqual(dict(panel.modes)["Du"], 31, "the last open is the one priced")
        rendered = bench.table(bench.parse(text), None, panel)
        self.assertIn("| Du | 31 | 365 ms |", rendered)
        self.assertIn("2 open lines and they do not all say the same counts", rendered)

    def test_a_journal_from_before_the_split_keeps_its_old_tail(self):
        # The old tail, unchanged, and the parser says the spans are not
        # there rather than failing or inventing them.
        book = "Renegades_ Born in the USA - Barack Obama.epub"
        text = self.journal(
            opening(book),
            "libra2-reader: page 1, turn 1, 309 ms to render and blit (40 ms of it the engine)",
        )
        runs = bench.parse(text)
        self.assertEqual(runs[0].turns, [(1, 1, 309, False)])
        self.assertEqual(runs[0].splits, [])
        rendered = bench.table(runs)
        self.assertIn("309/309/309 ms", rendered)
        self.assertIn("before the reader performance round", rendered)

    def test_a_missing_line_is_said_rather_than_invented(self):
        text = self.journal(opening("Renegades_ Born in the USA - Barack Obama.epub"),
                            TAP.format(8700))
        rendered = bench.table(bench.parse(text))
        self.assertIn(
            "| Renegades_ Born in the USA - Barack Obama.epub | 8700 ms | not taken | "
            "NOT IN THIS JOURNAL | none |", rendered)
        self.assertIn("No font change in this journal.", rendered)

        text = self.journal(opening("Renegades_ Born in the USA - Barack Obama.epub"),
            "libra2-reader: page 1, turn 1, 99 ms to render and blit (x ms of it the engine)")
        rendered = bench.table(bench.parse(text))
        self.assertIn("| Renegades_ Born in the USA - Barack Obama.epub | NOT IN THIS JOURNAL |",
                      rendered)

    def test_two_opens_of_the_same_book_are_the_cold_and_the_warm(self):
        book = "Investment Banks, Hedge Funds, and Private - David P. Stowell.epub"
        text = self.journal(
            opening(book),
            laid_out(book, 1200, 28000),
            TAP.format(28600),
            "libra2-reader: page 1, turn 1, 300 ms to render and blit (x ms of it the engine)",
            opening(book),
            laid_out(book, 1200, 2900, resumed=True),
            TAP.format(3100),
        )
        runs = bench.parse(text)
        self.assertEqual(len(runs), 1, "one row, because it is one book opened twice")
        self.assertEqual(runs[0].opens, [28600, 3100], "cold first, then warm")
        rendered = bench.table(runs)
        self.assertIn(f"| {book} | 28600 ms | 3100 ms |", rendered,
                      "the two columns the record asks for, on one row")

    def test_a_different_book_between_two_opens_is_a_row_of_its_own(self):
        # Only CONSECUTIVE opens of one path are the cold and the warm.
        # A, B, A is what the operator did and it is three rows.
        first = "Pride and Prejudice - Jane Austen.epub"
        second = "Make Something Wonderful - Steve Jobs.epub"
        text = self.journal(
            opening(first), TAP.format(4500),
            opening(second), TAP.format(6400),
            opening(first), TAP.format(900),
        )
        runs = bench.parse(text)
        self.assertEqual([run.label for run in runs], [first, second, first])
        self.assertEqual([run.opens for run in runs], [[4500], [6400], [900]])

    def test_a_journal_with_a_systemd_prefix_is_still_read(self):
        # journalctl without -o cat puts a stamp and a unit in front of
        # every line, and the operator may take it either way.
        stamp = "Sep 17 09:14:02 reMarkable remarkable-session[310]: "
        book = "Make Something Wonderful - Steve Jobs.epub"
        text = self.journal(
            stamp + opening(book),
            stamp + "libra2-reader: first frame on the glass 6400 ms after start",
        )
        runs = bench.parse(text)
        self.assertEqual(len(runs), 1)
        self.assertEqual(runs[0].label, book)
        self.assertEqual(runs[0].opens, [6400])

    def test_a_journal_with_no_reader_lines_at_all_is_an_exit(self):
        self.assertEqual(bench.parse("systemd[1]: Started inkhub.service.\n"), [])

    def test_an_open_measured_from_start_is_read_too(self):
        text = self.journal(opening("Make Something Wonderful - Steve Jobs.epub"),
            "libra2-reader: first frame on the glass 6400 ms after start")
        self.assertEqual(bench.parse(text)[0].opens, [6400])


if __name__ == "__main__":
    unittest.main(verbosity=2)

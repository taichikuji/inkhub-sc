#!/usr/bin/env python3
"""Check the boot-capture reader against this controller's own event shapes.

THE FIXTURES ARE THE RECORD'S, not invented. The reMarkable 2's touch node is
event2, pt_mt, a Parade controller reporting protocol B - ABS_MT_SLOT,
ABS_MT_TRACKING_ID, ABS_MT_POSITION_X and ABS_MT_POSITION_Y, closed by
SYN_REPORT, with NO BTN_TOUCH (docs/ports/remarkable-2.md, the input-node
inventory of 16 September 2026). Every capture below is written in that shape,
which is the whole reason these tests are worth having: a reader that only
understood BTN_TOUCH would pass a test written the easy way and say nothing at
all about this tablet.
"""
import importlib.util
import pathlib
import re
import unittest

REPO = pathlib.Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location(
    "touchboot", REPO / "tools/remarkable-touch-boot.py")
touchboot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(touchboot)

EV_SYN, EV_KEY, EV_ABS = 0x00, 0x01, 0x03
SYN_REPORT, SYN_DROPPED = 0, 3
BTN_TOUCH = 0x14a
ABS_MT_SLOT, ABS_MT_POSITION_X = 0x2f, 0x35
ABS_MT_POSITION_Y, ABS_MT_TRACKING_ID = 0x36, 0x39

HEADER = (
    "# remarkable-touch-capture /dev/input/event2\n"
    "# stamps are CLOCK_MONOTONIC milliseconds, the session's own clock\n"
    "# opened at 9000 ms, bound 120 s or 65536 bytes\n"
    "# ms type code value\n"
)


def lines(*records):
    return HEADER + "".join("%d %d %d %d\n" % r for r in records)


def tap(ms, x, y, slot=0, tracking=1000, lift=None, resend=True):
    """One stationary tap, as this controller reports one.

    `resend` off is the case protocol B makes and nothing else does: a finger
    that lands exactly where the last one left sends its tracking id and no
    position at all, because the kernel only reports what changed.
    """
    lift = ms + 90 if lift is None else lift
    out = [(ms, EV_ABS, ABS_MT_SLOT, slot),
           (ms, EV_ABS, ABS_MT_TRACKING_ID, tracking)]
    if resend:
        out += [(ms, EV_ABS, ABS_MT_POSITION_X, x),
                (ms, EV_ABS, ABS_MT_POSITION_Y, y)]
    out += [(ms, EV_SYN, SYN_REPORT, 0),
            (lift, EV_ABS, ABS_MT_SLOT, slot),
            (lift, EV_ABS, ABS_MT_TRACKING_ID, -1),
            (lift, EV_SYN, SYN_REPORT, 0)]
    return out


JOURNAL = """\
Sep 17 09:12:01 reMarkable inkhub[840]: remarkable-session: the boot capture of /dev/input/event2 started at 9000 ms, writing /run/inkhub-startup/touch-boot.txt
Sep 17 09:12:01 reMarkable inkhub[840]: remarkable-session: touch: the node was opened at 9800 ms (before the UI is built)
Sep 17 09:12:03 reMarkable inkhub[840]: remarkable-session: touch: the node was opened at 11400 ms (after ui.show() and the PIN gate)
Sep 17 09:12:05 reMarkable inkhub[840]: remarkable-session: the first frame was on the glass at 13600 ms (home)
Sep 17 09:12:07 reMarkable inkhub[840]: remarkable-session: touch: the first raw record this session read was type 3 code 47 value 0 at 15200 ms
Sep 17 09:12:07 reMarkable inkhub[840]: remarkable-session: touch: the first event this session decoded was TouchDown { x: 700, y: 1600 } at 15200 ms
Sep 17 09:12:07 reMarkable inkhub[840]: remarkable-session: touch: the first press this session dispatched was at 700,271 on screen home at 15200 ms
"""


class Capture(unittest.TestCase):
    def test_a_header_only_capture_has_no_records(self):
        self.assertEqual(touchboot.parse_capture(HEADER), [])

    def test_a_line_that_is_not_four_numbers_is_refused(self):
        for bad in ["1 2 3", "1 2 3 4 5", "a b c d", "1 2 3 x"]:
            with self.assertRaises(ValueError):
                touchboot.parse_capture(HEADER + bad + "\n")

    def test_one_tap_is_one_contact_with_its_place_and_its_length(self):
        found = touchboot.contacts(
            touchboot.parse_capture(lines(*tap(15200, 700, 1600))))
        self.assertEqual(len(found), 1)
        c = found[0]
        self.assertEqual((c.down, c.up, c.x, c.y), (15200, 15290, 700, 1600))
        self.assertEqual(c.duration, 90)
        self.assertEqual(c.moves, 0)

    def test_a_second_tap_where_the_first_landed_keeps_its_position(self):
        # THE ONE THIS FILE IS FOR. Protocol B sends only what changed, so the
        # second tap carries a tracking id and no axes at all; a reader that
        # took that for a contact with no position would report exactly the
        # thing the bench is asking about and be wrong.
        records = tap(15200, 700, 1600) + tap(15600, 700, 1600, tracking=1001,
                                              resend=False)
        found = touchboot.contacts(touchboot.parse_capture(lines(*records)))
        self.assertEqual(len(found), 2)
        self.assertEqual((found[1].x, found[1].y), (700, 1600))
        self.assertEqual(found[1].down, 15600)

    def test_a_finger_that_never_lifts_has_no_duration_and_is_not_a_gap(self):
        records = [(15200, EV_ABS, ABS_MT_SLOT, 0),
                   (15200, EV_ABS, ABS_MT_TRACKING_ID, 1000),
                   (15200, EV_ABS, ABS_MT_POSITION_X, 700),
                   (15200, EV_ABS, ABS_MT_POSITION_Y, 1600),
                   (15200, EV_SYN, SYN_REPORT, 0)]
        c = touchboot.contacts(touchboot.parse_capture(lines(*records)))[0]
        self.assertIsNone(c.up)
        self.assertIsNone(c.duration)

    def test_a_slide_counts_its_moves(self):
        records = [(100, EV_ABS, ABS_MT_SLOT, 0),
                   (100, EV_ABS, ABS_MT_TRACKING_ID, 7),
                   (100, EV_ABS, ABS_MT_POSITION_X, 200),
                   (100, EV_ABS, ABS_MT_POSITION_Y, 400),
                   (100, EV_SYN, SYN_REPORT, 0),
                   (120, EV_ABS, ABS_MT_POSITION_X, 260),
                   (120, EV_SYN, SYN_REPORT, 0),
                   (140, EV_ABS, ABS_MT_POSITION_X, 320),
                   (140, EV_SYN, SYN_REPORT, 0),
                   (160, EV_ABS, ABS_MT_TRACKING_ID, -1),
                   (160, EV_SYN, SYN_REPORT, 0)]
        c = touchboot.contacts(touchboot.parse_capture(lines(*records)))[0]
        self.assertEqual(c.moves, 2)
        self.assertEqual((c.x, c.y), (320, 400))

    def test_two_fingers_are_two_contacts_in_two_slots(self):
        records = [(100, EV_ABS, ABS_MT_SLOT, 0),
                   (100, EV_ABS, ABS_MT_TRACKING_ID, 1),
                   (100, EV_ABS, ABS_MT_POSITION_X, 100),
                   (100, EV_ABS, ABS_MT_POSITION_Y, 100),
                   (100, EV_ABS, ABS_MT_SLOT, 1),
                   (100, EV_ABS, ABS_MT_TRACKING_ID, 2),
                   (100, EV_ABS, ABS_MT_POSITION_X, 900),
                   (100, EV_ABS, ABS_MT_POSITION_Y, 900),
                   (100, EV_SYN, SYN_REPORT, 0),
                   (200, EV_ABS, ABS_MT_SLOT, 1),
                   (200, EV_ABS, ABS_MT_TRACKING_ID, -1),
                   (200, EV_ABS, ABS_MT_SLOT, 0),
                   (200, EV_ABS, ABS_MT_TRACKING_ID, -1),
                   (200, EV_SYN, SYN_REPORT, 0)]
        found = touchboot.contacts(touchboot.parse_capture(lines(*records)))
        self.assertEqual([(c.slot, c.x, c.y) for c in found],
                         [(0, 100, 100), (1, 900, 900)])

    def test_a_dropped_sample_is_named_on_the_contact_it_happened_in(self):
        records = [(100, EV_ABS, ABS_MT_SLOT, 0),
                   (100, EV_ABS, ABS_MT_TRACKING_ID, 1),
                   (100, EV_ABS, ABS_MT_POSITION_X, 100),
                   (100, EV_ABS, ABS_MT_POSITION_Y, 100),
                   (100, EV_SYN, SYN_REPORT, 0),
                   (120, EV_SYN, SYN_DROPPED, 0),
                   (120, EV_SYN, SYN_REPORT, 0)]
        self.assertTrue(
            touchboot.contacts(touchboot.parse_capture(lines(*records)))[0].dropped)

    def test_btn_touch_still_lifts_a_contact_for_the_other_tablet(self):
        records = [(100, EV_ABS, ABS_MT_SLOT, 0),
                   (100, EV_ABS, ABS_MT_TRACKING_ID, 1),
                   (100, EV_ABS, ABS_MT_POSITION_X, 100),
                   (100, EV_ABS, ABS_MT_POSITION_Y, 100),
                   (100, EV_KEY, BTN_TOUCH, 1),
                   (100, EV_SYN, SYN_REPORT, 0),
                   (180, EV_KEY, BTN_TOUCH, 0),
                   (180, EV_SYN, SYN_REPORT, 0)]
        self.assertEqual(
            touchboot.contacts(touchboot.parse_capture(lines(*records)))[0].up, 180)


class Journal(unittest.TestCase):
    def setUp(self):
        self.s = touchboot.parse_journal(JOURNAL)

    def test_every_stamp_is_read_off_the_words_and_not_off_a_column(self):
        self.assertEqual(self.s.capture_started, 9000)
        self.assertEqual(self.s.opens, [(9800, "before the UI is built"),
                                        (11400, "after ui.show() and the PIN gate")])
        self.assertEqual(self.s.first_frame, (13600, "home"))
        self.assertEqual(self.s.first_raw, (15200, 3, 47, 0))
        self.assertEqual(self.s.first_event[0], 15200)
        self.assertIn("TouchDown", self.s.first_event[1])
        self.assertEqual(self.s.first_press, (15200, 700.0, 271.0, "home"))

    def test_an_open_before_the_first_one_is_nobody_reading(self):
        self.assertIsNone(self.s.open_at(9000))
        self.assertIsNone(self.s.discarded_at(9000))
        self.assertEqual(self.s.open_at(99999)[1], "after ui.show() and the PIN gate")
        self.assertIsNone(self.s.discarded_at(99999))

    def test_the_client_the_session_never_reads_is_not_a_client(self):
        # THE ONE THE BENCH NOTES CALL THE INTERESTING CASE, and it is not
        # this. The open before the UI is built is never polled and its whole
        # backlog is thrown away at the drop, so a contact in that window had
        # no reader; reporting it as "the session had the node open" put the
        # verdict that points AT the seam on the case the record explains.
        self.assertIsNone(self.s.open_at(9900))
        self.assertEqual(self.s.discarded_at(9900), (9800, "before the UI is built"))
        self.assertEqual(self.s.discarded_at(11399)[0], 9800)

    def test_a_journal_with_none_of_the_sessions_words_is_refused(self):
        # A parse failure reads exactly like the answer the bench is hunting
        # for - nobody had the node - so it must not be allowed to look like
        # one. A rotated journal, the wrong unit, or a line reworded on the
        # session's side all land here.
        for text in ["", "Sep 17 09:12:01 reMarkable systemd[1]: Started something else.\n"]:
            with self.assertRaises(ValueError):
                touchboot.parse_journal(text)
        # And one real stamp is enough to be a journal.
        self.assertEqual(
            touchboot.parse_journal(JOURNAL.splitlines()[1] + "\n").opens,
            [(9800, "before the UI is built")])

    def test_a_contact_that_straddles_a_reopen_is_named(self):
        self.assertEqual(self.s.reopened_between(11000, 11800),
                         [(11400, "after ui.show() and the PIN gate")])
        self.assertEqual(self.s.reopened_between(11500, 12000), [])


class Timeline(unittest.TestCase):
    def test_the_three_taps_of_the_bench_read_as_two_lost_and_one_taken(self):
        # THE BENCH'S OWN SHAPE: two taps before the session's first press and
        # one at it. What the report must not do is invent a reason; what it
        # must do is say, for each of them, whether this session had the node
        # open and what it did.
        records = (tap(11200, 700, 271, tracking=1, lift=11600)  # across the reopen
                   + tap(14000, 700, 271, tracking=2, resend=False)
                   + tap(15200, 700, 271, tracking=3, resend=False))
        out = "\n".join(touchboot.timeline(
            touchboot.parse_capture(lines(*records)),
            touchboot.parse_journal(JOURNAL)))
        self.assertIn("3 contacts in the capture", out)
        self.assertIn("contact 1: landed at 11200 ms at 700,271", out)
        self.assertIn("THE NODE WAS REOPENED AT 11400 ms", out)
        self.assertIn("dispatched its first press here, on home", out)
        self.assertIn("the session had the node open and dispatched no press for it", out)

    def test_a_press_read_after_the_lift_still_belongs_to_that_tap(self):
        # 17 September 2026, 16:08, the bench's own record: the finger landed
        # at 12961 ms for 95 ms, the session read the node at 13264 ms and
        # dispatched the press then, and My Apps opened. The second finger
        # landed at 13572 ms. The report credits the press to the first
        # contact and says how late it was; the second is not charged with
        # a press it never had.
        journal = JOURNAL.replace("at 15200 ms", "at 13264 ms")
        records = (tap(12961, 878, 91, tracking=1, lift=13056)
                   + tap(13572, 877, 83, tracking=2, lift=13689))
        out = "\n".join(touchboot.timeline(
            touchboot.parse_capture(lines(*records)),
            touchboot.parse_journal(journal)))
        self.assertIn("dispatched its first press for this contact 208 ms after the "
                      "finger had lifted, on home (read late, taken all the same)", out)
        self.assertNotIn("dispatched no press for it", out)

    def test_a_press_long_after_a_tap_is_not_credited_to_it(self):
        # Three seconds is not a late read of the same tap.
        journal = JOURNAL.replace("at 15200 ms", "at 16100 ms")
        records = tap(12961, 878, 91, tracking=1, lift=13056)
        out = "\n".join(touchboot.timeline(
            touchboot.parse_capture(lines(*records)),
            touchboot.parse_journal(journal)))
        self.assertIn("the session had the node open and dispatched no press for it", out)

    def test_the_fetch_names_the_bench_key_when_it_is_given(self):
        self.assertEqual(touchboot.ssh_command("root@10.11.99.1", "/k/bench"),
                         ["ssh", "-o", "BatchMode=yes", "-i", "/k/bench", "root@10.11.99.1"])
        self.assertEqual(touchboot.ssh_command("root@10.11.99.1", None),
                         ["ssh", "-o", "BatchMode=yes", "root@10.11.99.1"])

    def test_a_contact_before_any_open_says_nobody_had_the_node(self):
        out = "\n".join(touchboot.timeline(
            touchboot.parse_capture(lines(*tap(9200, 100, 100))),
            touchboot.parse_journal(JOURNAL)))
        self.assertIn("THE SESSION HAD NO CLIENT ON THE NODE", out)

    def test_a_contact_in_the_ui_build_names_the_client_that_reads_nothing(self):
        # Between the first open and the drop. It is neither "nobody had the
        # node" nor "the session had it open and did nothing": it is the case
        # the record already explains, and the row has to say which.
        out = "\n".join(touchboot.timeline(
            touchboot.parse_capture(lines(*tap(10400, 700, 271))),
            touchboot.parse_journal(JOURNAL)))
        self.assertIn("AND NEVER READ THAT CLIENT", out)
        self.assertIn("(before the UI is built)", out)
        self.assertNotIn("THE SESSION HAD NO CLIENT ON THE NODE", out)
        self.assertNotIn("the session had the node open and dispatched no press for it", out)

    def test_an_empty_capture_says_so_rather_than_failing(self):
        out = "\n".join(touchboot.timeline(
            touchboot.parse_capture(HEADER), touchboot.parse_journal(JOURNAL)))
        self.assertIn("0 contacts in the capture", out)


class TheSessionsOwnWords(unittest.TestCase):
    """The fixture above is not the record: the session's source is.

    Every stamp this tool reads is matched on a phrase the session prints, and
    until this class nothing held the two together - a line reworded in
    `remarkable-session.rs` would have left the parser silently reading
    nothing, which the refusal added beside it now turns into a loud failure
    but which nobody would see until the bench.
    """

    SESSION = (REPO / "mainline/src/libra2-launcher2/libra2-launcher/examples"
               / "remarkable-session.rs")

    def setUp(self):
        # Rust joins a string literal across lines with a trailing backslash,
        # which eats the newline and the indent after it. This is that rule,
        # so the phrases below are searched for as the session PRINTS them.
        self.source = re.sub(r"\\\n\s*", "", self.SESSION.read_text(encoding="utf-8"))

    def test_every_phrase_this_parser_anchors_on_is_one_the_session_prints(self):
        for phrase in [
            "remarkable-session: touch: the node was opened at ",
            "remarkable-session: the boot capture of ",
            " started at ",
            "remarkable-session: the first frame was on the glass at ",
            "the first raw record this session read was ",
            "the first event this session decoded was ",
            "the first press this session dispatched was at ",
            " on screen ",
        ]:
            self.assertIn(phrase, self.source,
                          "the parser anchors on %r and the session no longer says it" % phrase)

    def test_the_open_the_tool_discounts_is_the_one_the_session_never_reads(self):
        # `DISCARDED_OPEN` is matched against the reason the session gives its
        # first open, so the two spellings have to be one spelling.
        self.assertIn('open_input("%s")' % touchboot.DISCARDED_OPEN, self.source)


if __name__ == "__main__":
    unittest.main()

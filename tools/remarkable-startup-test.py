#!/usr/bin/env python3
"""Exercise startup choice without touching a device or system services."""
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
STARTUP = TOOLS / 'remarkable-startup'
SCRIPT = STARTUP / 'select.sh'
STARTS = STARTUP / 'xochitl-starts.sh'
HOLDERS = STARTUP / 'fb-holders.sh'
RECOVERY = STARTUP / 'stock-recovery.sh'
INSTALL = STARTUP / 'install.sh'
UNINSTALL = STARTUP / 'uninstall.sh'
INSTALL_POWER = STARTUP / 'install-power.sh'
DEPLOY = TOOLS / 'remarkable2-deploy.sh'


def payload_manifest():
    """The payload the deploy script says it stages, straight from it.

    `--manifest` prints one relative path per line and touches nothing,
    so the fixture below and the tests that say what must and must not
    ship read the same list the installer checks."""
    result = subprocess.run(['bash', str(DEPLOY), '--manifest'],
                            text=True, capture_output=True, cwd=str(TOOLS.parent))
    assert result.returncode == 0, result.stdout + result.stderr
    return [line.strip() for line in result.stdout.splitlines() if line.strip()]

class StartupChoice(unittest.TestCase):
    """The reMarkable 1: a page key held at boot chooses stock.

    ROUND 2 MOVED THE PROBE ABOVE THE STARTUP PREFERENCE on both boards, so
    these cases are the shared ones: every probe answer against every
    preference. Each board names its own probe and the subclass below adds
    what only the second tablet has, which is the counter and the window.
    """
    model = 'reMarkable 1.0'
    probe_name = 'remarkable-boot-key'

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / 'root'
        self.state = Path(self.tmp.name) / 'state'
        self.model_file = Path(self.tmp.name) / 'model'
        self.model_file.write_bytes(self.model.encode() + b'\x00')
        (self.root / 'bin').mkdir(parents=True)
        (self.root / 'preferences').mkdir()
        (self.root / 'preferences/startup').write_text('inkhub\n')
        (self.root / 'build-epoch').write_text('123\n')
        for name in ('remarkable-session', 'libra2-reader'):
            self.executable(name, 0)
        # 1 is a clear glass on the second tablet and a released left page key
        # on the first: the answer that permits InkHub on both.
        self.executable(self.probe_name, 1)

    def executable(self, name, code):
        p = self.root / 'bin' / name
        p.write_text(f'#!/bin/sh\nexit {code}\n')
        p.chmod(0o700)

    def startup(self):
        p = self.root / 'preferences/startup'
        return p.read_text() if p.exists() else None

    def choose(self, expected):
        result = subprocess.run(['sh', str(SCRIPT)], env=dict(os.environ,
            INKHUB_REMARKABLE_ROOT=str(self.root), INKHUB_STARTUP_STATE=str(self.state),
            INKHUB_MODEL_FILE=str(self.model_file)),
            text=True, capture_output=True, check=True)
        self.assertEqual(result.stdout.strip(), expected)
        self.assertEqual((self.state / 'inkhub').exists(), expected == 'inkhub')
        return result

    def test_a_probe_that_reports_no_contact_selects_inkhub(self):
        self.choose('inkhub')

    def test_a_probe_that_reports_a_contact_selects_stock(self):
        # The held key, and the finger held on the glass: the override that
        # needs no network and no shell.
        self.choose('inkhub')
        self.executable(self.probe_name, 0)
        self.choose('stock')

    def test_probe_error_prefers_stock(self):
        # 3 is not in this list any more: it is the chooser's answer of
        # InkHub and has its own case below.
        for code in (2, 127, 139):
            with self.subTest(code=code):
                self.executable(self.probe_name, code)
                self.choose('stock')

    def test_a_one_start_request_is_stock_once_and_then_inkhub_again(self):
        # "Restart into reMarkable", 18 September 2026. InkHub is the default
        # at all times, so the request is one start of the stock software:
        # consumed by the start it was meant for, above the probe and above
        # both guards, and the preference is never written.
        next_boot = self.root / 'preferences/next-boot'
        next_boot.write_text('stock\n')
        result = self.choose('stock')
        self.assertIn('one start of the reMarkable software', result.stderr)
        self.assertFalse(next_boot.exists(), 'the request is consumed')
        self.assertEqual(self.startup(), 'inkhub\n', 'the default is never written')
        self.assertFalse((self.root / 'preferences/boot-count').exists(),
            'a start somebody asked for spends no count')
        self.choose('inkhub')
        # A request that says anything else is taken away and not obeyed.
        next_boot.write_text('rubbish\n')
        self.choose('inkhub')
        self.assertFalse(next_boot.exists())

    def test_a_chooser_answer_of_inkhub_is_honoured_from_a_stock_tree(self):
        # THE WAY BACK INTO InkHub WITH NO CABLE, and the whole reason the
        # probe was hoisted above the startup preference. The 3 arm sits
        # outside the model case and is written once, so it is asserted on
        # both boards; the reMarkable 1 cannot produce a 3 until its own
        # boot-key gains --chooser, and the arm is shared so that it will not
        # have to be written twice when it does.
        (self.root / 'preferences/startup').write_text('stock\n')
        self.executable(self.probe_name, 3)
        self.choose('inkhub')
        self.assertEqual(self.startup(), 'inkhub\n',
            'one boot of InkHub is not what the owner asked for')

    def test_a_chooser_answer_of_inkhub_over_a_failed_recheck_is_stock(self):
        # The payload is re-read at the moment of honouring rather than
        # trusted from the read taken before the probe ran: the chooser has
        # been alive for up to twenty seconds and the tree lives on /home.
        # The probe stub is what takes the payload away here, because that is
        # the only way to be a tree that was whole when the probe started and
        # is not when it answers.
        (self.root / 'preferences/startup').write_text('stock\n')
        p = self.root / 'bin' / self.probe_name
        p.write_text(f'#!/bin/sh\nchmod 600 {self.root}/bin/remarkable-session\nexit 3\n')
        p.chmod(0o700)
        result = self.choose('stock')
        self.assertIn('payload is not whole', result.stderr)
        self.assertEqual(self.startup(), 'stock\n', 'and nothing was written')

    def test_an_unknown_board_never_selects_inkhub(self):
        # Both tablets answer at the same address and the same key; the
        # model is what tells them apart, here as everywhere else.
        for model in ('Kobo Libra 2', 'reMarkable 3.0', ''):
            with self.subTest(model=model):
                self.model_file.write_bytes(model.encode() + b'\x00')
                self.choose('stock')

    def test_missing_install_files_prefer_stock(self):
        for name in ('remarkable-session', 'libra2-reader', self.probe_name):
            with self.subTest(name=name):
                p = self.root / 'bin' / name
                p.rename(str(p) + '.saved')
                self.choose('stock')
                Path(str(p) + '.saved').rename(p)
        (self.root / 'build-epoch').unlink()
        self.choose('stock')

    def test_missing_or_unknown_preference_prefers_stock(self):
        p = self.root / 'preferences/startup'
        for value in ('stock', '', 'typo', 'inkhub\nstock'):
            p.write_text(value)
            self.choose('stock')
        p.unlink()
        self.choose('stock')


class StartupChoiceOnTheSecondTablet(StartupChoice):
    """The reMarkable 2: no key to hold, so the glass and two guards are the
    way back."""
    model = 'reMarkable 2.0'
    probe_name = 'remarkable-boot-touch'

    def count(self):
        p = self.root / 'preferences/boot-count'
        return p.read_text().strip() if p.exists() else None

    def window(self):
        p = self.root / 'preferences/boot-window'
        return p.read_text() if p.exists() else None

    def test_a_probe_that_reports_no_contact_selects_inkhub(self):
        super().test_a_probe_that_reports_no_contact_selects_inkhub()
        self.assertEqual(self.count(), '1')

    def test_a_probe_that_reports_a_contact_selects_stock(self):
        super().test_a_probe_that_reports_a_contact_selects_stock()
        self.assertEqual(self.count(), '1',
            'a finger held is not a failed start and spends no count')

    def test_three_starts_without_a_session_hand_the_tablet_back(self):
        # THE NO-SSH WAY BACK. Each start raises the count; the session
        # clears it once a touch has been delivered to it (boot_count.rs). A
        # session that never gets there spends the count, and the fourth
        # boot is stock.
        for expected in ('1', '2', '3'):
            self.choose('inkhub')
            self.assertEqual(self.count(), expected)
        window = self.window()
        result = self.choose('stock')
        self.assertEqual(self.count(), '3', 'a stock boot does not raise it further')
        self.assertIn('did not reach a session', result.stderr)
        # THE FIRST GUARD THAT FIRES ENDS THE DECISION, so the window is not
        # consulted and not written: from here on this file stands still.
        self.assertEqual(self.window(), window)
        self.assertEqual(len([l for l in result.stderr.splitlines() if l.startswith('select:')]), 1,
            'exactly one reason line')
        for _ in range(2):
            self.choose('stock')
            self.assertEqual(self.window(), window)
        self.assertFalse((self.root / 'preferences/session-up').exists(),
            "the selector never writes the session mark: that is the session's")
        # And a session that did come up clears it, so the next boot
        # starts from nothing again.
        (self.root / 'preferences/boot-count').unlink()
        self.choose('inkhub')
        self.assertEqual(self.count(), '1')

    def test_a_count_that_is_there_and_is_not_a_number_is_spent(self):
        # A REVERSAL OF ROUND 1'S MERGED BEHAVIOUR, and deliberately: a
        # counter corrupted by a bad shutdown used to read as "never failed",
        # which threw the no-ssh way back away. A zero-byte file is exactly
        # what a power cut during the write leaves behind, which is why the
        # test that guards the read is -e and not -s.
        for junk in ('', 'three', '-2', '2 3'):
            with self.subTest(junk=junk):
                (self.root / 'preferences/boot-count').write_text(junk)
                result = self.choose('stock')
                self.assertIn('is not a number', result.stderr)
                self.assertEqual((self.root / 'preferences/boot-count').read_text(), junk,
                    'a stock boot writes nothing at all')

    def test_an_absent_counter_is_a_tablet_that_has_never_failed(self):
        # Absent stays 0: a fresh install has no counter and its first
        # InkHub boot must be allowed to start.
        self.assertIsNone(self.count())
        self.choose('inkhub')
        self.assertEqual(self.count(), '1')


class TheFingerHoldAndTheChooser(unittest.TestCase):
    """The reMarkable 2's probe above the startup preference, and the four
    answers select.sh reads from it.

    HALF OF THESE RUN ON A TREE WHOSE startup READS stock, which is the whole
    point of the hoist: a held finger is answered before select.sh has read
    the preference at all, so the question is the same from a stock-selected
    tablet and from an InkHub-selected one.
    """

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / 'root'
        self.state = Path(self.tmp.name) / 'state'
        self.model_file = Path(self.tmp.name) / 'model'
        self.model_file.write_bytes(b'reMarkable 2.0\x00')
        self.argv = Path(self.tmp.name) / 'probe-argv'
        (self.root / 'bin').mkdir(parents=True)
        (self.root / 'preferences').mkdir()
        (self.root / 'build-epoch').write_text('123\n')
        for name in ('remarkable-session', 'libra2-reader'):
            p = self.root / 'bin' / name
            p.write_text('#!/bin/sh\nexit 0\n')
            p.chmod(0o700)
        self.probe(1)
        self.chooser()
        (self.root / 'chooser.pgm').write_text('P5 not really\n')

    def probe(self, code):
        """The boot probe, which records what select.sh handed it."""
        p = self.root / 'bin/remarkable-boot-touch'
        p.write_text(f'#!/bin/sh\nprintf "%s\\n" "$*" > {self.argv}\nexit {code}\n')
        p.chmod(0o700)

    def chooser(self, present=True):
        p = self.root / 'bin/remarkable-boot-chooser'
        if not present:
            p.unlink(missing_ok=True)
            return
        p.write_text('#!/bin/sh\nexit 0\n')
        p.chmod(0o700)

    def selected(self, value):
        (self.root / 'preferences/startup').write_text(f'{value}\n')

    def startup(self):
        p = self.root / 'preferences/startup'
        return p.read_text() if p.exists() else None

    def guards(self):
        """Both guard files, byte for byte, or None where there is none."""
        out = []
        for name in ('boot-count', 'boot-window', 'session-up'):
            p = self.root / 'preferences' / name
            out.append(p.read_bytes() if p.exists() else None)
        return out

    def choose(self, expected):
        result = subprocess.run(['sh', str(SCRIPT)], env=dict(os.environ,
            INKHUB_REMARKABLE_ROOT=str(self.root), INKHUB_STARTUP_STATE=str(self.state),
            INKHUB_MODEL_FILE=str(self.model_file)),
            text=True, capture_output=True, check=True)
        self.assertEqual(result.stdout.strip(), expected, result.stderr)
        self.assertEqual((self.state / 'inkhub').exists(), expected == 'inkhub')
        return result

    def part_filled_window(self):
        """A window with something in it, so that "unchanged" means something."""
        (self.root / 'preferences/boot-window').write_text('1700000000 2 1700000600\n')

    def test_the_chooser_and_its_picture_are_passed_together(self):
        self.selected('stock')
        self.choose('stock')
        self.assertEqual(self.argv.read_text().strip(),
            f'--chooser {self.root}/bin/remarkable-boot-chooser '
            f'--chooser-asset {self.root}/chooser.pgm')

    def test_a_tree_with_no_chooser_runs_the_probe_with_no_arguments(self):
        # A missing chooser is not a refusal; it is the old answer, and the
        # asset is not passed on its own because half a pair is a chooser
        # that would meet its own missing-asset rule.
        self.chooser(present=False)
        self.selected('stock')
        self.choose('stock')
        self.assertEqual(self.argv.read_text().strip(), '')

    def test_the_asset_is_passed_even_when_it_is_not_there(self):
        # What a missing asset means is the chooser's to say and not this
        # script's: it prints its line and exits 0, which is stock.
        (self.root / 'chooser.pgm').unlink()
        self.selected('inkhub')
        self.choose('inkhub')
        self.assertIn('--chooser-asset', self.argv.read_text())

    def test_every_chooser_answer_on_both_trees_leaves_both_guards_alone(self):
        # THE ORDERING, WHICH IS THE PROPERTY THE WAYS BACK REST ON. A boot
        # somebody answered by hand is the last boot that should spend the
        # counter that exists to overrule him, and a finger-held boot that
        # spent the window would pin the tablet to stock for two hours after
        # the finger came off.
        for selected in ('inkhub', 'stock'):
            for count in ('0', '1', '2'):
                for code, expected in ((3, 'inkhub'), (0, 'stock'), (2, 'stock')):
                    with self.subTest(selected=selected, count=count, code=code):
                        self.selected(selected)
                        (self.root / 'preferences/boot-count').write_text(f'{count}\n')
                        self.part_filled_window()
                        before = self.guards()
                        self.probe(code)
                        self.choose(expected)
                        self.assertEqual(self.guards(), before,
                            'neither guard file is read, incremented or removed')
                        if code == 3:
                            self.assertEqual(self.startup(), 'inkhub\n')
                        else:
                            self.assertEqual(self.startup(), f'{selected}\n',
                                'the expiry default and the stock tile leave the same tablet')

    def test_a_missing_probe_is_stock_on_every_boot_and_writes_nothing(self):
        # AFTER THE HOIST THIS IS WORSE THAN AN OMISSION, which is why the
        # probe is in the payload manifest, in stage() and in install.sh: a
        # payload without it installs cleanly onto a tablet that can then
        # never select InkHub again except over the cable.
        for selected in ('inkhub', 'stock'):
            for count in ('0', '1', '2'):
                with self.subTest(selected=selected, count=count):
                    self.selected(selected)
                    (self.root / 'preferences/boot-count').write_text(f'{count}\n')
                    self.part_filled_window()
                    before = self.guards()
                    (self.root / 'bin/remarkable-boot-touch').unlink()
                    self.choose('stock')
                    self.assertEqual(self.guards(), before)
                    self.probe(1)

    def test_no_contact_still_reaches_the_merged_guard_on_both_trees(self):
        # THE ASSERTION THAT KEEPS 1 AND 3 APART. Exit 1 is the ordinary boot
        # and it is the only way into the preference and the counter that
        # exists; exit 3 is the boot somebody answered.
        self.selected('inkhub')
        self.probe(1)
        self.choose('inkhub')
        self.assertEqual((self.root / 'preferences/boot-count').read_text(), '1\n')
        # And on a stock-selected tree the same 1 chooses stock and writes
        # nothing whatever.
        self.selected('stock')
        (self.root / 'preferences/boot-count').unlink()
        (self.root / 'preferences/boot-window').unlink()
        self.choose('stock')
        self.assertFalse((self.root / 'preferences/boot-count').exists())
        self.assertFalse((self.root / 'preferences/boot-window').exists())

    def test_the_preference_is_written_once_and_the_run_mark_with_it(self):
        self.selected('stock')
        self.probe(3)
        self.choose('inkhub')
        self.assertEqual(self.startup(), 'inkhub\n')
        stamp = (self.root / 'preferences/startup').stat().st_mtime_ns
        # A second boot answered the same way has nothing to write: the file
        # already says what the owner asked for.
        self.choose('inkhub')
        self.assertEqual(self.startup(), 'inkhub\n')
        self.assertEqual((self.root / 'preferences/startup').stat().st_mtime_ns, stamp,
            'byte for byte unchanged, because there is nothing to write')

    def test_a_chooser_answer_of_inkhub_over_a_failed_recheck_is_stock(self):
        self.selected('stock')
        # The probe stub empties build-epoch on its way to answering InkHub,
        # which is a tree that was whole when the question was drawn and is
        # not when it is answered.
        p = self.root / 'bin/remarkable-boot-touch'
        p.write_text(f'#!/bin/sh\n: > {self.root}/build-epoch\nexit 3\n')
        p.chmod(0o700)
        result = self.choose('stock')
        self.assertEqual(self.startup(), 'stock\n')
        self.assertEqual(len([l for l in result.stderr.splitlines() if l.startswith('select:')]), 1)
        self.assertEqual(self.guards(), [None, None, None])


class TheLoopWindow(TheFingerHoldAndTheChooser):
    """The second guard: it counts the loop and not the boots.

    A loop pass is a selection whose PREVIOUS selection produced no session
    that lived. An InkHub selection is not a failure, so three good boots in
    an afternoon fill nothing; four selections that each followed a session
    which never marked fill it, and the fifth chooses stock.
    """

    def setUp(self):
        super().setUp()
        self.selected('inkhub')
        self.probe(1)

    def session_lived(self):
        """What a session that was touched and stayed up past settle leaves."""
        (self.root / 'preferences/boot-count').unlink(missing_ok=True)
        (self.root / 'preferences/session-up').write_text(f'{int(time.time())}\n')

    def session_died_inside_settle(self):
        """Touched, so the counter is cleared, but never up long enough to
        mark: the selection after it scores a loop pass, and nothing about a
        short session is spared by this design."""
        (self.root / 'preferences/boot-count').unlink(missing_ok=True)

    def age_the_window(self, by=10000):
        start, count, last = (self.root / 'preferences/boot-window').read_text().split()
        (self.root / 'preferences/boot-window').write_text(
            f'{int(start) - by} {count} {last}\n')

    def parts(self):
        return (self.root / 'preferences/boot-window').read_text().split()

    def test_the_first_selection_opens_the_window_and_earns_nothing(self):
        self.choose('inkhub')
        start, count, last = self.parts()
        self.assertEqual(count, '0', 'there is no previous selection to judge')
        self.assertEqual(start, last)

    def test_four_dead_sessions_fill_it_and_the_fifth_selection_is_stock(self):
        for expected_count in ('0', '1', '2', '3'):
            self.choose('inkhub')
            self.assertEqual(self.parts()[1], expected_count)
            self.session_died_inside_settle()
        result = self.choose('stock')
        self.assertIn('produced no session that lived', result.stderr)
        self.assertEqual(self.parts()[1], '3', 'a stock boot writes nothing at all')
        self.assertEqual(len([l for l in result.stderr.splitlines() if l.startswith('select:')]), 1)

    def test_the_same_four_spread_past_the_window_choose_inkhub_every_time(self):
        # THE OTHER END OF THE NUMBER, and what makes it defensible: a tablet
        # put on stock by four short readings comes back to InkHub by itself
        # at the first selection after the window ends, with no ssh, no
        # finger and nothing to clear by hand.
        for _ in range(5):
            self.choose('inkhub')
            self.assertEqual(self.parts()[1], '0')
            self.session_died_inside_settle()
            self.age_the_window()

    def test_three_good_boots_in_an_afternoon_select_inkhub_every_time(self):
        for _ in range(3):
            self.choose('inkhub')
            self.assertEqual(self.parts()[1], '0',
                'a session that lived clears the window and opens a new one')
            self.session_lived()

    def test_a_mark_older_than_the_previous_selection_is_a_loop_pass(self):
        (self.root / 'preferences/session-up').write_text('1700000000\n')
        self.choose('inkhub')
        self.session_died_inside_settle()
        self.choose('inkhub')
        self.assertEqual(self.parts()[1], '1')

    def test_a_missing_mark_is_a_loop_pass(self):
        self.choose('inkhub')
        self.session_died_inside_settle()
        self.assertFalse((self.root / 'preferences/session-up').exists())
        self.choose('inkhub')
        self.assertEqual(self.parts()[1], '1')

    def test_a_clock_that_steps_neither_arms_it_nor_disarms_it(self):
        # timesyncd steps the clock once Wi-Fi joins, which is during the
        # session and therefore between one selection and the next.
        for what in ('a mark in the future', 'a window start in the future'):
            with self.subTest(what=what):
                (self.root / 'preferences/boot-window').unlink(missing_ok=True)
                (self.root / 'preferences/session-up').unlink(missing_ok=True)
                self.choose('inkhub')
                self.session_died_inside_settle()
                if what == 'a mark in the future':
                    (self.root / 'preferences/session-up').write_text(
                        f'{int(time.time()) + 90000}\n')
                else:
                    self.age_the_window(by=-90000)
                self.choose('inkhub')
                self.assertEqual(self.parts()[1], '0', 'a fresh window rather than a firing')

    def test_a_window_file_that_is_short_or_junk_opens_a_fresh_one(self):
        for text in ('', '1700000000\n', 'not a window at all\n', '1700000000 x 3\n'):
            with self.subTest(text=text):
                (self.root / 'preferences/boot-window').write_text(text)
                (self.root / 'preferences/boot-count').unlink(missing_ok=True)
                self.choose('inkhub')
                self.assertEqual(self.parts()[1], '0')

    def test_the_window_limit_and_the_window_are_driven_by_the_environment(self):
        # Which is how the tests move them rather than by fabricating epochs,
        # and it is not a new liberty: this file already drives select.sh
        # entirely by environment. No bench step moves either of them.
        result = subprocess.run(['sh', str(SCRIPT)], env=dict(os.environ,
            INKHUB_REMARKABLE_ROOT=str(self.root), INKHUB_STARTUP_STATE=str(self.state),
            INKHUB_MODEL_FILE=str(self.model_file), INKHUB_BOOT_WINDOW_LIMIT='1'),
            text=True, capture_output=True, check=True)
        self.assertEqual(result.stdout.strip(), 'inkhub')
        self.session_died_inside_settle()
        result = subprocess.run(['sh', str(SCRIPT)], env=dict(os.environ,
            INKHUB_REMARKABLE_ROOT=str(self.root), INKHUB_STARTUP_STATE=str(self.state),
            INKHUB_MODEL_FILE=str(self.model_file), INKHUB_BOOT_WINDOW_LIMIT='1'),
            text=True, capture_output=True, check=True)
        self.assertEqual(result.stdout.strip(), 'stock')
        self.assertIn('produced no session that lived', result.stderr)


class XochitlStartLimit(unittest.TestCase):
    """Every path that starts xochitl asks the same question first."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.bin = Path(self.tmp.name) / 'bin'
        self.bin.mkdir()
        self.uptime = Path(self.tmp.name) / 'uptime'
        self.uptime.write_text('4000.25 7000.00\n')
        self.stub('systemctl', 'case "$*" in *ActiveEnterTimestampMonotonic*) echo 3000000000;; '
                               '*NRestarts*) echo 0;; esac')
        self.stub('journalctl', 'exit 0')

    def stub(self, name, body):
        p = self.bin / name
        p.write_text(f'#!/bin/sh\n{body}\n')
        p.chmod(0o755)

    def run_starts(self, *args):
        return subprocess.run(['sh', str(STARTS), *args], text=True, capture_output=True,
            env=dict(os.environ, PATH=f'{self.bin}:' + os.environ['PATH'],
                     INKHUB_UPTIME_FILE=str(self.uptime)))

    def test_a_quiet_ten_minutes_allows_a_start(self):
        result = self.run_starts()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('0 start(s)', result.stdout)

    def test_one_start_in_the_window_still_allows_ours(self):
        self.stub('journalctl', 'echo "[ 3600.123456] tablet systemd[1]: Started xochitl."')
        result = self.run_starts()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('1 start(s)', result.stdout)

    def test_two_starts_in_the_window_refuse(self):
        self.stub('journalctl', 'echo "[ 3600.1] tablet systemd[1]: Started xochitl."; '
                                'echo "[ 3700.2] tablet systemd[1]: Started xochitl."')
        result = self.run_starts()
        self.assertEqual(result.returncode, 1)
        self.assertIn('refusing', result.stdout)
        self.assertIn('StartLimitBurst=4', result.stdout)

    def test_starts_older_than_the_window_do_not_count(self):
        self.stub('journalctl', 'echo "[ 3200.0] tablet systemd[1]: Started xochitl."; '
                                'echo "[ 3300.0] tablet systemd[1]: Started xochitl."')
        result = self.run_starts()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('0 start(s)', result.stdout)

    def test_a_crash_restart_counts_against_us(self):
        self.stub('systemctl', 'case "$*" in *ActiveEnterTimestampMonotonic*) echo 3900000000;; '
                               '*NRestarts*) echo 2;; esac')
        result = self.run_starts()
        self.assertEqual(result.returncode, 1, result.stdout)

    def test_the_first_ten_minutes_of_a_boot_count_the_boot_start(self):
        self.uptime.write_text('120.4 300.0\n')
        result = self.run_starts()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('1 start(s)', result.stdout)
        self.assertIn('boot start missing from the journal 1', result.stdout)

    def test_a_boot_where_xochitl_never_started_counts_no_phantom(self):
        # THE BUDGET THE RECOVERY PATH NEEDS. The compensating boot start
        # exists for a journal that lost the record; on an InkHub boot
        # xochitl genuinely never ran, and adding one there made the
        # first recovery of the boot count 1 instead of 0 and the second
        # refuse. ActiveEnterTimestampMonotonic of 0 is the proof that
        # the unit has never been active this boot.
        self.uptime.write_text('120.4 300.0\n')
        self.stub('systemctl', 'case "$*" in *ActiveEnterTimestampMonotonic*) echo 0;; '
                               '*NRestarts*) echo 0;; esac')
        result = self.run_starts()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('0 start(s)', result.stdout)
        self.assertIn('boot start missing from the journal 0', result.stdout)

    def test_count_only_prints_the_number(self):
        result = self.run_starts('--count')
        self.assertEqual(result.stdout.strip(), '0')

    def test_an_unreadable_uptime_is_an_error_rather_than_a_guess(self):
        self.uptime.write_text('not a number\n')
        result = self.run_starts()
        self.assertEqual(result.returncode, 3)


class DeployDryRun(unittest.TestCase):
    """The installer against a tablet that is a shell script."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.bin = Path(self.tmp.name) / 'bin'
        self.bin.mkdir()
        self.payload = Path(self.tmp.name) / 'payload'
        # THE FIXTURE IS BUILT FROM THE SCRIPT'S OWN MANIFEST, not from a
        # second copy of it. A payload list written out here drifted from
        # the one the installer checks the moment either grew, and the
        # drift showed up on the tablet rather than in this file.
        for entry in payload_manifest():
            if entry.endswith('/'):
                directory = self.payload / entry.rstrip('/')
                directory.mkdir(parents=True, exist_ok=True)
                (directory / 'staged').write_text('# staged\n')
            else:
                p = self.payload / entry
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text('#!/bin/sh\nexit 0\n')
        (self.payload / 'build-epoch').write_text('2000000000\n')
        self.fake_device('reMarkable 2.0')

    PROVED = dict(img='3.28.0.172', pretty='Codex Linux 5.8.203 (scarthgap)',
                  etc_version='20260827113527', kernel='5.4.70-v1.6.3-rm11x')

    def fake_device(self, model, fb='mxs-lcdif 260,23936 32 1040', wbf='1',
                    hwmon='/sys/class/hwmon/hwmon1', free='4000000', epoch='0',
                    home_device='/dev/mmcblk2p4', inkhub_active=False, selected='',
                    uboot_requests='', powerd_unit='no', powerd_conf='no', **firmware):
        """An ssh that answers the preflight the way the tablet did."""
        f = dict(self.PROVED, **firmware)
        active = '0' if inkhub_active else '1'
        (self.bin / 'ssh').write_text(f"""#!/bin/sh
while [ $# -gt 1 ]; do shift; done
command="$1"
printf '%s\\n' "$command" >> {self.tmp.name}/ssh.log
case "$command" in
*device-tree/model*) printf '{model}' ;;
*IMG_VERSION*) printf '{f["img"]}\\n' ;;
*PRETTY_NAME*) printf '{f["pretty"]}\\n' ;;
*/etc/version*) printf '{f["etc_version"]}\\n' ;;
*"uname -r"*) printf '{f["kernel"]}\\n' ;;
*/proc/mounts*) printf '{home_device}\\n' ;;
*graphics/fb0*) printf '%s\\n' {' '.join(fb.split())} ;;
*factory-reset-requested*) printf '{uboot_requests}' ;;
*uboot*) printf '{wbf}\\n' ;;
*sy7636a_temperature*) printf '{hwmon}\\n' ;;
*"df -k /home"*) printf '{free}\\n' ;;
*"command -v"*) exit 0 ;;
*inkhub-power.service*) printf '{powerd_unit}\\n' ;;
*preferences/power.conf*) printf '{powerd_conf}\\n' ;;
*preferences/startup*) printf '{selected}' ;;
*build-epoch*) printf '{epoch}\\n' ;;
*"is-active --quiet inkhub.service"*) exit {active} ;;
*) echo "FAKE SSH RAN: $command" >&2; exit 9 ;;
esac
""")
        (self.bin / 'ssh').chmod(0o755)

    def ssh_log(self):
        log = Path(self.tmp.name) / 'ssh.log'
        return log.read_text() if log.exists() else ''

    def deploy(self, *args):
        return subprocess.run(['bash', str(DEPLOY), '--dry-run', '--payload', str(self.payload), *args],
            text=True, capture_output=True, cwd=str(TOOLS.parent),
            env=dict(os.environ, PATH=f'{self.bin}:' + os.environ['PATH'],
                     INKHUB_SSH=str(self.bin / 'ssh')))

    def deploy_live(self, *args):
        """The same script without --dry-run, for the gates that refuse
        before they ever write. The fake tablet shouts if anything else
        reaches it."""
        return subprocess.run(['bash', str(DEPLOY), '--payload', str(self.payload), *args],
            text=True, capture_output=True, cwd=str(TOOLS.parent),
            env=dict(os.environ, PATH=f'{self.bin}:' + os.environ['PATH'],
                     INKHUB_SSH=str(self.bin / 'ssh')))

    def test_a_dry_run_install_writes_nothing_and_says_every_step(self):
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('model: reMarkable 2.0', result.stdout)
        self.assertIn('would back up the unit files', result.stdout)
        self.assertIn('would send the payload', result.stdout)
        self.assertIn('would run startup/install.sh', result.stdout)
        self.assertIn('--select inkhub', result.stdout)
        # The one staged file that is somebody else's release is weighed
        # against its pin before an install sends anything, and a dry run
        # says so rather than refusing on a fixture's stub.
        self.assertIn('would weigh the staged rclone and fastfetch against their own locks',
                      result.stdout)
        # Nothing was run on the tablet: the fake ssh says so loudly if a
        # write ever reaches it.
        self.assertNotIn('FAKE SSH RAN', result.stderr)

    def test_the_preflight_reports_power_management_and_names_the_step(self):
        """Round 7 stages the power set and the install still cannot start
        it: inkhub-power.service is BindsTo=inkhub.service and an install
        leaves stock selected. So the preflight says what the tablet has and
        what the one command is, on every action including the ways back."""
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('power management: inkhub-power.service installed: no', result.stdout)
        self.assertIn('preferences/power.conf: no', result.stdout)
        self.assertIn('startup/install-power.sh', result.stdout)
        self.assertIn('both timers start at Never', result.stdout)
        # A tablet that already has it is told so and not told again how.
        self.fake_device('reMarkable 2.0', powerd_unit='yes', powerd_conf='yes')
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('inkhub-power.service installed: yes', result.stdout)
        self.assertNotIn('to turn it on', result.stdout)

    def test_rclones_licence_travels_with_the_binary(self):
        """The payload ships somebody else's MIT-licensed release, so the
        licence and the README are in the manifest beside it: a payload
        without them is a refusal rather than a quiet omission."""
        manifest = payload_manifest()
        for entry in ('bin/rclone', 'licences/LICENCE-rclone',
                      'licences/README-rclone.txt'):
            self.assertIn(entry, manifest)
        # And the check is the manifest's own: remove one and the
        # installer refuses before it reaches the tablet.
        (self.payload / 'licences/LICENCE-rclone').unlink()
        result = self.deploy()
        self.assertEqual(result.returncode, 2, result.stdout)
        self.assertIn('missing', result.stdout)
        self.assertIn('licences/LICENCE-rclone', result.stdout)

    def test_fastfetchs_licence_and_its_two_files_travel_with_the_binary(self):
        """fastfetch is somebody else's MIT-licensed release, so its licence
        is in the manifest beside it, and so are the two files it cannot
        answer without: the config that says what may print and the logo it
        prints beside it. A payload without any of them is a refusal rather
        than a quiet omission - a terminal that answers `fastfetch` with
        reMarkable's own os-release would be the one false line on the page."""
        manifest = payload_manifest()
        for entry in ('bin/fastfetch', 'licences/LICENCE-fastfetch',
                      'share/fastfetch/config.jsonc', 'share/fastfetch/logo.txt',
                      'share/fastfetch/build.txt'):
            self.assertIn(entry, manifest)
        for entry in ('licences/LICENCE-fastfetch', 'share/fastfetch/config.jsonc',
                      'share/fastfetch/logo.txt', 'share/fastfetch/build.txt'):
            (self.payload / entry).unlink()
            result = self.deploy()
            self.assertEqual(result.returncode, 2, result.stdout)
            self.assertIn('missing', result.stdout)
            self.assertIn(entry, result.stdout)
            (self.payload / entry).write_text('# staged\n')

    def test_both_upstream_binaries_are_pinned_by_a_lock_of_their_own(self):
        """The two files under bin/ that were fetched rather than built. Each
        has a lock with the release, the archive's checksum and the binary's,
        and the binary's is what the deploy weighs at stage and again at
        install: the archive is long gone by then."""
        for lock, prefix in (('rclone.lock', 'RCLONE'), ('fastfetch.lock', 'FASTFETCH')):
            text = (TOOLS.parent / 'mainline' / lock).read_text()
            keys = dict(line.split('=', 1) for line in text.splitlines()
                        if line and not line.startswith('#') and '=' in line)
            self.assertIn(f'{prefix}_VERSION', keys, lock)
            for key in (f'{prefix}_SHA256', f'{prefix}_BINARY_SHA256'):
                self.assertIn(key, keys, lock)
                self.assertRegex(keys[key], r'^[0-9a-f]{64}$', f'{lock}: {key}')

    def test_an_install_refuses_a_binary_that_is_not_what_the_lock_pins(self):
        """And the gate is reached before anything leaves for the tablet. The
        fixture's bin/ holds stubs, so the first of the two weighings refuses
        and says which lock it read."""
        result = self.deploy_live()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn('is sha256', result.stdout)
        self.assertIn('mainline/rclone.lock pins', result.stdout)
        self.assertNotIn('FAKE SSH RAN', result.stderr)

    def test_the_other_tablet_at_the_same_address_is_refused(self):
        self.fake_device('reMarkable 1.0')
        result = self.deploy()
        self.assertEqual(result.returncode, 2)
        self.assertIn('reMarkable 2.0 only', result.stdout)

    def test_an_unproved_panel_geometry_is_refused(self):
        self.fake_device('reMarkable 2.0', fb='mxc_epdc_fb 1404,1872 16 2808')
        result = self.deploy()
        self.assertEqual(result.returncode, 2)
        self.assertIn('not the geometry the display was proved on', result.stdout)

    def test_two_waveform_files_or_none_are_refused(self):
        for count in ('0', '2'):
            with self.subTest(count=count):
                self.fake_device('reMarkable 2.0', wbf=count)
                result = self.deploy()
                self.assertEqual(result.returncode, 2)
                self.assertIn('exactly one .wbf', result.stdout)

    def test_a_missing_sy7636a_is_refused(self):
        self.fake_device('reMarkable 2.0', hwmon='')
        result = self.deploy()
        self.assertEqual(result.returncode, 2)
        self.assertIn('sy7636a_temperature', result.stdout)

    def test_a_full_home_partition_is_refused(self):
        self.fake_device('reMarkable 2.0', free='100000')
        result = self.deploy()
        self.assertEqual(result.returncode, 2)
        self.assertIn('512 MB free', result.stdout)

    def test_a_newer_build_on_the_tablet_needs_force(self):
        self.fake_device('reMarkable 2.0', epoch='2100000000')
        result = self.deploy()
        self.assertEqual(result.returncode, 2)
        self.assertIn('--force', result.stdout)
        forced = self.deploy('--force')
        self.assertEqual(forced.returncode, 0, forced.stdout + forced.stderr)

    def test_install_never_selects_inkhub(self):
        result = self.deploy()
        self.assertNotIn("startup=inkhub", result.stdout)
        self.assertIn('stock', result.stdout)

    def test_select_stock_puts_the_panel_and_the_clock_back_first(self):
        result = self.deploy('--select', 'stock')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('remarkable2-fb-neutral --governor ondemand', result.stdout)
        self.assertIn('xochitl-starts.sh', result.stdout)
        self.assertIn('systemctl start xochitl.service', result.stdout)

    def test_select_inkhub_is_a_step_of_its_own_and_does_not_reboot_by_itself(self):
        result = self.deploy('--select', 'inkhub')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("printf 'inkhub", result.stdout)
        self.assertNotIn('systemctl reboot', result.stdout)
        with_reboot = self.deploy('--select', 'inkhub', '--reboot')
        self.assertIn('systemctl reboot', with_reboot.stdout)

    def test_a_payload_that_is_not_there_is_named(self):
        (self.payload / 'bin/remarkable-session').unlink()
        result = self.deploy()
        self.assertEqual(result.returncode, 2)
        self.assertIn('missing', result.stdout)

    def test_every_piece_of_the_payload_is_named_when_it_is_missing(self):
        # Not a sample of it. A staging step that quietly forgot one file
        # is the failure this catches, and the only way to catch it for
        # all of them is to ask for all of them.
        for entry in payload_manifest():
            with self.subTest(entry=entry):
                path = self.payload / entry.rstrip('/')
                saved = Path(str(path) + '.saved')
                path.rename(saved)
                result = self.deploy()
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn(f'missing {self.payload}/{entry}\n', result.stdout)
                self.assertIn('--stage first', result.stdout)
                saved.rename(path)

    def test_a_directory_in_the_payload_that_is_empty_is_missing_too(self):
        # fonts/, engine-data/ and dictionary/ are staged as whole trees,
        # and an empty one is the shape a half-finished copy leaves. A
        # bare `test -e` reads that as present.
        for entry in [e for e in payload_manifest() if e.endswith('/')]:
            with self.subTest(entry=entry):
                directory = self.payload / entry.rstrip('/')
                saved = Path(str(directory) + '.saved')
                directory.rename(saved)
                directory.mkdir()
                result = self.deploy()
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn(f'missing {self.payload}/{entry}\n', result.stdout)
                directory.rmdir()
                saved.rename(directory)

    def deploy_live(self, *args):
        """The same script without --dry-run, for the steps that refuse
        before they ever write. The fake tablet shouts if anything else
        reaches it."""
        return subprocess.run(['bash', str(DEPLOY), '--payload', str(self.payload), *args],
            text=True, capture_output=True, cwd=str(TOOLS.parent),
            env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                     INKHUB_SSH=str(self.bin / 'ssh')))

    def test_a_way_back_does_not_need_a_payload(self):
        # THE REFUSAL THAT BLOCKED THE FIRST AND FOURTH WAYS BACK. The
        # epoch gate lived in the preflight, which --select, --rollback
        # and --uninstall all run; with no staged payload the comparison
        # read 0 against the tablet's epoch and refused, so a fresh
        # clone, a second laptop or a cleaned out/ could not put a stuck
        # tablet back on stock.
        self.fake_device('reMarkable 2.0', epoch='2100000000')
        for args in (('--select', 'stock'), ('--uninstall'), ('--rollback', '1758000000')):
            with self.subTest(args=args):
                result = subprocess.run(
                    ['bash', str(DEPLOY), '--dry-run', '--payload', '/nowhere/at/all',
                     *([args] if isinstance(args, str) else args)],
                    text=True, capture_output=True, cwd=str(TOOLS.parent),
                    env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                             INKHUB_SSH=str(self.bin / 'ssh')))
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertNotIn('newer build', result.stdout)
        # And the gate is still there for the install, which is the one
        # thing it was ever about.
        self.assertEqual(self.deploy().returncode, 2)

    def way_back(self, *args):
        return subprocess.run(
            ['bash', str(DEPLOY), '--dry-run', '--payload', '/nowhere/at/all', *args],
            text=True, capture_output=True, cwd=str(TOOLS.parent),
            env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                     INKHUB_SSH=str(self.bin / 'ssh')))

    def test_a_way_back_is_not_gated_on_what_an_install_needs(self):
        # THE SHAPE OF THE FAULT, IN EVERY PLACE IT WAS LEFT. A tablet
        # whose InkHub session died before it configured the panel reads
        # the mxsfb probe default from fb0; a /home that InkHub filled
        # with books is under the install's 512 MB; an OTA moves the
        # firmware and can take the waveform file's name with it. None of
        # that is a reason to refuse to write six bytes saying the next
        # boot is stock, and every one of those refusals used to fire
        # before the write.
        self.fake_device('reMarkable 2.0', fb='mxs-lcdif 1872,1404 16 3744', wbf='0',
                         hwmon='', free='100000', epoch='2100000000', img='3.29.0.1')
        for args in (('--select', 'stock'), ('--uninstall',), ('--rollback', '1758000000')):
            with self.subTest(args=args):
                result = self.way_back(*args)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                for refusal in ('REFUSED: this is not the firmware',
                                'REFUSED: fb0 is not the geometry',
                                'REFUSED: expected exactly one .wbf',
                                'REFUSED: no hwmon',
                                'REFUSED: less than 512 MB',
                                'REFUSED: the tablet carries a newer build'):
                    self.assertNotIn(refusal, result.stdout)
                self.assertIn('WARNING', result.stdout)
        # The install still answers for every one of them.
        install = self.deploy()
        self.assertEqual(install.returncode, 2)
        self.assertIn('not the firmware', install.stdout)

    def test_an_install_over_a_selected_inkhub_stops_before_the_backup(self):
        # install.sh refuses this too, but by the time it runs the backup
        # has moved bin/ and startup/ aside and the payload has replaced
        # them: new binaries, the unit files that were already here, and
        # InkHub still selected for the next boot.
        self.fake_device('reMarkable 2.0', selected='inkhub\n')
        result = self.deploy()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn('REFUSED: InkHub is selected', result.stdout)
        self.assertIn('--select stock', result.stdout)
        self.assertNotIn('would back up', result.stdout)
        # And a way back over the same tablet is exactly what it asks for.
        self.assertEqual(self.way_back('--select', 'stock').returncode, 0)

    def test_a_pending_factory_reset_or_luks_request_refuses_the_install(self):
        # /usr/sbin/factory-reset runs `mkfs.ext4 -F /dev/mmcblk2p4` on
        # the next boot when the first flag is there, and turns that
        # partition into a LUKS container when the second is. Both were
        # read on the tablet on 16 September 2026 and neither was there.
        for flag in ('/var/lib/uboot/factory-reset-requested',
                     '/var/lib/uboot/enable-disk-encryption'):
            with self.subTest(flag=flag):
                self.fake_device('reMarkable 2.0', uboot_requests=' ' + flag)
                result = self.deploy()
                self.assertEqual(result.returncode, 2, result.stdout)
                self.assertIn(flag, result.stdout)
                self.assertIn('REFUSED', result.stdout)
                # A way back says it and carries on; the tablet still has
                # to be able to come home before that boot.
                back = self.way_back('--select', 'stock')
                self.assertEqual(back.returncode, 0, back.stdout + back.stderr)
                self.assertIn(flag, back.stdout)

    def test_the_firmware_the_port_was_proved_on_is_compared_not_printed(self):
        # An OTA replaces the rootfs slot: the geometry, the waveform
        # name and the way /home is mounted are all facts about one
        # build, and none of that announces itself.
        self.fake_device('reMarkable 2.0', img='3.29.0.1')
        result = self.deploy()
        self.assertEqual(result.returncode, 2)
        self.assertIn('not the firmware the reMarkable 2 port was proved on', result.stdout)
        self.assertIn('3.28.0.172', result.stdout)
        self.assertIn('3.29.0.1', result.stdout)
        forced = self.deploy('--force')
        self.assertEqual(forced.returncode, 0, forced.stdout + forced.stderr)
        self.assertIn('WARNING: the firmware is not the one', forced.stdout)
        # A way back never has to answer for the firmware either.
        self.assertEqual(self.deploy('--select', 'stock').returncode, 0)

    def test_a_kernel_or_an_etc_version_that_moved_is_refused_too(self):
        for field, value in [('kernel', '5.4.70-v1.6.4-rm11x'),
                             ('etc_version', '20261101000000'),
                             ('pretty', 'Codex Linux 5.9.0 (scarthgap)')]:
            with self.subTest(field=field):
                self.fake_device('reMarkable 2.0', **{field: value})
                result = self.deploy()
                self.assertEqual(result.returncode, 2, result.stdout)
                self.assertIn('not the firmware', result.stdout)

    def test_select_stock_walks_proc_before_the_helper_and_never_masks_the_stop(self):
        result = self.deploy('--select', 'stock')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        script = result.stdout
        self.assertIn('fb-holders.sh', script)
        self.assertIn('REFUSED before the neutral helper', script)
        self.assertIn('NOT starting xochitl', script)
        self.assertNotIn('systemctl stop inkhub.service 2>/dev/null || true', script,
            'a stop that did not happen is the one case a live TCON is still on the ring')
        # The preference is written before anything can go wrong below it.
        self.assertLess(script.index("printf 'stock"), script.index('fb-holders.sh'))
        self.assertLess(script.index('fb-holders.sh'), script.index('remarkable2-fb-neutral'))

    def test_rollback_checks_the_backup_before_it_removes_the_live_tree(self):
        # The first install of all makes a rollback directory holding
        # etc.tar and nothing else; rolling back to it used to remove
        # bin/ and startup/ and then fail at the copy.
        result = self.deploy('--rollback', '1758000000')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        script = result.stdout
        self.assertIn('does not carry both bin/ and startup/', script)
        self.assertLess(script.index('REFUSED'), script.index('rm -rf'))

    def test_uninstall_puts_the_panel_back_before_it_removes_anything(self):
        result = self.deploy('--uninstall')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        script = result.stdout
        self.assertIn('would put the panel, the clock and xochitl back', script)
        self.assertLess(script.index('remarkable2-fb-neutral'), script.index('startup/uninstall.sh'))

    def test_uninstall_refuses_while_a_session_is_running(self):
        self.fake_device('reMarkable 2.0', inkhub_active=True)
        result = self.deploy_live('--uninstall')
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn('inkhub.service is running', result.stdout)
        self.assertIn('--select stock', result.stdout)
        self.assertNotIn('uninstall.sh', self.ssh_log())

    def test_the_verify_step_asks_the_tablet_only_what_it_can_answer(self):
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn('systemd-analyze', result.stdout,
            'there is no systemd-analyze on this tablet, and the install aborted on it')
        self.assertIn('daemon-reload', result.stdout)
        self.assertIn('LoadState', result.stdout)
        self.assertIn('--pipe', result.stdout)
        self.assertIn('read its report', result.stdout)

    def test_uninstall_and_rollback_say_what_they_would_do(self):
        result = self.deploy('--uninstall')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('would run startup/uninstall.sh', result.stdout)
        rolled = self.deploy('--rollback', '1758000000')
        self.assertEqual(rolled.returncode, 0, rolled.stdout + rolled.stderr)
        self.assertIn('rollback-1758000000', rolled.stdout)
        bad = self.deploy('--rollback', 'yesterday')
        self.assertEqual(bad.returncode, 2)


# ---------------------------------------------------------------------
# The unit files, off the tablet
# ---------------------------------------------------------------------


class PayloadParity(unittest.TestCase):
    """What the reMarkable 2 payload carries, and what it must not.

    The reMarkable 1's tree is the reference (docs/platform-sdk.md, "The
    reMarkable 2 payload"). Round 1 staged eleven files; the difference
    between that and the whole tree was a session with no fonts, no
    engine data, no dictionary and none of the helpers Home and Settings
    call."""

    def setUp(self):
        self.manifest = payload_manifest()

    def test_stage_reads_the_isolated_build_checkout(self):
        script = DEPLOY.read_text()
        self.assertIn('INKHUB_BUILD_CHECKOUT:-$HOME/build/inkhub-remarkable', script)
        self.assertIn('local target="$build_checkout/mainline/', script)
        self.assertNotIn("local target='build/libra2-linux/", script)

    def test_the_session_the_reader_and_the_twelve_apps_are_staged(self):
        for name in ('remarkable-session', 'libra2-reader', 'libra2-2048', 'libra2-blocks',
                     'libra2-calculator', 'libra2-chess', 'libra2-files', 'libra2-fiveletters',
                     'libra2-minesweeper', 'libra2-notes', 'libra2-pomodoro', 'libra2-solitaire',
                     'libra2-stats', 'libra2-sudoku'):
            self.assertIn(f'bin/{name}', self.manifest)

    def test_localsend_is_staged_and_is_built_for_this_target(self):
        # The thirteenth row of My Apps, and the one the payload forgot.
        # applications.rs lists LocalSend under Tools and gates it on the
        # binary being a file, so a payload without it loses the row in
        # silence rather than failing. Two halves, and neither on its own
        # puts the row back: the build has to produce the binary and the
        # manifest has to carry it.
        self.assertIn('bin/libra2-localsend', self.manifest)
        build = (TOOLS / 'remarkable-build.sh').read_text()
        self.assertIn('-p libra2-localsend', build,
            'tools/remarkable-build.sh must build LocalSend for armv7 beside the twelve apps')
        self.assertIn('--profile fast', build)
        # And the stage has to copy it off the build host with them: the
        # manifest alone would only turn the absence into a refusal.
        stage = DEPLOY.read_text().split('\nstage() {', 1)[1].split('\nrequire_payload() {', 1)[0]
        self.assertIn('libra2-localsend', stage)

    def test_the_boot_capture_is_built_and_staged_beside_the_session(self):
        # The session starts bin/remarkable-touch-capture as its very first
        # act and says one line and carries on when it is not there, which is
        # right for a diagnostic and is also how it would go missing in
        # silence: a payload without it answers the bench's question with an
        # empty file for ever. Three halves, and none of them alone puts it on
        # the tablet.
        self.assertIn('bin/remarkable-touch-capture', self.manifest)
        build = (TOOLS / 'remarkable-build.sh').read_text()
        self.assertIn('--bin remarkable-touch-capture', build,
            'tools/remarkable-build.sh must build the boot capture for armv7')
        stage = DEPLOY.read_text().split('\nstage() {', 1)[1]
        self.assertIn('remarkable-touch-capture', stage,
            'the stage must copy it off the build host with the session')

    def test_the_cloud_folder_is_staged_and_its_checksum_is_pinned(self):
        # The Kobo mounts rclone as an optional card image; a port stages
        # the binary. The launcher draws the Settings entry from that
        # file being there, so a payload without it loses the page in
        # silence, which is exactly what happened to LocalSend's row.
        self.assertIn('bin/rclone', self.manifest)
        build = (TOOLS / 'remarkable-build.sh').read_text()
        self.assertIn('remarkable-cloud-assets.sh', build,
            'tools/remarkable-build.sh must fetch the pinned rclone release')
        stage = DEPLOY.read_text().split('\nstage() {', 1)[1].split('\nverify_rclone() {', 1)[0]
        self.assertIn('out/remarkable-cloud-assets/rclone', stage)
        self.assertIn('verify_rclone', stage)
        # AND THE PIN IS A COMMITTED FACT, not a file the fetch wrote
        # about itself: the archive is gone by the time anything is
        # staged, so what the stage can weigh is the binary.
        lock = (ROOT / 'mainline' / 'rclone.lock').read_text()
        self.assertIn('RCLONE_VERSION=1.75.1', lock)
        self.assertRegex(lock, r'RCLONE_BINARY_SHA256=[0-9a-f]{64}')
        self.assertRegex(lock, r'RCLONE_SHA256=[0-9a-f]{64}')

    def test_no_app_is_staged_without_the_asset_that_makes_it_appear(self):
        # applications.rs gates Chess on app-assets/libra2-chess/gnuchess
        # and Five letters on app-assets/libra2-fiveletters/words.txt. A
        # binary without its asset vanishes from My Apps, which reads as
        # a build failure rather than an absence.
        self.assertIn('bin/libra2-chess', self.manifest)
        self.assertIn('app-assets/libra2-chess/gnuchess', self.manifest)
        self.assertIn('bin/libra2-fiveletters', self.manifest)
        self.assertIn('app-assets/libra2-fiveletters/words.txt', self.manifest)

    def test_every_helper_wrapper_is_staged_beside_the_script_it_execs(self):
        for wrapper, helper in (('remarkable-opds', 'libra2-opds'),
                                ('remarkable-sync', 'libra2-sync'),
                                ('remarkable-share', 'libra2-share-wifi'),
                                ('remarkable-calibre', 'libra2-calibre'),
                                ('remarkable-weather', 'libra2-weather')):
            with self.subTest(wrapper=wrapper):
                self.assertIn(f'bin/{wrapper}', self.manifest)
                self.assertIn(f'bin/{helper}', self.manifest)
        # The three the wrappers name that are not shell at all.
        for name in ('curl', 'dufs', 'libra2-calibred', 'remarkable-resolve',
                     'remarkable-usb-share', 'remarkable-weather-curl'):
            self.assertIn(f'bin/{name}', self.manifest)

    def test_the_readers_data_and_the_four_layouts_are_staged(self):
        for entry in ('fonts/', 'fonts/fallback/', 'engine-data/', 'engine-data/hyph/',
                      'dictionary/', 'share/', 'opds.conf', 'calibre.conf', 'share.conf',
                      'sync.conf', 'os-name', 'app-manifests/reader/app.conf',
                      'app-manifests/reader/libra2-reader'):
            self.assertIn(entry, self.manifest)

    def test_the_splash_ships_because_nothing_else_can_draw_one(self):
        # On this board there is no controller until the session's own
        # software TCON is up, so no init script, no bootloader and no
        # ExecStartPre can put anything on the glass: the session draws
        # the splash itself as its very first drive. Three halves, and
        # none of them alone puts a picture on the glass - the asset has
        # to be composed for THIS panel, the manifest has to carry it, and
        # the stage has to copy it.
        self.assertIn('splash.pgm', self.manifest)
        assets = (TOOLS / 'remarkable-payload-assets.sh').read_text()
        self.assertIn('gen-splash.py', assets,
            'the payload assets script must compose the splash')
        self.assertIn('--panel 1404x1872', assets,
            'this panel is 1404x1872 and a picture of the Kobo would be refused')
        stage = DEPLOY.read_text().split('\nstage() {', 1)[1].split('\nrequire_payload() {', 1)[0]
        self.assertIn('splash.pgm', stage)
        # And the session is the thing that draws it.
        session = (TOOLS.parent / 'mainline/src/libra2-launcher2/libra2-launcher'
                   / 'examples/remarkable-session.rs').read_text()
        self.assertIn('splash.pgm', session,
            'the session must name the asset it draws before it builds the UI')

    def test_the_package_worker_ships_with_its_verifier_and_its_trust(self):
        for entry in ('startup/package-worker', 'bin/minisign',
                      'package-keys/primary.pub', 'package-keys/reserve.pub'):
            self.assertIn(entry, self.manifest)

    def test_the_remarkable_one_helpers_never_ship_on_this_board(self):
        # remarkable-boot-key reads a LEFT page key this board does not
        # have; remarkable-display-init takes the panel from stock, which
        # is meaningless where the session drives it.
        for name in ('bin/remarkable-boot-key', 'bin/remarkable-display-init'):
            self.assertNotIn(name, self.manifest)
        # And the reMarkable 1's own three units, which install.sh picks
        # only under its 'reMarkable 1.0' arm. The .rm2 variants beside
        # them are the ones this board gets.
        for name in ('startup/inkhub.service', 'startup/inkhub-stock-recovery.service'):
            self.assertNotIn(name, self.manifest)
        self.assertIn('startup/inkhub.service.rm2', self.manifest)
        self.assertIn('startup/inkhub-stock-recovery.service.rm2', self.manifest)

    def test_the_power_set_ships_whole_now_that_powerd_has_its_fixture(self):
        # Round 7. powerd carries the max77818 fixture
        # (tests/powerd/test_core.c, test_remarkable2_power), so the
        # daemon, its request client and the four startup files travel
        # with everything else. Half a power set is worse than none:
        # install-power.sh refuses without the binaries and powerd execs
        # power-off.sh, so they go together or the manifest says so.
        for name in ('bin/libra2-powerd', 'bin/remarkable-power-request',
                     'startup/install-power.sh', 'startup/power-policy.sh',
                     'startup/power-off.sh', 'startup/inkhub-power.service'):
            self.assertIn(name, self.manifest)
        # And the stage copies all six, rather than the manifest turning
        # a forgotten cp into a refusal on the tablet.
        stage = DEPLOY.read_text().split('\nstage() {', 1)[1].split('\nrequire_payload() {', 1)[0]
        for name in ('libra2-powerd', 'remarkable-power-request', 'install-power.sh',
                     'power-policy.sh', 'power-off.sh', 'inkhub-power.service'):
            self.assertIn(name, stage, f'stage() does not copy {name}')
        # powerd execs the poweroff command, so it is a program on both
        # sides of the wire: in the staged tree and on the tablet.
        self.assertIn('chmod 755 "$startup/power-off.sh"', stage)
        self.assertIn('startup/power-off.sh', DEPLOY.read_text().split('install_payload() {', 1)[1])

    def test_the_package_supervisor_is_required_and_staged(self):
        stage = DEPLOY.read_text().split('\nstage() {', 1)[1].split('\nrequire_payload() {', 1)[0]
        for name in ('package-apply.sh', 'package-finish.sh', 'stock-updates.sh'):
            self.assertIn('startup/' + name, self.manifest)
            self.assertIn('tools/remarkable-startup/' + name, stage)

    def test_both_model_gates_accept_this_board(self):
        # install-power.sh:4 and power-policy.sh:8 refused every model
        # but the reMarkable 1 until round 7, which is why the rows on
        # Energy saving and privacy were dead to a tap. The client the
        # daemon asks the session through had the same gate.
        for name in ('install-power.sh', 'power-policy.sh'):
            text = (STARTUP / name).read_text()
            with self.subTest(script=name):
                self.assertIn("'reMarkable 1.0'|'reMarkable 2.0'", text)
                self.assertNotIn("= 'reMarkable 1.0' ] || exit 2", text,
                    'the single-model gate is still there')
        client = (TOOLS / 'remarkable-power-request.c').read_text()
        self.assertIn('"reMarkable 2.0"', client,
            'the request client still refuses this board')
        # And the read-only supply sampler, which is what an operator
        # reaches for when a measured sleep does not happen. It was
        # 1.0-only until round 7's fix pass; its two ci_hdrc reads are
        # the reMarkable 1's fallback and are harmless here.
        observe = (TOOLS / 'remarkable-power-observe.sh').read_text()
        self.assertIn("'reMarkable 1.0'|'reMarkable 2.0')", observe)
        self.assertNotIn("= 'reMarkable 1.0' ] || exit 2", observe,
            'the sampler still refuses the board powerd now runs on')

    def test_the_install_writes_both_timers_at_never_and_holds_them_on_the_cable(self):
        # A tablet that has never had a power.conf has to be given one:
        # power-policy.sh refuses without it. What it is given is not a
        # setting anybody chose, so both timers are off and the two rows
        # on Energy saving and privacy are where they are turned on.
        text = (STARTUP / 'install-power.sh').read_text()
        self.assertIn('idle_minutes = never', text)
        self.assertIn('power_off_minutes = never', text)
        # On the cable each board does what its stock does (ruled 23
        # September 2026): Sleep after runs on the cable on both boards, as
        # stock's does, and the session keeps the kernel out of it there
        # (the rM1 reads its USB controller for the cable).
        self.assertIn('suspend_on_power = yes', text)
        self.assertNotIn('suspend_on_power = no', text)
        # Never written over one that is already there.
        self.assertIn('if [ ! -f "$root/preferences/power.conf" ]; then', text)

    def test_the_preflight_no_longer_names_a_round_that_has_happened(self):
        # The line was printed by all four actions, including every way
        # back, so a bench meeting it read it at exactly the moment
        # nobody wants a puzzle.
        text = DEPLOY.read_text()
        self.assertNotIn('powerd needs its max77818 fixture first', text)
        self.assertNotIn('install-power.sh is NOT', text)
        preflight = text.split('\npreflight() {', 1)[1].split('\n}', 1)[0]
        self.assertIn('inkhub-power.service installed', preflight,
            'the preflight must report what the tablet actually has')
        self.assertIn('sh $dest/startup/install-power.sh', preflight,
            'and say the one command that turns it on')

    def test_listen_waits_for_hardware_this_board_does_not_have(self):
        # Listen is a Kobo app: it is not in the reMarkable My Apps
        # catalogue, the session exports none of its roots, and it plays
        # through BlueALSA and bluetoothctl over org.bluez with a bundled
        # ffmpeg. This board has no Bluetooth, no speaker and no jack, so
        # this absence is a hardware fact rather than a missing build, and
        # the script has to say which.
        self.assertNotIn('bin/libra2-listen', self.manifest)
        header = DEPLOY.read_text().split('payload_manifest() {', 1)[0]
        self.assertIn('bin/libra2-listen', header,
            'the left-out list must name Listen and say why')
        self.assertIn('Bluetooth', header)

    def test_the_stage_checks_itself_against_the_manifest(self):
        # The invariant that keeps a forgotten cp from becoming a missing
        # file on the tablet: stage() ends by running the same check the
        # install runs.
        text = DEPLOY.read_text()
        body = text.split('\nstage() {', 1)[1].split('\nrequire_payload() {', 1)[0]
        self.assertIn('require_payload', body,
            'stage() must check itself against payload_manifest before it says it staged anything')


class UsbGadgetInterface(unittest.TestCase):
    """WHICH INTERFACE THE CABLE ANSWERS ON, in the two shell helpers.

    It was the constant usb0 in four places, and on the reMarkable 2 that
    is the interface with carrier 0: the cable is usb1 (measured on the
    unit, 17 September 2026). The two Rust readers take it from
    inkhub-platform's profile; these two are shell and cannot, so the
    session hands it down in INKHUB_USB_IFACE and they keep usb0 as the
    default for a hand run.
    """

    SHARE = TOOLS / 'remarkable-share.sh'
    USB_SHARE = TOOLS / 'remarkable-usb-share.sh'

    def shell(self, line, env=None):
        """Evaluate one line of the real script and print what it set."""
        result = subprocess.run(['sh', '-c', f'{line}\nprintf "%s" "$out"'],
            text=True, capture_output=True, env=dict(os.environ, **(env or {})))
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout

    def test_the_share_helper_takes_the_interface_from_the_session(self):
        text = self.SHARE.read_text()
        self.assertIn('export LIBRA2_SHARE_IFACE=${INKHUB_USB_IFACE:-usb0}', text)
        self.assertNotIn('LIBRA2_SHARE_IFACE=usb0\n', text,
            'the interface is a constant again')
        # The real bytes, evaluated: the session's value wins and usb0 is
        # what is left for a hand run with no session in front of it.
        line = 'out=${INKHUB_USB_IFACE:-usb0}'
        self.assertEqual(self.shell(line, {'INKHUB_USB_IFACE': 'usb1'}), 'usb1')
        self.assertEqual(self.shell(line, {'INKHUB_USB_IFACE': ''}), 'usb0')

    def test_the_cable_watcher_watches_this_boards_own_interface(self):
        # The watcher is what stops a cable share when the cable comes
        # out. Pointed at usb0 on the reMarkable 2 it watches an
        # interface that is never up, so the share would stop the moment
        # it started.
        text = self.USB_SHARE.read_text()
        self.assertIn('iface=${INKHUB_USB_IFACE:-usb0}', text)
        self.assertIn('"/sys/class/net/$iface/carrier"', text)
        self.assertNotIn('/sys/class/net/usb0/carrier', text)

    def test_the_session_hands_the_profile_down_to_every_helper(self):
        # One place, because every helper the session runs is spawned
        # through run_observed.
        sharing = (TOOLS.parent / 'mainline/src/libra2-launcher2/libra2-launcher'
                   / 'examples/remarkable/sharing.rs').read_text()
        self.assertIn('command.env("INKHUB_USB_IFACE", libra2_ui::sysfs::usb_iface());', sharing)
        # And the SSH row and the About login line ask the same question
        # of the same authority rather than naming an interface.
        device = (TOOLS.parent / 'mainline/src/libra2-launcher2/libra2-launcher'
                  / 'examples/remarkable/device.rs').read_text()
        row = [l for l in device.splitlines() if 'let address=' in l]
        self.assertEqual(len(row), 1, 'the SSH row moved')
        self.assertIn('sysfs::usb_iface()', row[0])
        self.assertNotIn('usb0', row[0], 'the SSH row names an interface again')


def parse_unit(text):
    """A systemd unit file as {section: {key: [values]}}.

    Enough of the format for what we install: sections in square
    brackets, Key=Value lines, comments, and backslash continuations.
    """
    sections, section, pending = {}, None, ''
    for raw in text.splitlines():
        line = pending + raw
        pending = ''
        if line.endswith('\\'):
            pending = line[:-1]
            continue
        stripped = line.strip()
        if not stripped or stripped.startswith('#') or stripped.startswith(';'):
            continue
        if stripped.startswith('[') and stripped.endswith(']'):
            section = stripped[1:-1]
            sections.setdefault(section, {})
            continue
        if section is None:
            raise AssertionError(f'directive before any section: {stripped!r}')
        if '=' not in stripped:
            raise AssertionError(f'not a directive: {stripped!r}')
        key, value = stripped.split('=', 1)
        sections[section].setdefault(key.strip(), []).append(value.strip())
    if pending:
        raise AssertionError('the file ends inside a line continuation')
    return sections


def unit(name):
    return parse_unit((STARTUP / name).read_text())


class UnitFiles(unittest.TestCase):
    """THE VERIFY STEP THAT USED TO BE systemd-analyze.

    `command -v systemd-analyze` answers nothing on the reMarkable 2, and
    a find over its rootfs finds no such file, so the installer's verify
    aborted on every real install after the tree had already been sent.
    The units are checked here instead, before they are ever staged; the
    tablet is then asked only what it can answer (daemon-reload, then
    LoadState and LoadError per unit).
    """

    UNITS = ['inkhub-select.service', 'inkhub-select.service.rm2', 'inkhub.service',
             'inkhub.service.rm2', 'inkhub-stock-recovery.service',
             'inkhub-stock-recovery.service.rm2', 'inkhub-power.service']
    SECTIONS = {'Unit', 'Service', 'Install', 'Mount', 'Timer'}
    KNOWN = {
        'Unit': {'Description', 'After', 'Before', 'Requires', 'Wants', 'BindsTo', 'PartOf',
                 'Conflicts', 'OnFailure', 'ConditionPathExists', 'RequiresMountsFor',
                 'DefaultDependencies', 'StartLimitIntervalSec', 'StartLimitBurst',
                 'Documentation', 'SourcePath'},
        'Service': {'Type', 'ExecStart', 'ExecStartPre', 'ExecStartPost', 'ExecStop', 'BindReadOnlyPaths',
                    'ExecStopPost', 'RemainAfterExit', 'Restart', 'RestartSec',
                    'TimeoutStartSec', 'TimeoutStopSec', 'WatchdogSec', 'NotifyAccess',
                    'InaccessiblePaths', 'Environment', 'User', 'Group', 'StandardOutput',
                    'StandardError', 'SyslogIdentifier'},
        'Install': {'WantedBy', 'RequiredBy', 'Alias', 'Also'},
    }

    def test_every_unit_file_parses_and_uses_directives_systemd_knows(self):
        for name in self.UNITS:
            with self.subTest(unit=name):
                parsed = unit(name)
                self.assertTrue(parsed, 'a unit file with no sections is not a unit file')
                for section, directives in parsed.items():
                    self.assertIn(section, self.SECTIONS, f'{name}: unknown section')
                    for key in directives:
                        self.assertIn(key, self.KNOWN[section], f'{name}: {section}/{key}')

    def test_every_command_a_unit_runs_is_an_absolute_path(self):
        # systemd refuses a relative one, and refuses it at load time on
        # the tablet, which is the one place nothing can be fixed from.
        for name in self.UNITS:
            for key in ('ExecStart', 'ExecStartPre', 'ExecStopPost', 'ExecStop'):
                for value in unit(name).get('Service', {}).get(key, []):
                    command = value.lstrip('-+!@').split()[0]
                    with self.subTest(unit=name, key=key):
                        self.assertTrue(command.startswith('/'), f'{name}: {key}={value}')

    def test_the_second_tablet_gets_its_own_three_units(self):
        # One session binary, two boards, and everything that differs
        # between them is a separate file rather than a branch.
        self.assertNotIn('ExecStartPre', unit('inkhub.service.rm2')['Service'],
            'the reMarkable 1 display helper exits 1 on this board by design')
        stop_post = unit('inkhub.service.rm2')['Service']['ExecStopPost']
        self.assertEqual(['-/home/root/inkhub-dev/bin/remarkable2-fb-neutral --governor ondemand'],
            stop_post,
            'an ordinary stop has to put the rails down and the clock back, and the leading '
            'dash keeps the backstop from failing the unit it is backstopping')
        self.assertIn('/bin/sh /home/root/inkhub-dev/startup/stock-recovery.sh',
            unit('inkhub-stock-recovery.service.rm2')['Service']['ExecStart'])
        pre = unit('inkhub-select.service.rm2')['Service']['ExecStartPre'][0]
        self.assertIn('/proc/self/mountinfo', pre)
        self.assertIn('/dev/mmcblk2p4 /home', pre)

    def test_the_selector_holds_the_chooser_and_puts_the_panel_back_if_it_cannot(self):
        # ROUND 2. The probe and the chooser run inside this unit's start now,
        # so its timeout has to hold the whole of it: 0.3 s of select.sh's own
        # shell reads, 3.5 s of probe at its worst, the chooser's 20 s
        # deadline and the crate's 30 s flush ceiling, which is 53.8, plus the
        # ext4 mount of a 6.5 GB partition. A 45 s timeout would have been a
        # number the code cannot keep: a chooser that met its own deadline and
        # then met a thirty second quiesce would be killed mid-quiesce.
        service = unit('inkhub-select.service.rm2')['Service']
        self.assertEqual(service['TimeoutStartSec'], ['90'])
        # AND THE ONE THING THAT PUTS THE PANEL BACK IF IT IS KILLED ANYWAY.
        # A killed chooser leaves the panel mid-drive with the rails up, the
        # crate threads gone with the process and the governor at performance
        # with its tmpfs record still there. This runs after the main process
        # is gone whatever took it.
        self.assertEqual(['-/home/root/inkhub-dev/bin/remarkable2-fb-neutral --governor ondemand'],
            service['ExecStopPost'],
            'a killed chooser is the one path with nothing else to put the rails down')


class UnitGraph(unittest.TestCase):
    """THE ORDERING CYCLE, AND THE PROOF IT IS NOT THERE.

    Read on the tablet on 16 September 2026, read-only:

      /etc/fstab   /dev/unknown /home ext4 defaults,nofail,noauto,
                   x-systemd.after=xochitl.service,x-systemd.device-timeout=0
      home.mount   After=... xochitl.service ...   (the generated unit)
      xochitl      Before=... home.mount ...
      dropbear-usb0.socket  Requires=... home.mount ...

    So /home is ordered after xochitl, and what actually mounts
    /dev/mmcblk2p4 on it is xochitl itself, four seconds after it starts:
    home.mount is condition-skipped every boot. A RequiresMountsFor on
    anything ordered before xochitl closes

      xochitl -> inkhub-select -> home.mount -> xochitl

    and systemd breaks an ordering cycle by deleting one of the three
    start jobs. Losing home.mount takes the dropbear sockets with it,
    which is the cable, which is every way back.
    """

    # The stock facts above, as ordering edges. Only what was read.
    STOCK = {
        'xochitl.service': {'After': ['var-lib-uboot.mount', 'dbus.socket'],
                            'Before': ['home.mount', 'shutdown.target']},
        'home.mount': {'After': ['xochitl.service', 'dev-mmcblk2p4.device',
                                 'local-fs-pre.target', 'system.slice', '-.mount'],
                       'Where': ['/home']},
        'var-lib-uboot.mount': {'After': ['local-fs-pre.target', 'dev-mmcblk2p1.device'],
                                'Before': ['xochitl.service'],
                                'Where': ['/var/lib/uboot']},
        'dropbear-usb0.socket': {'After': ['home.mount', 'sysinit.target'],
                                 'Requires': ['home.mount']},
        # THE UNIT THAT FORMATS THE PARTITION THE SELECTOR MOUNTS.
        # /usr/sbin/factory-reset runs `mkfs.ext4 -F /dev/mmcblk2p4` when
        # /var/lib/uboot/factory-reset-requested exists, and this unit is
        # DefaultDependencies=no and WantedBy=local-fs.target, so it is
        # queued on every boot. Both stock consumers of /home are ordered
        # after it; the selector has to be as well, and nothing else in
        # the graph puts it there.
        'factory-reset.service': {'After': ['var-lib-uboot.mount', 'system.slice',
                                            'systemd-journald.socket'],
                                  'Before': ['home.mount', 'xochitl.service']},
    }

    def graph(self, extra_select=None, drop_select_after=None):
        """Every ordering edge the boot transaction would carry."""
        units = {name: dict(directives) for name, directives in self.STOCK.items()}
        for installed, source in [('inkhub-select.service', 'inkhub-select.service.rm2'),
                                  ('inkhub.service', 'inkhub.service.rm2'),
                                  ('inkhub-stock-recovery.service',
                                   'inkhub-stock-recovery.service.rm2')]:
            units[installed] = dict(unit(source).get('Unit', {}))
        # The drop-in, which systemd merges into xochitl.service.
        for key, values in unit('xochitl.conf').get('Unit', {}).items():
            units['xochitl.service'].setdefault(key, []).extend(values)
        if extra_select:
            for key, value in extra_select.items():
                units['inkhub-select.service'].setdefault(key, []).append(value)
        if drop_select_after:
            units['inkhub-select.service']['After'] = [
                ' '.join(name for name in value.split() if name != drop_select_after)
                for value in units['inkhub-select.service'].get('After', [])]

        mounts = {values['Where'][0]: name for name, values in units.items() if 'Where' in values}
        edges = set()
        for name, directives in units.items():
            for value in directives.get('After', []):
                for other in value.split():
                    edges.add((other, name))
            for value in directives.get('Before', []):
                for other in value.split():
                    edges.add((name, other))
            # RequiresMountsFor expands to Requires= and After= on every
            # mount unit covering the path, which is what closed the cycle.
            for value in directives.get('RequiresMountsFor', []):
                for path in value.split():
                    for where, mount in mounts.items():
                        if path == where or path.startswith(where.rstrip('/') + '/'):
                            edges.add((mount, name))
        return edges

    @staticmethod
    def cycle(edges):
        """One cycle in the ordering graph, or None."""
        successors = {}
        for before, after in edges:
            successors.setdefault(before, set()).add(after)
        colour, path = {}, []

        def walk(node):
            colour[node] = 'grey'
            path.append(node)
            for nxt in sorted(successors.get(node, ())):
                if colour.get(nxt) == 'grey':
                    return path[path.index(nxt):] + [nxt]
                if colour.get(nxt) is None:
                    found = walk(nxt)
                    if found:
                        return found
            path.pop()
            colour[node] = 'black'
            return None

        for node in sorted({n for edge in edges for n in edge}):
            if colour.get(node) is None:
                found = walk(node)
                if found:
                    return found
        return None

    def test_the_boot_transaction_has_no_ordering_cycle_in_it(self):
        found = self.cycle(self.graph())
        self.assertIsNone(found, f'ordering cycle: {found}')

    def test_and_the_test_can_see_the_cycle_that_was_there(self):
        # The control. Put the RequiresMountsFor back and the same walk
        # finds the three-unit cycle, so a green result above means the
        # graph was checked rather than that the check is blind.
        found = self.cycle(self.graph({'RequiresMountsFor': '/home/root/inkhub-dev'}))
        self.assertIsNotNone(found, 'the cycle that would have cost the cable went unseen')
        self.assertIn('home.mount', found)
        self.assertIn('xochitl.service', found)
        self.assertIn('inkhub-select.service', found)

    def test_the_selector_is_ordered_after_the_factory_reset(self):
        # The last way back of the four is a factory reset from stock
        # settings, and it is `mkfs.ext4 -F /dev/mmcblk2p4`: the same
        # partition the selector's ExecStartPre mounts. factory-reset
        # shares our anchor (var-lib-uboot.mount) and our Before
        # (xochitl.service), so without its name in our After= the two
        # are unordered and systemd is free to run them together.
        self.assertIn(('factory-reset.service', 'inkhub-select.service'), self.graph(),
            'the selector may not mount a partition a queued mkfs is about to format')
        self.assertIsNone(self.cycle(self.graph()), 'and it closes no cycle')
        # The control: nothing else in the transaction orders those two,
        # so the line itself is what stands between them.
        stripped = self.graph(drop_select_after='factory-reset.service')
        self.assertNotIn(('factory-reset.service', 'inkhub-select.service'), stripped)
        self.assertNotIn(('inkhub-select.service', 'factory-reset.service'), stripped)

    def test_neither_installed_unit_asks_systemd_for_home(self):
        for name in ('inkhub-select.service.rm2', 'inkhub.service.rm2'):
            with self.subTest(unit=name):
                self.assertNotIn('RequiresMountsFor', unit(name).get('Unit', {}))


class FbHolders(unittest.TestCase):
    """The one question every panel path on this board asks first."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.proc = Path(self.tmp.name) / 'proc'
        self.proc.mkdir()

    def holder(self, pid, target='/dev/fb0', command='/usr/bin/xochitl'):
        fd = self.proc / str(pid) / 'fd'
        fd.mkdir(parents=True)
        os.symlink(target, fd / '7')
        if command is not None:
            (fd.parent / 'cmdline').write_bytes(command.encode() + b'\x00--system\x00')

    def walk(self):
        return subprocess.run(['sh', str(HOLDERS)], text=True, capture_output=True,
            env=dict(os.environ, INKHUB_PROC_DIR=str(self.proc)))

    def test_an_empty_proc_means_nothing_holds_the_panel(self):
        result = self.walk()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, '')

    def test_a_process_holding_fb0_is_named_and_refused(self):
        # THE NAME IS PART OF THE ANSWER. xochitl holding fb0 means the
        # tablet is already on stock, and --select stock reads that as
        # "nothing to put back" rather than as a fault; our own session
        # means stop the unit and walk again. argv[0]'s basename, because
        # /proc/N/comm truncates at fifteen characters and the session's
        # name is eighteen.
        self.holder(289)
        result = self.walk()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout.split(), ['289', 'xochitl'])
        self.holder(4321, command='/home/root/inkhub-dev/bin/remarkable-session')
        self.assertEqual(sorted(self.walk().stdout.split()),
                         ['289', '4321', 'remarkable-session', 'xochitl'])

    def test_a_holder_with_no_cmdline_is_still_named_somehow(self):
        self.holder(7, command=None)
        (self.proc / '7' / 'comm').write_text('some-kernel-thread\n')
        self.assertEqual(self.walk().stdout.split(), ['7', 'some-kernel-thread'])

    def test_other_open_files_are_not_the_panel(self):
        self.holder(101, '/dev/input/event2')
        self.holder(102, '/home/root/inkhub-dev/bin/remarkable-session')
        self.assertEqual(self.walk().returncode, 0)


class StockRecovery(unittest.TestCase):
    """What runs when a session has failed, in the order it must run."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        self.bin = self.base / 'stubs'
        self.bin.mkdir()
        self.root = self.base / 'root'
        self.startup = self.root / 'startup'
        self.startup.mkdir(parents=True)
        (self.root / 'bin').mkdir()
        (self.startup / 'fb-holders.sh').write_text(HOLDERS.read_text())
        self.model = self.base / 'model'
        self.model.write_bytes(b'reMarkable 2.0\x00')
        self.proc = self.base / 'proc'
        self.proc.mkdir()
        self.state = self.base / 'state'
        self.state.mkdir()
        self.helper_ran = self.base / 'helper-ran'
        helper = self.root / 'bin/remarkable2-fb-neutral'
        helper.write_text('#!/bin/sh\necho "$@" >> ' + str(self.helper_ran) + '\n')
        helper.chmod(0o755)
        self.allow_start(True)
        self.stub('systemctl', 'echo "$@" >> ' + str(self.base) + '/systemctl.log\n'
                               'case "$1" in is-active) exit 1 ;; esac\nexit 0')
        self.stub('systemd-run', 'echo "$@" >> ' + str(self.base) + '/systemd-run.log\nexit 0')

    def stub(self, name, body):
        p = self.bin / name
        p.write_text('#!/bin/sh\n' + body + '\n')
        p.chmod(0o755)

    def allow_start(self, allowed):
        p = self.startup / 'xochitl-starts.sh'
        p.write_text('#!/bin/sh\necho "the accounting spoke"\n' + ('exit 0\n' if allowed else 'exit 1\n'))

    def holder(self, pid, command='/home/root/inkhub-dev/bin/remarkable-session'):
        fd = self.proc / str(pid) / 'fd'
        fd.mkdir(parents=True)
        os.symlink('/dev/fb0', fd / '3')
        (fd.parent / 'cmdline').write_bytes(command.encode() + b'\x00')

    def log(self, name):
        p = self.base / name
        return p.read_text() if p.exists() else ''

    def recover(self):
        return subprocess.run(['sh', str(RECOVERY)], text=True, capture_output=True,
            env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                     INKHUB_REMARKABLE_ROOT=str(self.root), INKHUB_STARTUP_DIR=str(self.startup),
                     INKHUB_STARTUP_STATE=str(self.state), INKHUB_MODEL_FILE=str(self.model),
                     INKHUB_PROC_DIR=str(self.proc), INKHUB_RETRY_MARK=str(self.state / 'retry')))

    def test_a_clean_recovery_neutralises_the_panel_and_starts_stock(self):
        (self.state / 'inkhub').write_text('')
        result = self.recover()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse((self.state / 'inkhub').exists(), 'the next boot chooses stock')
        self.assertIn('--governor ondemand', self.helper_ran.read_text())
        self.assertIn('start xochitl.service', self.log('systemctl.log'))

    def test_a_live_holder_of_fb0_stops_it_before_the_neutral_helper(self):
        # THE ORDER THAT MATTERS. The helper mmaps slot 16, rewrites it
        # and pans; run against a TCON that is still publishing slots
        # that is two writers on one LCDIF ring.
        self.holder(4321)
        result = self.recover()
        self.assertEqual(result.returncode, 1)
        self.assertIn('REFUSED before the neutral helper', result.stderr)
        self.assertIn('4321 remarkable-session', result.stderr)
        self.assertFalse(self.helper_ran.exists(), 'the helper must not have run')
        self.assertNotIn('start xochitl.service', self.log('systemctl.log'))

    def test_xochitl_holding_the_panel_is_a_refusal_here_too(self):
        # Unlike --select stock, this runs from inkhub.service's OnFailure
        # and its one retry can fire after the operator has started stock
        # by hand. A live holder of any name means the helper does not
        # run: it mmaps slot 16, rewrites it and pans.
        self.holder(1396, command='/usr/bin/xochitl')
        result = self.recover()
        self.assertEqual(result.returncode, 1)
        self.assertIn('1396 xochitl', result.stderr)
        self.assertFalse(self.helper_ran.exists())

    def test_a_missing_walk_is_not_the_same_answer_as_a_free_panel(self):
        # `sh fb-holders.sh || true` captures stdout, so a walk that
        # could not run reads as an empty holder list and the helper goes
        # ahead blind. A --rollback to a payload from before that file
        # existed is enough to reach it.
        (self.startup / 'fb-holders.sh').unlink()
        result = self.recover()
        self.assertEqual(result.returncode, 1)
        self.assertIn('is not there to walk /proc with', result.stderr)
        self.assertFalse(self.helper_ran.exists(), 'the helper must not have run')
        self.assertNotIn('start xochitl.service', self.log('systemctl.log'))
        self.assertFalse((self.state / 'inkhub').exists(), 'and the next boot still chooses stock')

    def test_a_refused_start_says_the_wait_and_schedules_one_retry(self):
        self.allow_start(False)
        result = self.recover()
        self.assertEqual(result.returncode, 1)
        self.assertIn('the start limit says wait', result.stderr)
        self.assertIn('Nothing is on the glass until it clears', result.stderr)
        self.assertIn('--on-active=610', self.log('systemd-run.log'))
        self.assertIn('stock-recovery.sh', self.log('systemd-run.log'))
        self.assertTrue((self.state / 'retry').exists(), 'and it is written down')
        self.assertNotIn('start xochitl.service', self.log('systemctl.log'))
        # One retry, not a loop: the second refusal says so and schedules
        # nothing.
        (self.base / 'systemd-run.log').unlink()
        again = self.recover()
        self.assertEqual(again.returncode, 1)
        self.assertIn('already scheduled', again.stderr)
        self.assertEqual(self.log('systemd-run.log'), '')


class Installer(unittest.TestCase):
    """install.sh and uninstall.sh against a tree that is not a tablet."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        self.bin = self.base / 'stubs'
        self.bin.mkdir()
        for name in ('systemctl', 'sync'):
            p = self.bin / name
            p.write_text('#!/bin/sh\necho "' + name + ' $@" >> ' + str(self.base) + '/systemctl.log\nexit 0\n')
            p.chmod(0o755)
        self.root = self.base / 'root'
        self.system = self.base / 'system'
        self.system.mkdir()
        self.model = self.base / 'model'
        self.model.write_bytes(b'reMarkable 2.0\x00')
        startup = self.root / 'startup'
        startup.mkdir(parents=True)
        (self.root / 'bin').mkdir()
        # THE PROBE IS STAGED WITH THEM because install.sh requires it on this
        # board now: since round 2 it runs above the startup preference, so a
        # tree without it chooses stock on every boot.
        for name in ('remarkable-session', 'libra2-reader', 'remarkable2-fb-neutral',
                     'remarkable-boot-touch', 'remarkable-vendor-bridge'):
            p = self.root / 'bin' / name
            p.write_text('#!/bin/sh\nexit 0\n')
            p.chmod(0o755)
        for name in ('select.sh', 'session.sh', 'xochitl.conf', 'inkhub-select.service',
                     'inkhub-select.service.rm2', 'inkhub.service.rm2',
                     'inkhub-stock-recovery.service.rm2', 'stock-recovery.sh',
                     'xochitl-starts.sh', 'fb-holders.sh'):
            (startup / name).write_text((STARTUP / name).read_text())

    def install(self):
        return subprocess.run(['sh', str(INSTALL)], text=True, capture_output=True,
            env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                     INKHUB_REMARKABLE_ROOT=str(self.root), INKHUB_SYSTEM_DIR=str(self.system),
                     INKHUB_MODEL_FILE=str(self.model)))

    def uninstall(self):
        return subprocess.run(['sh', str(UNINSTALL)], text=True, capture_output=True,
            env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                     INKHUB_REMARKABLE_ROOT=str(self.root), INKHUB_SYSTEM_DIR=str(self.system),
                     INKHUB_STARTUP_STATE=str(self.base / 'state'),
                     INKHUB_MODEL_FILE=str(self.model)))

    def test_a_first_install_leaves_stock_selected_and_the_units_in_place(self):
        result = self.install()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((self.root / 'preferences/startup').read_text(), 'stock\n')
        self.assertEqual((self.system / 'inkhub-select.service').read_text(),
            (STARTUP / 'inkhub-select.service.rm2').read_text(),
            'the second tablet gets the selector that mounts /home itself')
        self.assertTrue((self.system / 'xochitl.service.d/90-inkhub.conf').is_file())

    def test_a_second_install_over_a_first_replaces_it_and_says_so(self):
        # The operator's obvious next move after any failed install, and
        # it used to die on a bare `test` with nothing printed at all.
        self.assertEqual(self.install().returncode, 0)
        (self.system / 'inkhub.service').write_text('[Unit]\nDescription=an older one\n')
        result = self.install()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('copied into', result.stderr)
        kept = list((self.root / 'rollback-units').glob('*/inkhub.service'))
        self.assertEqual(len(kept), 1, 'what was there is kept')
        self.assertIn('an older one', kept[0].read_text())
        self.assertEqual((self.system / 'inkhub.service').read_text(),
            (STARTUP / 'inkhub.service.rm2').read_text())

    def test_an_install_over_a_selected_inkhub_is_refused_with_a_way_out(self):
        self.assertEqual(self.install().returncode, 0)
        (self.root / 'preferences/startup').write_text('inkhub\n')
        result = self.install()
        self.assertEqual(result.returncode, 1)
        self.assertIn('REFUSED', result.stderr)
        self.assertIn('--select stock', result.stderr)

    def test_every_missing_piece_of_the_payload_is_named(self):
        for missing, expected in [('bin/remarkable-session', 'remarkable-session'),
                                  ('bin/remarkable2-fb-neutral', 'remarkable2-fb-neutral'),
                                  ('bin/remarkable-boot-touch', 'remarkable-boot-touch'),
                                  ('bin/remarkable-vendor-bridge', 'remarkable-vendor-bridge'),
                                  ('startup/fb-holders.sh', 'fb-holders.sh'),
                                  ('startup/stock-recovery.sh', 'stock-recovery.sh')]:
            with self.subTest(missing=missing):
                path = self.root / missing
                path.rename(str(path) + '.saved')
                result = self.install()
                self.assertEqual(result.returncode, 1)
                self.assertIn('REFUSED', result.stderr)
                self.assertIn(expected, result.stderr)
                Path(str(path) + '.saved').rename(path)

    def test_a_unit_that_is_not_ours_is_refused_by_name(self):
        # A bare cmp under set -eu said `differ: char N` and stopped, and
        # every fix pass restages the payload, so way back four met that
        # on an ordinary iteration.
        self.assertEqual(self.install().returncode, 0)
        (self.system / 'inkhub.service').write_text('[Unit]\nDescription=edited by hand\n')
        result = self.uninstall()
        self.assertEqual(result.returncode, 1)
        self.assertIn('REFUSED', result.stderr)
        self.assertIn('inkhub.service', result.stderr)
        self.assertIn('--select stock', result.stderr)
        self.assertTrue((self.system / 'inkhub-select.service').exists(),
            'and nothing was removed on the way to saying so')

    def test_uninstall_takes_the_startup_preference_with_it(self):
        # Otherwise the documented recovery, uninstall then install
        # again, walked straight into the installer's own refusal.
        self.assertEqual(self.install().returncode, 0)
        result = self.uninstall()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse((self.root / 'preferences/startup').exists())
        self.assertFalse((self.system / 'inkhub.service').exists())
        self.assertFalse((self.system / 'xochitl.service.d').exists(),
            'the directory the installer made goes too')
        self.assertEqual(self.install().returncode, 0, 'and installing again works')


class PowerInstaller(unittest.TestCase):
    """install-power.sh RUN, against a tree that is not a tablet.

    Round 7 added a file-creating behaviour to this script - it writes
    preferences/power.conf when there is none - and it was covered by
    reading the script's text and nothing else. It is also the one step
    of that round an operator runs by hand, which the deploy's preflight
    now names. So it takes the same three overridable paths install.sh
    and uninstall.sh take, and it is driven here.
    """

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        self.bin = self.base / 'stubs'
        self.bin.mkdir()
        # systemctl, with is-active answering from a file the tests write:
        # the session has to be up before this script will do anything, and
        # the unit it installs has to come up afterwards.
        self.active = self.base / 'active'
        self.active.write_text('inkhub.service\n')
        systemctl = self.bin / 'systemctl'
        systemctl.write_text(
            '#!/bin/sh\n'
            'echo "systemctl $@" >> ' + str(self.base) + '/systemctl.log\n'
            'if [ "$1" = is-active ]; then\n'
            '    shift\n'
            '    [ "$1" = --quiet ] && shift\n'
            '    grep -qx "$1" ' + str(self.active) + ' || exit 3\n'
            '    exit 0\n'
            'fi\n'
            'if [ "$1" = enable ]; then\n'
            '    echo "inkhub-power.service" >> ' + str(self.active) + '\n'
            '    echo "Created symlink /etc/systemd/system/multi-user.target.wants/'
            'inkhub-power.service." >&2\n'
            'fi\n'
            'exit 0\n')
        systemctl.chmod(0o755)
        sync = self.bin / 'sync'
        sync.write_text('#!/bin/sh\nexit 0\n')
        sync.chmod(0o755)
        self.root = self.base / 'root'
        self.system = self.base / 'system'
        self.system.mkdir()
        self.model = self.base / 'model'
        self.model.write_bytes(b'reMarkable 2.0\x00')
        startup = self.root / 'startup'
        startup.mkdir(parents=True)
        (self.root / 'bin').mkdir()
        for name in ('libra2-powerd', 'remarkable-power-request'):
            p = self.root / 'bin' / name
            p.write_text('#!/bin/sh\nexit 0\n')
            p.chmod(0o755)
        p = startup / 'power-off.sh'
        p.write_text('#!/bin/sh\nexit 0\n')
        p.chmod(0o755)
        for name in ('power-policy.sh', 'inkhub-power.service'):
            (startup / name).write_text((STARTUP / name).read_text())

    def run_it(self):
        return subprocess.run(['sh', str(INSTALL_POWER)], text=True, capture_output=True,
            env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                     INKHUB_REMARKABLE_ROOT=str(self.root), INKHUB_SYSTEM_DIR=str(self.system),
                     INKHUB_MODEL_FILE=str(self.model)))

    @property
    def conf(self):
        return self.root / 'preferences' / 'power.conf'

    def test_a_first_run_writes_the_conf_and_installs_the_unit(self):
        result = self.run_it()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((self.system / 'inkhub-power.service').read_text(),
            (STARTUP / 'inkhub-power.service').read_text())
        text = self.conf.read_text()
        # The three lines the round decided, and no fourth.
        self.assertIn('idle_minutes = never', text)
        self.assertIn('power_off_minutes = never', text)
        # The fixture is a reMarkable 2, whose Sleep after runs on the cable
        # as stock's does.
        self.assertIn('suspend_on_power = yes', text)
        settings = [line for line in text.splitlines()
                    if line.strip() and not line.lstrip().startswith('#')]
        self.assertEqual(len(settings), 3, text)
        self.assertIn('enable --now inkhub-power.service',
            (self.base / 'systemctl.log').read_text())

    def test_a_conf_that_is_already_there_is_left_exactly_as_it_was(self):
        (self.root / 'preferences').mkdir(parents=True)
        mine = 'idle_minutes = 10\npower_off_minutes = 30\nsuspend_on_power = yes\n'
        self.conf.write_text(mine)
        result = self.run_it()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.conf.read_text(), mine,
            'the operator chose these on Energy saving and privacy')
        self.assertIn('is already here and is left as it is', result.stderr)

    def test_a_second_run_is_refused_rather_than_replacing_a_running_unit(self):
        self.assertEqual(self.run_it().returncode, 0)
        result = self.run_it()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn('REFUSED', result.stderr)
        self.assertIn('uninstall.sh', result.stderr)

    def test_running_it_before_inkhub_is_up_changes_nothing_and_says_why(self):
        # The state a fresh deploy leaves a tablet in, which is one step
        # earlier than this script's own instructions. It used to write
        # power.conf and then exit non-zero without a word.
        self.active.write_text('xochitl.service\n')
        result = self.run_it()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn('REFUSED', result.stderr)
        self.assertIn('BindsTo=inkhub.service', result.stderr)
        self.assertFalse(self.conf.exists(), 'nothing is written before the session check')
        self.assertFalse((self.system / 'inkhub-power.service').exists())

    def test_every_refusal_names_what_it_refused(self):
        for missing, expected in [('bin/libra2-powerd', 'libra2-powerd'),
                                  ('bin/remarkable-power-request', 'remarkable-power-request'),
                                  ('startup/power-off.sh', 'power-off.sh'),
                                  ('startup/power-policy.sh', 'power-policy.sh'),
                                  ('startup/inkhub-power.service', 'inkhub-power.service')]:
            with self.subTest(missing=missing):
                path = self.root / missing
                path.rename(str(path) + '.saved')
                result = self.run_it()
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn('REFUSED', result.stderr)
                self.assertIn(expected, result.stderr)
                self.assertFalse(self.conf.exists())
                Path(str(path) + '.saved').rename(path)

    def test_another_tablet_is_refused_by_the_model_it_read(self):
        self.model.write_bytes(b'reMarkable Paper Pro\x00')
        result = self.run_it()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn('reMarkable Paper Pro', result.stderr)


class SelectStockOnTheTablet(unittest.TestCase):
    """--select stock's remote body, RUN rather than read.

    The body is built here and sent over ssh as one string, so every test
    of it until now read the generated text. That is how a refusal that
    fires on every tablet already running stock got through: on stock,
    /dev/fb0 is held by xochitl, the walk said "still held" and the body
    exited 1, which took `--uninstall` with it, because --uninstall runs
    all of this first.

    So here the fake ssh answers the preflight's device reads and then
    EXECUTES the body, against a tree, a /proc, a governor file and a
    systemctl that are all fakes.
    """

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        self.bin = self.base / 'stubs'
        self.bin.mkdir()
        self.dest = self.base / 'inkhub-dev'
        (self.dest / 'preferences').mkdir(parents=True)
        (self.dest / 'preferences' / 'startup').write_text('inkhub\n')
        (self.dest / 'bin').mkdir()
        startup = self.dest / 'startup'
        startup.mkdir()
        (startup / 'fb-holders.sh').write_text(HOLDERS.read_text())
        (startup / 'xochitl-starts.sh').write_text('#!/bin/sh\necho "the accounting spoke"\nexit 0\n')
        self.uninstall_ran = self.base / 'uninstall-ran'
        (startup / 'uninstall.sh').write_text('#!/bin/sh\necho ran > ' + str(self.uninstall_ran) + '\n')
        self.helper_ran = self.base / 'helper-ran'
        helper = self.dest / 'bin' / 'remarkable2-fb-neutral'
        helper.write_text('#!/bin/sh\necho "$@" >> ' + str(self.helper_ran) + '\n')
        helper.chmod(0o755)
        self.state = self.base / 'run'
        self.state.mkdir()
        self.policy = self.base / 'scaling_governor'
        self.policy.write_text('performance')
        self.proc = self.base / 'proc'
        self.proc.mkdir()
        self.active = self.base / 'inkhub-is-active'
        self.stub('systemctl', f'''echo "$@" >> {self.base}/systemctl.log
case "$1 $2" in
"is-active --quiet") if [ "$3" = inkhub.service ] && [ -e {self.active} ]; then exit 0; fi; exit 1 ;;
"stop inkhub.service") rm -rf {self.proc}/[0-9]* ;;
esac
exit 0''')
        self.stub('sync', 'exit 0')
        (self.bin / 'ssh').write_text(f'''#!/bin/sh
while [ $# -gt 1 ]; do shift; done
command="$1"
case "$command" in
*device-tree/model*) printf 'reMarkable 2.0' ;;
*IMG_VERSION*) printf '3.28.0.172\\n' ;;
*PRETTY_NAME*) printf 'Codex Linux 5.8.203 (scarthgap)\\n' ;;
*/etc/version*) printf '20260827113527\\n' ;;
*"uname -r"*) printf '5.4.70-v1.6.3-rm11x\\n' ;;
*/proc/mounts*) printf '/dev/mmcblk2p4\\n' ;;
*graphics/fb0*) printf 'mxs-lcdif\\n260,23936\\n32\\n1040\\n' ;;
*factory-reset-requested*) : ;;
*.wbf*) printf '1\\n' ;;
*sy7636a_temperature*) printf '/sys/class/hwmon/hwmon1\\n' ;;
*"df -k /home"*) printf '4000000\\n' ;;
*"command -v"*) exit 0 ;;
*) exec /bin/sh -c "$command" ;;
esac
''')
        (self.bin / 'ssh').chmod(0o755)

    def stub(self, name, body):
        p = self.bin / name
        p.write_text('#!/bin/sh\n' + body + '\n')
        p.chmod(0o755)

    def holder(self, pid, command):
        fd = self.proc / str(pid) / 'fd'
        fd.mkdir(parents=True)
        os.symlink('/dev/fb0', fd / '3')
        (fd.parent / 'cmdline').write_bytes(command.encode() + b'\x00')

    def log(self, name):
        p = self.base / name
        return p.read_text() if p.exists() else ''

    def select_stock(self):
        return subprocess.run(['bash', str(DEPLOY), '--select', 'stock'],
            text=True, capture_output=True, cwd=str(TOOLS.parent),
            env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                     INKHUB_SSH=str(self.bin / 'ssh'), INKHUB_DEST=str(self.dest),
                     INKHUB_STARTUP_STATE=str(self.state),
                     INKHUB_GOVERNOR_POLICY=str(self.policy),
                     INKHUB_PROC_DIR=str(self.proc)))

    def selected(self):
        return (self.dest / 'preferences' / 'startup').read_text()

    def test_a_tablet_already_on_stock_is_told_so_rather_than_refused(self):
        self.holder(1396, '/usr/bin/xochitl')
        (self.state / 'governor-previous').write_text('schedutil\n')
        result = self.select_stock()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('stock is already on the glass', result.stdout)
        self.assertIn('1396 xochitl', result.stdout)
        self.assertEqual(self.selected(), 'stock\n', 'and the preference is written anyway')
        self.assertFalse(self.helper_ran.exists(),
            'the helper mmaps slot 16 and pans: never under a live xochitl')
        self.assertNotIn('start xochitl.service', self.log('systemctl.log'))
        # The clock the session took is still the session's to give back.
        self.assertEqual(self.policy.read_text(), 'schedutil')
        self.assertFalse((self.state / 'governor-previous').exists())

    def test_our_own_session_is_stopped_and_the_panel_put_back(self):
        self.active.write_text('')
        self.holder(4321, '/home/root/inkhub-dev/bin/remarkable-session')
        result = self.select_stock()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('stopping inkhub.service', result.stdout)
        self.assertEqual(self.selected(), 'stock\n')
        self.assertIn('--governor ondemand', self.helper_ran.read_text())
        self.assertIn('start xochitl.service', self.log('systemctl.log'))

    def test_a_free_panel_needs_no_stop_at_all(self):
        result = self.select_stock()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('--governor ondemand', self.helper_ran.read_text())
        self.assertIn('start xochitl.service', self.log('systemctl.log'))

    def test_a_holder_that_is_neither_is_refused_and_named(self):
        self.holder(99, '/usr/bin/something-else')
        result = self.select_stock()
        self.assertEqual(result.returncode, 1)
        self.assertIn('REFUSED before the neutral helper', result.stdout)
        self.assertIn('99 something-else', result.stdout)
        self.assertEqual(self.selected(), 'stock\n', 'the next boot is stock all the same')
        self.assertFalse(self.helper_ran.exists())
        self.assertNotIn('start xochitl.service', self.log('systemctl.log'))

    def test_a_walk_that_could_not_run_is_not_a_free_panel(self):
        (self.dest / 'startup' / 'fb-holders.sh').unlink()
        result = self.select_stock()
        self.assertEqual(result.returncode, 1)
        self.assertIn('the walk did not run', result.stdout)
        self.assertEqual(self.selected(), 'stock\n')
        self.assertFalse(self.helper_ran.exists())

    def uninstall(self):
        return subprocess.run(['bash', str(DEPLOY), '--uninstall'],
            text=True, capture_output=True, cwd=str(TOOLS.parent),
            env=dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                     INKHUB_SSH=str(self.bin / 'ssh'), INKHUB_DEST=str(self.dest),
                     INKHUB_STARTUP_STATE=str(self.state),
                     INKHUB_GOVERNOR_POLICY=str(self.policy),
                     INKHUB_PROC_DIR=str(self.proc)))

    def test_way_back_four_completes_on_a_tablet_that_is_already_on_stock(self):
        # --uninstall runs the whole of --select stock first, so the
        # refusal above took it down on every healthy tablet: the one
        # state in which an operator is most likely to run it.
        self.holder(1396, '/usr/bin/xochitl')
        result = self.uninstall()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('stock is already on the glass', result.stdout)
        self.assertTrue(self.uninstall_ran.exists(), 'and the definitions were then removed')

    def test_a_helper_that_refuses_does_not_stop_stock_coming_back(self):
        # The helper refuses an fb0 that is not an mxs-lcdif and can fail
        # on an ioctl. Neither is a reason to leave the operator with
        # nothing on the glass: the second walk is what decides.
        helper = self.dest / 'bin' / 'remarkable2-fb-neutral'
        helper.write_text('#!/bin/sh\necho "$@" >> ' + str(self.helper_ran) + '\nexit 3\n')
        helper.chmod(0o755)
        result = self.select_stock()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('the neutral helper failed (exit 3)', result.stdout)
        self.assertIn('start xochitl.service', self.log('systemctl.log'))


if __name__ == '__main__':
    unittest.main()

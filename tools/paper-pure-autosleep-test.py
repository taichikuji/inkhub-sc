#!/usr/bin/env python3
"""No device access: preserve stock state while InkHub owns suspend."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parent / 'remarkable-startup/paper-pure-autosleep.sh'


class Autosleep(unittest.TestCase):
    def test_session_leaves_stock_autosleep_on_and_names_the_wake_locks(self):
        # 23 September 2026: InkHub holds kernel wake locks and stock's
        # autosleep stays on, so nothing before the session switches it off.
        startup = SCRIPT.parent
        unit = (startup / 'inkhub.service.pure').read_text()
        directives = [line for line in unit.splitlines() if not line.startswith('#')]
        self.assertFalse(any('paper-pure-autosleep.sh take' in line for line in directives))
        self.assertIn('Environment=INKHUB_KERNEL_WAKE_LOCK=/sys/power', directives)
        self.assertLess(unit.index('INKHUB_KERNEL_WAKE_LOCK'), unit.index('ExecStart='))
        recovery = (startup / 'paper-pure-recover.sh').read_text()
        self.assertLess(recovery.index('paper-pure-autosleep.sh" restore'),
                        recovery.index('start xochitl.service'))

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.node = self.root / 'autosleep'
        self.node.write_text('mem\n')
        self.model = self.root / 'model'
        self.model.write_bytes(b'reMarkable Tatsu\0')
        self.record = self.root / 'state/autosleep-previous'
        commands = self.root / 'commands'
        commands.mkdir()
        ctl = commands / 'systemctl'
        ctl.write_text('''#!/bin/sh
printf '%s\\n' "$*" >> "$TEST_CALLS"
case "$1" in
 show) cat "$TEST_TIMER" ;;
 stop) printf 'inactive\\n' > "$TEST_TIMER" ;;
 start) printf 'active\\n' > "$TEST_TIMER" ;;
esac
''')
        ctl.chmod(0o755)
        self.timer = self.root / 'timer'
        self.timer.write_text('active\n')
        self.calls = self.root / 'calls'
        self.env = dict(os.environ, INKHUB_AUTOSLEEP_NODE=str(self.node),
                        INKHUB_MODEL_FILE=str(self.model),
                        INKHUB_STARTUP_STATE=str(self.record.parent),
                        TEST_TIMER=str(self.timer), TEST_CALLS=str(self.calls),
                        PATH=f'{commands}:/usr/bin:/bin')

    def run_action(self, action):
        return subprocess.run(['sh', str(SCRIPT), action], env=self.env,
                              capture_output=True, text=True)

    def test_take_then_restore_preserves_every_supported_state(self):
        for value in ('mem', 'off', 'freeze', 'standby'):
            with self.subTest(value=value):
                self.node.write_text(value + '\n')
                self.assertEqual(self.run_action('take').returncode, 0)
                self.assertEqual(self.node.read_text(), 'off\n')
                self.assertEqual(self.record.read_text(), value + '\n')
                self.assertEqual(self.run_action('restore').returncode, 0)
                self.assertEqual(self.node.read_text(), value + '\n')
                self.assertFalse(self.record.exists())

    def test_repeated_take_keeps_stock_value(self):
        for _ in range(2):
            self.assertEqual(self.run_action('take').returncode, 0)
        self.assertEqual(self.record.read_text(), 'mem\n')
        self.assertEqual(self.run_action('restore').returncode, 0)
        self.assertEqual(self.node.read_text(), 'mem\n')
        self.assertEqual(self.timer.read_text(), 'active\n')

    def test_boot_timer_is_stopped_and_only_restarted_if_previously_active(self):
        for original in ('active', 'inactive'):
            with self.subTest(original=original):
                self.timer.write_text(original + '\n')
                self.assertEqual(self.run_action('take').returncode, 0)
                self.assertEqual(self.timer.read_text(), 'inactive\n')
                self.assertIn('stop remarkable-enable-slumber.timer remarkable-enable-slumber.service',
                              self.calls.read_text())
                self.assertEqual(self.run_action('restore').returncode, 0)
                self.assertEqual(self.timer.read_text(), original + '\n')
                self.assertFalse((self.record.parent / 'autosleep-timer-previous').exists())

    def test_restore_without_record_changes_nothing(self):
        self.assertEqual(self.run_action('restore').returncode, 0)
        self.assertEqual(self.node.read_text(), 'mem\n')

    def test_unknown_state_or_wrong_board_refused_without_write(self):
        self.node.write_text('unknown\n')
        self.assertNotEqual(self.run_action('take').returncode, 0)
        self.assertEqual(self.node.read_text(), 'unknown\n')
        self.assertFalse(self.record.exists())
        self.node.write_text('mem\n')
        self.model.write_text('reMarkable 2.0')
        self.assertNotEqual(self.run_action('take').returncode, 0)
        self.assertEqual(self.node.read_text(), 'mem\n')

    def test_corrupt_record_is_kept_and_not_written_to_kernel(self):
        self.record.parent.mkdir()
        self.record.write_text('bad\n')
        for action in ('take', 'restore'):
            self.assertNotEqual(self.run_action(action).returncode, 0)
            self.assertEqual(self.node.read_text(), 'mem\n')
            self.assertEqual(self.record.read_text(), 'bad\n')


if __name__ == '__main__':
    unittest.main()

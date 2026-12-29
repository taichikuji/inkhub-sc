#!/usr/bin/env python3
"""Exercise the real recovery adapter using private services and paths."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).with_name('remarkable-startup') / 'paper-pure-recover.sh'


class Recovery(unittest.TestCase):
    def check_recovery(self, applying, marker=True, stopping=False):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'startup').mkdir()
            (root / 'commands').mkdir()
            (root / 'inkhub').touch()
            if marker:
                (root / 'trial').touch()
            (root / 'startup/paper-pure-autosleep.sh').write_text(
                '#!/bin/sh\nprintf "%s\\n" "$1" >> "$TEST_ROOT/autosleep"\n')
            ctl = root / 'commands/systemctl'
            ctl.write_text('''#!/bin/sh
printf '%s\n' "$*" >> "$TEST_ROOT/calls"
case "$1" in
 is-system-running) printf '%s\n' "$SYSTEM_STATE" ;;
 show) printf 'ActiveState=%s\n' "$APPLY_STATE" ;;
esac
''')
            ctl.chmod(0o755)
            env = dict(os.environ, TEST_ROOT=temp, INKHUB_REMARKABLE_ROOT=temp,
                       INKHUB_PACKAGE_TRIAL=str(root / 'trial'), INKHUB_STARTUP_STATE=temp,
                       APPLY_STATE=applying, SYSTEM_STATE='stopping' if stopping else 'running',
                       PATH=f'{root}/commands:/usr/bin:/bin')
            subprocess.run(['sh', str(SCRIPT)], env=env, check=True)
            suppressed = stopping or (marker and applying in ('active', 'activating'))
            self.assertEqual((root / 'inkhub').exists(), suppressed)
            self.assertEqual((root / 'autosleep').exists(), not suppressed)
            self.assertEqual('start xochitl.service' in (root / 'calls').read_text(), not suppressed)

    def test_live_update_owns_recovery(self):
        for state in ('active', 'activating'):
            self.check_recovery(state)

    def test_stale_marker_does_not_hide_stock(self):
        for state in ('inactive', 'failed', ''):
            self.check_recovery(state)

    def test_no_marker_keeps_ordinary_recovery(self):
        self.check_recovery('activating', marker=False)

    def test_shutdown_never_starts_stock(self):
        self.check_recovery('inactive', stopping=True)

    def test_killed_update_is_recovered_or_returns_to_stock(self):
        for failure in ('', 'recover', 'start'):
            with self.subTest(failure=failure), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                for directory in ('startup', 'commands', 'packages'):
                    (root / directory).mkdir()
                (root / 'trial').touch()
                (root / 'model').write_bytes(b'reMarkable Tatsu\0')
                scripts = {
                    'startup/package-worker': 'echo "$1" >> "$TEST_ROOT/calls"; [ "$FAIL" != recover ]',
                    'startup/paper-pure-recover.sh': 'echo stock >> "$TEST_ROOT/calls"',
                    'commands/flock': 'exit 0',
                    'commands/systemctl': '''echo "$*" >> "$TEST_ROOT/calls"
case "$1" in
 is-active) test -f "$TEST_ROOT/active" ;;
 start) [ "$FAIL" != start ] && touch "$TEST_ROOT/active" ;;
esac''',
                }
                for name, body in scripts.items():
                    path = root / name
                    path.write_text('#!/bin/sh\n' + body + '\n')
                    path.chmod(0o755)
                env = dict(os.environ, TEST_ROOT=temp, FAIL=failure, INKHUB_REMARKABLE_ROOT=temp,
                           INKHUB_MODEL_FILE=str(root / 'model'), INKHUB_PACKAGE_TRIAL=str(root / 'trial'),
                           PATH=f'{root}/commands:/usr/bin:/bin')
                subprocess.run(['sh', str(SCRIPT.with_name('package-finish.sh'))], env=env, check=True)
                calls = (root / 'calls').read_text().splitlines()
                self.assertIn('recover', calls)
                self.assertEqual('stock' in calls, bool(failure))
                self.assertFalse((root / 'trial').exists())


if __name__ == '__main__':
    unittest.main()

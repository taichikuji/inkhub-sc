#!/usr/bin/env python3
"""Encrypted-home startup adapter tests. All commands are private fixtures."""
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest

SCRIPT = Path(__file__).resolve().parent / 'remarkable-startup/paper-pure-boot.sh'


class Boot(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name)
        self.root = self.base / 'root'
        self.prefs = self.root / 'preferences'
        self.prefs.mkdir(parents=True)
        (self.root / 'bin').mkdir()
        self.commands = self.base / 'commands'
        self.commands.mkdir()
        self.log = self.base / 'calls'
        for binary in ('remarkable-session', 'paper-pure-bridge', 'libra2-reader'):
            self.executable(self.root / 'bin' / binary, 'exit 0')
        self.executable(self.commands / 'systemctl',
                        'echo "$*" >> "$CALLS"\n'
                        '[ "$*" != "start inkhub.service" ] || [ "${FAIL_START:-0}" = 0 ]')
        self.executable(self.commands / 'sync', 'exit 0')
        self.executable(self.commands / 'sha256sum', 'cat >/dev/null\n[ "${BAD_HASH:-0}" = 0 ]')
        (self.base / 'model').write_bytes(b'reMarkable Tatsu\0')
        (self.base / 'os').write_text('IMG_VERSION="3.28.0.172"\n')
        self.env = dict(os.environ, PATH=f'{self.commands}:/usr/bin:/bin',
                        CALLS=str(self.log), INKHUB_REMARKABLE_ROOT=str(self.root),
                        INKHUB_MODEL_FILE=str(self.base / 'model'),
                        INKHUB_OS_FILE=str(self.base / 'os'),
                        INKHUB_STARTUP_STATE=str(self.base / 'state'))

    def executable(self, path, body):
        path.write_text('#!/bin/sh\n' + body + '\n')
        path.chmod(0o755)

    def run_boot(self):
        return subprocess.run(['sh', str(SCRIPT)], env=self.env, capture_output=True, text=True)

    def calls(self):
        return self.log.read_text() if self.log.exists() else ''

    def test_default_starts_inkhub_after_stopping_stock(self):
        self.assertEqual(self.run_boot().returncode, 0)
        self.assertEqual(self.calls().splitlines(), ['is-active --quiet xochitl.service',
                         'stop xochitl.service', 'start inkhub.service'])
        self.assertEqual((self.prefs / 'boot-count').read_text(), '1\n')
        self.assertTrue((self.base / 'state/inkhub').exists())
        self.assertTrue((self.prefs / 'boot-last').read_text().strip().isdigit())

    def test_stock_choice_is_consumed_once(self):
        (self.prefs / 'next-boot').write_text('stock\n')
        self.assertEqual(self.run_boot().returncode, 0)
        self.assertEqual(self.calls(), '')
        self.assertFalse((self.prefs / 'next-boot').exists())
        self.assertEqual(self.run_boot().returncode, 0)
        self.assertIn('start inkhub.service', self.calls())

    def test_refusals_never_stop_stock(self):
        for name, value in [('disabled', ''), ('boot-count', ''), ('boot-count', '3'),
                            ('boot-count', 'garbled'), ('next-boot', 'wrong')]:
            with self.subTest(name=name, value=value):
                path = self.prefs / name
                path.write_text(value)
                self.run_boot()
                self.assertNotIn('stop xochitl.service', self.calls())
                path.unlink()

    # 23 September 2026: the count used to grow on every run and only a touch
    # cleared it, so four untouched boots left the tablet on stock for good.

    def started(self):
        return 'stop xochitl.service' in self.calls() and 'start inkhub.service' in self.calls()

    def test_a_start_that_lived_clears_the_count(self):
        now = int(time.time())
        (self.prefs / 'boot-count').write_text('3\n')
        (self.prefs / 'boot-last').write_text(f'{now - 600}\n')
        (self.prefs / 'session-up').write_text(f'{now - 480}\n')
        self.assertEqual(self.run_boot().returncode, 0)
        self.assertTrue(self.started())
        self.assertEqual((self.prefs / 'boot-count').read_text(), '1\n')

    def test_starts_that_never_lived_still_keep_stock(self):
        for expected in ('1\n', '2\n', '3\n'):
            self.assertEqual(self.run_boot().returncode, 0)
            self.assertEqual((self.prefs / 'boot-count').read_text(), expected)
        self.log.unlink()
        result = self.run_boot()
        self.assertEqual(result.returncode, 0)
        self.assertIn('startup guard keeps reMarkable', result.stdout)
        self.assertNotIn('stop xochitl.service', self.calls())

    def test_a_mark_from_before_the_last_start_is_not_a_session_that_lived(self):
        now = int(time.time())
        (self.prefs / 'boot-count').write_text('3\n')
        (self.prefs / 'boot-last').write_text(f'{now - 10}\n')
        (self.prefs / 'session-up').write_text(f'{now - 900}\n')
        self.run_boot()
        self.assertNotIn('stop xochitl.service', self.calls())

    def test_the_count_ages_out_after_the_window(self):
        now = int(time.time())
        (self.prefs / 'boot-count').write_text('3\n')
        (self.prefs / 'boot-last').write_text(f'{now - 8000}\n')
        self.assertEqual(self.run_boot().returncode, 0)
        self.assertTrue(self.started())
        self.assertEqual((self.prefs / 'boot-count').read_text(), '1\n')
        # The window is the environment's to set, as select.sh's is.
        (self.prefs / 'boot-count').write_text('3\n')
        (self.prefs / 'boot-last').write_text(f'{now - 50}\n')
        self.env['INKHUB_BOOT_WINDOW_SECONDS'] = '30'
        self.log.unlink()
        self.run_boot()
        self.assertTrue(self.started())

    def test_a_clock_stepped_back_judges_nothing(self):
        now = int(time.time())
        (self.prefs / 'boot-count').write_text('3\n')
        (self.prefs / 'boot-last').write_text(f'{now + 100000}\n')
        self.run_boot()
        self.assertTrue(self.started())

    def test_an_unreadable_last_start_or_mark_judges_nothing(self):
        (self.prefs / 'boot-count').write_text('3\n')
        (self.prefs / 'boot-last').write_text('garbled\n')
        (self.prefs / 'session-up').write_text('also garbled\n')
        self.run_boot()
        self.assertNotIn('stop xochitl.service', self.calls())

    def test_start_failure_restores_stock(self):
        self.env['FAIL_START'] = '1'
        self.assertNotEqual(self.run_boot().returncode, 0)
        self.assertTrue(self.calls().endswith('start xochitl.service\n'))
        self.assertFalse((self.base / 'state/inkhub').exists())

    def test_ota_driver_change_refuses_before_stock_stop(self):
        self.env['BAD_HASH'] = '1'
        self.assertNotEqual(self.run_boot().returncode, 0)
        self.assertEqual(self.calls(), '')

    def test_wrong_board_and_firmware_refuse(self):
        for model, firmware in [('reMarkable 2.0', '3.28.0.172'), ('reMarkable Tatsu', 'changed')]:
            (self.base / 'model').write_text(model)
            (self.base / 'os').write_text(f'IMG_VERSION="{firmware}"\n')
            self.assertNotEqual(self.run_boot().returncode, 0)
            self.assertEqual(self.calls(), '')


if __name__ == '__main__':
    unittest.main()

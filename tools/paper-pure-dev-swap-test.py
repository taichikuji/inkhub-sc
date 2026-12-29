#!/usr/bin/env python3
"""Development swap tests. No device access: every command is a private fixture."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parent / 'remarkable-startup/paper-pure-dev-swap.sh'


class DevSwap(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name)
        self.root = self.base / 'root'
        self.bin = self.root / 'bin'
        self.bin.mkdir(parents=True)
        (self.root / 'run').mkdir()
        self.units = self.base / 'units'
        self.units.mkdir()
        self.power = self.base / 'power'
        self.power.mkdir()
        self.commands = self.base / 'commands'
        self.commands.mkdir()
        self.log = self.base / 'calls'
        self.trial = self.base / 'trial'
        self.startup = self.base / 'startup'
        self.executable('systemctl',
                        'echo "systemctl $*" >> "$CALLS"\n'
                        'case "$1" in\n'
                        'is-active) [ -f "$UNITS/$3" ] ;;\n'
                        'stop) rm -f "$UNITS/$2" ;;\n'
                        'start)\n'
                        '  if [ "$2" = inkhub.service ] && [ -s "$FAILS" ]; then\n'
                        '    n=$(cat "$FAILS"); if [ "$n" -gt 0 ]; then echo $((n - 1)) > "$FAILS"; exit 1; fi\n'
                        '  fi\n'
                        '  : > "$UNITS/$2" ;;\n'
                        'esac')
        self.executable('systemd-run',
                        'echo "systemd-run $*" >> "$CALLS"\n'
                        'while [ $# -gt 0 ] && [ "$1" != /bin/sh ]; do shift; done\n'
                        'exec "$@"')
        self.executable('sha256sum', 'cat >/dev/null 2>&1\n[ "${BAD_SUMS:-0}" = 0 ]')
        self.executable('flock', '[ "${LOCK_HELD:-0}" = 0 ]')
        self.executable('sync', 'exit 0')
        (self.base / 'model').write_bytes(b'reMarkable Tatsu\0')
        self.env = dict(os.environ, PATH=f'{self.commands}:/usr/bin:/bin',
                        CALLS=str(self.log), UNITS=str(self.units),
                        FAILS=str(self.base / 'fails'),
                        INKHUB_REMARKABLE_ROOT=str(self.root),
                        INKHUB_MODEL_FILE=str(self.base / 'model'),
                        INKHUB_WAKE_LOCK_DIR=str(self.power),
                        INKHUB_STARTUP_STATE=str(self.startup),
                        INKHUB_PACKAGE_TRIAL=str(self.trial),
                        INKHUB_DEV_SWAP_SETTLE='1',
                        INKHUB_DEV_SWAP_SELF=str(SCRIPT))

    def executable(self, name, body):
        path = self.commands / name
        path.write_text('#!/bin/sh\n' + body + '\n')
        path.chmod(0o755)

    def stage(self, files, extra=()):
        stage = self.root / 'run/stage-t1'
        stage.mkdir()
        for name, text in files.items():
            (stage / name).write_text(text)
        for name in extra:
            (stage / name).write_text('x')
        (stage / 'SHA256SUMS').write_text('sums\n')
        return stage

    def run_swap(self, *args):
        return subprocess.run(['sh', str(SCRIPT), *(args or ('t1',))], env=self.env,
                              capture_output=True, text=True)

    def calls(self):
        return self.log.read_text() if self.log.exists() else ''

    def inkhub_running(self):
        (self.units / 'inkhub.service').write_text('')

    def test_refusals_stop_nothing_and_take_no_lock(self):
        cases = [('wrong board', lambda: (self.base / 'model').write_text('reMarkable 2.0'), ('t1',)),
                 ('bad id', lambda: self.stage({'a': 'new'}), ('../x',)),
                 ('no stage', lambda: None, ('t1',)),
                 ('resource forks', lambda: self.stage({'a': 'new'}, extra=['._a']), ('t1',)),
                 ('empty stage', lambda: self.stage({}), ('t1',)),
                 ('bad sums', lambda: (self.stage({'a': 'new'}), self.env.update(BAD_SUMS='1')), ('t1',))]
        for what, prepare, args in cases:
            with self.subTest(what):
                self.setUp()
                self.inkhub_running()
                prepare()
                result = self.run_swap(*args)
                self.assertNotEqual(result.returncode, 0)
                self.assertNotIn('stop', self.calls())
                self.assertNotIn('systemd-run', self.calls())
                self.assertFalse((self.power / 'wake_lock').exists())

    def test_swap_on_a_running_inkhub_keeps_the_tablet_off_stock(self):
        self.inkhub_running()
        (self.bin / 'remarkable-session').write_text('old')
        self.stage({'remarkable-session': 'new', 'libra2-reader': 'new reader'})
        result = self.run_swap()
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls()
        self.assertIn('systemd-run --wait --collect --unit=inkhub-package-apply', calls)
        self.assertIn("ExecStopPost=/bin/sh -c 'rm -f", calls)
        self.assertIn('paper-pure-recover.sh', calls)
        self.assertIn('systemctl stop inkhub.service', calls)
        self.assertIn('systemctl start inkhub.service', calls)
        self.assertNotIn('restart', calls)
        self.assertNotIn('xochitl', calls.replace('systemctl is-active --quiet xochitl.service', ''))
        self.assertEqual((self.bin / 'remarkable-session').read_text(), 'new')
        self.assertEqual((self.bin / 'libra2-reader').read_text(), 'new reader')
        self.assertEqual((self.root / 'install-record/dev-swap-t1/remarkable-session').read_text(), 'old')
        self.assertFalse(self.trial.exists())
        self.assertEqual((self.power / 'wake_lock').read_text(), 'inkhub-deploy 900000000000\n')
        self.assertEqual((self.power / 'wake_unlock').read_text(), 'inkhub-deploy\n')

    def test_a_start_that_fails_puts_the_old_binaries_back(self):
        self.inkhub_running()
        (self.bin / 'remarkable-session').write_text('old')
        self.stage({'remarkable-session': 'broken'})
        (self.base / 'fails').write_text('1')
        result = self.run_swap()
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual((self.bin / 'remarkable-session').read_text(), 'old')
        self.assertEqual(self.calls().count('systemctl start inkhub.service'), 2)
        self.assertNotIn('restart', self.calls())
        self.assertTrue((self.units / 'inkhub.service').exists())
        self.assertFalse(self.trial.exists())
        self.assertEqual((self.power / 'wake_unlock').read_text(), 'inkhub-deploy\n')

    def test_from_stock_it_starts_inkhub_the_way_a_boot_does(self):
        (self.units / 'xochitl.service').write_text('')
        self.stage({'remarkable-session': 'new'})
        result = self.run_swap()
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls()
        self.assertIn('systemctl stop xochitl.service', calls)
        self.assertNotIn('systemctl stop inkhub.service', calls)
        self.assertLess(calls.index('systemctl stop xochitl.service'),
                        calls.index('systemctl start inkhub.service'))
        self.assertTrue((self.startup / 'inkhub').exists())
        self.assertEqual((self.bin / 'remarkable-session').read_text(), 'new')

    def test_a_held_package_lock_changes_nothing(self):
        self.inkhub_running()
        (self.bin / 'remarkable-session').write_text('old')
        self.stage({'remarkable-session': 'new'})
        self.env['LOCK_HELD'] = '1'
        result = self.run_swap()
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn('systemctl stop', self.calls())
        self.assertEqual((self.bin / 'remarkable-session').read_text(), 'old')
        self.assertEqual((self.power / 'wake_unlock').read_text(), 'inkhub-deploy\n')


if __name__ == '__main__':
    unittest.main()

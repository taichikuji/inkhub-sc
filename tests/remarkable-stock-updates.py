#!/usr/bin/env python3
"""Exercise the real shell policy without changing host services or mounts."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'tools/remarkable-startup/stock-updates.sh'
UNITS = ('update-engine.service', 'swupdate.service', 'swupdate.socket')

class Policy(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        self.system = self.base / 'system'
        self.marker = self.base / 'blocked'
        (self.base / 'model').write_text('reMarkable Tatsu\0')
        (self.base / 'mounts').write_text('/dev/root / ext4 ro,relatime 0 0\n')
        bindir = self.base / 'bin'
        bindir.mkdir()
        for name in ('systemctl', 'mount', 'sync'):
            p = bindir / name
            p.write_text('#!/bin/sh\nprintf "%s\\n" "' + name + ' $*" >>"$CALLS"\n')
            p.chmod(0o755)
        self.env = dict(os.environ, PATH=str(bindir)+':'+os.environ['PATH'],
            CALLS=str(self.base/'calls'), INKHUB_REMARKABLE_ROOT=str(self.base/'root'),
            INKHUB_SYSTEM_DIR=str(self.system), INKHUB_STOCK_UPDATE_MARKER=str(self.marker),
            INKHUB_MODEL_FILE=str(self.base/'model'), INKHUB_MOUNTS_FILE=str(self.base/'mounts'),
            INKHUB_STOCK_UPDATE_LOCK=str(self.base/'lock'))

    def run_policy(self, action, ok=True):
        result = subprocess.run(['sh', str(SCRIPT), action], env=self.env, capture_output=True, text=True)
        self.assertEqual(result.returncode == 0, ok, result.stderr)
        return result.stdout.strip()

    def test_all_boards_and_reversible_next_boot_policy(self):
        for model in ('reMarkable 1.0', 'reMarkable 2.0', 'reMarkable Tatsu'):
            (self.base/'model').write_text(model+'\0')
            self.assertEqual(self.run_policy('status'), 'allowed')
            self.run_policy('block')
            self.assertEqual(self.run_policy('status'), 'blocked')
            for unit in UNITS:
                self.assertIn('ConditionPathExists=!'+str(self.marker),
                    (self.system/(unit+'.d')/'90-inkhub-stock-updates.conf').read_text())
            self.run_policy('block')  # idempotent
            self.run_policy('allow')
            self.assertEqual(self.run_policy('status'), 'allowed')
            self.run_policy('uninstall')
            self.assertFalse(list(self.system.rglob('90-inkhub-stock-updates.conf')))
        calls = (self.base/'calls').read_text()
        self.assertIn('mount -o remount,ro /', calls)
        self.assertNotIn('stop', calls)
        self.assertNotIn('restart', calls)
        self.assertNotIn('enable', calls)

    def test_foreign_policy_is_not_overwritten(self):
        path = self.system/'swupdate.service.d/90-inkhub-stock-updates.conf'
        path.parent.mkdir(parents=True)
        path.write_text('foreign\n')
        self.run_policy('block', False)
        self.assertFalse(self.marker.exists())
        self.assertEqual(path.read_text(), 'foreign\n')

    def test_default_policy_survives_volatile_etc(self):
        script = SCRIPT.read_text()
        self.assertIn('INKHUB_SYSTEM_DIR:-/usr/lib/systemd/system', script)
        self.assertIn('INKHUB_STOCK_UPDATE_MARKER:-/usr/lib/inkhub-stock-updates-blocked', script)
        ui = (SCRIPT.parents[2] / 'mainline/src/libra2-launcher2/libra2-launcher/examples/remarkable/stock_updates.rs').read_text()
        self.assertIn('"/usr/lib/inkhub-stock-updates-blocked"', ui)

    def test_foreign_marker_and_unknown_model_are_refused(self):
        self.marker.write_text('foreign')
        self.run_policy('allow', False)
        self.assertEqual(self.marker.read_text(), 'foreign')
        (self.base/'model').write_text('Kobo')
        self.run_policy('block', False)

if __name__ == '__main__':
    unittest.main()

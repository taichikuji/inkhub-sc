#!/usr/bin/env python3
"""Backup and reset copy must describe the actual recovery mechanism."""
from pathlib import Path
import re
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class BackupMessaging(unittest.TestCase):
    def test_reinstall_without_stock_fonts_is_not_reported_as_a_failure(self):
        source = (ROOT / 'mainline/phase2/backup/libra2-backup').read_text()
        function = re.search(r'^harvest_fonts\(\) \{.*?^\}', source, re.M | re.S).group()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            marker = root / 'usr/share/libra2-linux/os-name'
            marker.parent.mkdir(parents=True)
            marker.write_text('InkHub')
            script = '''
OS_NAME=InkHub
dest_root=/unused
KOBO_FONTS_SUBDIR=fonts
KOBO_FONTS_DIR=kobo
KOBO_FONTS_STOCK_DIR=/usr/local/Trolltech/QtEmbedded-4.6.2-arm/lib/fonts
say() { :; }
line() { printf '%s\\n' "$*"; }
''' + function + '\nharvest_fonts "$1"\n'
            result = subprocess.run(['sh', '-c', script, 'test', str(root)], capture_output=True, text=True)
            self.assertIn('InkHub is already installed', result.stdout)
            self.assertIn('Existing fonts on the card are kept', result.stdout)
            self.assertIn('Installation can continue', result.stdout)
            self.assertNotIn('could not be saved', result.stdout)

    def test_both_installers_explain_backup_loss(self):
        for path in ('[device]/kobo-installer.jsx', 'kobo-session/session-client.jsx'):
            source = (ROOT / 'web/storefront/app/install' / path).read_text()
            self.assertIn('manual recovery', source)
            self.assertIn('not a switch between systems', source)
            self.assertIn('erases InkHub, books, settings and the on-card backup folder', source)


if __name__ == '__main__':
    unittest.main()

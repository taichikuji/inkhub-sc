#!/usr/bin/env python3
"""Exercise RAM preparation ordering with inert gates/mounts, never devices."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]

class Prepare(unittest.TestCase):
    def test_prewrite_gates(self):
        source = (ROOT/'mainline/phase2/install/prepare').read_text()
        for path, name in [('ram-boot-gate', 'ram_gate'), ('hwcfg-gate', 'board_gate'),
                           ('ram-storage-clock', 'clock_gate'), ('libra2-backup', 'backup_gate'),
                           ('harvest-bt-firmware.sh', 'firmware_gate')]:
            source = source.replace('/sbin/'+path, name)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            firmware = root/'libra2-linux/firmware/rtl_bt'
            firmware.mkdir(parents=True)
            (firmware/'fw').write_bytes(b'firmware')
            (firmware/'cfg').write_bytes(b'configuration')
            harness = r'''
set -eu
step() { printf '%s\n' "$1"; [ "${FAIL:-}" != "$1" ]; }
die() { echo "REFUSED $*"; exit 1; }
id() { echo 0; }
ram_gate() { step ram; }
board_gate() { step board; }
clock_gate() { step clock; }
backup_gate() { [ "$1" = --return-after-backup ]; step backup; }
firmware_gate() { step firmware; }
find_quiesce_target() { QUIESCE_MP="${MOUNTED:-}"; }
do_verify_received() { step verify || die signature; }
umount() { step close-card; }
mount() { step mount; }
mkdir() { :; }
sync() { :; }
apps_offered() { :; }
free_kb() { echo 9999999; }
check_power() { step power; }
TARGET_DISK=/dev/mmcblk0
TARGET_PART=/dev/mmcblk0p1
RECOVERY_PART=/dev/mmcblk0p2
LOG_PART=/dev/mmcblk0p3
LOG_MOUNTPOINT="$FIXTURE"
LOG_SUBDIR=libra2-linux
FAKE_RELEASE="$FIXTURE/libra2-linux/install/session.test"
LAYOUT=unused
MANIFEST=unused
BT_FIRMWARE_SUBDIR=firmware
BT_FIRMWARE_DIR=/lib/firmware/rtl_bt
BT_FIRMWARE_FW=fw
BT_FIRMWARE_CONFIG=cfg
'''+source+'\nprepare_ram_install\necho PREPARED\n'
            def run(**env):
                return subprocess.run(['sh'], input=harness, text=True, capture_output=True,
                    env={**os.environ, 'FIXTURE': str(root), **env}, timeout=5)
            good = run()
            self.assertEqual(good.returncode, 0, good.stdout+good.stderr)
            steps = good.stdout.splitlines()
            self.assertEqual(steps[:8], ['ram', 'board', 'clock', 'verify', 'close-card', 'backup', 'mount', 'verify'])
            self.assertEqual(steps[-3:], ['firmware', 'power', 'PREPARED'])
            for fail in ['ram', 'board', 'clock', 'verify', 'close-card', 'backup', 'mount', 'power']:
                result = run(FAIL=fail)
                self.assertNotEqual(result.returncode, 0, fail)
                self.assertNotIn('PREPARED', result.stdout, fail)
                if fail in ['ram', 'board', 'clock', 'verify', 'close-card']:
                    self.assertNotIn('\nbackup\n', result.stdout)
            result = run(MOUNTED='/old-system')
            self.assertNotEqual(result.returncode, 0)
            self.assertNotIn('\nbackup\n', result.stdout)

if __name__ == '__main__': unittest.main()

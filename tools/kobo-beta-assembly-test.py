#!/usr/bin/env python3
"""Exercise the actual assembly Bluetooth policy without assembling an image."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'scripts/in-container/build-p1-image.sh'
SOURCE = SCRIPT.read_text()
POLICY = SOURCE.split('bt_firmware_state="absent"', 1)[1].split('# --- the mainline overlay', 1)[0]


class Assembly(unittest.TestCase):
    def test_assembly_does_not_hardcode_the_previous_release(self):
        build = (SCRIPT.parents[2] / 'tools/kobo-beta-assemble.sh').read_text()
        self.assertNotIn('0.9.1', build)
        self.assertNotIn('+beta.1', build)
        self.assertIn('INKHUB_RELEASE_VERSION=$release_version', build)
        self.assertIn('P1_COMMIT=$commit_label', build)

    def test_release_requires_current_rotation_and_power_helpers(self):
        section = SOURCE.split('# Release assembly must not silently reuse', 1)[1].split('\nfi', 1)[0]
        for name, directory in (('libra2-orientd', 'orientd'), ('libra2-powerd', 'powerd')):
            self.assertIn(f'[ -s /out/{directory}/{name} ] || die', section)
            self.assertIn(f'install -m 0755 /out/{directory}/{name}', section)
        build = (SCRIPT.parents[2] / 'tools/kobo-beta-assemble.sh').read_text()
        self.assertLess(build.index('-lm -o /out/orientd/libra2-orientd'),
                        build.index('bash /repo/scripts/in-container/build-p1-image.sh'))

    def test_only_the_optional_radio_omission_can_be_absent(self):
        live = SCRIPT.with_name('build-live-image.sh').read_text()
        loop = live[live.index('omitted_list="'):live.index('# They have to be disjoint')]
        with tempfile.TemporaryDirectory() as temp:
            env = dict(os.environ, staging=temp, work=temp,
                       LIVE_OMITTED_PATHS='lib/modules/*/extra')
            command = 'say() { :; }; die() { exit 1; };\n' + loop
            result = subprocess.run(['bash', '-ec', command], env=env)
            self.assertEqual(result.returncode, 0)
            env['LIVE_OMITTED_PATHS'] += ' missing-required-path'
            result = subprocess.run(['bash', '-ec', command], env=env)
            self.assertNotEqual(result.returncode, 0)

    def test_isolated_output_mount_replaces_default(self):
        with tempfile.TemporaryDirectory() as temp:
            repo = Path(temp) / 'repo'
            isolated = Path(temp) / 'package'
            repo.mkdir()
            isolated.mkdir()
            env = dict(os.environ, TEST_REPO=str(repo), LIBRA2_OUT_DIR=str(isolated),
                       LIBRA2_BUILD_LOCK='0')
            libraries = SCRIPT.parents[2] / 'lib'
            command = '''
source "$1/common.sh"
source "$1/docker.sh"
repo_root() { printf "%s" "$TEST_REPO"; }
require_docker() { :; }
require_container_image() { :; }
docker() { if [ "$1" = run ]; then printf "%s\\n" "$@"; fi; }
in_container -- true
'''
            result = subprocess.run(['bash', '-ec', command, 'test', str(libraries)],
                                    env=env, capture_output=True, text=True, check=True)
            mounts = [line for line in result.stdout.splitlines() if line.endswith(':/out')]
            self.assertEqual(mounts, [str(isolated.resolve()) + ':/out'])

    def run_policy(self, release, explicit=False):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'backups/test').mkdir(parents=True)
            (root / 'backups/test/p1-stock.img').write_bytes(b'private stock')
            (root / 'firmware/rtl_bt').mkdir(parents=True)
            (root / 'firmware/rtl_bt/rtl8723ds_fw.bin').write_bytes(b'stale blob')
            (root / 'installer').mkdir()
            helper = root / 'installer/harvest-bt-firmware.sh'
            helper.write_text('#!/bin/sh\ntouch "$repo/harvest-was-run"\n')
            helper.chmod(0o755)
            env = dict(os.environ, repo=temp, fwdir=str(root / 'firmware'),
                       P1_RELEASE_BUILD=str(release),
                       P1_BT_FIRMWARE_SRC=str(root / 'backups/test/p1-stock.img') if explicit else '')
            result = subprocess.run(['bash', '-ec', 'say() { :; }; die() { exit 1; };\n' + POLICY],
                                    env=env, capture_output=True)
            return result.returncode, (root / 'harvest-was-run').exists(), (root / 'firmware/rtl_bt').exists()

    def test_release_ignores_backup_and_removes_cached_blobs(self):
        self.assertEqual(self.run_policy(1), (0, False, False))

    def test_release_refuses_explicit_private_input(self):
        self.assertEqual(self.run_policy(1, explicit=True)[0:2], (1, False))

    def test_development_still_can_harvest(self):
        self.assertEqual(self.run_policy(0), (0, True, True))


if __name__ == '__main__':
    unittest.main()

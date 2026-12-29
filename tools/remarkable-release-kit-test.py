#!/usr/bin/env python3
"""Tiny kit assembly with disposable runtime signatures, no firmware or release keys."""
import contextlib
import importlib.util
import io
import json
import shutil
import tarfile
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('release_kit', Path(__file__).with_name('remarkable-release-kit.py'))
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
ROOT = Path(__file__).resolve().parents[1]
COMMIT = 'a' * 40
spec = importlib.util.spec_from_file_location('package_builder', ROOT / 'tools/remarkable-package.py')
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


class Provenance(unittest.TestCase):
    def test_clean_stable_source_records_actual_commit_and_state(self):
        with patch.object(kit.subprocess, 'check_output', side_effect=[COMMIT + '\n', '']) as git:
            self.assertEqual(kit.source_provenance('1.0.0'),
                             dict(source_commit=COMMIT, source_dirty=False))
        self.assertEqual(git.call_args_list[0].args[0], ['git', 'rev-parse', 'HEAD'])
        self.assertIn('--untracked-files=all', git.call_args.args[0])
        self.assertIn('--ignore-submodules=none', git.call_args.args[0])

    def test_stable_rejects_unstaged_staged_untracked_and_submodule_changes(self):
        for status in (' M source.rs\n', 'M  source.rs\n', '?? source.rs\n', ' m vendor/submodule\n'):
            with self.subTest(status=status), \
                    patch.object(kit.subprocess, 'check_output', side_effect=[COMMIT, status]):
                with self.assertRaisesRegex(ValueError, 'clean source repository'):
                    kit.source_provenance('1.0.0')

    def test_prerelease_records_real_dirty_flag(self):
        for status in ('', ' M source.rs\n'):
            with self.subTest(status=status), \
                    patch.object(kit.subprocess, 'check_output', side_effect=[COMMIT, status]):
                self.assertEqual(kit.source_provenance('1.0.0_RC')['source_dirty'], bool(status))

    def test_git_failure_never_becomes_clean_provenance(self):
        for responses in ([subprocess.CalledProcessError(1, 'git')],
                          [COMMIT, subprocess.CalledProcessError(1, 'git')]):
            with patch.object(kit.subprocess, 'check_output', side_effect=responses):
                with self.assertRaises(subprocess.CalledProcessError):
                    kit.source_provenance('1.0.0')

    def test_invalid_version_cannot_bypass_stable_guard(self):
        with patch.object(kit.subprocess, 'check_output') as git:
            for version in ('', 'stable', '1.0', '1.0.0\ninvalid'):
                with self.assertRaisesRegex(ValueError, 'Invalid repository VERSION'):
                    kit.source_provenance(version)
            git.assert_not_called()


class Assembly(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        base = Path(self.temp.name)
        self.root = base / 'repo'
        self.root.mkdir()
        (self.root / 'VERSION').write_text('1.0.0\n')
        (self.root / 'tools').symlink_to(ROOT / 'tools', target_is_directory=True)
        self.source = base / 'source'
        for name in kit.TREES:
            (self.source / name).mkdir(parents=True)
        (self.source / 'share/fastfetch').mkdir()
        for name in ('bin/libra2-koreader', 'app-assets/libra2-koreader/koreader/reader.lua',
                     'startup/package-worker', 'bin/minisign', 'bin/libra2-powerd',
                     'bin/remarkable-power-request', 'bin/paper-pure-bridge',
                     'bin/libra2-orientd', 'startup/paper-pure-install.sh',
                     'startup/install.sh', 'startup/install-power.sh'):
            path = self.source / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('fixture')
        self.binaries = base / 'binaries'
        self.binaries.mkdir()
        names = ['remarkable-session', 'libra2-reader', 'libra2-calibred'] + [
            'libra2-' + name for name in kit.audit.APPS]
        for name in names:
            (self.binaries / name).write_text('fixture ' + name)
            (self.binaries / name).chmod(0o755)
        (self.binaries / 'SHA256SUMS').write_text(''.join(
            kit.audit.digest(self.binaries / name) + '  ' + name + '\n' for name in names))
        self.output = base / 'result'
        self.trust = self.root / 'br2-external/configs/inkhub-keys'
        self.trust.mkdir(parents=True)
        self.secret, self.public = base / 'test.key', self.trust / 'primary.pub'
        subprocess.run(['minisign', '-G', '-W', '-s', str(self.secret), '-p', str(self.public)],
                       check=True, capture_output=True)
        shutil.copyfile(self.public, self.trust / 'reserve.pub')
        for name in ('primary.pub', 'reserve.pub'):
            shutil.copyfile(self.trust / name, self.source / 'package-keys' / name)
        self.runtime_source = base / 'runtime-source'
        (self.runtime_source / 'bin').mkdir(parents=True)
        for name in names:
            shutil.copy2(self.binaries / name, self.runtime_source / 'bin' / name)
        self.runtime = base / 'runtime.inkhub'
        self.write_runtime()
        self.enterContext(patch.object(kit, 'ROOT', self.root))
        self.git = self.enterContext(patch.object(kit.subprocess, 'check_output',
                                                side_effect=[COMMIT, '', COMMIT, '']))
        self.sign = self.enterContext(patch.object(kit, 'sign_kit'))
        self.enterContext(patch.object(kit, 'refresh_helpers', return_value={}))
        self.enterContext(patch.object(kit.audit, 'audit', return_value={'passed': True, 'errors': []}))
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))

    def write_runtime(self, platform='remarkable-paper-pure', version='1.0.0', build=123):
        self.runtime.unlink(missing_ok=True)
        builder.package(self.runtime_source, self.runtime, self.secret, 'runtime', 'inkhub',
                        version, build, 'InkHub', 'Fixture', 'Tools', platform)

    def assemble(self, device='remarkable-paper-pure', **options):
        args = dict(ota_url=f'https://downloads.example/updates/{kit.ota.TARGETS[device]}.json',
                    runtime_package=self.runtime, runtime_public_key=self.public)
        args.update(options)
        kit.assemble(self.source, self.binaries, self.output, device, 123, Path('unused.key'), 'unused', **args)

    def test_stable_kit_records_provenance_pending_acceptance_and_shared_power_defaults(self):
        self.assemble()
        manifest = json.loads((self.output / 'manifest.json').read_text())
        self.assertEqual(manifest['version'], '1.0.0')
        self.assertEqual(manifest['source_commit'], COMMIT)
        self.assertIs(manifest['source_dirty'], False)
        self.assertEqual(manifest['acceptance'], 'pending')
        self.assertEqual(manifest['stock_firmware'], '3.28.0.172')
        payload = self.output / 'payload'
        self.assertEqual((payload / 'share/fastfetch/build.txt').read_text(),
                         'INKHUB_OS="InkHub 1.0.0"\nINKHUB_BUILD="123"\n')
        power = (payload / 'preferences/power.conf').read_text()
        self.assertTrue(power.strip())
        self.assertTrue(all(not line.strip() or line.startswith('#') for line in power.splitlines()))
        self.assertNotIn('never', power)
        self.assertNotIn('Development trial', power)
        entry = next(e for e in manifest['entries'] if e['path'] == 'preferences/power.conf')
        self.assertEqual(entry['sha256'], kit.audit.digest(payload / entry['path']))
        kit.verify_archive(self.output / manifest['archive'], manifest['entries'])
        self.sign.assert_called_once()
        report = json.loads((self.output / 'audit.json').read_text())
        self.assertIn('bin/libra2-koreader', report['inherited_paths'])
        self.assertNotIn('bin/remarkable-session', report['inherited_paths'])
        with tarfile.open(self.runtime, 'r:') as archive:
            raw = archive.extractfile('manifest.json').read()
        self.assertEqual((payload / 'packages/installed/runtime-inkhub.json').read_bytes(), raw)
        self.assertEqual((payload / 'preferences/ota-url').read_text(),
                         'https://downloads.example/updates/remarkable-paper-pure.json\n')
        for path in ('preferences/ota-url', 'packages/installed/runtime-inkhub.json'):
            entry = next(e for e in manifest['entries'] if e['path'] == path)
            self.assertEqual(entry['sha256'], kit.audit.digest(payload / path))
            self.assertIn(entry['sha256'] + '  ' + path, (payload / 'FILES.sha256').read_text())

    def test_rm2_requires_shared_armv7_package_and_feed(self):
        self.write_runtime(platform='remarkable-1')
        self.assemble(device='remarkable-2')
        self.assertEqual((self.output / 'payload/preferences/ota-url').read_text(),
                         'https://downloads.example/updates/remarkable-1.json\n')

    def test_endpoint_is_explicit_https_and_platform_specific(self):
        for url in ('http://downloads.example/updates/remarkable-paper-pure.json',
                    'https://downloads.example/updates/remarkable-2.json',
                    'https://downloads.example/updates/remarkable-1.json',
                    'https://downloads.example/updates/remarkable-paper-pure.json?token=secret'):
            with self.subTest(url=url), self.assertRaises(ValueError):
                self.git.side_effect = [COMMIT, '']
                self.assemble(ota_url=url)
            self.assertFalse(self.output.exists())
        self.sign.assert_not_called()

    def test_wrong_version_build_platform_or_missing_application_fails_before_copy(self):
        for args in ({'version': '1.0.1'}, {'build': 124}, {'platform': 'remarkable-1'}):
            self.write_runtime(**args)
            self.git.side_effect = [COMMIT, '']
            with self.subTest(args=args), self.assertRaises(ValueError):
                self.assemble()
            self.assertFalse(self.output.exists())
        (self.runtime_source / 'bin/libra2-reader').unlink()
        self.write_runtime()
        self.git.side_effect = [COMMIT, '']
        with self.assertRaisesRegex(ValueError, 'missing fresh application'):
            self.assemble()
        self.sign.assert_not_called()

    def test_signed_stale_binary_or_extra_asset_is_not_accepted_as_baseline(self):
        (self.runtime_source / 'bin/libra2-reader').write_bytes(b'stale')
        self.write_runtime()
        with self.assertRaisesRegex(ValueError, 'baseline differs'):
            self.assemble()
        self.sign.assert_not_called()

    def test_every_runtime_asset_and_mode_is_checked(self):
        (self.runtime_source / 'fonts').mkdir()
        (self.runtime_source / 'fonts/test.font').write_bytes(b'new')
        (self.source / 'fonts/test.font').write_bytes(b'old')
        self.write_runtime()
        with self.assertRaisesRegex(ValueError, 'baseline differs.*fonts/test.font'):
            self.assemble()
        self.sign.assert_not_called()

    def test_mode_mismatch_is_not_accepted(self):
        (self.binaries / 'libra2-reader').chmod(0o644)
        with self.assertRaisesRegex(ValueError, 'baseline differs.*libra2-reader'):
            self.assemble()
        self.sign.assert_not_called()

    def test_trust_key_and_packaged_keys_must_match_release_trust(self):
        wrong = self.source / 'package-keys/reserve.pub'
        wrong.write_bytes(b'untrusted')
        with self.assertRaisesRegex(ValueError, 'not a release trust key'):
            self.assemble(runtime_public_key=wrong)
        self.git.side_effect = [COMMIT, '']
        with self.assertRaisesRegex(ValueError, 'Staged package trust key differs'):
            self.assemble()
        self.sign.assert_not_called()

    def test_tampered_signature_is_rejected_before_copy(self):
        data = bytearray(self.runtime.read_bytes())
        data[520] ^= 1  # Change a signed manifest byte, leaving the tar header intact.
        self.runtime.write_bytes(data)
        with self.assertRaises(subprocess.CalledProcessError):
            self.assemble()
        self.assertFalse(self.output.exists())
        self.sign.assert_not_called()

    def test_personal_settings_records_and_backups_are_not_inherited_or_deleted(self):
        paths = ('preferences/ota-url', 'preferences/ota-local-test', 'preferences/sync/token',
                 'packages/installed/runtime-inkhub.json', 'packages/backups/private/data',
                 'books/private.epub', 'data/private', 'cache/private')
        for name in paths:
            path = self.source / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b'private fixture')
        self.assemble()
        payload = self.output / 'payload'
        for name in paths:
            self.assertEqual((self.source / name).read_bytes(), b'private fixture')
            self.assertFalse((payload / name).exists() and (payload / name).read_bytes() == b'private fixture')
        self.assertEqual(list((payload / 'packages/backups').iterdir()), [])

    def test_extra_private_or_backup_key_is_never_copied(self):
        for name in ('primary.key', 'primary.pub.bak'):
            path = self.source / 'package-keys' / name
            path.write_bytes(b'private fixture')
            self.git.side_effect = [COMMIT, '']
            with self.assertRaisesRegex(ValueError, 'must contain only'):
                self.assemble()
            self.assertFalse(self.output.exists())
            self.assertEqual(path.read_bytes(), b'private fixture')
            path.unlink()

    def test_intentional_cross_tree_app_link_survives(self):
        shutil.copy2(self.binaries / 'libra2-reader', self.source / 'bin/libra2-reader')
        app = self.source / 'app-manifests/reader'
        app.mkdir()
        (app / 'libra2-reader').symlink_to('../../bin/libra2-reader')
        self.assemble()
        linked = self.output / 'payload/app-manifests/reader/libra2-reader'
        self.assertTrue(linked.is_symlink())
        self.assertEqual(linked.read_bytes(), (self.binaries / 'libra2-reader').read_bytes())

    def test_linked_source_file_or_helper_cannot_copy_private_data_or_mutate_source(self):
        private = self.source.parent / 'private'
        private.write_bytes(b'private fixture')
        for relative in ('share.conf', 'bin/libra2-reader', 'fonts/linked-font'):
            path = self.source / relative
            path.symlink_to(private)
            self.git.side_effect = [COMMIT, '']
            with self.subTest(relative=relative), self.assertRaises(ValueError):
                self.assemble()
            self.assertFalse(self.output.exists())
            self.assertEqual(private.read_bytes(), b'private fixture')
            path.unlink()
        self.sign.assert_not_called()

    def test_dirty_stable_refuses_before_creating_output(self):
        self.git.side_effect = [COMMIT, ' M firmware.rs\n']
        with self.assertRaisesRegex(ValueError, 'clean source repository'):
            self.assemble()
        self.assertFalse(self.output.exists())
        self.sign.assert_not_called()

    def test_source_changed_during_assembly_is_never_signed(self):
        for final in [('b' * 40, ''), (COMMIT, ' M firmware.rs\n')]:
            with self.subTest(final=final):
                self.output = self.output.with_name('changed-' + final[0][:1] + str(bool(final[1])))
                self.git.side_effect = [COMMIT, '', *final]
                with self.assertRaisesRegex(ValueError, 'changed during|clean source repository'):
                    self.assemble()
                self.assertFalse((self.output / 'manifest.json').exists())
                self.sign.assert_not_called()


if __name__ == '__main__':
    unittest.main()

#!/usr/bin/env python3
import importlib.util
import json
from pathlib import Path
import os
import subprocess
import tempfile
import types
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('fresh', Path(__file__).with_name('remarkable-fresh-web-helper.py'))
fresh = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fresh)


class Fresh(unittest.TestCase):
    def manifest_fixture(self, root, device='remarkable-1', version='1.0.0_RC', archive_name='kit.tar.gz'):
        archive = root / 'kit.tar.gz'
        archive.write_bytes(b'fixture archive')
        value = {'schema': 1, 'kind': 'fresh-install-kit',
                 'device': 'remarkable-paper-pure' if device == 'paper-pure' else device,
                 'model': fresh.web.MODELS[device][0], 'version': version,
                 'archive': archive_name, 'size': archive.stat().st_size,
                 'sha256': fresh.web.digest(archive), 'entries': []}
        manifest = root / 'manifest.json'
        manifest.write_text(json.dumps(value))
        return manifest

    def test_rc_is_pinned_and_verified_on_every_model(self):
        for device in fresh.web.MODELS:
            with self.subTest(device=device), tempfile.TemporaryDirectory() as directory:
                manifest = self.manifest_fixture(Path(directory), device)
                with patch.object(fresh.subprocess, 'run') as signature, patch.object(fresh.kit, 'verify_archive') as inventory:
                    value, archive = fresh.verified_manifest(manifest, Path('release.pub'), device, '1.0.0_RC')
                    self.assertEqual(value['version'], '1.0.0_RC')
                    self.assertEqual(signature.call_args.args[0], ['minisign', '-Vm', str(manifest), '-p', 'release.pub'])
                    inventory.assert_called_once_with(archive, [])

    def test_signed_previous_version_is_not_the_requested_rc(self):
        with tempfile.TemporaryDirectory() as directory:
            manifest = self.manifest_fixture(Path(directory), version='0.9.1')
            with patch.object(fresh.subprocess, 'run'), patch.object(fresh.kit, 'verify_archive') as inventory:
                with self.assertRaisesRegex(ValueError, 'Expected the signed 1.0.0_RC'):
                    fresh.verified_manifest(manifest, Path('release.pub'), expected_version='1.0.0_RC')
                inventory.assert_not_called()

    def test_signature_failure_prevents_manifest_use(self):
        with patch.object(fresh.subprocess, 'run', side_effect=subprocess.CalledProcessError(1, 'minisign')):
            with self.assertRaises(subprocess.CalledProcessError):
                fresh.verified_manifest(Path('absent.json'), Path('release.pub'), expected_version='1.0.0_RC')

    def test_archive_name_cannot_escape_or_be_a_directory(self):
        for name in ('..', '.', '../kit.tar.gz', '/kit.tar.gz', 'dir/kit.tar.gz', 'dir\\kit.tar.gz', ''):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                manifest = self.manifest_fixture(Path(directory), archive_name=name)
                with patch.object(fresh.subprocess, 'run'):
                    with self.assertRaisesRegex(ValueError, 'beside its manifest'):
                        fresh.verified_manifest(manifest, Path('release.pub'), expected_version='1.0.0_RC')

    def test_preflight_refuses_wrong_model_before_transfer(self):
        backend = fresh.Backend.__new__(fresh.Backend)
        backend.args = types.SimpleNamespace(device='remarkable-1')
        with patch.object(backend, 'ssh', return_value='reMarkable 2.0\narmv7l\nIMG_VERSION="3.28.0.172"') as ssh:
            with self.assertRaisesRegex(RuntimeError, 'verified stock'):
                backend.preflight()
            self.assertEqual(ssh.call_count, 1)
            self.assertIn('test ! -e /home/root/inkhub-dev', ssh.call_args.args[0])

    def test_low_space_refuses_before_transfer(self):
        backend = fresh.Backend.__new__(fresh.Backend)
        backend.args = types.SimpleNamespace(device='remarkable-1', candidate=types.SimpleNamespace(stat=lambda: types.SimpleNamespace(st_size=100)))
        backend.manifest = {'entries': [{'type': 'file', 'size': 100}]}
        with patch.object(backend, 'ssh', side_effect=['reMarkable 1.0\narmv7l\nIMG_VERSION="3.28.0.172"',
                'Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/home 1000 900 100 90% /home']):
            with self.assertRaisesRegex(RuntimeError, 'Insufficient'):
                backend.preflight()

    def test_browser_status_identifies_fresh_trial(self):
        backend = types.SimpleNamespace(fresh=True, args=types.SimpleNamespace(device='remarkable-1'), manifest={'version': '0.9.1'})
        session = fresh.web.Session(backend)
        token = session.request('/pair', {'device': 'remarkable-1', 'code': session.code}, '')['token']
        self.assertTrue(session.request('/status', {}, 'Bearer ' + token)['fresh'])

    def trial(self, decision='restore', finish_only=False, installed=False, foreign=False, model='reMarkable 1.0'):
        with tempfile.TemporaryDirectory() as d:
            temp = Path(d)
            home = temp / 'home/root'
            root = home / 'inkhub-dev'
            job = home / ('inkhub-install-' + 'a'*32)
            for directory in (root / 'startup', root / 'preferences', job,
                              temp / 'run/systemd/system', temp / 'run/inkhub-startup',
                              temp / 'etc/systemd/system', temp / 'usr/lib/systemd/system', temp / 'bin'):
                directory.mkdir(parents=True, exist_ok=True)
            (temp / 'model').write_text(model)
            (root / 'FILES.sha256').write_text('fixture')
            (root / 'startup/inkhub-power.service').write_text('fixture-power-unit')
            (root / 'startup/inkhub.service').write_text('[Service]\nEnvironment=INKHUB_PAPER_PURE_BRIDGE=fixture\n')
            (root / 'startup/inkhub.service.rm2').write_text('[Unit]\nRequires=inkhub-select.service\nAfter=inkhub-select.service dbus.socket\nOnFailure=inkhub-stock-recovery.service\n[Service]\nEnvironment=INKHUB_VENDOR_LIBRARY_PATH=fixture\n')
            (root / 'startup/paper-pure-install.sh').write_text('#!/bin/sh\nexit 0\n')
            (root / 'startup/install.sh').write_text('#!/bin/sh\nprintf stock > "' + str(root / 'preferences/startup') + '"\n')
            (job / 'decision').write_text(decision)
            (job / 'status').write_text('installed' if installed else 'starting')
            if foreign: (temp / 'etc/systemd/system/inkhub.service').write_text('foreign')
            for name, script in {
                'systemctl': '#!/bin/sh\nprintf "%s\\n" "$*" >> "$CALL_LOG"\n',
                'sleep': '#!/bin/sh\nexit 0\n', 'sync': '#!/bin/sh\nexit 0\n',
                'sha256sum': '#!/bin/sh\nexit 0\n',
            }.items():
                target = temp / 'bin' / name
                target.write_text(script); target.chmod(0o755)
            source = (Path(__file__).parent / 'remarkable-startup/fresh-trial.sh').read_text()
            for path in ('/home/root', '/etc/systemd/system', '/usr/lib/systemd/system', '/run/systemd/system', '/run/inkhub-startup'):
                source = source.replace(path, str(temp) + path)
            source = source.replace('/proc/device-tree/model', str(temp / 'model'))
            runner = temp / 'trial.sh'; runner.write_text(source)
            env = dict(os.environ, PATH=str(temp/'bin') + ':' + os.environ['PATH'], CALL_LOG=str(temp/'calls'))
            first = subprocess.run(['sh', str(runner), str(job)] + (['finish'] if finish_only else []), env=env, capture_output=True)
            if not finish_only:
                subprocess.run(['sh', str(runner), str(job), 'finish'], env=env, check=True, capture_output=True)
            return first.returncode, (job/'status').read_text().strip(), (temp/'calls').read_text() if (temp/'calls').exists() else '', root.exists(), (home/('inkhub-trial-'+'a'*32)).exists()

    def test_return_restores_stock_and_preserves_trial_data(self):
        code, status, calls, root, preserved = self.trial()
        self.assertEqual((code, status, root, preserved), (0, 'restored', False, True))
        self.assertIn('start xochitl.service', calls)
        self.assertNotIn('enable', calls)

    def test_install_commits_and_finish_does_not_restore(self):
        code, status, calls, root, preserved = self.trial('install')
        self.assertEqual((code, status, root, preserved), (0, 'installed', True, False))
        self.assertNotIn('start xochitl.service', calls)

    def test_refused_foreign_install_is_not_stopped(self):
        code, status, calls, root, preserved = self.trial(foreign=True)
        self.assertNotEqual(code, 0)
        self.assertEqual(status, 'failed')
        self.assertNotIn('stop ', calls)
        self.assertTrue(root)

    def test_finish_before_ownership_does_not_touch_services(self):
        self.assertEqual(self.trial(finish_only=True)[1:3], ('failed', ''))

    def test_other_boards_return_without_installing(self):
        for model in ('reMarkable 2.0', 'reMarkable Tatsu'):
            with self.subTest(model=model):
                code, status, calls, root, preserved = self.trial(model=model)
                self.assertEqual((code, status, root, preserved), (0, 'restored', False, True))
                self.assertNotIn('enable', calls)

    def test_pure_installs_from_stock_then_starts_its_boot_adapter(self):
        code, status, calls, root, preserved = self.trial('install', model='reMarkable Tatsu')
        self.assertEqual((code, status, root, preserved), (0, 'installed', True, False))
        self.assertIn('start xochitl.service', calls)
        self.assertIn('start inkhub-paper-pure-boot.service', calls)

    def test_rm2_uses_shared_commit(self):
        self.assertEqual(self.trial('install', model='reMarkable 2.0')[:2], (0, 'installed'))


if __name__ == '__main__': unittest.main()

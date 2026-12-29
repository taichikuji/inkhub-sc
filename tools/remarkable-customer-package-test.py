#!/usr/bin/env python3
"""Tiny customer bundles and helper version checks, without builds or devices."""
import contextlib
import importlib.util
import io
import json
from pathlib import Path
import plistlib
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile


def load(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(name + '.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


mac = load('remarkable-customer-package')
linux = load('remarkable-customer-linux-package')
helper = load('remarkable-customer-helper')
ROOT = Path(__file__).resolve().parents[1]
REAL_RUN = subprocess.run


class CustomerPackages(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / 'VERSION').write_text('1.0.0\n')
        (self.root / 'tools').symlink_to(ROOT / 'tools', target_is_directory=True)
        (self.root / 'LICENSE').write_text('fixture licence')
        self.kit = self.root / 'kit'
        self.kit.mkdir()
        self.archive = self.kit / 'kit.tar.gz'
        with tarfile.open(self.archive, 'w:gz'):
            pass
        (self.kit / 'manifest.json.minisig').write_text('fixture signature')
        key = self.root / 'br2-external/configs/inkhub-keys/primary.pub'
        key.parent.mkdir(parents=True)
        key.write_text('fixture key')
        self.inputs = self.root / 'inputs'
        self.inputs.mkdir()
        with tarfile.open(self.inputs / 'python-macos-arm64.tar.gz', 'w:gz'):
            pass
        (self.inputs / 'python-macos-arm64-full.tar.zst').write_bytes(b'fixture notices')
        with zipfile.ZipFile(self.inputs / 'minisign-macos.zip', 'w') as archive:
            archive.writestr('minisign', b'fixture verifier')
        pins = {name: mac.digest(self.inputs / name) for name in mac.PINS}
        self.enterContext(patch.object(mac, 'ROOT', self.root))
        self.enterContext(patch.object(linux, 'ROOT', self.root))
        self.enterContext(patch.object(mac, 'PINS', pins))
        # Replace external signature verification and platform-only commands.
        # Version checks, hashing, copying, and archive inventory checks stay real.
        self.commands = self.enterContext(patch.object(subprocess, 'run', side_effect=self.command))
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))

    def command(self, args, **kwargs):
        if args[0] == '/usr/bin/tar':
            root = Path(args[args.index('-C') + 1]) / 'python'
            (root / 'licenses').mkdir(parents=True)
            (root / 'licenses/LICENSE').write_text('fixture licence')
            (root / 'PYTHON.json').write_text('{}')
        elif args[0] == '/usr/bin/xcrun':
            Path(args[args.index('-o') + 1]).write_text('fixture launcher')
        elif args[0] != 'minisign' and not args[0].endswith('/python/bin/python3'):
            self.fail('Unexpected external command: ' + str(args))

    def manifest(self, version='1.0.0', device='remarkable-1', build=123):
        value = dict(schema=1, kind='fresh-install-kit',
                     device='remarkable-paper-pure' if device == 'paper-pure' else device,
                     model=linux.fresh.web.MODELS[device][0], version=version, build=build,
                     archive=self.archive.name, size=self.archive.stat().st_size,
                     sha256=mac.digest(self.archive), entries=[])
        (self.kit / 'manifest.json').write_text(json.dumps(value))

    def package(self, platform, output, device='remarkable-1', app=False):
        if platform == 'mac':
            mac.package(self.inputs, self.kit, output, device, app)
        else:
            linux.package(self.kit, device, output)

    def test_exact_repository_versions_package_on_every_device(self):
        for version in ('1.0.0', '1.0.0_RC', '1.2.3'):
            (self.root / 'VERSION').write_text(version + '\n')
            for device in linux.fresh.web.MODELS:
                self.manifest(version, device)
                for platform in ('mac', 'linux'):
                    with self.subTest(version=version, device=device, platform=platform):
                        output = self.root / (version + device + platform)
                        self.package(platform, output, device)
                        if platform == 'mac':
                            self.assertEqual((output / 'VERSION').read_text(), version + '\n')
                            metadata = json.loads((output / 'PACKAGING.json').read_text())
                            self.assertEqual(metadata['version'], version)
                            manifest = json.loads((output / 'release/manifest.json').read_text())
                        else:
                            with tarfile.open(output) as archive:
                                self.assertEqual(archive.extractfile('InkHub-Installer/VERSION').read(),
                                                 (version + '\n').encode())
                                manifest = json.load(archive.extractfile('InkHub-Installer/release/manifest.json'))
                        self.assertEqual(manifest['version'], version)

    def test_mismatched_versions_refused_without_output(self):
        for version in ('1.0.0_RC', '0.9.1', '1.0.1', '1.0.0+build', None):
            self.manifest(version)
            for platform in ('mac', 'linux'):
                with self.subTest(version=version, platform=platform):
                    output = self.root / 'refused'
                    with self.assertRaisesRegex(ValueError, '1.0.0'):
                        self.package(platform, output)
                    self.assertFalse(output.exists())

    def test_standalone_bundle_imports_include_ota_dependency_without_checkout(self):
        self.manifest()
        unrelated = self.root / 'unrelated-cwd'
        unrelated.mkdir()
        for variant in ('mac-folder', 'mac-app', 'linux'):
            with self.subTest(variant=variant):
                output = self.root / variant
                if variant == 'linux':
                    self.package('linux', output)
                    extracted = self.root / 'extracted'
                    with tarfile.open(output) as archive:
                        archive.extractall(extracted, filter='data')
                    tree = extracted / 'InkHub-Installer'
                    readme = (tree / 'README.txt').read_text()
                    self.assertIn('Linux installation is supported.', readme)
                    self.assertIn('Paper Pure on Arch Linux with Chromium', readme)
                    self.assertIn('individual Linux distributions may need USB setup.', readme)
                    self.assertNotIn('\u2014', readme)
                else:
                    self.package('mac', output, app=variant == 'mac-app')
                    tree = output / 'Contents/Resources' if variant == 'mac-app' else output
                dependency = tree / 'tools/remarkable-ota-feed.py'
                self.assertTrue(dependency.is_file())
                self.assertFalse(dependency.is_symlink())
                self.assertEqual(dependency.read_bytes(), (ROOT / 'tools/remarkable-ota-feed.py').read_bytes())
                before = sorted(str(path.relative_to(tree)) for path in tree.rglob('*'))
                # This is a real fresh interpreter, not the packaging command
                # stub. Isolated mode removes checkout/cwd import fallbacks;
                # -B protects the eventual app seal from bytecode writes.
                args = [sys.executable, '-I', '-B', str(tree / 'tools/remarkable-customer-helper.py'), '--help']
                result = REAL_RUN(args, cwd=unrelated, capture_output=True, text=True, timeout=30)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn('--device', result.stdout)
                self.assertEqual(sorted(str(path.relative_to(tree)) for path in tree.rglob('*')), before)
                # Regression control: the old incomplete bundle must fail,
                # even though the source module is available in this checkout.
                dependency.unlink()
                result = REAL_RUN(args, cwd=unrelated, capture_output=True, text=True, timeout=30)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('remarkable-ota-feed.py', result.stderr)

    def test_missing_or_invalid_version_never_falls_back_to_manifest(self):
        self.manifest()
        for version in ('', 'not-a-release', None):
            path = self.root / 'VERSION'
            if version is None:
                path.unlink()
            else:
                path.write_text(version)
            for platform in ('mac', 'linux'):
                with self.subTest(version=version, platform=platform):
                    with self.assertRaises((ValueError, FileNotFoundError)):
                        self.package(platform, self.root / 'refused')
                    self.assertFalse((self.root / 'refused').exists())

    def test_wrong_device_and_bad_signature_are_still_refused(self):
        self.manifest(device='remarkable-2')
        for platform in ('mac', 'linux'):
            with self.subTest(platform=platform):
                with self.assertRaises(ValueError):
                    self.package(platform, self.root / 'refused')
                self.assertFalse((self.root / 'refused').exists())
        self.manifest()
        self.commands.side_effect = subprocess.CalledProcessError(1, 'minisign')
        for platform in ('mac', 'linux'):
            with self.assertRaises(subprocess.CalledProcessError):
                self.package(platform, self.root / 'refused')
            self.assertFalse((self.root / 'refused').exists())

    def test_app_versions_track_repository_and_signed_build(self):
        for version, numeric, build in [('1.0.0', '1.0.0', 124),
                                        ('1.0.0_RC', '1.0.0', 123),
                                        ('1.2.3_RC', '1.2.3', 456)]:
            with self.subTest(version=version, build=build):
                (self.root / 'VERSION').write_text(version + '\n')
                self.manifest(version, build=build)
                output = self.root / (version + '.app')
                self.package('mac', output, app=True)
                with (output / 'Contents/Info.plist').open('rb') as stream:
                    plist = plistlib.load(stream)
                self.assertEqual(plist['CFBundleShortVersionString'], numeric)
                self.assertEqual(plist['CFBundleVersion'], str(build))
                self.assertEqual((output / 'Contents/Resources/VERSION').read_text(), version + '\n')
                packaged = json.loads((output / 'Contents/Resources/release/manifest.json').read_text())
                self.assertEqual(plist['CFBundleVersion'], str(packaged['build']))

    def test_app_invalid_or_missing_signed_build_refused_before_output(self):
        for build in (None, True, False, 0, -1, '123', 1.5):
            with self.subTest(build=build):
                self.manifest(build=build)
                if build is None:
                    path = self.kit / 'manifest.json'
                    manifest = json.loads(path.read_text())
                    del manifest['build']
                    path.write_text(json.dumps(manifest))
                output = self.root / 'refused.app'
                with self.assertRaisesRegex(ValueError, 'build must be a positive integer'):
                    self.package('mac', output, app=True)
                self.assertFalse(output.exists())
                self.assertEqual(self.commands.call_args.args[0][0], 'minisign')

    def test_app_signature_failure_never_writes_bundle_metadata(self):
        self.manifest(build=124)
        self.commands.side_effect = subprocess.CalledProcessError(1, 'minisign')
        output = self.root / 'refused.app'
        with self.assertRaises(subprocess.CalledProcessError):
            self.package('mac', output, app=True)
        self.assertFalse(output.exists())

    def run_helper(self):
        # Use a non-symlink path so resolving __file__ selects the fixture root.
        with patch.object(helper, '__file__', str(self.root / 'helper/entry.py')), \
                patch.object(helper.sys, 'argv', ['helper', '--device', 'remarkable-1']), \
                patch.object(helper.sys.stdin, 'isatty', return_value=True):
            helper.main()

    def helper_kit(self, version):
        self.manifest(version)
        (self.root / 'release').symlink_to(self.kit, target_is_directory=True)

    def test_helper_uses_packaged_pin_and_verifies_before_connection(self):
        self.helper_kit('1.0.0')
        with patch.object(helper.transport, 'CustomerSSH') as connection, \
                patch.object(helper, 'Backend') as backend, patch.object(helper, 'serve'):
            self.run_helper()
            connection.return_value.connect.assert_called_once()
            self.assertEqual(backend.call_args.args[0].version, '1.0.0')
        self.assertEqual(self.commands.call_args.args[0][0], 'minisign')

    def test_helper_rejects_old_signed_kit_before_connection(self):
        self.helper_kit('1.0.0_RC')
        with patch.object(helper.transport, 'CustomerSSH') as connection:
            with self.assertRaisesRegex(ValueError, 'Expected the signed 1.0.0'):
                self.run_helper()
            connection.assert_not_called()

    def test_helper_signature_failure_prevents_connection(self):
        self.helper_kit('1.0.0')
        self.commands.side_effect = subprocess.CalledProcessError(1, 'minisign')
        with patch.object(helper.transport, 'CustomerSSH') as connection:
            with self.assertRaises(subprocess.CalledProcessError):
                self.run_helper()
            connection.assert_not_called()

    def test_helper_requires_independent_packaged_pin(self):
        self.helper_kit('1.0.0')
        (self.root / 'VERSION').unlink()
        with patch.object(helper.transport, 'CustomerSSH') as connection:
            with self.assertRaises(FileNotFoundError):
                self.run_helper()
            connection.assert_not_called()
        self.commands.assert_not_called()


class SourceHelper(unittest.TestCase):
    """Exercise the upstream helper's actual source path, outside its cwd."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.enterContext(contextlib.chdir(self.temp.name))
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.enterContext(patch.object(helper.sys, 'argv', ['helper', '--device', 'paper-pure']))
        self.enterContext(patch.object(helper.sys.stdin, 'isatty', return_value=True))
        self.connection = self.enterContext(patch.object(helper.transport, 'CustomerSSH'))
        self.backend = self.enterContext(patch.object(helper, 'Backend'))
        self.enterContext(patch.object(helper, 'serve'))

    def test_source_entrypoint_uses_own_repository_version_and_release_paths(self):
        # An unrelated cwd must not supply the pin or select an older kit.
        Path('VERSION').write_text('0.9.1\n')
        with patch.object(helper.fresh, 'verified_manifest') as verify:
            helper.main()
            verify.assert_called_once_with(ROOT / 'release/manifest.json', ROOT / 'release.pub',
                                           'paper-pure', (ROOT / 'VERSION').read_text().strip())
        args = self.backend.call_args.args[0]
        self.assertEqual(args.version, (ROOT / 'VERSION').read_text().strip())
        self.assertEqual(args.manifest, ROOT / 'release/manifest.json')
        self.connection.return_value.connect.assert_called_once()

    def test_source_entrypoint_verification_failure_prevents_device_access(self):
        with patch.object(helper.fresh, 'verified_manifest',
                          side_effect=subprocess.CalledProcessError(1, 'minisign')):
            with self.assertRaises(subprocess.CalledProcessError):
                helper.main()
        self.connection.assert_not_called()
        self.backend.assert_not_called()


if __name__ == '__main__':
    unittest.main()

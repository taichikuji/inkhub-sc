#!/usr/bin/env python3
"""Assemble an unsigned Apple-silicon customer-helper acceptance bundle.

Only the small macOS launcher is compiled; credentials and host configuration
are not included. Publication
still requires customer-flow acceptance and the chosen macOS signing route.
"""
import argparse
import hashlib
import json
import plistlib
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
PINS = {
    'python-macos-arm64.tar.gz': 'd3904bd6a072246e07aa0bdadee9a14e80521e42a943c0848059feb16a2816dc',
    'minisign-macos.zip': '89000b19535765f9cffc65a65d64a820f433ef6db8020667f7570e06bf6aac63',
    'python-macos-arm64-full.tar.zst': '46685a8e6dbad3e94534e0d73f483d08149867707200aa39e99690b76002053f',
}
MODULES = ('remarkable-customer-helper.py', 'remarkable-customer-ssh.py',
           'remarkable-fresh-web-helper.py', 'remarkable-web-helper.py',
           'remarkable-release-kit.py', 'remarkable-ota-feed.py', 'beta-payload-audit.py')


def digest(path):
    with path.open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def package(inputs, kit, output, device, app=False):
    if output.exists():
        raise ValueError('Refusing to overwrite a previous bundle')
    version = (ROOT / 'VERSION').read_text().strip()
    version_match = re.fullmatch(r'([0-9]+\.[0-9]+\.[0-9]+)(?:[._+-][A-Za-z0-9._+-]+)?', version)
    if not version_match:
        raise ValueError('Invalid repository VERSION')
    for name, expected in PINS.items():
        if digest(inputs / name) != expected:
            raise ValueError('Pinned helper dependency differs: ' + name)
    manifest = json.loads((kit / 'manifest.json').read_text())
    expected_device = 'remarkable-paper-pure' if device == 'paper-pure' else device
    if manifest.get('device') != expected_device or manifest.get('version') != version:
        raise ValueError('Expected the ' + version + ' release kit for the selected device')
    archive = manifest['archive']
    if Path(archive).name != archive or not archive.endswith('.tar.gz'):
        raise ValueError('Unsafe archive name')
    if digest(kit / archive) != manifest['sha256']:
        raise ValueError('Kit archive checksum differs')
    subprocess.run(['minisign', '-Vm', str(kit / 'manifest.json'), '-p',
                    str(ROOT / 'br2-external/configs/inkhub-keys/primary.pub')],
                   check=True, capture_output=True)
    build = manifest.get('build')
    if app and (type(build) is not int or build <= 0):
        raise ValueError('Signed release kit build must be a positive integer')
    output.mkdir(parents=True, mode=0o700)
    app_root = output if app else None
    if app:
        output = output / 'Contents/Resources'
        output.mkdir(parents=True)
    with tarfile.open(inputs / 'python-macos-arm64.tar.gz') as runtime:
        runtime.extractall(output, filter='data')
    # The stripped runtime omits the dependency notices carried by the matching
    # full upstream archive. Include those without shipping its build objects.
    notices = output / 'ThirdPartyNotices'
    shutil.copytree(ROOT / 'tools/customer-helper-notices', notices)
    full_runtime = (inputs / 'python-macos-arm64-full.tar.zst').resolve()
    with tempfile.TemporaryDirectory(prefix='inkhub-runtime-notices-') as scratch:
        subprocess.run(['/usr/bin/tar', '-xf', str(full_runtime), '-C', scratch,
                        'python/licenses', 'python/PYTHON.json'], check=True)
        shutil.copytree(Path(scratch) / 'python/licenses', notices / 'python')
        shutil.copy2(Path(scratch) / 'python/PYTHON.json', notices / 'python-build.json')
    (output / 'bin').mkdir()
    with zipfile.ZipFile(inputs / 'minisign-macos.zip') as verifier:
        (output / 'bin/minisign').write_bytes(verifier.read('minisign'))
    (output / 'bin/minisign').chmod(0o755)
    (output / 'tools/remarkable-startup').mkdir(parents=True)
    for name in MODULES:
        shutil.copy2(ROOT / 'tools' / name, output / 'tools' / name)
    shutil.copy2(ROOT / 'tools/remarkable-startup/fresh-trial.sh',
                 output / 'tools/remarkable-startup/fresh-trial.sh')
    shutil.copy2(ROOT / 'tools/remarkable-customer-launch.command', output / 'Open InkHub Installer.command')
    (output / 'Open InkHub Installer.command').chmod(0o755)
    shutil.copy2(ROOT / 'br2-external/configs/inkhub-keys/primary.pub', output / 'release.pub')
    shutil.copy2(ROOT / 'LICENSE', output / 'LICENSE')
    (output / 'device').write_text(device + '\n')
    (output / 'VERSION').write_text(version + '\n')
    (output / 'release').mkdir()
    for name in ('manifest.json', 'manifest.json.minisig', archive):
        shutil.copy2(kit / name, output / 'release' / name)
    (output / 'PACKAGING.json').write_text(json.dumps({
        'version': version, 'device': device, 'status': 'unsigned-private-acceptance',
        'dependencies': PINS, 'kit_sha256': manifest['sha256'],
        'credentials_included': False,
    }, indent=2) + '\n')
    if app_root:
        executable = app_root / 'Contents/MacOS/InkHubInstaller'
        executable.parent.mkdir()
        with tempfile.TemporaryDirectory(prefix='inkhub-swift-cache-') as cache:
            subprocess.run(['/usr/bin/xcrun', 'swiftc', '-O', '-target', 'arm64-apple-macos13.0',
                            '-module-cache-path', cache,
                            str(ROOT / 'tools/remarkable-customer-launch.swift'),
                            '-o', str(executable)], check=True)
        with (app_root / 'Contents/Info.plist').open('wb') as stream:
            plistlib.dump({'CFBundleIdentifier': 'com.einkhub.installer',
                          'CFBundleName': 'InkHub Installer',
                          'CFBundleDisplayName': 'InkHub Installer',
                          'CFBundleExecutable': 'InkHubInstaller',
                          'CFBundlePackageType': 'APPL',
                          'CFBundleShortVersionString': version_match.group(1),
                          'CFBundleVersion': str(build),
                          'LSMinimumSystemVersion': '13.0', 'LSUIElement': True,
                          'NSHumanReadableCopyright': '© 2026 AllMumsTalk Limited t/a InkHub'}, stream)
        # Smoke-test without writing bytecode inside the eventual sealed app.
        # The launcher also uses -B so running it cannot invalidate its seal.
        subprocess.run([str(output / 'python/bin/python3'), '-I', '-B',
                        str(output / 'tools/remarkable-customer-helper.py'), '--help'],
                       check=True, stdout=subprocess.DEVNULL)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--inputs', type=Path, required=True)
    parser.add_argument('--kit', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--device', choices=('remarkable-1', 'remarkable-2', 'paper-pure'), required=True)
    parser.add_argument('--app', action='store_true', help='Assemble a macOS app and compile only its small launcher')
    args = parser.parse_args()
    package(args.inputs, args.kit, args.output, args.device, args.app)
    print('Assembled private acceptance bundle:', args.output)

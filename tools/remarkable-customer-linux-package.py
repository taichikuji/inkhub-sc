#!/usr/bin/env python3
"""Package the shared helper for Linux; no device binaries are rebuilt."""
import argparse
import importlib.util
from pathlib import Path
import shutil
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('fresh', ROOT / 'tools/remarkable-fresh-web-helper.py')
fresh = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fresh)

def package(kit, device, output):
    if output.exists():
        raise ValueError('Refusing to replace an existing release artifact')
    version = (ROOT / 'VERSION').read_text().strip()
    manifest, archive = fresh.verified_manifest(kit / 'manifest.json',
        ROOT / 'br2-external/configs/inkhub-keys/primary.pub', device, version)
    with tempfile.TemporaryDirectory(prefix='inkhub-linux-package-') as scratch:
        tree = Path(scratch) / 'InkHub-Installer'
        (tree / 'tools/remarkable-startup').mkdir(parents=True)
        for name in ('remarkable-customer-helper.py', 'remarkable-customer-ssh.py',
                     'remarkable-fresh-web-helper.py', 'remarkable-web-helper.py',
                     'remarkable-release-kit.py', 'remarkable-ota-feed.py', 'beta-payload-audit.py'):
            shutil.copy2(ROOT / 'tools' / name, tree / 'tools' / name)
        shutil.copy2(ROOT / 'tools/remarkable-startup/fresh-trial.sh', tree / 'tools/remarkable-startup/fresh-trial.sh')
        shutil.copy2(ROOT / 'tools/remarkable-customer-linux.sh', tree / 'install.sh')
        (tree / 'install.sh').chmod(0o755)
        shutil.copy2(ROOT / 'LICENSE', tree / 'LICENSE')
        shutil.copy2(ROOT / 'br2-external/configs/inkhub-keys/primary.pub', tree / 'release.pub')
        (tree / 'device').write_text(device + '\n')
        (tree / 'VERSION').write_text(version + '\n')
        (tree / 'release').mkdir()
        for source in (kit / 'manifest.json', kit / 'manifest.json.minisig', archive):
            shutil.copy2(source, tree / 'release' / source.name)
        (tree / 'README.txt').write_text(
            'InkHub installer for Linux.\n\n'
            'Requires Python 3.11+, OpenSSH client and minisign.\n'
            'Ubuntu/Debian: sudo apt install python3 openssh-client minisign\n'
            'Extract this archive, open a terminal in InkHub-Installer, and run:\n'
            './install.sh\n\n'
            'Connect only the selected reMarkable by USB. Do not run as root.\n'
            'Enter its SSH password locally, then use the pairing code at:\n'
            'https://inkhub.dev/install/' + device + '\n\n'
            'Keep the terminal open during Try and Install.\n'
            'Linux installation is supported. Paper Pure on Arch Linux with Chromium\nwas physically tested; individual Linux distributions may need USB setup.\n')
        with output.open('xb') as stream:
            with tarfile.open(fileobj=stream, mode='w:gz') as tar:
                tar.add(tree, arcname=tree.name)
    print('Packaged Linux installer:', output)

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--kit', type=Path, required=True)
    parser.add_argument('--device', choices=fresh.web.MODELS, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    package(args.kit, args.device, args.output)

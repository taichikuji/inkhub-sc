#!/usr/bin/env python3
"""Sign an assembled customer app inside-out using an existing Keychain identity.

No signing keys or passwords are read by this script. Notarization and stapling
are separate steps; signing alone is not a publication gate.
"""
import argparse
from pathlib import Path
import subprocess

MACHO = {bytes.fromhex(value) for value in (
    'feedface', 'cefaedfe', 'feedfacf', 'cffaedfe', 'cafebabe', 'bebafeca',
    'cafebabf', 'bfbafeca')}


def machos(app):
    result = []
    for path in app.rglob('*'):
        if path.is_symlink() or not path.is_file():
            continue
        with path.open('rb') as stream:
            if stream.read(4) in MACHO:
                result.append(path)
    return sorted(result, key=lambda path: (-len(path.parts), str(path)))


def sign(app, identity):
    app = app.resolve(strict=True)
    if app.suffix != '.app' or not (app / 'Contents/Info.plist').is_file():
        raise ValueError('Expected an assembled app bundle')
    binaries = machos(app)
    if not binaries:
        raise ValueError('App has no native executables')
    for target in [*binaries, app]:
        subprocess.run(['/usr/bin/codesign', '--force', '--sign', identity,
                        '--options', 'runtime', '--timestamp', str(target)], check=True)
    subprocess.run(['/usr/bin/codesign', '--verify', '--deep', '--strict',
                    '--verbose=2', str(app)], check=True)
    print(f'Verified signatures: {len(binaries)} native files and app bundle')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('app', type=Path)
    parser.add_argument('--identity', required=True)
    args = parser.parse_args()
    sign(args.app, args.identity)

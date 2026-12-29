#!/usr/bin/env python3
"""Sign the explicit fresh runtime set; never include credentials or vendor assets."""
import argparse
import hashlib
import importlib.util
import pathlib
import re
import shutil
import tempfile

TOOLS = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('package_builder', TOOLS/'remarkable-package.py')
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)
NAMES = ['remarkable-session', 'libra2-reader', 'libra2-calibred'] + [
    'libra2-'+name for name in ('2048', 'blocks', 'calculator', 'chess', 'files', 'fiveletters',
                              'localsend', 'minesweeper', 'notes', 'pomodoro', 'solitaire', 'stats', 'sudoku')]

def runtime_names(platform):
    # Display protocol changes must travel with the launcher over OTA too.
    # RM1 does not launch the RM2 helper, but shares the ARMv7 runtime package.
    helper = ('paper-pure-bridge' if platform == 'remarkable-paper-pure'
              else 'remarkable-vendor-bridge')
    return [*NAMES, helper]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binaries', type=pathlib.Path)
    parser.add_argument('output', type=pathlib.Path)
    parser.add_argument('--key', type=pathlib.Path, required=True)
    parser.add_argument('--build', type=int, required=True)
    parser.add_argument('--keychain-service', choices=['inkhub-release-primary', 'inkhub-release-reserve'])
    parser.add_argument('--platform', choices=['remarkable-1', 'remarkable-paper-pure'], required=True)
    args = parser.parse_args()
    version = (TOOLS.parent / 'VERSION').read_text().strip()
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(?:[._+-][A-Za-z0-9._+-]+)?', version):
        raise ValueError('Invalid release version')
    expected = {}
    for line in (args.binaries/'SHA256SUMS').read_text().splitlines():
        checksum, name = line.split(None, 1)
        expected[name.strip().lstrip('*')] = checksum
    with tempfile.TemporaryDirectory(prefix='inkhub-beta-runtime-') as directory:
        stage = pathlib.Path(directory)
        (stage/'bin').mkdir()
        for name in runtime_names(args.platform):
            source = args.binaries/name
            if source.is_symlink() or not source.is_file(): raise ValueError('Missing fresh runtime: '+name)
            with source.open('rb') as stream:
                if hashlib.file_digest(stream, 'sha256').hexdigest() != expected.get(name):
                    raise ValueError('Build checksum differs: '+name)
            shutil.copy2(source, stage/'bin'/name)
        builder.package(stage, args.output, args.key, 'runtime', 'inkhub', version,
                        args.build, 'InkHub ' + version,
                        'Runtime update for an existing InkHub installation; keeps installed board assets.',
                        'Tools', args.platform, args.keychain_service)
    print(args.output)


if __name__ == '__main__': main()

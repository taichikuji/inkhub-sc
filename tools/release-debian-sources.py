#!/usr/bin/env python3
"""Collect exact Debian toolchain source packages for private release review.

Downloads only. Snapshot content identities and the .dsc SHA256 inventory are
both checked; nothing is compiled or published. Package selection comes from
the release container, including the versions used by its cross packages.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import urllib.parse
import urllib.request

PACKAGES = (
    ('glibc', '2.36-9+deb12u14'),
    ('glibc', '2.36-8'),
    ('cross-toolchain-base', '66'),
    ('gcc-12', '12.2.0-14+deb12u1'),
    ('gcc-12', '12.2.0-14'),
    ('gcc-12-cross', '15'),
)
ORIGIN = 'https://snapshot.debian.org'


def metadata(path):
    with urllib.request.urlopen(ORIGIN + path, timeout=60) as response:
        return json.load(response)


def checksum(path, algorithm='sha256'):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, algorithm).hexdigest()


def collect(destination):
    destination.mkdir(parents=True, exist_ok=True)
    records = []
    for package, version in PACKAGES:
        folder = destination / (package + '_' + version)
        folder.mkdir(exist_ok=True)
        files = metadata('/mr/package/' + package + '/' + urllib.parse.quote(version, safe='') + '/srcfiles')['result']
        entries = []
        for item in files:
            identity = item['hash']
            if not re.fullmatch('[0-9a-f]{40}', identity):
                raise ValueError('Invalid snapshot identity')
            info = metadata('/mr/file/' + identity + '/info')['result'][0]
            name = info['name']
            if Path(name).name != name or name in ('.', '..'):
                raise ValueError('Invalid source filename')
            output = folder / name
            if not output.exists():
                with urllib.request.urlopen(ORIGIN + '/file/' + identity, timeout=120) as response, output.open('xb') as stream:
                    while block := response.read(1024 * 1024):
                        stream.write(block)
            if output.is_symlink() or output.stat().st_size != info['size'] or checksum(output, 'sha1') != identity:
                raise ValueError('Source download differs: ' + name)
            entries.append({'name': name, 'bytes': info['size'], 'sha256': checksum(output),
                            'snapshot_sha1': identity})
        descriptors = list(folder.glob('*.dsc'))
        if len(descriptors) != 1:
            raise ValueError('Expected one source descriptor')
        text = descriptors[0].read_text()
        section = re.search(r'^Checksums-Sha256:\n((?: [^\n]+\n)+)', text, re.M)
        if not section:
            raise ValueError('Missing source SHA256 inventory')
        for line in section[1].splitlines():
            sha, size, name = line.split()
            entry = next((entry for entry in entries if entry['name'] == name), None)
            if not entry or entry['sha256'] != sha or entry['bytes'] != int(size):
                raise ValueError('Source descriptor differs: ' + name)
        records.append({'package': package, 'version': version, 'files': entries})
        print('Verified source package:', package, version, flush=True)
    manifest = destination / 'verified-sources.json'
    with manifest.open('x') as stream:
        json.dump({'schema': 1, 'origin': ORIGIN, 'packages': records}, stream, indent=2)
        stream.write('\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('destination', type=Path)
    collect(parser.parse_args().destination)

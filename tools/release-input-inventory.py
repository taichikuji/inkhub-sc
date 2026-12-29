#!/usr/bin/env python3
"""Record private build-input provenance; this is NOT a publication allowlist.

Records tracked and unignored device/build inputs including uncommitted changes.
Dependency caches are separate inputs and must be recorded before publication.
No contents or development history are copied by this command.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOTS = {'mainline', 'br2-external', 'scripts', 'tools', 'lib', 'docker', 'tests',
         'installer', 'kernel'}
FILES = {'VERSION', 'LICENSE', 'NOTICE', 'Makefile', 'sources.lock', 'build.sh',
         'fetch-sources.sh', 'mkrootfs.sh', 'mkimage.sh', 'layout.conf', 'test.sh'}


def inventory(root):
    root = Path(root).resolve()
    names = subprocess.check_output(
        ['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard'], cwd=root)
    entries = []
    for name in sorted(set(names.decode().split('\0')) - {''}):
        path = Path(name)
        if path.parts[0] not in ROOTS and name not in FILES:
            continue
        if any(part in {'target', 'node_modules', '__pycache__', '.git'} for part in path.parts):
            continue
        source = root / path
        if source.is_symlink():
            target = source.readlink()
            if not source.resolve(strict=True).is_relative_to(root):
                raise ValueError('External symlink input: ' + name)
            entries.append({'path': name, 'type': 'symlink', 'target': str(target)})
            continue
        if not source.exists():
            continue  # A tracked deletion is not an input to this build.
        if not source.is_file():
            raise ValueError('Not a file: ' + name)
        with source.open('rb') as stream:
            digest = hashlib.file_digest(stream, 'sha256').hexdigest()
        entries.append({'path': name, 'sha256': digest, 'size': source.stat().st_size,
                        'mode': 0o755 if source.stat().st_mode & 0o111 else 0o644})
    return {'schema': 1, 'purpose': 'private-build-provenance-not-publication-approval',
            'version': (root / 'VERSION').read_text().strip(),
            'base_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip(),
            'dependency_caches_recorded': False, 'files': entries}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    value = inventory(args.root)
    with args.output.open('x') as output:
        json.dump(value, output, indent=2, sort_keys=True)
        output.write('\n')
    print(f'Recorded {len(value["files"])} build input files; not approved for publication.')

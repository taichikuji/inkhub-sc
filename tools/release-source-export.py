#!/usr/bin/env python3
"""Export explicitly reviewed source inputs, never an entire private checkout.

This verifies a supplied inventory; it does not establish licence completeness.
Build/test the export and audit dependencies before publishing it as source.
"""
import argparse
import gzip
import hashlib
import io
import json
import os
import posixpath
from pathlib import Path, PurePosixPath
import re
import tarfile


PRIVATE = {'.git', '.env', '.ssh', '.vercel', '.claude', '.codex',
           'backups', 'scratchpad', 'node_modules'}


def safe_path(value):
    if not isinstance(value, str) or not value or '\\' in value:
        raise ValueError('Invalid source path')
    path = PurePosixPath(value)
    if path.is_absolute() or str(path) != value or '..' in path.parts:
        raise ValueError('Source paths must be canonical relative paths')
    if any(ord(c) < 32 for c in value):
        raise ValueError('Control character in source path')
    if any(p in PRIVATE or p.startswith('.env.') for p in path.parts):
        raise ValueError('Private path refused')
    if path.suffix.lower() in {'.key', '.pem', '.p12', '.pfx'}:
        raise ValueError('Credential-shaped file refused; review separately')
    return path


def export(root, inventory, destination):
    root = Path(root).resolve(strict=True)
    destination = Path(destination)
    if inventory.get('schema') != 1 or not re.fullmatch(r'[A-Za-z0-9._-]+', inventory.get('release', '')):
        raise ValueError('Invalid inventory schema/release')
    entries = inventory.get('files')
    if not isinstance(entries, list) or not entries:
        raise ValueError('An explicit reviewed file inventory is required')
    if destination.exists():
        raise ValueError('Refusing to overwrite an existing export')
    selected = set()
    verified = []
    links = []
    for entry in entries:
        path = safe_path(entry['path'])
        if str(path) in selected:
            raise ValueError('Duplicate source path')
        selected.add(str(path))
        source = root.joinpath(*path.parts)
        if entry.get('type') == 'symlink':
            target = entry.get('target')
            if (not isinstance(target, str) or not target or target.startswith('/') or
                    '\\' in target or any(ord(c) < 32 for c in target)):
                raise ValueError('Invalid link target')
            resolved = safe_path(posixpath.normpath(posixpath.join(str(path.parent), target)))
            if any(root.joinpath(*path.parts[:i]).is_symlink() for i in range(1, len(path.parts))):
                raise ValueError('Link parent must not be another link')
            if not source.is_symlink() or str(source.readlink()) != target:
                raise ValueError('Source link changed since review')
            if source.resolve(strict=True) != root.joinpath(*resolved.parts).absolute():
                raise ValueError('Link chains or external targets refused')
            links.append((str(path), target, str(resolved)))
            continue
        # Do not follow even an in-tree symlink: its destination may be private
        # or absent from the reviewed inventory. Inventory real sources instead.
        if any(root.joinpath(*path.parts[:i]).is_symlink() for i in range(1, len(path.parts) + 1)):
            raise ValueError('Symlink refused')
        if not source.resolve(strict=True).is_relative_to(root) or not source.is_file():
            raise ValueError('Source outside root or not a regular file')
        if not re.fullmatch(r'[0-9a-f]{64}', entry.get('sha256', '')):
            raise ValueError('Missing source SHA256')
        mode = entry.get('mode')
        if mode not in (0o644, 0o755):
            raise ValueError('Only explicit 0644/0755 source modes are supported')
        data = source.read_bytes()
        if hashlib.sha256(data).hexdigest() != entry['sha256']:
            raise ValueError(f'Source changed since review: {path}')
        # Permit source-code assertions about PEM headers, not PEM blocks.
        # This is a tripwire, not a substitute for the separate secret review.
        if re.search(rb'^\s*-----BEGIN (?:[A-Z0-9]+ )?PRIVATE KEY-----', data, re.MULTILINE):
            raise ValueError('Private key material refused')
        verified.append((str(path), mode, data))
    real_paths = {path for path, _, _ in verified}
    for path, target, resolved in links:
        if not any(p == resolved or p.startswith(resolved + '/') for p in real_paths):
            raise ValueError('Link target omitted from source inventory: ' + path)
    # All inputs are checked before creating any output. Exclusive creation
    # preserves an existing archive even if another process races this export.
    with destination.open('xb') as output:
        try:
            with gzip.GzipFile(fileobj=output, mode='wb', filename='', mtime=0) as compressed:
                with tarfile.open(fileobj=compressed, mode='w') as archive:
                    for path, mode, data in sorted(verified):
                        info = tarfile.TarInfo(f'inkhub-{inventory["release"]}/{path}')
                        info.mode, info.size, info.mtime = mode, len(data), 0
                        info.uid = info.gid = 0
                        archive.addfile(info, io.BytesIO(data))
                    for path, target, _ in sorted(links):
                        info = tarfile.TarInfo(f'inkhub-{inventory["release"]}/{path}')
                        info.type, info.linkname = tarfile.SYMTYPE, target
                        info.mode, info.mtime = 0o777, 0
                        info.uid = info.gid = 0
                        archive.addfile(info)
            output.flush()
            os.fsync(output.fileno())
        except BaseException:
            # Leave failed output in place for inspection; never treat it as a
            # complete export or replace a previously successful source bundle.
            raise
    return {'files': len(verified), 'links': len(links), 'bytes': destination.stat().st_size,
            'sha256': hashlib.sha256(destination.read_bytes()).hexdigest()}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', required=True, type=Path)
    parser.add_argument('--inventory', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    result = export(args.root, json.loads(args.inventory.read_text()), args.output)
    print(json.dumps(result, sort_keys=True))

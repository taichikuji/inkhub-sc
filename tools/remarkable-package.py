#!/usr/bin/env python3
"""Build a signed, device-specific userspace package from an explicit staging tree."""
import argparse
import hashlib
import json
import pathlib
import re
import subprocess
import tarfile
import tempfile


def package(source, output, key, kind, identity, version, build, name, description, category, platform='remarkable-1', keychain_service=None):
    if platform not in ('remarkable-1', 'remarkable-paper-pure'):
        raise ValueError('Unsupported userspace package platform')
    if kind not in ('runtime', 'app') or not re.fullmatch(r'[a-z0-9-]{1,32}', identity):
        raise ValueError('Invalid package identity')
    if kind == 'runtime' and identity != 'inkhub':
        raise ValueError('Runtime packages must use the inkhub identity')
    for value, limit in ((version, 40), (name, 80), (description, 300)):
        if not value or len(value.encode()) > limit or any(ord(c) < 32 or ord(c) == 127 for c in value):
            raise ValueError('Invalid package text')
    if not 0 < build < 2**64 or category not in ('Tools', 'Games', 'Reading'):
        raise ValueError('Invalid build or category')
    source = pathlib.Path(source).resolve()
    files = []
    for path in sorted(source.rglob('*')):
        if path.is_symlink():
            raise ValueError(f'Symbolic links are not supported: {path.relative_to(source)}')
        if not path.is_file():
            continue
        rel = path.relative_to(source).as_posix()
        allowed = rel.startswith(f'apps/{identity}/') if kind == 'app' else (
            rel.startswith(('bin/', 'app-assets/', 'fonts/', 'engine-data/', 'dictionary/'))
            or rel in ('share.conf', 'sync.conf', 'calibre.conf', 'opds.conf', 'build-epoch'))
        if len(rel) > 240 or any(not re.fullmatch(r'[A-Za-z0-9_.+-]+', part) or part in ('.', '..') for part in rel.split('/')):
            raise ValueError(f'Invalid package path: {rel}')
        if not allowed:
            raise ValueError(f'File is outside package storage: {rel}')
        with path.open('rb') as src:
            header = src.read(20)
        if header.startswith(b'\x7fELF'):
            expected = (1, 40) if platform == 'remarkable-1' else (2, 183)
            if len(header) != 20 or header[5] != 1 or (header[4], int.from_bytes(header[18:20], 'little')) != expected:
                raise ValueError(f'ELF architecture does not match {platform}: {rel}')
        digest = hashlib.sha256()
        with path.open('rb') as src:
            for chunk in iter(lambda: src.read(65536), b''):
                digest.update(chunk)
        files.append(dict(path=rel, size=path.stat().st_size, sha256=digest.hexdigest(),
                          mode=0o755 if path.stat().st_mode & 0o111 else 0o644))
    if not files or len(files) > 8192 or sum(f['size'] for f in files) > 768*1024*1024:
        raise ValueError('The staging tree is empty or too large')
    if kind == 'app' and not any(f['path'] == f'apps/{identity}/bin/app' and f['mode'] == 0o755 for f in files):
        raise ValueError('The app executable is missing')
    manifest = dict(schema=1, platform=platform, id=identity, kind=kind,
                    version=version, build=build, name=name, description=description,
                    category=category, files=files)
    output = pathlib.Path(output).resolve()
    if output.exists():
        raise ValueError('Output already exists')
    with tempfile.TemporaryDirectory(prefix='inkhub-package-') as tmp:
        tmp = pathlib.Path(tmp)
        metadata = tmp / 'manifest.json'
        signature = tmp / 'manifest.minisig'
        metadata.write_text(json.dumps(manifest, sort_keys=True, separators=(',', ':')) + '\n')
        if keychain_service:
            subprocess.run(['expect', str(pathlib.Path(__file__).with_name('minisign-keychain.exp')),
                            keychain_service, str(key), str(metadata), str(signature)], check=True)
        else:
            subprocess.run(['minisign', '-Sm', str(metadata), '-s', str(key), '-x', str(signature)], check=True)
        staged = tmp / 'package.tar'
        with tarfile.open(staged, 'w', format=tarfile.USTAR_FORMAT) as archive:
            for path, arcname in [(metadata, 'manifest.json'), (signature, 'manifest.minisig')] + [
                    (source / f['path'], 'payload/' + f['path']) for f in files]:
                info = archive.gettarinfo(str(path), arcname)
                info.uid = info.gid = 0
                info.uname = info.gname = ''
                info.mtime = 0
                info.mode = 0o644
                with path.open('rb') as stream:
                    archive.addfile(info, stream)
        # Exclusive creation preserves an existing package even across a race.
        with output.open('xb') as dst, staged.open('rb') as src:
            for chunk in iter(lambda: src.read(65536), b''):
                dst.write(chunk)
    return manifest


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('source', type=pathlib.Path)
    p.add_argument('output', type=pathlib.Path)
    p.add_argument('--key', type=pathlib.Path, required=True)
    p.add_argument('--kind', choices=['runtime', 'app'], required=True)
    p.add_argument('--id', required=True)
    p.add_argument('--version', required=True)
    p.add_argument('--build', type=int, required=True)
    p.add_argument('--name', required=True)
    p.add_argument('--description', required=True)
    p.add_argument('--category', choices=['Tools', 'Games', 'Reading'], default='Tools')
    p.add_argument('--platform', choices=['remarkable-1', 'remarkable-paper-pure'], default='remarkable-1')
    a = p.parse_args()
    package(a.source, a.output, a.key, a.kind, a.id, a.version, a.build, a.name, a.description, a.category, a.platform)
    print(a.output)


if __name__ == '__main__':
    main()

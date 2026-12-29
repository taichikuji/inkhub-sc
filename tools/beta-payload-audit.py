#!/usr/bin/env python3
"""Check a staged filesystem against this beta's freshly built applications.

This is a packaging gate, not a hardware test or a licensing clearance.
Kobo takes the extracted p1 tree and separate extracted card-app tree;
reMarkables take their private payload tree.
No files or devices are changed.
"""
import argparse
import hashlib
import json
from pathlib import Path

APPS = ('2048', 'blocks', 'calculator', 'chess', 'files', 'fiveletters',
        'localsend', 'minesweeper', 'notes', 'pomodoro', 'solitaire', 'stats', 'sudoku')
DEVICES = ('kobo-libra2', 'remarkable-1', 'remarkable-2', 'remarkable-paper-pure')


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def audit(root, binaries, device, card_apps=None, bench_public_key=None):
    root, binaries = Path(root).resolve(), Path(binaries).resolve()
    if device not in DEVICES:
        raise ValueError('Unsupported device')
    kobo = device == 'kobo-libra2'
    expected_elf = (2, 183) if device == 'remarkable-paper-pure' else (1, 40)
    paths = {f'libra2-{app}': f'apps/{app}/libra2-{app}' if kobo else f'bin/libra2-{app}'
             for app in (*APPS, 'reader')}
    paths['libra2-launcher2' if kobo else 'remarkable-session'] = (
        'usr/bin/libra2-launcher2' if kobo else 'bin/remarkable-session')
    if kobo:
        paths['libra2-listen'] = 'apps/listen/libra2-listen'
        paths['libra2-calibred'] = 'usr/bin/libra2-calibred'
    else:
        paths['libra2-calibred'] = 'bin/libra2-calibred'
    errors, verified = [], {}
    for name, relative in paths.items():
        candidate, current = root / relative, binaries / name
        # Reader and Files live on p1; the other app files live at the root
        # of their own card image. Never let a stale p1 copy mask a missing one.
        if kobo and relative.startswith('apps/') and relative.split('/')[1] not in ('reader', 'files'):
            candidate = (Path(card_apps) / relative.removeprefix('apps/')) if card_apps else root / 'missing-card-apps' / relative
        if not candidate.is_file() or not current.is_file():
            errors.append(f'Missing staged or current application: {relative}')
            continue
        if candidate.is_symlink() or not candidate.stat().st_mode & 0o111:
            errors.append(f'Application is a symlink or not executable: {relative}')
            continue
        with candidate.open('rb') as stream:
            elf = stream.read(20)
        if len(elf) != 20 or elf[:4] != b'\x7fELF' or elf[5] != 1 or (
                elf[4], int.from_bytes(elf[18:20], 'little')) != expected_elf:
            errors.append(f'Wrong executable architecture: {relative}')
        sha = digest(candidate)
        if sha != digest(current):
            errors.append(f'Stale application: {relative}')
        verified[relative] = sha
    for tree in (root, *([Path(card_apps)] if card_apps else [])):
        for path in tree.rglob('*'):
            relative = path.relative_to(tree)
            if (bench_public_key and tree == root and
                    str(relative) in ('root/.ssh/authorized_keys', 'usr/share/libra2-linux/authorized_keys') and
                    path.is_file() and not path.is_symlink() and
                    path.read_bytes() == Path(bench_public_key).read_bytes()):
                continue
            # Empty owner-key placeholders are intentional in the Kobo image.
            if path.name == 'authorized_keys' and path.is_file() and not path.is_symlink() and path.stat().st_size == 0:
                continue
            if path.name in ('authorized_keys', 'id_ed25519', 'id_rsa', 'epdc.fw', 'libqsgepaper.so', 'rtl8723ds_fw.bin', 'rtl8723ds_config.bin') or path.name.startswith('dropbear_') and path.name.endswith('_host_key') or path.suffix.lower() == '.wbf':
                errors.append(f'Device/private material must not be distributed: {relative}')
    return dict(device=device, passed=not errors, errors=errors, applications=verified,
                scope='Application parity and selected forbidden files only; not full release clearance')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('device', choices=DEVICES)
    parser.add_argument('root', type=Path)
    parser.add_argument('binaries', type=Path)
    parser.add_argument('--card-apps', type=Path, help='Extracted Kobo card images, one directory per app')
    parser.add_argument('--bench-public-key', type=Path, help='Private rehearsal only: require this exact owner public key')
    args = parser.parse_args()
    report = audit(args.root, args.binaries, args.device, args.card_apps, args.bench_public_key)
    print(json.dumps(report, indent=2))
    raise SystemExit(0 if report['passed'] else 1)

#!/usr/bin/env python3
"""Local USB client for the E70K10B RAM session. No account or network service."""
import argparse
import io
import os
from pathlib import Path, PurePosixPath
import subprocess
import tarfile
import time

LIMIT = 48 * 1024 * 1024


def library(books, resume):
    out = io.BytesIO()
    names = set()
    with tarfile.open(fileobj=out, mode='w', format=tarfile.GNU_FORMAT) as tar:
        def add(name, size, stream):
            if name in names or len(names) >= 1024 or out.tell() + size > LIMIT:
                raise ValueError('Duplicate name or library exceeds 48 MiB / 1024 files')
            names.add(name)
            item = tarfile.TarInfo(name)
            item.size, item.mode = size, 0o600
            tar.addfile(item, stream)

        if resume:
            with tarfile.open(resume, 'r:') as src:
                for entry in src:
                    path = PurePosixPath(entry.name)
                    if path.parts[:2] != ('libra2-linux', 'reader') or '..' in path.parts:
                        raise ValueError('Invalid progress path')
                    if entry.isdir():
                        continue
                    if not entry.isreg() or len(path.parts) < 3 or entry.size < 0:
                        raise ValueError('Invalid progress file')
                    add(str(path), entry.size, src.extractfile(entry))
        for book in books:
            if (book.is_symlink() or not book.is_file() or book.name.startswith('.') or
                    book.suffix.lower() != '.epub' or not book.name.isprintable()):
                raise ValueError('Use regular DRM-free book files')
            with book.open('rb') as f:
                add('books/' + book.name, os.fstat(f.fileno()).st_size, f)
    return out.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['vendor-stage', 'start', 'check', 'save', 'finish'])
    parser.add_argument('key', type=Path)
    parser.add_argument('books', type=Path, nargs='*')
    parser.add_argument('--resume', type=Path)
    args = parser.parse_args()
    if args.action != 'start' and (args.books or args.resume):
        parser.error('Books and progress are accepted only at start')
    os.umask(0o077)
    hosts = Path('session.hosts')
    if args.action in ('start', 'vendor-stage') and hosts.exists():
        hosts.rename('session.hosts.' + str(time.time_ns()))

    def ssh(command, data=None, binary=False):
        result = subprocess.run(['ssh', '-T', '-o', 'IdentitiesOnly=yes',
            '-o', 'UserKnownHostsFile=' + str(hosts), '-o', 'ConnectTimeout=10',
            '-i', args.key, 'root@192.168.2.2', command], input=data or b'',
            stdout=subprocess.PIPE, timeout=160)
        if not binary:
            print(result.stdout.decode(errors='replace'), end='', flush=True)
        result.check_returncode()
        return result.stdout

    if args.action == 'finish':
        stopped = ssh('stop')
        if (b'Radio stop reported' in stopped or b'busy=0 stopped=1 fault=0' not in stopped or
                (b'power=' in stopped and b'stopped=1 power=0 wlan=0 bt=0 fault=0' not in stopped)):
            raise SystemExit('Inspect shutdown before rebooting')
        ssh('reboot')
        return
    if args.action == 'save':
        data = ssh('save', binary=True)
        if not data.endswith(bytes(1024)):
            raise SystemExit('Incomplete archive')
        name = Path('progress-' + str(time.time_ns()) + '.tar')
        with name.open('xb') as f:
            f.write(data)
        library([], name)
        print('Verified private reader archive', name)
        return
    status = ssh('status').splitlines()
    expected = [('/dev/mmcblk0' + part + ' ro=1').encode() for part in ('', 'p1', 'p2', 'p3')]
    if status != [b'configured', *expected]:
        raise SystemExit('Unexpected USB or storage status')
    if args.action == 'vendor-stage':
        ssh('vendor-stage', Path('vendor.tar.gz').read_bytes())
        return
    if args.action == 'start':
        if args.books or args.resume:
            ssh('load', library(args.books, args.resume))
        ssh('ui', Path('reader.tar.gz').read_bytes())
        time.sleep(8)
    report = ssh('ui-status')
    if b'Launcher running' not in report or b'stopped=0 fault=0' not in report or any(
            error in report for error in (b'Failed at', b'Battery or USB check failed', b'Radio result 1', b'Audio stopped at')):
        raise SystemExit('Check the reported stage before continuing')


if __name__ == '__main__':
    main()

#!/usr/bin/env python3
"""Local USB client for the E70K10B RAM session. No account or network service."""
import argparse
import hashlib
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
    parser.add_argument('action', choices=['start', 'check', 'save', 'pause', 'resume', 'finish', 'recover'])
    parser.add_argument('key', type=Path)
    parser.add_argument('books', type=Path, nargs='*')
    parser.add_argument('--resume', type=Path)
    args = parser.parse_args()
    if args.action != 'start' and (args.books or args.resume):
        parser.error('Books and progress are accepted only at start')
    os.umask(0o077)
    hosts = Path('session.hosts')
    # Keep the first USB host key pinned through retries and reconnects.
    policy = 'accept-new' if args.action in ('start', 'recover') and not hosts.exists() else 'yes'

    def ssh(command, data=None, binary=False):
        result = subprocess.run(['ssh', '-F', '/dev/null', '-T', '-o', 'IdentitiesOnly=yes',
            '-o', 'PasswordAuthentication=no', '-o', 'KbdInteractiveAuthentication=no', '-o', 'StrictHostKeyChecking=' + policy,
            '-o', 'GlobalKnownHostsFile=/dev/null', '-o', 'ServerAliveInterval=10',
            '-o', 'ServerAliveCountMax=3',
            '-o', 'UserKnownHostsFile=' + str(hosts), '-o', 'ConnectTimeout=10',
            '-i', args.key, 'root@192.168.2.2', command], input=data or b'',
            stdout=subprocess.PIPE, timeout=160)
        if not binary:
            print(result.stdout.decode(errors='replace'), end='', flush=True)
        if command == 'reboot' and result.returncode == 255 and b'Rebooting' in result.stdout:
            return result.stdout
        result.check_returncode()
        return result.stdout

    if args.action == 'recover':
        ssh('reboot')
        hosts.unlink(missing_ok=True)
        return
    if args.action == 'finish':
        stopped = ssh('stop')
        if (b'Radio stop reported' in stopped or b'busy=0 stopped=1 fault=0' not in stopped or
                (b'power=' in stopped and b'stopped=1 power=0 wlan=0 bt=0 fault=0' not in stopped)):
            raise SystemExit('Inspect shutdown before rebooting')
        ssh('reboot')
        hosts.unlink(missing_ok=True)
        return
    if args.action == 'save':
        data = ssh('save', binary=True)
        if not data.endswith(bytes(1024)):
            raise SystemExit('Incomplete archive')
        if len(data) > LIMIT + 10240:
            raise SystemExit('Oversized progress archive')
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
    if args.action in ('pause', 'resume'):
        ssh(args.action)
        return
    if args.action == 'start':
        phase = ssh('phase').strip()
        if phase == b'waiting':
            if args.books or args.resume:
                data = library(args.books, args.resume)
                ssh('load-' + hashlib.sha256(data).hexdigest(), data)
            ssh('ui', Path('reader.tar.gz').read_bytes())
            time.sleep(8)
        elif phase != b'running':
            raise SystemExit('Startup incomplete. Use check, then recover if needed.')
    report = ssh('ui-status')
    if b'Launcher running' not in report or b'stopped=0 fault=0' not in report or any(
            error in report for error in (b'Failed at', b'Battery or USB check failed', b'Radio result 1', b'Audio stopped at')):
        raise SystemExit('Check the reported stage before continuing')


if __name__ == '__main__':
    main()

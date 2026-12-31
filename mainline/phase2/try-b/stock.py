"""Private host-side stock backup. Restore only to a new regular file."""
import argparse
import gzip
import hashlib
import json
import os
import re
import shutil
import stat
import struct
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
CONF = HERE / 'backup.conf'
if not CONF.exists():
    CONF = HERE.parent / 'backup.conf'
# Reuse upstream's measured geometry, in sectors. P3 extends to its MBR limit.
CONFIG = dict(re.findall(r'^BACKUP_EXPECT_(\w+)=(\d+)$', CONF.read_text(), re.M))
CHUNK = 1024 * 1024


def require(ok, message):
    if not ok:
        raise ValueError(message)


def regions(geometry):
    disk, a, n, b, m, c, data = geometry
    require(all(type(v) is int and v > 0 for v in geometry), 'invalid geometry')
    expected = [int(CONFIG[key]) for key in
                ('P1_START', 'P1_SECTORS', 'P2_START', 'P2_SECTORS', 'P3_START')]
    require(geometry[1:6] == expected and c+data <= disk <= 2**32, 'unsupported layout')
    return dict(head=(0, a*512), p1=(a*512, n*512), p2=(b*512, m*512), p3=(c*512, data*512))


def identity(f, geometry):
    f.seek(0)
    mbr = f.read(512)
    require(mbr[510:] == b'\x55\xaa' and mbr[494:510] == bytes(16), 'invalid MBR')
    require(mbr[450] == mbr[466] == 0x83 and mbr[482] in (11, 12), 'partition types')
    for i in range(3):
        require(list(struct.unpack_from('<II', mbr, 454+16*i)) == geometry[1+2*i:3+2*i],
                'MBR geometry mismatch')
    serial = f.read(512)
    require(serial.startswith(b'SN-') and len(serial) == 512, 'missing unit identity')
    f.seek(1024*512)
    h = f.read(1024)
    require(h.startswith(b'HW CONFIG ') and len(h) == 1024 and h[15] >= 45 and
            [h[i] for i in (16, 43, 57, 58, 60)] == [101, 10, 0, 1, 1] and
            h[36] == int(CONFIG['SYSPARTTYPE']), 'unsupported HWCONFIG')
    return hashlib.sha256(serial).hexdigest()


def transfer(source, length, dest=None):
    digest = hashlib.sha256()
    remaining = length
    while remaining:
        buf = source.read(min(remaining, CHUNK))
        require(buf, 'short read')
        digest.update(buf)
        if dest:
            dest.write(buf)
        remaining -= len(buf)
    return digest.hexdigest()


def check(folder, target=None):
    manifest = json.loads((folder/'manifest.json').read_text())
    require(manifest['schema'] == 1, 'unknown version')
    geometry = manifest['sectors']
    bounds = regions(geometry)
    parts = manifest['parts']
    require(set(parts) in ({'head', 'p1', 'p2'}, {'p3'}), 'incomplete backup')
    for part, info in parts.items():
        offset, size = bounds[part]
        require(info['bytes'] == size, 'wrong length')
        if target:
            target.seek(offset)
        with gzip.open(folder/(part+'.gz'), 'rb') as src:
            if part == 'head':
                require(identity(src, geometry) == manifest['unit'], 'wrong device')
                src.seek(0)
            require(transfer(src, size, target) == info['sha256'] and not src.read(1),
                    'damaged '+part)
    return manifest


def backup(folder, mode, ssh):
    words = subprocess.check_output(ssh+['geometry']).decode().split()
    require(len(words) == 9 and re.fullmatch('[0-9a-f]{64}', words[7]), 'geometry failed')
    geometry = list(map(int, words[:7]))
    bounds = regions(geometry)
    folder.mkdir(mode=0o700)
    parts = {}
    for part in (['p3'] if mode == 'personal' else ['head', 'p1', 'p2']):
        size = bounds[part][1]
        with (folder/(part+'.gz')).open('xb') as f, gzip.GzipFile(
                filename='', fileobj=f, mode='wb', compresslevel=6, mtime=0) as out:
            with subprocess.Popen(ssh+[part], stdout=subprocess.PIPE) as proc:
                digest = transfer(proc.stdout, size, out)
                require(not proc.stdout.read(1) and proc.wait() == 0, 'stream failed')
        actual = subprocess.check_output(ssh+['sha-'+part]).decode().split()[0]
        require(actual == digest, 'source changed')
        parts[part] = dict(bytes=size, sha256=digest)
        if part == 'head':
            with gzip.open(folder/'head.gz') as head:
                require(identity(head, geometry) == words[7], 'wrong device')
    manifest = dict(schema=1, sectors=geometry, unit=words[7], parts=parts)
    (folder/'manifest.json').write_text(json.dumps(manifest, indent=2)+'\n')
    check(folder)
    for f in folder.iterdir():
        f.chmod(0o400)
    folder.chmod(0o500)


def restore(folder, source, output):
    manifest = check(folder)
    geometry = manifest['sectors']
    bounds = regions(geometry)
    require('head' in manifest['parts'], 'restore requires system archive')
    require(stat.S_ISREG(source.lstat().st_mode) and source.stat().st_size == geometry[0]*512,
            'requires a same-size regular image')
    with source.open('rb') as old:
        require(identity(old, geometry) == manifest['unit'], 'foreign device')
        old.seek(0)
        with output.open('xb') as new:
            shutil.copyfileobj(old, new, CHUNK)
            check(folder, new)
            new.flush()
            os.fsync(new.fileno())
        with output.open('rb') as new:
            for part, info in manifest['parts'].items():
                offset, size = bounds[part]
                new.seek(offset)
                require(transfer(new, size) == info['sha256'], 'restore readback')
            # Include P3 and any unpartitioned tail.
            offset = bounds['p3'][0]
            old.seek(offset)
            new.seek(offset)
            size = geometry[0]*512-offset
            require(transfer(old, size) == transfer(new, size), 'data changed')


if __name__ == '__main__':
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['system', 'personal', 'verify', 'restore-image'])
    parser.add_argument('folder', type=Path)
    parser.add_argument('--key', type=Path)
    parser.add_argument('--source', type=Path)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    if args.action == 'verify':
        check(args.folder)
    elif args.action == 'restore-image':
        if not (args.source and args.output):
            parser.error('specify --source and --output')
        restore(args.folder, args.source, args.output)
    else:
        if not args.key:
            parser.error('specify --key')
        backup(args.folder, args.action, [
            'ssh', '-T', '-oBatchMode=yes', '-oIdentitiesOnly=yes',
            '-oStrictHostKeyChecking=yes', '-oUserKnownHostsFile=./try.hosts',
            '-i', args.key, 'root@192.168.2.2'])
    print(args.action, 'verified')

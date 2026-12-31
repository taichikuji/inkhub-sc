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
import tempfile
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


def checksum(path):
    with path.open('rb') as f:
        return transfer(f, os.fstat(f.fileno()).st_size)


def check(folder, target=None, *, pending=False):
    name = 'manifest.pending' if pending else 'manifest.json'
    manifest = json.loads((folder/name).read_text())
    require(manifest['schema'] == 1, 'unknown version')
    geometry = manifest['sectors']
    bounds = regions(geometry)
    parts = manifest['parts']
    require(set(parts) in ({'head', 'p1', 'p2'}, {'p3'}), 'incomplete backup')
    require(re.fullmatch('[a-f0-9]{64}', manifest['unit']), 'invalid unit fingerprint')
    for part, info in parts.items():
        path = folder/(part+'.gz')
        require(stat.S_ISREG(path.lstat().st_mode), 'expected a regular archive')
        if 'compressed_sha256' in info:
            require(checksum(path) == info['compressed_sha256'], 'compressed checksum '+part)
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
    require(mode in ('system', 'personal'), 'invalid mode')
    selected = ['p3'] if mode == 'personal' else ['head', 'p1', 'p2']
    folder.mkdir(mode=0o700)
    parts = {}
    for part in selected:
        size = bounds[part][1]
        print(f'{part}: reading {size} bytes', flush=True)
        with (folder/(part+'.gz')).open('xb') as f, gzip.GzipFile(
                filename='', fileobj=f, mode='wb', compresslevel=6, mtime=0) as out:
            with subprocess.Popen(ssh+[part], stdout=subprocess.PIPE) as proc:
                digest = transfer(proc.stdout, size, out)
                require(not proc.stdout.read(1) and proc.wait() == 0, 'stream failed')
            out.close()
            f.flush()
            os.fsync(f.fileno())
        print(f'{part}: comparing source SHA-256', flush=True)
        actual = subprocess.check_output(ssh+['sha-'+part]).decode().split()[0]
        require(actual == digest, 'source changed')
        parts[part] = dict(bytes=size, sha256=digest,
                           compressed_sha256=checksum(folder/(part+'.gz')))
        if part == 'head':
            with gzip.open(folder/'head.gz') as head:
                require(identity(head, geometry) == words[7], 'wrong device')
    manifest = dict(schema=1, sectors=geometry, unit=words[7], parts=parts)
    require(subprocess.check_output(ssh+['geometry']).decode().split() == words,
            'device or layout changed')
    publish(folder, manifest)


def publish(folder, manifest):
    # A failed or interrupted readback must never yield a complete manifest.
    draft = folder/'manifest.pending'
    with draft.open('x') as output:
        json.dump(manifest, output, indent=2)
        output.write('\n')
        output.flush()
        os.fsync(output.fileno())
    check(folder, pending=True)
    for part in manifest['parts']:
        (folder/(part+'.gz')).chmod(0o400)
    draft.chmod(0o400)
    draft.rename(folder/'manifest.json')
    folder.chmod(0o500)


def copy_archive(folder, output):
    manifest = check(folder)
    output.mkdir(mode=0o700)
    for part in manifest['parts']:
        name = part+'.gz'
        with (folder/name).open('rb') as src, (output/name).open('xb') as dst:
            shutil.copyfileobj(src, dst, CHUNK)
            dst.flush()
            os.fsync(dst.fileno())
    publish(output, manifest)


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


def rebuild(folder, output, personal=None):
    """Reconstruct a replacement image without reading the old card."""
    manifest = check(folder)
    geometry = manifest['sectors']
    bounds = regions(geometry)
    require('head' in manifest['parts'], 'system archive required')
    offset, length = bounds['p3']
    if personal:
        data = check(personal)
        require(set(data['parts']) == {'p3'} and data['unit'] == manifest['unit']
                and data['sectors'] == geometry, 'personal archive mismatch')
        expected = data['parts']['p3']['sha256']
    # Format a private regular file, never a device or a path supplied to mkfs.
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        fat = Path(tmp)/'data.img'
        if not personal:
            with fat.open('xb') as f:
                f.truncate(length)
            subprocess.run(['mkfs.fat', '-F', '32', '-S', '512', '-h', str(offset//512),
                            '-n', 'KOBOeReader', fat], check=True)
            subprocess.run(['fsck.fat', '-n', fat], check=True)
            expected = checksum(fat)
        image = Path(tmp)/'card.img'
        with image.open('xb') as f:
            f.truncate(geometry[0]*512)
            require(check(folder, f) == manifest, 'system archive changed')
            if personal:
                require(check(personal, f) == data, 'personal archive changed')
            else:
                f.seek(offset)
                with fat.open('rb') as src:
                    transfer(src, length, f)
            f.flush()
            os.fsync(f.fileno())
        with image.open('rb') as f:
            require(identity(f, geometry) == manifest['unit'], 'identity mismatch')
            for name, (start, size) in bounds.items():
                f.seek(start)
                digest = expected if name == 'p3' else manifest['parts'][name]['sha256']
                require(transfer(f, size) == digest, 'readback failed '+name)
        image.chmod(0o400)
        os.link(image, output)  # Atomic, exclusive publication on the same filesystem.


if __name__ == '__main__':
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['system', 'personal', 'verify', 'copy', 'restore-image', 'rebuild-image'])
    parser.add_argument('folder', type=Path)
    parser.add_argument('--key', type=Path)
    parser.add_argument('--source', type=Path)
    parser.add_argument('--output', type=Path)
    parser.add_argument('--personal', type=Path)
    parser.add_argument('--empty-data', action='store_true')
    args = parser.parse_args()
    if args.action != 'rebuild-image' and (args.personal or args.empty_data):
        parser.error('data options require rebuild-image')
    if args.action == 'verify':
        check(args.folder)
    elif args.action == 'copy':
        if not args.output:
            parser.error('specify --output on an independent drive')
        copy_archive(args.folder, args.output)
    elif args.action == 'rebuild-image':
        if not args.output or bool(args.personal) == args.empty_data:
            parser.error('specify --output and either --personal FOLDER or --empty-data')
        rebuild(args.folder, args.output, args.personal)
    elif args.action == 'restore-image':
        if not (args.source and args.output):
            parser.error('specify --source and --output')
        restore(args.folder, args.source, args.output)
    else:
        if not args.key:
            parser.error('specify --key')
        backup(args.folder, args.action, [
            'ssh', '-T', '-oBatchMode=yes', '-oIdentitiesOnly=yes',
            '-oConnectTimeout=10', '-oServerAliveInterval=15', '-oStrictHostKeyChecking=yes', '-oUserKnownHostsFile=./try.hosts',
            '-i', args.key, 'root@192.168.2.2'])
    print(args.action, 'verified')

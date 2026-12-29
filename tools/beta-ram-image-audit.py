#!/usr/bin/env python3
"""Inspect actual Kobo Android boot-image RAM archives for release SSH policy."""
import gzip
import importlib.util
from pathlib import Path
import re
import struct
import sys
import argparse

spec = importlib.util.spec_from_file_location('mkcpio', Path(__file__).with_name('mkcpio.py'))
cpio = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cpio)


def audit(path, bench_public_key=None):
    raw = Path(path).read_bytes()
    if raw[:8] != b'ANDROID!':
        raise ValueError('Not an Android boot image')
    kernel, _, size, _, _, _, _, page = struct.unpack_from('<8I', raw, 8)
    if page != 2048 or not size:
        raise ValueError('Unexpected image geometry')
    offset = page + ((kernel + page - 1) // page) * page
    data = gzip.decompress(raw[offset:offset + size])
    files = {}
    for name, mode, uid, gid, device, body in cpio.walk(data, str(path)):
        basename = Path(name).name
        approved = (bench_public_key is not None and
                    name in ('root/.ssh/authorized_keys', 'usr/share/libra2-linux/authorized_keys') and
                    body == Path(bench_public_key).read_bytes())
        if (basename == 'authorized_keys' and body.strip() and not approved or
            basename in ('epdc.fw', 'rtl8723ds_fw.bin', 'rtl8723ds_config.bin', 'id_rsa', 'id_ed25519') or
            basename.endswith('.wbf') or
            basename.startswith('dropbear_') and basename.endswith('_host_key')):
            raise ValueError('Forbidden device/access material: ' + name)
        files[name] = body
    args = files.get('etc/default/dropbear', b'').decode()
    if not re.search(r'^DROPBEAR_ARGS="[^"\n]*-(?:g|s)(?: |")', args, re.M):
        raise ValueError('Password SSH login is not disabled')
    if 'init' not in files:
        raise ValueError('Missing init')
    if Path(path).name in ('fastboot-backup.img', 'fastboot-finish.img'):
        source = Path(__file__).resolve().parents[1] / 'mainline/phase2/ram-storage-clock'
        if files.get('sbin/ram-storage-clock') != source.read_bytes():
            raise ValueError('Missing or stale RAM storage clock guard')
        init = files['init'].decode()
        if '/sbin/ram-storage-clock' not in init or init.index('/sbin/ram-storage-clock') > init.index('/etc/init.d/S20libra2-display start'):
            raise ValueError('RAM clock guard must run before display/storage work')
    print(f'{Path(path).name}: release SSH/selected private-file checks passed ({len(files)} paths)')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bench-public-key', type=Path)
    parser.add_argument('images', nargs='+')
    args = parser.parse_args()
    for argument in args.images:
        audit(argument, args.bench_public_key)

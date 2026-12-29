#!/usr/bin/env python3
"""Compose a no-write serial proof from the cached, audited backup image.

No kernel build; no release replacement; not an installation payload.
"""
import argparse
import gzip
import io
from pathlib import Path
import stat
import struct
import tempfile
from types import SimpleNamespace
import mkcpio
import mkbootimg

ROOT = Path(__file__).resolve().parents[1]

def build(base, binary, output, installer_files=None):
    raw = base.read_bytes()
    if raw[:8] != b'ANDROID!': raise ValueError('Not an Android boot image')
    ks, ka, rs, ra, ds, da, tags, page = struct.unpack_from('<8I', raw, 8)
    if (ka, ra, da, page) != (0x82000000, 0x84000000, 0x83000000, 2048):
        raise ValueError('Unexpected cached RAM image geometry')
    align = lambda n: (n + page - 1) // page * page
    ro = page + align(ks)
    do = ro + align(rs)
    files = {name: body for name, _, _, _, _, body in mkcpio.walk(gzip.decompress(raw[ro:ro+rs]), str(base))}
    init = files['init'].decode()
    if init.count('\n/sbin/libra2-backup\n') != 1: raise ValueError('Backup init entry changed')
    program = 'inkhub-install-control' if installer_files else 'inkhub-serial-proof'
    init = init.replace('\n/sbin/libra2-backup\n', f'\n/sbin/{program}\n')
    overlay = io.BytesIO(); writer = mkcpio.Writer(overlay)
    changes = {
        'init': (0o755, init.encode()),
        f'sbin/{program}': (0o755, binary.read_bytes()),
        'etc/init.d/S05libra2-usbgadget': (0o755, (ROOT/'mainline/rootfs/etc/init.d/S05libra2-usbgadget').read_bytes()),
        'etc/libra2-linux/gadget.conf': (0o644, b'USB_GADGET_STORAGE_FUNCTION=\nUSB_GADGET_SERIAL_FUNCTION=acm.inkhub\n'),
    }
    if installer_files:
        changes.update(installer_files)
    for name, (mode, body) in changes.items():
        parent = name.rsplit('/', 1)[0]
        if parent not in files and '/' in name:
            writer.entry(parent, stat.S_IFDIR | 0o755)
            files[parent] = b''
        writer.entry(name, stat.S_IFREG | mode, data=body)
    writer.close()
    ramdisk = raw[ro:ro+rs] + gzip.compress(overlay.getvalue(), mtime=0)
    if ra + len(ramdisk) >= 0x87800000: raise ValueError('RAM payload exceeds safe address ceiling')
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory)
        for name, body in [('kernel', raw[page:page+ks]), ('ramdisk', ramdisk), ('dtb', raw[do:do+ds])]:
            (tmp/name).write_bytes(body)
        image = mkbootimg.build(SimpleNamespace(kernel=tmp/'kernel', ramdisk=tmp/'ramdisk', second=tmp/'dtb',
            kernel_addr=ka, ramdisk_addr=ra, second_addr=da, tags_addr=tags, page_size=page,
            cmdline='console=ttymxc0,115200 ro rdinit=/init', name='inkhub-install' if installer_files else 'inkhub-proof',
            output=tmp/'proof.img', allow_boot_in_place=False))
    if 0x80800000 + len(image) >= ka: raise ValueError('Download overlaps kernel destination')
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(image)
    purpose = 'RAM installer, hardware acceptance pending' if installer_files else 'transport proof only, no storage worker'
    print(f'{output}: {len(image)} bytes, {purpose}')

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('base', type=Path)
    parser.add_argument('binary', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    build(args.base, args.binary, args.output)

#!/usr/bin/env python3
"""Assemble the RAM installer from cached artifacts. No kernel or app build."""
import argparse
import importlib.util
from pathlib import Path
import tarfile

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('proof_image', ROOT/'tools/kobo-serial-proof-image.py')
proof = importlib.util.module_from_spec(spec)
spec.loader.exec_module(proof)

def build(package, control, receiver, output):
    changes = {}
    for target, source, mode in [
        ('sbin/inkhub-install-worker', 'mainline/phase2/install/worker', 0o755),
        ('sbin/inkhub-install-prepare', 'mainline/phase2/install/prepare', 0o755),
        ('sbin/libra2-backup', 'mainline/phase2/backup/libra2-backup', 0o755),
        ('usr/sbin/libra2-update', 'mainline/rootfs/usr/sbin/libra2-update', 0o755),
        ('etc/inkhub/primary.pub', 'br2-external/configs/inkhub-keys/primary.pub', 0o644),
        ('etc/inkhub/reserve.pub', 'br2-external/configs/inkhub-keys/reserve.pub', 0o644),
    ]:
        changes[target] = (mode, (ROOT/source).read_bytes())
    changes['sbin/inkhub-install-receive'] = (0o755, receiver.read_bytes())
    with tarfile.open(package/'rootfs.tar') as archive:
        member = archive.getmember('./usr/bin/minisign')
        if not member.isfile(): raise ValueError('Cached minisign is not a regular file')
        changes['usr/bin/minisign'] = (0o755, archive.extractfile(member).read())
    proof.build(package/'phase2/backup/fastboot-backup.img', control, output, changes)

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('package', type=Path)
    parser.add_argument('control', type=Path)
    parser.add_argument('receiver', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    build(args.package, args.control, args.receiver, args.output)

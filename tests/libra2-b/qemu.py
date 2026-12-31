"""Run from the repo. Needs an extracted Debian ARM armmp kernel, iproute2
and dropbear-bin with dependencies in ROOT. Never ships the test key or init.
"""
import gzip
import io
import lzma
import re
import stat
import struct
import subprocess as sp
import sys
import tempfile
from pathlib import Path

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parents[1] / "tools"))
from mkcpio import Writer

root, bundle = map(Path, sys.argv[1:])
buf = io.BytesIO()
writer = Writer(buf)
modules = {p.name.split('.')[0].replace('-', '_'): p
           for p in (root / 'usr/lib/modules').rglob('*.ko.xz')}
loaded = set()


def add(name, data):
    writer.entry(name, stat.S_IFREG | 0o755, data=data)


def load(name):
    name = name.replace('-', '_')
    if name in loaded:
        return
    data = lzma.open(modules[name]).read()
    for dep in re.search(rb'\0depends=([^\0]*)', data)[1].decode().split(','):
        if dep:
            load(dep)
    add('mod%02d' % len(loaded), data)
    loaded.add(name)


for module in ('dummy_hcd', 'usb_f_ecm', 'cdc_ether'):
    load(module)
for lib in ('selinux.so.1', 'bpf.so.1', 'elf.so.1', 'mnl.so.0', 'cap.so.2',
            'pcre2-8.so.0', 'zstd.so.1'):
    add('lib/lib'+lib, (root / 'usr/lib/arm-linux-gnueabihf' / ('lib'+lib)).read_bytes())
add('bin/ip2', (root / 'usr/sbin/ip').read_bytes())
add('bin/dbclient', (root / 'usr/bin/dbclient').read_bytes())
add('test', (here / 'qemu-init').read_bytes())
hw = bytearray(1024)
hw[:16] = b'HW CONFIG v3.0\0E'
hw[16], hw[43], hw[58], hw[60] = 101, 10, 1, 1
add('hw', bytes(hw))

with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    sp.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', 'id'], cwd=tmp, check=True)
    sp.run(['dropbearconvert', 'openssh', 'dropbear', 'id', 'client'], cwd=tmp, check=True)
    add('key', (path / 'client').read_bytes())
    writer.close()
    for f in bundle.iterdir():
        if f.is_file() and f.name != 'try.img':
            (path / f.name).symlink_to(f.resolve())
    sp.run(['sh', 'prepare.sh', 'id.pub'], cwd=tmp, check=True)
    image = (path / 'try.img').read_bytes()
    ks, _, rs = struct.unpack_from('<III', image, 8)
    start = 2048 + ((ks+2047)//2048)*2048
    test = path / 'test.gz'
    test.write_bytes(image[start:start+rs] + gzip.compress(buf.getvalue()))
    result = sp.run(['qemu-system-arm', '-machine', 'virt', '-cpu', 'cortex-a15',
                     '-m', '256', '-nographic', '-nodefaults', '-serial', 'stdio',
                     '-kernel', next((root / 'boot').glob('vmlinuz-*armmp')),
                     '-initrd', test, '-append', 'console=ttyAMA0 rdinit=/test panic=-1',
                     '-no-reboot'], stdout=sp.PIPE, stderr=sp.STDOUT, timeout=150, check=True)
    print(result.stdout.decode(errors='replace'))
    if b'PASS: ECM SSH 2' not in result.stdout:
        sys.exit('ECM reconnect failed')

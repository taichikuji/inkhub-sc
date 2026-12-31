"""Check actual fastboot headers, ramdisk permissions and mode separation."""
import gzip
import struct
import subprocess as sp
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]/'tools'))
from mkcpio import walk

bundle = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    for f in bundle.iterdir():
        if f.is_file() and f.suffix != '.img':
            (path/f.name).symlink_to(f)
    sp.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', 'owner'], cwd=tmp, check=True)
    for mode in ('try', 'system', 'personal'):
        args = [] if mode == 'try' else [mode]
        sp.run(['sh', 'prepare.sh', 'owner.pub', *args], cwd=tmp, check=True)
        a = (path/(mode+'.img')).read_bytes()
        assert a[:8] == b'ANDROID!'
        ks, ka, rs, ra, ds, da, ta, ps = struct.unpack_from('<8I', a, 8)
        assert (ka, ra, da, ta, ps) == (0x82000000, 0x84000000, 0x83000000, 0x81000000, 2048)
        assert a[2048:2048+ks] == (path/'zImage').read_bytes()
        start = 2048+((ks+2047)//2048)*2048
        entries = {name: (perm & 0o777, body) for name, perm, _, _, _, body in
                   walk(gzip.decompress(a[start:start+rs]), mode)}
        key = b' '.join((path/'owner.pub').read_bytes().split()[:2])
        assert entries['root/.ssh/authorized_keys'] == (0o600, key+b'\n')
        assert not any(b'PRIVATE KEY' in body for _, body in entries.values())
        if mode == 'try':
            assert 'etc/export-mode' not in entries
        else:
            assert entries['etc/export-mode'] == (0o400, mode.encode()+b'\n')
        end = start+((rs+2047)//2048)*2048
        assert a[end:end+ds] == (path/'imx6sll-kobo-libra2-b.dtb').read_bytes()
        print(mode, len(a), 'bytes OK')

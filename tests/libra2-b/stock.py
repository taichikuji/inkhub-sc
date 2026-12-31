"""Full upstream sector counts, synthetic unit and private tail."""
import hashlib
import os
import struct
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]/'mainline/phase2/try-b'))
import stock

geometry = [1359890, 49152, 524289, 573441, 786433, 1359874, 12]
bounds = stock.regions(geometry)


def refuse(fn, *args):
    try:
        fn(*args)
    except (ValueError, FileExistsError, OSError, EOFError):
        return
    raise AssertionError('unsafe operation accepted')


with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    disk = path/'disk'
    archive = path/'os'
    user = path/'personal'
    out = path/'restored'
    head = bytearray(1024)
    head[510:516] = b'\x55\xaaSN-A'
    for i, t in enumerate([131, 131, 12]):
        head[450+i*16] = t
        struct.pack_into('<II', head, 454+i*16, *geometry[1+2*i:3+2*i])
    hw = bytearray(1024)
    hw[:16] = b'HW CONFIG v3.0\0E'
    hw[16], hw[36], hw[43], hw[58], hw[60] = 101, 2, 10, 1, 1
    with disk.open('wb') as f:
        f.write(head)
        f.seek(1024*512)
        f.write(hw)
        for part, (offset, size) in bounds.items():
            f.seek(offset+size-1024)
            f.write(os.urandom(1024))
        f.write(b'private tail')
        f.truncate(geometry[0]*512)
    # A local executable emulates the restricted SSH endpoint.
    helper = path/'stream.py'
    helper.write_text(f'''
import hashlib,sys
bounds={bounds!r}
with open({str(disk)!r},'rb') as f:
    arg=sys.argv[1]
    if arg=='geometry':
        f.seek(512)
        print(*{geometry!r},hashlib.sha256(f.read(512)).hexdigest(),'-')
    else:
        pos,n=bounds[arg.split('-')[-1]]
        f.seek(pos)
        sha=hashlib.sha256()
        while n:
            b=f.read(min(n,1048576))
            if not b: raise EOFError
            if arg.startswith("sha-"): sha.update(b)
            else: sys.stdout.buffer.write(b)
            n-=len(b)
        if arg.startswith("sha-"):print(sha.hexdigest(),'-')
''')
    ssh = [sys.executable, helper]
    stock.backup(archive, 'system', ssh)
    stock.backup(user, 'personal', ssh)
    assert set(stock.check(user)['parts']) == {'p3'}
    refuse(stock.restore, user, disk, out)
    refuse(stock.restore, archive, Path('/dev/null'), out)
    refuse(stock.regions, [geometry[0]-15]+geometry[1:])
    refuse(stock.regions, [geometry[0], 4096]+geometry[2:])
    with disk.open('r+b') as f:
        f.seek(515)
        f.write(b'B')
    refuse(stock.restore, archive, disk, out)
    assert not out.exists()
    with disk.open('r+b') as f:
        f.seek(515)
        f.write(b'A')
        f.seek(bounds['p1'][0])
        f.write(b'bad system')
        f.seek(bounds['p3'][0])
        f.write(b'new annotations')
    stock.restore(archive, disk, out)
    with out.open('rb') as f:
        f.seek(bounds['p1'][0])
        assert f.read(10) == bytes(10)
        f.seek(bounds['p3'][0])
        assert f.read(15) == b'new annotations'
    refuse(stock.restore, archive, disk, out)
    print('synthetic gzip bytes:', sum(f.stat().st_size for f in archive.glob('*.gz')))
    (archive/'p2.gz').chmod(0o600)
    with (archive/'p2.gz').open('r+b') as f:
        f.truncate(100)
    refuse(stock.check, archive)
    archive.chmod(0o700)
    user.chmod(0o700)
print('stock restore OK')

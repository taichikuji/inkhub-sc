"""Full upstream sector counts, synthetic unit and private tail."""
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]/'mainline/phase2/try-b'))
import stock

geometry = [1490950, 49152, 524289, 573441, 786433, 1359874, 131072]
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
    hw[55:57] = struct.pack('>h', -147)
    with disk.open('wb') as f:
        f.write(head)
        f.seek(1024*512)
        f.write(hw)
        # NTX dual-colour header and three complete 32-bit vendor rows.
        fw = bytearray(52)
        fw[:10] = b'{NTXFW-->\0'
        fw[46] = 2
        rows = bytearray(3*844)
        for row, percent, a, b in [(0,20,0,149), (2,20,148,0), (0,50,0,194),
                                   (2,50,194,0), (0,100,0,246), (2,100,246,0),
                                   (1,50,168,169), (1,100,220,221)]:
            rows[row*844+35+percent] = a
            rows[row*844+235+percent] = b
        for kind, body in [(6, struct.pack('<IBB10x', 3, 5, 6)), (7, rows)]:
            fw.extend(struct.pack('<8sIHHI36x', bytes.fromhex('fffc5cc55cc5cfff'),
                                  0x12345678, kind, 0, len(body)))
            fw.extend(body)
        f.seek(1030*512)
        f.write(fw)
        if '--bundle' in sys.argv:
            from touch import fixture
            f.seek(1286*512)
            f.write(fixture())
        f.seek(14336*512-16)
        f.write(bytes.fromhex('fff5afff78563412')+struct.pack('<II', 512, 0))
        f.write(b'fixture waveform')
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
    if '--audit' in sys.argv:
        audit = Path(__file__).resolve().parents[2]/'tools/audit-libra2-b.sh'
        r = subprocess.run(['sh', audit, archive], text=True, capture_output=True)
        assert r.returncode != 0 and 'centre observations match' in r.stdout, r
        assert 'does not carry the Realtek blobs' in r.stderr, r
        print('VCOM, waveform, LM3630A passed, missing Bluetooth rejected')
    copy = path/'verified-copy'
    stock.copy_archive(archive, copy)
    assert (archive/'manifest.json').read_bytes() == (copy/'manifest.json').read_bytes()
    refuse(stock.copy_archive, archive, copy)
    if '--bundle' in sys.argv:
        from touch import verify_image
        verify_image(Path(sys.argv[sys.argv.index('--bundle')+1]), archive, copy)
    copy.chmod(0o700)
    (copy/'p1.gz').chmod(0o600)
    with (copy/'p1.gz').open('ab') as extra:
        extra.write(bytes(10))
    refuse(stock.check, copy)
    stock.backup(user, 'personal', ssh)
    assert set(stock.check(user)['parts']) == {'p3'}
    replacement = path/'replacement'
    disk.rename(path/'dead')
    stock.rebuild(archive, replacement, user)
    with replacement.open('rb') as f, (path/'dead').open('rb') as original:
        for start, size in bounds.values():
            f.seek(start)
            original.seek(start)
            assert stock.transfer(f, size) == stock.transfer(original, size)
    replacement.unlink()
    if '--fat' in sys.argv:
        stock.rebuild(archive, replacement)
        with replacement.open('rb') as f:
            f.seek(bounds['p3'][0])
            fat = f.read(512)
            assert fat[82:90] == b'FAT32   ' and fat[510:] == b'\x55\xaa'
            assert struct.unpack_from('<I', fat, 28)[0] == geometry[5]
        replacement.unlink()
    (path/'dead').rename(disk)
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

"""Private offline build from a verified NTX session directory. No boot image."""
import gzip
import hashlib
import io
import lzma
import os
from pathlib import Path
import stat
import sys
import tarfile
import tempfile

here = Path(__file__).resolve().parent
sys.path[:0] = [str(here.parent / 'try-b'), str(here.parents[2] / 'tools')]
import mkcpio
import profile_b


def payload(folder):
    # Pin the source archives, never take executable content from the reader.
    def checked(name, digest):
        data = (folder / name).read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError('Unexpected ' + name)
        return data

    base = checked('base.cpio.gz', '8c66aec8613576abca75cb5a6973f7bd3e5e88038318554b1c2a1b2d288ae512')
    ui = checked('integrated.cpio.xz', '0b9685cdb0cb6e84913eb6afb8232d9d585e9d603bdc6669be236c482636f53b')
    reader = checked('reader.tar.gz', '634397a7ea45670cbc4c580dac6fd101f90e4c67a89c98ed7f739dd8c65dcb8e')
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode='w', format=tarfile.GNU_FORMAT) as tar:
        launcher = 'usr/bin/libra2-launcher2'
        binary, = [data for name, *_, data in mkcpio.walk(lzma.decompress(ui), 'ui')
                   if name == launcher]
        entry = tarfile.TarInfo(launcher)
        entry.mode, entry.size = 0o755, len(binary)
        tar.addfile(entry, io.BytesIO(binary))
        with tarfile.open(fileobj=io.BytesIO(reader), mode='r:gz') as src:
            for item in src:
                if not (item.isdir() or item.isreg()) or '..' in Path(item.name).parts or item.name.startswith('/'):
                    raise ValueError(item.name)
                tar.addfile(item, src.extractfile(item) if item.isreg() else None)
    data = gzip.compress(out.getvalue(), compresslevel=3, mtime=0)
    if len(data) > 48 * 1024**2:
        raise ValueError('Oversized payload')
    return gzip.decompress(base), data


def build(folder, public, record, output):
    output.mkdir(mode=0o700)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        kind, key, *_ = public.read_text().split()
        auth = f'{kind} {key}\n'.encode()
        (work/'key').write_bytes(auth)
        profile_b.load(record, work/'key', work)
        base, data = payload(folder)
        stream = io.BytesIO()
        writer = mkcpio.Writer(stream)
        for name, mode, uid, gid, dev, body in mkcpio.walk(base, 'base'):
            if name == 'init':
                if body.count(b'-c /bin/rescue') != 1 or body.count(b'\nhwcfg-gate\n') != 1:
                    raise ValueError('Unexpected SSH command')
                body = body.replace(b'\nhwcfg-gate\n', b'\n/bin/stage verify\n')
                body = body.replace(b'-c /bin/rescue', b'-c /bin/stage')
            writer.entry(name, mode, uid, gid, data=body, rdev=dev)
        writer.entry('root/.ssh/authorized_keys', stat.S_IFREG | 0o600, data=auth)
        for name in profile_b.FIELDS - {'manifest'}:
            writer.entry('etc/' + name, stat.S_IFREG | 0o400, data=(work/name).read_bytes())
        checksum = hashlib.sha256(data).hexdigest() + '  bundle\n'
        writer.entry('etc/vendor.sha256', stat.S_IFREG | 0o400, data=checksum.encode())
        writer.entry('bin/stage', stat.S_IFREG | 0o700, data=(here/'stage').read_bytes())
        writer.close()
        (output/'base.cpio.gz').write_bytes(gzip.compress(stream.getvalue(), mtime=0))
        (output/'vendor.tar.gz').write_bytes(data)


if __name__ == '__main__':
    os.umask(0o077)
    build(*map(Path, sys.argv[1:]))

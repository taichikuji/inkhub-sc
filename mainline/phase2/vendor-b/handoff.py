"""Private vendor DT composition. No boot command and no physical addresses."""
import hashlib
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile

from stage import profile_b

B00 = '24629bc3c5415f4fe72723ea6df82d80ea494082dddc033a33e622616e3e0dfe'


def compose(base, public, record, windows, output):
    if hashlib.sha256(base.read_bytes()).hexdigest() != B00:
        raise ValueError('Unexpected B00 tree')
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        key = work/'key'
        key.write_text(' '.join(public.read_text().split()[:2]) + '\n')
        profile_b.load(record, key, work)
        with windows.open('rb') as f:
            data = f.read(1024 + 131072 + 1)
        if len(data) != 1024 + 131072:
            raise ValueError('Invalid window size')
        digests = bytearray()
        for name, part in [('hw', data[:1024]), ('catalogue', data[1024:])]:
            digest = hashlib.sha256(part)
            if digest.hexdigest() != (work/name).read_text():
                raise ValueError('Signed window mismatch')
            digests.extend(digest.digest())
        # Only private scratch contains the raw windows. Never pass them in argv.
        (work/'windows').write_bytes(digests + data)
        overlay = b'/dts-v1/; /plugin/; &{/chosen} { inkhub,ntx-v1 = /incbin/("windows"); };'
        sp.run(['dtc', '-I', 'dts', '-O', 'dtb', '-o', 'overlay'], input=overlay, cwd=work, check=True)
        sp.run(['fdtoverlay', '-i', base.resolve(), '-o', 'result', 'overlay'], cwd=work, check=True)
        result = (work/'result').read_bytes()
        if len(result) >= 256 * 1024 or result.count(digests + data) != 1:
            raise ValueError('Unexpected DT size or contents')
        with output.open('xb') as f:
            os.fchmod(f.fileno(), 0o600)
            f.write(result)


if __name__ == '__main__':
    os.umask(0o077)
    compose(*map(Path, sys.argv[1:]))

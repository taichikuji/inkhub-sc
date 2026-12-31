"""One-time owner-signed record. No archive paths, raw serial or firmware."""
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

from inspect_stock import inspect
from stock import check, checksum, require

SCHEMA = 'inkhub-libra2-b-v1'
FIELDS = {'unit', 'stock-dtb', 'hw', 'catalogue', 'wave', 'manifest'}


def register(folder, second, key, record):
    manifest = check(folder)
    require(not folder.samefile(second) and manifest == check(second),
            'two matching verified archives required')
    for part, info in manifest['parts'].items():
        name = part+'.gz'
        require('compressed_sha256' in info and not (folder/name).samefile(second/name),
                'missing checksum or shared backup file')
    values = inspect(folder, manifest)
    values.update(unit=manifest['unit'], manifest=checksum(folder/'manifest.json'))
    payload = json.dumps(values, sort_keys=True).encode()
    sig = subprocess.run(['ssh-keygen', '-Y', 'sign', '-n', SCHEMA, '-f', key],
                         input=payload, stdout=subprocess.PIPE, check=True).stdout
    with record.open('x') as out:
        json.dump([SCHEMA, values, sig.decode()], out)
    record.chmod(0o400)


def load(record, public, work):
    st = record.lstat()
    require(stat.S_ISREG(st.st_mode) and st.st_uid == os.getuid()
            and not st.st_mode & 0o077 and st.st_size < 4096, 'unsafe record')
    version, values, sig = json.loads(record.read_text())
    require(version == SCHEMA and set(values) == FIELDS and
            all(re.fullmatch('[a-f0-9]{64}', v) for v in values.values()), 'invalid record')
    with tempfile.TemporaryDirectory() as tmp:
        allowed, signature = Path(tmp)/'allowed', Path(tmp)/'signature'
        key = public.read_text().split()
        require(len(key) == 2 and key[0] == 'ssh-ed25519', 'expected normalized public key')
        allowed.write_text('owner '+' '.join(key)+'\n')
        signature.write_text(sig)
        subprocess.run(['ssh-keygen', '-Y', 'verify', '-n', SCHEMA, '-f', allowed,
                        '-I', 'owner', '-s', signature], input=json.dumps(values, sort_keys=True).encode(),
                       stdout=subprocess.DEVNULL, check=True)
    for name in FIELDS - {'manifest'}:
        (work/name).write_text(values[name])


if __name__ == '__main__':
    os.umask(0o077)
    args = list(map(Path, sys.argv[2:]))
    if sys.argv[1:] and sys.argv[1] == 'register' and len(args) == 4:
        register(*args)
        print('Private record created. You may unmount both backups.')
    elif sys.argv[1:] and sys.argv[1] == 'load' and len(args) == 3:
        load(*args)
    else:
        sys.exit('profile_b.py register OS COPY PRIVATE_KEY NEW_RECORD')

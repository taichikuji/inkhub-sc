import hashlib
import json
from pathlib import Path
import subprocess as sp
import sys
import tempfile

from handoff import compose, profile_b

sys.path.insert(0, str(Path(__file__).resolve().parents[3]/'tests/libra2-b'))
from light import signed_windows

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    data = signed_windows()
    src = root/'windows'
    src.write_bytes(data)
    key, record = root/'key', root/'record'
    sp.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', key], check=True)
    values = {k: 'a'*64 for k in profile_b.FIELDS}
    values.update(hw=hashlib.sha256(data[:1024]).hexdigest(), catalogue=hashlib.sha256(data[1024:]).hexdigest())
    ns = profile_b.SCHEMA
    sig = sp.check_output(['ssh-keygen', '-Y', 'sign', '-n', ns, '-f', key],
                          input=json.dumps(values, sort_keys=True).encode())
    record.write_text(json.dumps([ns, values, sig.decode()]))
    record.chmod(0o400)
    args = Path(sys.argv[1]), root/'key.pub', record, src
    compose(*args, root/'dtb')
    raw = sp.check_output(['fdtget', '-t', 'bx', root/'dtb', '/chosen', 'inkhub,ntx-v1'])
    capsule = bytes(int(x, 16) for x in raw.split())
    assert capsule == bytes.fromhex(values['hw'] + values['catalogue']) + data
    sp.run(['qemu-arm', sys.argv[2]], input=capsule[64:], check=True)
    for bad in (data[:-1], data+b'x', bytes(len(data)), data[:-1]+b'x'):
        src.write_bytes(bad)
        try:
            compose(*args, root/'bad')
        except ValueError:
            assert not (root/'bad').exists()
        else:
            raise AssertionError('Invalid capsule accepted')
    print('Signed DT handoff and ARM NTX bounds OK')

"""Simulate fastboot responses. The only possible operation is RAM boot."""
import os
import subprocess
import tempfile
from pathlib import Path

script = Path(__file__).resolve().parents[2]/'mainline/phase2/try-b/boot-ram.sh'
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    (path/'system.img').write_bytes(b'test')
    (path/'ui.img').write_bytes(b'test')
    (path/'light.img').write_bytes(b'test')
    (path/'dark.img').write_bytes(b'test')
    (path/'radio.img').write_bytes(b'test')
    (path/'air.img').write_bytes(b'test')
    (path/'handoff.img').write_bytes(b'test')
    fastboot = path/'fastboot'
    fastboot.write_text('''#!/bin/sh
echo "$*" >>calls
case "$*" in
    "getvar max-download-size") echo "max-download-size: $LIMIT" >&2 ;;
    devices) printf '%s\\n' "$DEVICES" ;;
    "-s fixture boot system.img" | "-s fixture boot ui.img" | "-s fixture boot radio.img" | "-s fixture boot air.img" | "-s fixture boot handoff.img") exit 0 ;;
    *) exit 99 ;;
esac
''')
    fastboot.chmod(0o700)
    for mode, devices, limit, ok in [
        ('light', 'fixture fastboot', '0x19000000', False),
        ('dark', 'fixture fastboot', '0x19000000', False),
        ('air', 'fixture fastboot', '0x19000000', True),
        ('handoff', 'fixture fastboot', '0x19000000', True),
        ('radio', 'fixture fastboot', '0x19000000', True),
        ('ui', 'fixture fastboot', '0x19000000', True),
        ('system', 'fixture fastboot', '0x19000000', True),
        ('system', 'fixture fastboot', '0x19000001', False),
        ('system', 'fixture fastboot\nextra fastboot', '0x19000000', False),
        ('system', '', '0x19000000', False),
        ('install', 'fixture fastboot', '0x19000000', False),
    ]:
        (path/'calls').write_text('')
        result = subprocess.run(['sh', script, mode], cwd=tmp, capture_output=True,
                                env=dict(os.environ, PATH=tmp+':/usr/bin:/bin',
                                         LIMIT=limit, DEVICES=devices))
        assert (result.returncode == 0) == ok
        calls = (path/'calls').read_text().splitlines()
        assert all(c in ['getvar max-download-size', 'devices'] for c in (calls[:-1] if ok else calls))
        if ok:
            lines = result.stdout.decode().splitlines()
            assert 'DO NOT press the power button' in lines[0]
            assert [s[:2] for s in lines[1:]] == ['1.', '2.', '3.', '4.', '5.']
            assert calls[-1] == f'-s fixture boot {mode}.img'
print('fastboot command guard OK')

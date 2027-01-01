"""No actual radios, credentials, lease or external network."""
import os
from pathlib import Path
import runpy
import socket
import subprocess as sp
import tempfile


def exercise(files):
    helper = Path(__file__).resolve().parents[2]/'mainline/phase2/try-b/air/connect.py'
    payload = runpy.run_path(str(helper))['payload']
    data = payload('Example network', 'Test secret only')
    name, key = data.decode().splitlines()
    assert len(key) == 64 and bytes.fromhex(name) == b'Example network'
    assert b'Test secret' not in data
    for ssid, phrase in [('', 'notshort'), ('x'*33, 'notshort'), ('name', 'short')]:
        try:
            payload(ssid, phrase)
        except ValueError:
            continue
        raise AssertionError('invalid input accepted')
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp)
        (path/'ctrl').mkdir()
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        sock.bind(str(path/'ctrl/wlan0'))
        env = dict(os.environ, PATH=tmp+':/usr/bin:/bin')
        def mock(name, script):
            target = path/name
            target.write_text('#!/bin/sh\n'+script+'\n')
            target.chmod(0o700)
        mock('wpa_supplicant', '''exec sleep 3''')
        mock('wpa_cli', 'echo PRIVATE; echo wpa_state=COMPLETED')
        mock('busybox', '''[ "$*" = "timeout 8 busybox udhcpc -f -q -n -R -i wlan0 -t 3 -T 2 -s /bin/lease" ] || exit 1
exec ./lease bound''')
        mock('lease', files['bin/lease'].decode().replace('/tmp/air', tmp))
        (path/'wifi').write_text(files['bin/air-wifi'].decode().replace('/tmp/air',tmp))
        for value, device, ip, ok in [(data,'wlan0','10.1.1.4',True),
                (data,'usb0','10.1.1.4',False), (data,'wlan0','0.0.0.0',False),
                (data.replace(b'45',b'{}',1),'wlan0','10.1.1.4',False),
                (data[:-2]+b'\n','wlan0','10.1.1.4',False)]:
            (path/'bound').unlink(missing_ok=True)
            result = sp.run(['sh','wifi'], cwd=tmp, input=value, capture_output=True,
                            env=dict(env,interface=device,ip=ip,lease='120'))
            assert (result.returncode == 0) == ok, result.returncode
            assert not (path/'wpa').exists()
            assert all(x not in result.stdout+result.stderr for x in
                       (b'PRIVATE', key.encode(), name.encode(), ip.encode()))
        sock.close()

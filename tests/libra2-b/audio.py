"""Run the packaged audio script against a private, simulated Classic sink."""
import os
from pathlib import Path
import socket
import subprocess as sp
import tempfile


def exercise(files):
    with tempfile.TemporaryDirectory() as tmp, socket.socket(socket.AF_UNIX) as bus:
        p = Path(tmp)
        bus.bind(tmp+'/bus')
        script = files['bin/air-audio'].decode()
        script = script.replace('/var/lib/', tmp+'/state/')
        for prefix in ('/etc/', '/tmp/air/'):
            script = script.replace(prefix, tmp+'/')
        (p/'pulse.raw').write_bytes(files['etc/pulse.raw'])

        def mock(name, code):
            f = p/name
            f.write_text('#!/bin/sh\n'+code+'\n')
            f.chmod(0o700)

        mock('ram-boot-gate', 'exit 0')
        for name in ('dbus-daemon', 'bluetoothd', 'bluealsa'):
            mock(name, 'exec /bin/sleep 10')
        mock('sleep', 'exit 0')
        mock('bluetoothctl', '''echo "PRIVATE $*"
case "$*" in
    "pairable on") touch bondable ;;
    "pairable off") rm -f bondable ;;
    info*) echo "Paired: yes"; if [ "$fault" != transient ]; then echo "Bonded: yes"; fi; echo 0000110b-0000-1000-8000-00805f9b34fb ;;
    *" pair "*) [ -f bondable ] && [ "$fault" != pair ] || exit 1 ;;
esac''')
        mock('bluealsa-cli', '''echo "PRIVATE $*"
case "$1" in
    info)
        echo "Format: S16_LE"
        echo "Selected codec: SBC"
        echo "Channels: 2"
        if [ "$fault" != rate ]; then echo "Sampling: 44100 Hz"; fi
        if [ "$fault" != idle ]; then echo "Running: true"; fi ;;
    open) cat >played ;;
esac''')
        for fault in ('target', 'pair', 'transient', 'rate', 'idle', 'ok'):
            (p/"machine-id").unlink(missing_ok=True)
            peer = 'invalid' if fault == 'target' else '02:00:00:00:00:01'
            result = sp.run(['sh', '-c', script], input=peer+'\n', text=True, timeout=5,
                            cwd=p, capture_output=True, env=dict(os.environ, fault=fault,
                                                               PATH=tmp+':/usr/bin:/bin'))
            assert (result.returncode == 0) == (fault == 'ok'), (fault, result.stdout, result.stderr)
            assert 'PRIVATE' not in result.stdout and peer not in result.stdout
            assert not (p/'state/bluetooth').exists() and not (p/'state/bluealsa').exists()
            if fault in ('target', 'pair', 'transient', 'rate'):
                assert not (p/'played').exists()
        assert (p/'played').read_bytes() == files['etc/pulse.raw']

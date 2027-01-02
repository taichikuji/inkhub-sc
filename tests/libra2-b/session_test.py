"""Offline session transport, archive and ELF dependency checks."""
import hashlib
import lzma
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import tarfile
import tempfile
from unittest.mock import patch

folder = Path(sys.argv[1]).resolve()
sys.path[:0] = [str(folder), str(Path(__file__).resolve().parents[2]/'tools')]
from mkcpio import walk
import session

files = {name: data for name, *_, data in walk(lzma.decompress(
    (folder/'integrated.cpio.xz').read_bytes()), 'boot')}
payload = (folder/'reader.tar.gz').read_bytes()
assert len(payload) < 40*1024**2
assert files['etc/reader.sha256'].split()[0].decode() == hashlib.sha256(payload).hexdigest()
assert b'-l usb0' in files['init'] and b'-c /bin/touch-command' in files['init']
assert not any('authorized_keys' in path or 'lm3630' in path for path in files)
with tarfile.open(folder/'reader.tar.gz') as tar:
    for m in tar:
        assert not m.name.startswith('/') and '..' not in Path(m.name).parts
        assert m.isdir() or m.isreg()
        if m.isreg():
            files[m.name] = tar.extractfile(m).read()
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    count = 0
    for name, data in files.items():
        if not data.startswith(b'\x7fELF') or name.endswith('.ko'):
            continue
        assert data[4:6] == b'\1\1' and data[18:20] == b'(\0', name
        elf = root/'program'
        elf.write_bytes(data)
        listing = sp.check_output(['readelf', '-d', elf], text=True)
        for lib in re.findall(r'NEEDED.*?\[(.*?)\]', listing):
            assert 'lib/'+lib in files, (name, lib)
        count += 1
    print(count, 'ARM ELFs checked')
    # A truncated upload must leave no partial tar extraction or marker.
    receiver = files['bin/reader-stage'].decode()
    for path in ('/tmp/reader.tar.gz','/etc/reader.sha256','/tmp/ui.pid','/apps'):
        receiver = receiver.replace(path, str(root/Path(path).name))
    (root/'reader.sha256').write_text(hashlib.sha256(payload).hexdigest()+'  '+str(root/'reader.tar.gz')+'\n')
    receiver = receiver.replace('busybox tar -C / -xzf', 'exit 90 #')
    ret = sp.run(['sh','-c',receiver], input=payload[:65536], capture_output=True)
    assert ret.returncode == 1 and b'payload mismatch' in ret.stderr and not (root/'reader.tar.gz').exists()

    sp.run(['ln', '-s', folder/'reader.tar.gz', root/'reader.tar.gz'], check=True)
    os.chdir(root)
    Path('Test.epub').write_bytes(b'local')
    calls = []
    def ssh(args, **kw):
        assert args[0] == 'ssh' and args[-2] == 'root@192.168.2.2'
        assert 'StrictHostKeyChecking=' + policy in args
        cmd = args[-1]
        calls.append(cmd)
        if cmd.startswith('load-'):
            assert cmd == 'load-' + hashlib.sha256(kw['input']).hexdigest()
        if cmd == 'ui':
            assert kw['input'] == payload
        replies = {
            'status': b'configured\n'+b''.join(b'/dev/mmcblk0'+p+b' ro=1\n' for p in (b'',b'p1',b'p2',b'p3')),
            'phase': phase, 'ui-status': b'Launcher running\nstopped=0 fault=0\n',
            'stop': stop, 'reboot': b'Rebooting to Nickel\n',
        }
        Path('session.hosts').touch()
        return sp.CompletedProcess(args, 255 if cmd == fail or cmd == 'reboot' else 0, replies.get(cmd,b''))
    def action(cmd, *extra):
        with patch.object(session.subprocess, 'run', ssh), patch.object(session.time, 'sleep'), \
             patch.object(sys, 'argv', ['session.py',cmd,'owner',*extra]):
            session.main()
    phase, stop, policy, fail = b'waiting', b'busy=0 stopped=1 fault=0', 'accept-new', 'ui'
    try:
        action('start', 'Test.epub')
    except sp.CalledProcessError:
        assert Path('session.hosts').exists()
    else:
        raise AssertionError('Disconnect ignored')
    policy, fail = 'yes', ''
    action('start', 'Test.epub')
    phase = b'running'
    action('start')
    assert calls.count('ui') == 2
    stop = b'busy=1 stopped=0 fault=1'
    try:
        action('finish')
    except SystemExit:
        assert 'reboot' not in calls
    else:
        raise AssertionError('Fault ignored')
    stop = b'busy=0 stopped=1 fault=0\nstopped=1 power=0 wlan=0 bt=0 fault=0'
    action('finish')
    assert calls[-1] == 'reboot' and not Path('session.hosts').exists()
    print('Interrupted transfer, key pinning, restart and shutdown checks passed')

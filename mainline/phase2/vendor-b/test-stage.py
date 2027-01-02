import hashlib
import json
import os
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

from stage import build, profile_b, mkcpio

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    key, record, dest = root/'key', root/'record', root/'private'
    subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', key], check=True)
    values = {k: 'a'*64 for k in profile_b.FIELDS}
    for name, count in zip(('unit', 'stock-dtb', 'hw', 'catalogue', 'wave'), (1, 250, 2, 256, 20481)):
        values[name] = hashlib.sha256(bytes(count * 512)).hexdigest()
    ns = profile_b.SCHEMA
    sig = subprocess.check_output(['ssh-keygen', '-Y', 'sign', '-n', ns, '-f', key],
                                  input=json.dumps(values, sort_keys=True).encode())
    record.write_text(json.dumps([ns, values, sig.decode()]))
    record.chmod(0o400)
    build(Path(sys.argv[1]), root/'key.pub', record, dest)
    archive, payload = dest/'base.cpio.gz', dest/'vendor.tar.gz'
    files = {name: data for name, *_, data in mkcpio.walk(mkcpio.load_cpio(archive), 'test')}
    assert b'-c /bin/stage' in files['init'] and 'bin/stage' in files
    assert files['init'].index(b'/bin/stage verify') < files['init'].index(b'gadget start')
    assert not any(n.endswith(('.ko', 'launcher2', 'reader')) for n in files)
    assert files['etc/vendor.sha256'] == (hashlib.sha256(payload.read_bytes()).hexdigest() + '  bundle\n').encode()
    with tarfile.open(payload) as tar:
        for name in ('usr/bin/libra2-launcher2', 'apps/reader/libra2-reader'):
            assert tar.getmember(name).mode & 0o111 and tar.extractfile(name).read(4) == b'\x7fELF'
    print('initramfs', archive.stat().st_size, 'userspace', payload.stat().st_size)
    # Exercise the actual forced command on a sparse fixture. Never open devices.
    dev = root/'disk'
    with dev.open('wb') as f:
        f.truncate(34816 * 512)
    for name in ('ram-boot-gate', 'hwcfg-gate', 'blockdev'):
        tool = root/name
        tool.write_text('#!/bin/sh\necho "${RO:-1}"\n')
        tool.chmod(0o700)
    env = dict(os.environ, SSH_ORIGINAL_COMMAND='vendor-stage', PATH=f"{root}:{os.environ['PATH']}")
    (root/'udc').write_text('configured')
    for name in profile_b.FIELDS - {'manifest'}:
        (root/name).write_bytes(files['etc/'+name])
    (root/'vendor.sha256').write_bytes(files['etc/vendor.sha256'])
    script = files['bin/stage'].decode().replace('/dev/mmcblk0', str(dev)).replace(
        '/sys/class/udc/ci_hdrc.0/state', str(root/'udc')).replace('/etc/', str(root)+'/')
    assert '/dev/mmc' not in script
    for case in ('rw', 'wrong-unit', 'truncated', 'ok'):
        folder = root/case
        code = script.replace('/tmp/vendor', str(folder))
        (root/'unit').write_text('0'*64 if case == 'wrong-unit' else values['unit'])
        boot = subprocess.run(['sh', '-ec', code, 'stage', 'verify'],
                              env=dict(env, SSH_ORIGINAL_COMMAND='', RO=str(int(case != 'rw'))))
        assert (boot.returncode == 0) == (case in ('truncated', 'ok')) and not folder.exists()
        if case == 'ok':
            # Exercise the session client with no network or device access.
            ssh = root/'ssh'
            ssh.write_text("""#!/bin/sh
for cmd do :; done
case "$cmd" in
    status)
        echo configured
        for suffix in '' p1 p2 p3; do echo "/dev/mmcblk0$suffix ro=$RO"; done ;;
    vendor-stage) exec sh "$RECEIVER" ;;
    *) exit 1 ;;
esac
""")
            ssh.chmod(0o700)
            receiver = root/'receive'
            receiver.write_text(code)
            client = Path(__file__).resolve().parents[1]/'try-b/session.py'
            args = [sys.executable, '-B', client, 'vendor-stage', key]
            env['RECEIVER'] = str(receiver)
            denied = subprocess.run(args, cwd=dest, env=dict(env, RO='0'))
            assert denied.returncode and not folder.exists()
            run = subprocess.run(args, cwd=dest, env=dict(env, RO='1'))
        else:
            run = subprocess.run(['sh', '-ec', code], input=b'incomplete',
                                 env=dict(env, RO=str(int(case != 'rw'))))
        assert (run.returncode == 0) == (case == 'ok')
        assert (folder/'usr/bin/libra2-launcher2').exists() == (case == 'ok')
    values['hw'] = 'b'*64
    record = root/'tampered'
    record.write_text(json.dumps([ns, values, sig.decode()]))
    record.chmod(0o400)
    try:
        build(Path(sys.argv[1]), root/'key.pub', record, root/'bad')
    except subprocess.CalledProcessError:
        print('Modified profile refused')
    else:
        raise AssertionError('Modified profile accepted')

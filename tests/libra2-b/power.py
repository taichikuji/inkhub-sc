"""Audit signed power-only Try. No device or stock dump required."""
import os
from pathlib import Path
import subprocess as sp


def exercise(path, files, nodes, root, fixture, stock):
    assert b'-c /bin/power-command' in files['init']
    assert [n for n in files if n.endswith('.ko')] == ['i2c-imx.ko']
    assert b'vermagic=7.1.10 ' in files['i2c-imx.ko']
    assert not any(n.startswith('lib/firmware') for n in files)
    for label in ('i2c@21a0000', 'i2c@21a4000', 'mmc@2198000', 'serial@2024000'):
        assert next(v for n, v in nodes.items() if n.endswith('/'+label))['status'] == b'disabled\0'
    bus = next(n for n in nodes if n.endswith('/i2c@21a8000'))
    assert nodes[bus]['status'] == b'okay\0'
    assert not any(n.startswith(bus+'/') for n in nodes)
    for name in ('radio-check', 'busybox', 'ricoh-read'):
        (path/name).write_bytes(files['bin/'+name])
        (path/name).chmod(0o700)

    def arm(name, *args, **kw):
        return sp.run(['qemu-arm', '-L', root, path/name, *args], capture_output=True, **kw)

    apps = arm('busybox', '--list').stdout.splitlines()
    assert all(n in apps for n in (b'insmod', b'rmmod', b'timeout'))
    hw = bytearray(1024)
    hw[:16] = b'HW CONFIG v3.8\0-'
    hw[16], hw[43], hw[58], hw[60] = 101, 10, 1, 1
    def check(src):
        return arm('radio-check', 'power', input=hw+stock(src))
    valid = check(fixture)
    assert valid.returncode == 0 and valid.stdout.count(b' match') == 3, valid
    for old, new in [('0x68c', '0x68d'), ('0x690', '0x68c'), ('100000>', '400000>'),
                     ('gpio4 19 1', 'gpio4 19 0'), ('0x21a8000', '0x21a4000')]:
        assert check(fixture.replace(old, new)).returncode == 1
    assert b'unconfirmed (DT only)' in check(fixture.replace('0x1dc', '0x1d8')).stdout
    hw[60] = 6
    assert check(fixture).returncode == 1

    # Mock fastboot, including its validated single-device result.
    fastboot = path/'fastboot'
    fastboot.write_text('''#!/bin/sh
case "$1" in
getvar) echo max-download-size: 0x19000000 ;;
devices) echo fake fastboot ;;
*) test "$*" = "-s fake boot power.img" ;;
esac
''')
    fastboot.chmod(0o700)
    env = dict(os.environ, PATH=str(path)+':'+os.environ['PATH'])
    sp.run(['sh', 'boot-ram.sh', 'power'], cwd=path, check=True, env=env, capture_output=True)
    script = files['bin/power-command'].decode()
    for prefix in ('/tmp/power', '/sys/', '/dev/', '/bin/radio-command', '/bin/ricoh-read'):
        script = script.replace(prefix, './'+prefix.split('/')[-1] if not prefix.endswith('/') else './')
    # Substitute module operations, sysfs and helper. Execute the real shell control flow.
    script = script.replace('busybox ', 'fakebox ')
    for name, body in [('fakebox', 'echo "$1" >>trace; if [ "$1" = timeout ]; then exit "$FAIL"; fi'),
                       ('radio-command', 'test "$1" = power && test "$GATE" = 0')]:
        (path/name).write_text('#!/bin/sh\n'+body+'\n')
        (path/name).chmod(0o700)
    for gate, fail in ((1, 0), (0, 1), (0, 0)):
        work = path/f'cycle{gate}{fail}'
        work.mkdir()
        adapter = work/'21a8000.i2c/i2c-2'
        adapter.mkdir(parents=True)
        (work/'bus/i2c/devices').mkdir(parents=True)
        (work/'bus/i2c/devices/i2c-2').symlink_to(adapter)
        (work/'radio-command').symlink_to(path/'radio-command')
        state = work/'class/udc/ci_hdrc.0/state'
        state.parent.mkdir(parents=True)
        state.write_text('configured')
        def run(cmd):
            return arm('busybox', 'sh', '-c', script, cwd=work, env=dict(
                env, GATE=str(gate), FAIL=str(fail), SSH_ORIGINAL_COMMAND=cmd))
        assert run('light').returncode and run('radios').returncode
        result = run('power')
        assert result.returncode == (gate or fail), result
        assert run('power-result').stdout == result.stdout
        assert run('power').returncode
        if gate:
            assert not (work/'trace').exists()
        else:
            assert (work/'trace').read_text().split() == ['insmod', 'timeout', 'rmmod'], (result.stdout, (work/'trace').read_text())

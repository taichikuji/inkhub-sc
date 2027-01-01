"""Run the bundled ARM parser on synthetic NTX records and stock DTs."""
import subprocess as sp


def exercise(path, files, nodes, root, fixture, stock):
    assert not any(n.endswith('.ko') or 'firmware' in n for n in files)
    assert b'-c /bin/radio-command' in files['init']
    for label in ('mmc@2198000', 'serial@2024000', 'i2c@21a0000', 'i2c@21a4000', 'i2c@21a8000'):
        assert next(v for n, v in nodes.items() if n.endswith('/'+label))['status'] == b'disabled\0'
    arm = path/'radio-check'
    arm.write_bytes(files['bin/radio-check'])
    arm.chmod(0o700)

    def run(data, ok):
        result = sp.run(['qemu-arm', '-L', root, arm], input=data, capture_output=True)
        assert result.returncode == (0 if ok else 1), result
        assert b'PRIVATE' not in result.stdout + result.stderr
        if ok:
            assert result.stdout.count(b' match\n') == 7

    hw = bytearray(1024)
    hw[:16] = b'HW CONFIG v3.8\0-'
    hw[16], hw[21], hw[43], hw[58], hw[60] = 101, 2, 10, 1, 1
    hw[-7:] = b'PRIVATE'
    dt = stock(fixture)
    for hw[20] in (0, 255, 11, 12, 14):
        run(hw+dt, hw[20] in (11, 12, 14))
    for offset in (0, 15, 16, 43, 57, 58, 60):
        bad = hw.copy()
        bad[offset] ^= 1
        run(bad+dt, False)
    run(hw+dt[:-1], False)
    for old, new in [('gpio4 29', 'gpio4 30'), ('gpio5 0 0', 'gpio5 0 1'),
                     ('gpio5 11', 'gpio5 10'), ('gpio5 8', 'gpio5 7'),
                     ('gpio4 19 1', 'gpio4 19 0'), ('0x748', '0x744'),
                     ('0x11059', '0x10059'), ('0x2024000', '0x21e8000'),
                     ('<4>;', '<8>;'), ('&rail', '&bt'), ('3000000', '3300000'),
                     ('fsl,uart-has-rtscts;', ''), ('wifi-host;', '')]:
        assert old in fixture
        run(hw+stock(fixture.replace(old, new)), False)

    # Exercise the actual forced-command gates with a disposable head image.
    import hashlib
    import os
    image = bytearray(1536 * 512)
    for name, pos, data in [('hw', 1024, hw), ('stock-dtb', 1286, dt), ('unit', 1, bytes(512))]:
        image[pos*512:pos*512+len(data)] = data
        (path/name).write_text(hashlib.sha256(data).hexdigest())
    (path/'disk').write_bytes(image)
    (path/'state').write_text('configured')
    script = files['bin/radio-command'].decode().replace('/dev/mmcblk0', './disk').replace(
        '/sys/class/udc/ci_hdrc.0/state', './state').replace('/etc/', './').replace('/tmp/', './')
    for name, body in [('blockdev', 'echo "$RO"'), ('busybox', 'exec "$@"'),
                       ('ram-boot-gate', 'exit 0'), ('hwcfg-gate', 'exit 0')]:
        (path/name).write_text('#!/bin/sh\n'+body+'\n')
        (path/name).chmod(0o700)
    arm.rename(path/'parser')
    arm.write_text('#!/bin/sh\nexec qemu-arm -L "$ROOT" ./parser\n')
    arm.chmod(0o700)

    def invoke(cmd='radio-check', ro='1'):
        env = dict(os.environ, PATH=str(path)+':'+os.environ['PATH'], ROOT=root,
                   SSH_ORIGINAL_COMMAND=cmd, RO=ro)
        return sp.run(['sh', '-ec', script], cwd=path, env=env, capture_output=True)

    if 'bin/light-audit' in files:
        from light import catalogue
        hw[61] = 2
        cat = catalogue(11).ljust(256*512, b'\0')
        binary = path/'audit'
        binary.write_bytes(files['bin/light-audit'])
        binary.chmod(0o700)
        for data in (hw+cat[:-1], hw+cat+b'x', hw+catalogue(3).ljust(len(cat), b'\0')):
            bad = sp.run(['qemu-arm', binary], input=data, capture_output=True)
            assert bad.returncode and not bad.stdout
        for name, pos, data in [('hw', 1024, hw), ('catalogue', 1030, cat)]:
            image[pos*512:pos*512+len(data)] = data
            (path/name).write_text(hashlib.sha256(data).hexdigest())
        (path/'disk').write_bytes(image)
        script = script.replace('/bin/light-audit', './light-audit')
        messages = 'PRIVATE\n' + ''.join(
            f'[0.1] libra-handoff {pin} mux=5 pad=10059\n'
            f'[0.2] libra-handoff {pin} output=1 latch=0 sample=0\n'
            for pin in ('POWER', 'HWEN'))
        for name, body in [('light-audit', 'exec qemu-arm ./audit'),
                           ('dmesg', 'cat messages')]:
            (path/name).write_text('#!/bin/sh\n'+body+'\n')
            (path/name).chmod(0o700)
        (path/'messages').write_text(messages)
        result = invoke('handoff')
        assert result.returncode == 0 and result.stdout.count(b'libra-handoff ') == 4, result
        assert b'10201 pairs' in result.stdout and b'PRIVATE' not in result.stdout
        assert b'A=5 B=3 neither=1092' in result.stdout
        assert b'I_A update after init=false' in result.stdout
        for cmd in ('radio-check', 'logs', 'power', 'light', 'ui', 'handoff extra'):
            assert invoke(cmd).returncode
        assert invoke('handoff', '0').returncode
        for bad in (messages*2, messages.replace('HWEN', 'other')):
            (path/'messages').write_text(bad)
            assert invoke('handoff').returncode
        (path/'messages').write_text(messages)
        (path/'catalogue').write_text('0'*64)
        failed = invoke('handoff')
        assert failed.returncode and b'Stock mismatch' in failed.stderr
        assert (path/'disk').read_bytes() == image
        return

    result = invoke()
    assert result.returncode == 0 and result.stdout.count(b' match\n') == 7, result
    assert invoke(ro='0').returncode
    for cmd in ('light-dark-once', 'light', 'ui', 'p1', 'head', 'radio-check extra'):
        assert invoke(cmd).returncode
    for name in ('unit', 'stock-dtb', 'hw'):
        saved = (path/name).read_bytes()
        (path/name).write_text('0'*64)
        assert b'Stock mismatch' in invoke().stderr
        (path/name).write_bytes(saved)
    assert (path/'disk').read_bytes() == image

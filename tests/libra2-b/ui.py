"""Boot the prepared RAM filesystem with virtual input and a fake panel."""
import gzip
import io
import lzma
from pathlib import Path
import stat
import re
import subprocess as sp

from mkcpio import Writer


def exercise(path, ram, kernel, module, launcher=None):
    root = Path(kernel)
    buf = io.BytesIO()
    w = Writer(buf)
    for name, data in [
        ('mod0', lzma.open(next(root.rglob('evdev.ko.xz'))).read()),
        ('mod1', Path(module).read_bytes()),
        ('test', Path(__file__).with_name('ui-init').read_bytes()),
    ]:
        w.entry(name, stat.S_IFREG | 0o755, data=data)
    if launcher:
        # Only the VM sees this overlay. No device driver for real LEDs.
        source = Path(__file__).resolve().parents[2]/'mainline/phase2/try-b'
        for name, file in [('usr/bin/libra2-launcher2', launcher),
                           ('bin/ui-start', source/'ui-start'),
                           ('bin/touch-command', source/'touch-command')]:
            w.entry(name, stat.S_IFREG | 0o755, data=file.read_bytes())
        w.entry('vm-light', stat.S_IFREG | 0o400, data=b'1')
    w.close()
    init = path/'init.gz'
    init.write_bytes(ram + gzip.compress(buf.getvalue()))
    dt = path/'virt.dtb'
    vm = ['qemu-system-arm', '-cpu', 'cortex-a15', '-m', '512', '-nographic',
          '-nodefaults', '-serial', 'stdio', '-kernel', next((root/'boot').glob('vmlinuz-*armmp')),
          '-initrd', init, '-append', 'console=ttyAMA0 rdinit=/test panic=-1', '-no-reboot']
    sp.run(vm+['-machine', f'virt,dumpdtb={dt}'], check=True)
    sp.run(['fdtput', '-t', 's', dt, '/', 'model', 'Kobo Libra 2'], check=True)
    log = sp.check_output(vm+['-machine', 'virt', '-dtb', dt], timeout=120)
    print(log.decode(errors='replace'))
    assert b'Page buttons available' in log
    if ram.startswith(b'\xfd7zXZ'):
        assert b'page keys /dev/input/' in log
        assert b'cannot run /bin/ui-' not in log
        assert b'Radio worker refused missing UDC' in log
        assert log.count(b'RAM radio session unavailable') == 1
    assert log.count(b'UI FRAME dark=') >= 3
    assert b'Launcher running' in log and b'busy=0 stopped=1 fault=0' in log
    assert b'portrait 1264x1680' in log and b'touch axes x 0..1700 y 0..1300' in log
    stages = [b'setup: step 1 of 7, welcome', b'setup: skipped', b'home: the page',
              b'settings: the page']
    if launcher or (path/'light.cpio.gz').exists():
        assert b'LM3630A calibrated interface bound=true' in log
        assert b'libra-b: page up' in log and b'libra-b: page down' in log
        for expected in [b'LIGHT request 20 0', b'LIGHT request 20 100',
                         b'LIGHT request 50 100', b'LIGHT request 50 50', b'LIGHT request 50 0', b'LIGHT request 0 0']:
            assert expected in log, expected
        if launcher:
            assert re.findall(rb'LIGHT request (\d+ \d+)', log) == [
                b'20 0', b'20 100', b'50 100', b'50 50', b'50 0', b'0 0']
        assert log.count(b'LIGHT injected EIO') == 1
        assert log.count(b'LM3630A stopped for this boot:') == 1
        assert log.count(b'Launcher running') == 2
        stages.append(b'frontlight: the page')
    else:
        stages.append(b'home: the page')
    for stage in stages + [b'stopped /usr/bin/libra2-launcher2']:
        log = log[log.index(stage) + len(stage):]


if __name__ == '__main__':
    import sys
    import tempfile
    bundle, kernel, module, launcher = map(Path, sys.argv[1:])
    ram = (bundle/'base.cpio.gz').read_bytes() + (bundle/'ui.cpio.gz').read_bytes()
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(tmp), ram, kernel, module, launcher)

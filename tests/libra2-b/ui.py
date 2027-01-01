"""Boot the prepared RAM filesystem with virtual input and a fake panel."""
import gzip
import io
import lzma
from pathlib import Path
import stat
import subprocess as sp

from mkcpio import Writer


def exercise(path, ram, kernel, module):
    root = Path(kernel)
    buf = io.BytesIO()
    w = Writer(buf)
    for name, data in [
        ('mod0', lzma.open(next(root.rglob('evdev.ko.xz'))).read()),
        ('mod1', Path(module).read_bytes()),
        ('test', Path(__file__).with_name('ui-init').read_bytes()),
    ]:
        w.entry(name, stat.S_IFREG | 0o755, data=data)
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
    assert log.count(b'UI FRAME dark=') >= 3
    assert b'Launcher running' in log and b'busy=0 stopped=1 fault=0' in log
    assert b'portrait 1264x1680' in log and b'touch axes x 0..1700 y 0..1300' in log
    stages = [b'setup: step 1 of 7, welcome', b'setup: skipped', b'home: the page',
              b'settings: the page']
    if (path/'light.cpio.gz').exists():
        assert b'LM3630A calibrated interface bound=true' in log
        assert b'libra-b: page up' in log and b'libra-b: page down' in log
        for expected in [b'LIGHT request 20 0', b'LIGHT request 20 100',
                         b'LIGHT request 50 100', b'LIGHT request 50 50', b'LIGHT request 50 0', b'LIGHT request 0 0']:
            assert expected in log, expected
        assert log.count(b'LIGHT injected EIO') == 1
        assert log.count(b'LM3630A stopped for this boot:') == 1
        assert log.count(b'Launcher running') == 2
        stages.append(b'frontlight: the page')
    else:
        stages.append(b'home: the page')
    for stage in stages + [b'stopped /usr/bin/libra2-launcher2']:
        log = log[log.index(stage) + len(stage):]

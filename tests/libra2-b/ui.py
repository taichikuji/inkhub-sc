"""Boot the prepared RAM filesystem with virtual input and a fake panel."""
import gzip
import io
import lzma
from pathlib import Path
import stat
import re
import subprocess as sp

from mkcpio import Writer


def exercise(path, ram, kernel, module, launcher=None, bundle=None):
    root = Path(kernel)
    buf = io.BytesIO()
    w = Writer(buf)
    for name, data in [
        ('mod0', lzma.open(next(root.rglob('evdev.ko.xz'))).read()),
        ('mod1', Path(module).read_bytes()),
        ('test', Path(__file__).with_name('ui-init').read_bytes()),
    ]:
        w.entry(name, stat.S_IFREG | 0o755, data=data)
    if bundle and (bundle/'reader.tar.gz').exists():
        from session import library
        from light import signed_windows
        w.entry('windows', stat.S_IFREG | 0o400, data=signed_windows())
        w.entry('mod2', stat.S_IFREG | 0o400, data=lzma.open(next(root.rglob('dummy.ko.xz'))).read())
        import zipfile
        title = path/'Test.epub'
        with zipfile.ZipFile(title, 'w') as z:
            z.writestr('mimetype', 'application/epub+zip')
            z.writestr('META-INF/container.xml', '<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
            z.writestr('book.opf', """<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
              <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">sample</dc:identifier>
              <dc:title>Test</dc:title><dc:language>en</dc:language></metadata>
              <manifest><item id="page" href="page.xhtml" media-type="application/xhtml+xml"/></manifest>
              <spine><itemref idref="page"/></spine></package>""")
            z.writestr('page.xhtml', '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Test</title></head><body>' +
                       '<p>A new page to read.</p>' * 500 + '</body></html>')
        w.entry('sample.tar', stat.S_IFREG | 0o400, data=library([title], None))
        w.entry('reader.tgz', stat.S_IFREG | 0o400, data=(bundle/'reader.tar.gz').read_bytes())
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
    init.write_bytes(ram + gzip.compress(buf.getvalue(), compresslevel=1))
    dt = path/'virt.dtb'
    vm = ['qemu-system-arm', '-cpu', 'cortex-a15', '-m', '512', '-nographic',
          '-nodefaults', '-serial', 'stdio', '-kernel', next((root/'boot').glob('vmlinuz-*armmp')),
          '-initrd', init, '-append', 'console=ttyAMA0 rdinit=/test panic=-1', '-no-reboot']
    sp.run(vm+['-machine', f'virt,dumpdtb={dt}'], check=True)
    sp.run(['fdtput', '-t', 's', dt, '/', 'model', 'Kobo Libra 2'], check=True)
    log = sp.check_output(vm+['-machine', 'virt', '-dtb', dt], timeout=320)
    print(log.decode(errors='replace'))
    assert b'Page buttons available' in log
    if ram.startswith(b'\xfd7zXZ'):
        assert b'both selectors match NTX. Light blocked.' in log
        assert b'libra2-reader: page 2, turn 1' in log
        assert b'Reader state exported' in log
        assert b'power: sleep after never, power off after never' in log
        assert max(map(int, re.findall(rb'frames=(\d+) busy=0 stopped=1 fault=0', log))) > 32
        assert b'page keys /dev/input/' in log
        assert b'cannot run /bin/ui-' not in log
        assert b'Radio worker refused missing UDC' in log
        assert log.count(b'Launcher paused.') == 2 and log.count(b'Launcher active') == 2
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

"""Pack a disposable signed fixture, inspect resulting RAM image and run its ARM DT gate."""
import gzip
import hashlib
import json
import lzma
from pathlib import Path
import struct
import subprocess as sp
import sys
import tempfile

repo = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(repo/'tools'), str(repo/'mainline/phase2/try-b')]
from mkcpio import walk
from profile_b import SCHEMA, FIELDS
from touch import tree


def stock(src):
    dt = sp.check_output(['dtc', '-I', 'dts', '-O', 'dtb'], input=src.encode())
    return dt.ljust(250*512, b'\0')


bundle = Path(sys.argv[1]).resolve()
fixture = Path(__file__).with_name('stock-fixture.dts').read_text()
integrated = (bundle/'integrated.cpio.xz').exists()
air = (bundle/'air.cpio.gz').exists()
power = (bundle/'power.cpio.gz').exists()
handoff = (bundle/'handoff.cpio.gz').exists()
radio = handoff or power or air or (bundle/'radio.cpio.gz').exists()
if radio:
    fixture += Path(__file__).with_name('power-fixture.dtsi' if power else 'radio-fixture.dtsi').read_text()
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    for f in bundle.iterdir():
        if f.is_file() and f.suffix != '.img':
            (path/f.name).symlink_to(f)
    sp.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', 'owner'], cwd=tmp, check=True)
    values = {k: hashlib.sha256(k.encode()).hexdigest() for k in FIELDS}
    values['stock-dtb'] = hashlib.sha256(stock(fixture)).hexdigest()
    sig = sp.check_output(['ssh-keygen', '-Y', 'sign', '-n', SCHEMA, '-f', 'owner'],
                          input=json.dumps(values, sort_keys=True).encode(), cwd=tmp)
    rec = path/'record'
    rec.write_text(json.dumps([SCHEMA, values, sig.decode()]))
    rec.chmod(0o600)
    mode = 'panel'
    if radio:
        mode = 'handoff' if handoff else 'power' if power else 'air' if air else 'radio'
        for other in ['radio', 'power', 'air', 'handoff', 'dark', 'ui', 'touch', 'light', 'panel', 'system', 'personal', 'try']:
            if other == mode:
                continue
            for script in [['prepare.sh', 'owner.pub', other, 'record'], ['boot-ram.sh', other]]:
                assert sp.run(['sh', *script], cwd=tmp).returncode == 2
        assert sp.run(['sh', 'prepare.sh', 'owner.pub', mode, 'missing'], cwd=tmp,
                      capture_output=True).returncode != 0
    elif len(sys.argv) == 5:
        mode = 'ui'
    cmd = ['sh', 'prepare.sh', './owner.pub', mode, 'record']
    sp.run(cmd, check=True, cwd=tmp)
    image = (path/f'{mode}.img').read_bytes()
    k, ka, r, ra, d, da = struct.unpack_from('<6I', image, 8)
    start = 2048 + (k+2047)//2048*2048
    dt = start + (r+2047)//2048*2048
    assert (ka, ra, da) == (0x82000000, 0x84000000, 0x83000000)
    assert image[2048:2048+k] == (bundle/('zImage' if radio else 'zImage.touch')).read_bytes()
    nodes = tree(image[dt:dt+d])
    assert next(v for n,v in nodes.items() if n.endswith('/backlight@36'))['status'] == b'disabled\0'
    if integrated or (bundle/'ui.cpio.gz').exists():
        ui = tree((bundle/'imx6sll-kobo-libra2-b-ui.dtb').read_bytes())
        assert ui['/gpio-keys']['status'] == b'okay\0'
        assert next(v for n,v in ui.items() if n.endswith('/i2c@21a0000'))['status'] == b'disabled\0'
        assert {k for k in ui if k.startswith('/gpio-keys/')} == {
            '/gpio-keys/key-pageup', '/gpio-keys/key-pagedown'}
        for key, code in [('pageup', 193), ('pagedown', 194)]:
            assert ui['/gpio-keys/key-'+key]['linux,code'] == struct.pack('>I', code)
    for name in ['pmic@62', 'pmic@32', 'regulator-epd-in', 'regulator-light']:
        if (power or mode == 'ui') and name == 'pmic@32':
            assert not any(n.endswith('/'+name) for n in nodes)
            continue
        assert next(v for n, v in nodes.items() if n.endswith('/'+name))['status'] == b'disabled\0'
    ram = image[start:start+r]
    if integrated:
        for forbidden in ('system', 'touch', 'light', 'air', 'panel', 'install'):
            assert sp.run(['sh', 'prepare.sh', './owner.pub', forbidden, 'record'], cwd=tmp).returncode == 2
            assert sp.run(['sh', 'boot-ram.sh', forbidden], cwd=tmp).returncode == 2
        assert mode == 'ui' and len(image) < 0x1800000
        assert ram.startswith((bundle/'integrated.cpio.xz').read_bytes())
        decoder = lzma.LZMADecompressor()
        raw = decoder.decompress(ram) + gzip.decompress(decoder.unused_data)
        for label in ('mmc@2198000', 'serial@2024000'):
            assert next(v for n, v in nodes.items() if n.endswith('/'+label))['status'] == b'disabled\0'
        assert nodes['/radio-test']['compatible'] == b'inkhub,libra2-b-air\0'
    else:
        raw = gzip.decompress(ram)
    files = {n: b for n, _, _, _, _, b in walk(raw, 'panel')}
    if integrated:
        for name in ['bin/radio-ui', 'bin/ui-wifi', 'bin/air-audio', 'bin/air-cycle',
                     'bin/wpa_passphrase', 'libra_air.ko', 'bin/bluetoothctl', 'bin/ui-wlan']:
            assert name in files, name
        assert b'-c /bin/touch-command' in files['init']
        assert 'bin/air-command' not in files
        assert not any(n.startswith('lib/firmware/rtl_bt/') for n in files)
        assert not any(n.endswith('.ko') and b'vermagic=7.1.10 ' not in data for n,data in files.items())
    assert 'etc/export-mode' not in files and b'insmod' not in files['init']
    for name in FIELDS - {'manifest'}:
        assert files['etc/'+name] == values[name].encode()
    assert 'libra_light.ko' not in files
    if power:
        from power import exercise
        exercise(path, files, nodes, sys.argv[2], fixture, stock)
        print('Power RAM image and gates OK:', len(image), 'bytes')
        sys.exit(0)
    if air:
        from air import exercise
        exercise(path, files, nodes, sys.argv[2], fixture, stock)
        print('Air RAM image and gates OK:', len(image), 'bytes')
        sys.exit(0)
    if radio:
        from radio import exercise
        exercise(path, files, nodes, sys.argv[2], fixture, stock)
        print(mode, 'image and ARM guard OK:', len(image), 'bytes')
        sys.exit(0)
    epdc = next(v for n, v in nodes.items() if n.endswith('/epdc@20f4000'))
    assert epdc['compatible'] == b'inkhub,libra2-b-panel-test\0'
    assert epdc['status'] == b'okay\0'
    refs = {v['phandle']: v for v in nodes.values() if 'phandle' in v}
    for key, pin in [('pgood', 13), ('pwrall', 14), ('enable', 8), ('vcom', 3)]:
        prop = epdc[key+'-gpios']
        assert prop[4:] == struct.pack('>II', pin, 0)
        assert refs[prop[:4]]['reg'][:4] == struct.pack('>I', 0x20a0000)
    assert struct.pack('>6I', 0xfc, 0x3c4, 0, 5, 0, 0x17059) in refs[epdc['pinctrl-0'][4:]]['fsl,pins']
    for module in ['libra_panel.ko', 'i2c-imx.ko']:
        assert b'depends=\0' in files[module] and b'vermagic=7.1.10 ' in files[module]
    arm = path/'check-stock'
    arm.write_bytes(files['bin/check-stock'])
    arm.chmod(0o700)
    for a, b in [('', ''), ('0x17059', '0x13059'), ('on_delay2 = <2>', 'on_delay2 = <0>'),
                 ('gpio_pmic_powerup = <&gpio2 8', 'gpio_pmic_powerup = <&gpio2 7')]:
        result = sp.run(['qemu-arm', '-L', sys.argv[2], arm], input=stock(fixture.replace(a, b)))
        assert result.returncode == (1 if a else 0)
    assert ('inkhub,ram-ui' in epdc) == (mode != 'panel')
    if mode == 'ui':
        from ui import exercise
        bus = next(n for n in nodes if n.endswith('/i2c@21a8000'))
        assert nodes[bus]['status'] == b'okay\0'
        assert not any(n.startswith(bus+'/') for n in nodes)
        assert b'inkhub-light' not in files['bin/ui-start']
        command = files['bin/touch-command']
        assert command.index(b'radio-check power') < command.index(b'insmod /i2c-imx.ko')
        assert command.index(b'ricoh-read clock') < command.index(b'insmod /libra_panel.ko')
        assert 'bin/ricoh-read' in files and 'bin/radio-check' in files
        if integrated:
            import tarfile
            assert 'usr/bin/libra2-launcher2' not in files
            with tarfile.open(bundle/'reader.tar.gz') as payload:
                assert payload.getmember('usr/bin/libra2-launcher2').mode & 0o111
                launcher = payload.extractfile('usr/bin/libra2-launcher2').read()
        else:
            launcher = files['usr/bin/libra2-launcher2']
        assert hashlib.sha256(launcher).hexdigest() == (
            '88798623a5542d9618bf5010236a3d2b70c54e799e0d285905bd10ba6fbad612')
        exercise(path, image[start:start+r], *sys.argv[3:], bundle=bundle)
    print(mode, 'image and ARM guard OK:', len(image), 'bytes')

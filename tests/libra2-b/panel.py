"""Pack a disposable signed fixture, inspect resulting RAM image and run its ARM DT gate."""
import gzip
import hashlib
import json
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
    if (bundle/'dark.cpio.gz').exists():
        mode = 'dark'
        for other in ['ui', 'touch', 'light', 'panel', 'system', 'personal', 'try']:
            for script in [['prepare.sh', 'owner.pub', other, 'record'], ['boot-ram.sh', other]]:
                assert sp.run(['sh', *script], cwd=tmp).returncode == 2
        assert sp.run(['sh', 'prepare.sh', 'owner.pub', 'dark', 'missing'], cwd=tmp,
                      capture_output=True).returncode != 0
    elif len(sys.argv) == 5:
        mode = 'light' if (bundle/'light.cpio.gz').exists() else 'ui'
    cmd = ['sh', 'prepare.sh', './owner.pub', mode, 'record']
    sp.run(cmd, check=True, cwd=tmp)
    image = (path/f'{mode}.img').read_bytes()
    k, ka, r, ra, d, da = struct.unpack_from('<6I', image, 8)
    start = 2048 + (k+2047)//2048*2048
    dt = start + (r+2047)//2048*2048
    assert (ka, ra, da) == (0x82000000, 0x84000000, 0x83000000)
    assert image[2048:2048+k] == (bundle/'zImage.touch').read_bytes()
    nodes = tree(image[dt:dt+d])
    epdc = next(v for n, v in nodes.items() if n.endswith('/epdc@20f4000'))
    assert epdc['compatible'] == b'inkhub,libra2-b-panel-test\0'
    assert epdc['status'] == (b'disabled\0' if mode == 'dark' else b'okay\0')
    if mode in ('light', 'dark'):
        lm = next(v for n, v in nodes.items() if n.endswith('/backlight@36'))
        assert lm['compatible'] == f'inkhub,libra2-b-{mode}\0'.encode() and lm['status'] == b'okay\0'
        assert lm['power-gpios'][4:] == struct.pack('>II', 13, 0)
        assert lm['enable-gpios'][4:] == struct.pack('>II', 10, 0)
        assert nodes['/gpio-keys']['status'] == (b'disabled\0' if mode == 'dark' else b'okay\0')
        if mode == 'dark':
            assert next(v for n,v in nodes.items() if n.endswith('/i2c@21a4000'))['status'] == b'disabled\0'
        assert {k for k in nodes if k.startswith('/gpio-keys/')} == {
            '/gpio-keys/key-pageup', '/gpio-keys/key-pagedown'}
        for key, code in [('pageup', 193), ('pagedown', 194)]:
            assert nodes['/gpio-keys/key-'+key]['linux,code'] == struct.pack('>I', code)
    else:
        assert next(v for n, v in nodes.items() if n.endswith('/backlight@36'))['status'] == b'disabled\0'
    for name in ['pmic@62', 'pmic@32', 'regulator-epd-in', 'regulator-light']:
        assert next(v for n, v in nodes.items() if n.endswith('/'+name))['status'] == b'disabled\0'
    refs = {v['phandle']: v for v in nodes.values() if 'phandle' in v}
    for key, pin in [('pgood', 13), ('pwrall', 14), ('enable', 8), ('vcom', 3)]:
        prop = epdc[key+'-gpios']
        assert prop[4:] == struct.pack('>II', pin, 0)
        assert refs[prop[:4]]['reg'][:4] == struct.pack('>I', 0x20a0000)
    assert struct.pack('>6I', 0xfc, 0x3c4, 0, 5, 0, 0x17059) in refs[epdc['pinctrl-0'][4:]]['fsl,pins']
    files = {n: b for n, _, _, _, _, b in walk(gzip.decompress(image[start:start+r]), 'panel')}
    assert 'etc/export-mode' not in files and b'insmod' not in files['init']
    for name in FIELDS - {'manifest'}:
        assert files['etc/'+name] == values[name].encode()
    if mode == 'dark':
        for name in ['libra_panel.ko', 'bin/ui-start', 'bin/touch-events', 'usr/bin/libra2-launcher2']:
            assert name not in files
        assert b'dark-once' in files['bin/touch-command']
        assert b'inkhub,libra2-b-dark' in files['libra_light.ko']
    for module in ['libra_light.ko' if mode == 'dark' else 'libra_panel.ko', 'i2c-imx.ko']:
        assert b'depends=\0' in files[module] and b'vermagic=7.1.10 ' in files[module]
    arm = path/'check-stock'
    arm.write_bytes(files['bin/check-stock'])
    arm.chmod(0o700)
    for a, b in [('', ''), ('0x17059', '0x13059'), ('on_delay2 = <2>', 'on_delay2 = <0>'),
                 ('gpio_pmic_powerup = <&gpio2 8', 'gpio_pmic_powerup = <&gpio2 7')]:
        result = sp.run(['qemu-arm', '-L', sys.argv[2], arm], input=stock(fixture.replace(a, b)))
        assert result.returncode == (1 if a else 0)
    assert ('inkhub,ram-ui' in epdc) == (mode != 'panel')
    if mode in ('light', 'dark'):
        assert b'depends=\0' in files['libra_light.ko']
        for a, b in [('', ''), ('gpio2 10 0', 'gpio2 11 0'), ('gpio5 13 0', 'gpio5 13 1')]:
            result = sp.run(['qemu-arm', '-L', sys.argv[2], arm, 'light'],
                            input=stock(fixture.replace(a, b)))
            assert result.returncode == (1 if a else 0)
        from light import check
        check(path, files['bin/light-table'])
    if mode in ('ui', 'light'):
        from ui import exercise
        assert 'bin/ui-start' in files
        if mode == 'ui':
            assert hashlib.sha256(files['usr/bin/libra2-launcher2']).hexdigest() == (
                '88798623a5542d9618bf5010236a3d2b70c54e799e0d285905bd10ba6fbad612')
        exercise(path, image[start:start+r], *sys.argv[3:])
    print(mode, 'image and ARM guard OK:', len(image), 'bytes')

"""Offline checks for the touch-only kernel and its gated ARM payload."""
import gzip
import struct
import subprocess as sp
import sys
import tempfile
from pathlib import Path

repo = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(repo/'tools'), str(repo/'mainline/phase2/try-b')]
from inspect_stock import tree, wiring, compatible, vcom_readback
from mkcpio import walk


def fixture():
    src = Path(__file__).with_name('stock-fixture.dts')
    return sp.check_output(['dtc', '-I', 'dts', '-O', 'dtb', src])


def verify_image(bundle, archive, copy):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp)
        for f in bundle.iterdir():
            if f.is_file() and f.suffix != '.img':
                (path/f.name).symlink_to(f.resolve())
        sp.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', 'id'], cwd=tmp, check=True)
        for mode in ('system', 'touch'):
            args = ['sh', 'prepare.sh', 'id.pub', mode]
            if mode == 'touch':
                args += [archive, copy]
            sp.run(args, cwd=tmp, check=True)
            data = (path/(mode+'.img')).read_bytes()
            k, ka, r, ra, d, da = struct.unpack_from('<6I', data, 8)
            assert (ka, ra, da) == (0x82000000, 0x84000000, 0x83000000)
            start = 2048 + (k+2047)//2048*2048
            dt = start + (r+2047)//2048*2048
            ram = gzip.decompress(data[start:start+r])
            files = {n: b for n, _, _, _, _, b in walk(ram, mode)}
            if mode == 'touch':
                assert b'-c /bin/touch-command' in files['init']
                assert 'etc/export-mode' not in files
                assert len(files['etc/unit']) == len(files['etc/stock-dtb']) == 64
                assert b'depends=\0' in files['i2c-imx.ko']
                assert files['bin/touch-events'].startswith(b'\x7fELF')
                assert data[2048:2048+k] == (bundle/'zImage.touch').read_bytes()
                assert data[dt:dt+d] == (bundle/'imx6sll-kobo-libra2-b-touch.dtb').read_bytes()
            else:
                assert files['etc/export-mode'] == b'system\n'
                assert 'i2c-imx.ko' not in files
                assert data[2048:2048+k] == (bundle/'zImage').read_bytes()
                assert data[dt:dt+d] == (bundle/'imx6sll-kobo-libra2-b.dtb').read_bytes()
            print(mode, len(data), 'bytes OK')


if __name__ == '__main__':
    bundle = Path(sys.argv[1])
    cfg = (bundle/'kernel.config').read_text()
    assert cfg.replace('CONFIG_I2C_IMX=y', 'CONFIG_I2C_IMX=m') == (bundle/'touch.config').read_text()
    nodes = tree((bundle/'imx6sll-kobo-libra2-b-touch.dtb').read_bytes())
    original = tree((bundle/'imx6sll-kobo-libra2-b.dtb').read_bytes())
    bus = '/soc/bus@2100000/i2c@21a4000'
    panel = bus+'/pmic@62'
    assert nodes[panel]['status'] == b'disabled\0'
    for path in (bus, bus+'/touchscreen@10'):
        assert nodes[path]['status'] == b'okay\0'
        nodes[path]['status'] = b'disabled\0'
    assert nodes == original
    for selector in range(512):
        for ext in range(32):
            vendor, pinned = vcom_readback(selector, ext)
            assert vendor == selector
            assert (vendor == pinned) == ((selector >> 8) == (ext & 1))
    stock = tree(fixture())
    wiring(stock)
    for props in stock.values():
        if compatible(props, b'elan,ekth3500'):
            props['gpio_elan_rst'] = props['gpio_intr']
    try:
        wiring(stock)
    except ValueError as e:
        assert 'gpio_elan_rst' in str(e)
    else:
        raise AssertionError('wrong reset GPIO accepted')
    print('touch tree OK')

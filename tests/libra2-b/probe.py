import os
import subprocess as sp
import tempfile
from pathlib import Path

probe = Path(__file__).resolve().parents[2]/'tools/kobo-probe.sh'
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)

    def put(name, data):
        file = root/name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(data)

    def run(name, *args, ok=True):
        folder = root/name
        result = sp.run(['sh', probe, args[0], folder, *args[1:]],
                        env=dict(os.environ, PROBE_ROOT=tmp))
        assert (result.returncode == 0) == ok
        if ok:
            text = (folder/'report.tsv').read_text()
            assert 'inkhub.kobo/1' in text and 'SECRET' not in text
            return text

    assert 'ntx\tunavailable' in run('empty', '--libra2')
    put('proc/device-tree/model', b'Freescale i.MX6SLL NTX Board\0')
    put('proc/device-tree/compatible', b'fsl,imx6sll-lpddr3-arm2\0fsl,imx6sll\0')
    put('proc/device-tree/serial-number', b'SECRET')
    put('sys/firmware/fdt', b'\xd0\x0d\xfe\xed\0serial-number\0SECRET')
    put('sys/class/net/wlan0/address', b'SECRET')
    put('sys/class/power_supply/hid-SECRET-battery/type', b'Battery')
    put('proc/device-tree/chosen/bootargs', b'SECRET')
    put('proc/device-tree/i2c@021a8000/pmic@32/reg', bytes([0,0,0,50]))
    put('sys/class/backlight/lm3630a_leda/actual_brightness', b'168')
    put('sys/class/backlight/lm3630a_ledb/actual_brightness', b'169')
    disk = 'sys/devices/2194000.usdhc/mmcblk0'
    for i, start in enumerate([49152, 573441, 1359874], 1):
        put(f'{disk}/mmcblk0p{i}/start', str(start).encode())
    (root/'sys/block').mkdir()
    (root/'sys/block/mmcblk0').symlink_to(root/disk)
    hw = bytearray(512)
    hw[:16] = b'HW CONFIG v3.0\0E'
    hw[16], hw[43], hw[58], hw[60] = 101, 10, 1, 1
    put('dev/mmcblk0', bytes(524288)+hw)
    assert '101 10 0 1 1' in run('board', '--libra2')
    props = (root/'board/bindings.tsv').read_text()
    assert 'pmic@32/reg\t00000032' in props and b'SECRET'.hex() not in props
    assert 'ntx.pcb' not in run('probe', '--collect')
    assert '168' in run('sample', '--sample', 'centre')
    run('restricted', '--private-tree', ok=False)
    assert not (root/'restricted/private.dtb').exists()
    put('proc/device-tree/compatible', b'unknown')
    assert 'ntx\tunavailable' in run('other', '--libra2')
print('probe OK')

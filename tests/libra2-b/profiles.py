"""Host gate fixtures and optional post-build checks."""
import subprocess as sp
import sys
import tempfile
from pathlib import Path

repo = Path(__file__).resolve().parents[2]
phase = repo / 'mainline/phase2'
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    config = (phase / 'wifi-test.conf').read_text()
    original = path / 'original'
    original.write_text(config)
    b = path / 'b'
    b.write_text(config.replace('EXPECT_BPMIC=6', 'EXPECT_BPMIC=1') +
                 '\nWIFI_TEST_PROFILE=libra2-b\n')
    hw = bytearray(1024)
    hw[:16] = b'HW CONFIG v3.0\0E'
    hw[16], hw[43], hw[58], hw[60] = 101, 10, 1, 1

    def gate(record, profile, expected):
        (path / 'hw').write_bytes(record)
        r = sp.run(['sh', phase / 'wifi-test/hwcfg-gate', '--conf', profile,
                    '--file', path / 'hw'], capture_output=True)
        assert (r.returncode == 0) == expected, r

    gate(hw, b, True)
    gate(hw, original, False)
    gate(hw[:64], b, False)
    for off in (0, 9, 10, 15, 16, 43, 57, 58, 60):
        bad = hw.copy()
        bad[off] = 0 if off == 15 else bad[off] ^ 1
        gate(bad, b, False)
    hw[60] = 6
    gate(hw, original, True)
    gate(hw, b, False)

    for args, passed in [('console=ttymxc0', True), ('root=/dev/mmcblk0p1', False)]:
        (path / 'cmd').write_text(args)
        (path / 'mounts').write_text('rootfs / rootfs rw 0 0\n')
        check = sp.run(['sh', phase / 'backup/ram-boot-gate', '--cmdline', path / 'cmd',
                        '--mounts', path / 'mounts'], capture_output=True)
        assert (check.returncode == 0) == passed

if len(sys.argv) > 1:
    tree = Path(sys.argv[1])
    cfg = (tree / '.config').read_text().splitlines()
    for key in ('SOC_IMX6SLL MMC_BLOCK MMC_SDHCI_ESDHC_IMX USB_CHIPIDEA_IMX '
                'USB_CHIPIDEA_UDC USB_CONFIGFS_ECM USB_F_ECM CONFIGFS_FS '
                'MFD_RN5T618 RN5T618_ADC RN5T618_POWER REGULATOR_RN5T618 RTC_DRV_RC5T619 '
                'BACKLIGHT_LM3630A MFD_SY7636A REGULATOR_SY7636A RD_GZIP TMPFS '
                'DEVTMPFS PROC_FS SYSFS INET').split():
        assert f'CONFIG_{key}=y' in cfg, key
    for key in ('CPU_FREQ', 'SUSPEND', 'USB_CONFIGFS_MASS_STORAGE', 'USB_F_MASS_STORAGE'):
        assert not any(line.startswith(f'CONFIG_{key}=') for line in cfg), key
    prefix = str(tree / 'arch/arm/boot/dts/nxp/imx/imx6sll-kobo-libra2')
    def decode(suffix):
        return sp.check_output(['dtc', '-q', '-I', 'dtb', '-O', 'dts', prefix+suffix+'.dtb'])
    old, new = decode(''), decode('-b')
    for chip in (b'rohm,bd71828', b'awinic,aw99703', b'fitipower,jd9930'):
        assert chip in old and chip not in new
    assert b'kobo,libra2-b' in new and b'dr_mode = "peripheral"' in new
    for chip in ('ricoh,rc5t619', 'ti,lm3630a', 'silergy,sy7636a', 'hid-over-i2c'):
        node = new.split(f'compatible = "{chip}";'.encode(), 1)
        assert len(node) == 2 and b'status = "disabled";' in node[1].split(b'};', 1)[0], chip
    assert b'mmc0 = "/soc/bus@2100000/mmc@2194000"' in new
print('profiles OK')

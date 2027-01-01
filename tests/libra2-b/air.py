"""Audit the assembled RAM trial, including real ARM tools on synthetic data."""
import hashlib
import os
from pathlib import Path
import re
import struct
import subprocess as sp
import tempfile


def sha(data):
    return hashlib.sha256(data).hexdigest()


def exercise(path, files, nodes, root, fixture, stock):
    assert b'-c /bin/air-command' in files['init']
    for label in ('mmc@2198000', 'serial@2024000', 'i2c@21a0000', 'i2c@21a4000', 'i2c@21a8000'):
        props = next(v for n, v in nodes.items() if n.endswith('/'+label))
        assert props['status'] == b'disabled\0'
        if label.startswith('mmc'):
            assert all(k in props for k in ('no-mmc', 'no-sd', 'no-1-8-v', 'non-removable'))
            assert 'cap-power-off-card' not in props and 'vmmc-supply' not in props
    pins = nodes['/radio-test']
    refs = {v['phandle']: v for v in nodes.values() if 'phandle' in v}
    for key, bank, number in [('power', 4, 29), ('wlan', 5, 0), ('wlan-int', 4, 31),
                              ('bt', 5, 11), ('bt-int', 5, 8)]:
        prop = pins[key+'-gpios']
        assert prop[4:] == struct.pack('>II', number, 0)
        assert refs[prop[:4]]['reg'][:4] == struct.pack('>I', 0x209c000 + 0x4000*(bank-1))
    bt = next(v for n, v in nodes.items() if n.endswith('/serial@2024000/bluetooth'))
    assert bt['enable-gpios'] == pins['bt-gpios']
    assert bt['compatible'] == b'realtek,rtl8723ds-bt\0'
    order = 'rtw88_core rtw88_sdio rtw88_8723x rtw88_8723d crc-ccitt btrtl hci_uart libra_air rtw88_8723ds'.split()
    assert {k for k in files if k.endswith('.ko')} == {k+'.ko' for k in order}
    previous = set()
    for module in order:
        data = files[module+'.ko']
        assert b'vermagic=7.1.10 ' in data
        deps = re.search(rb'\0depends=([^\0]*)', data)[1].decode()
        assert all(d.replace('-', '_') in previous for d in deps.split(',') if d), (module, deps)
        previous.add(module.replace('-', '_'))
    assert not any(k.startswith('lib/firmware/rtl_bt/') for k in files)
    assert len(files['etc/bt.allow'].splitlines()) == 3
    for line in files['etc/wifi.sha256'].decode().splitlines():
        digest, name = line.split()
        assert digest == sha(files[name[1:]])
    # Run shipped utilities against only the libraries present in the image.
    for name, data in files.items():
        if data and (name.startswith('lib/') or name.startswith('bin/')):
            f = path/name
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(data)
            f.chmod(0o700)
    def arm(name, *args, **kw):
        return sp.run(['qemu-arm', '-L', path, path/'bin'/name, *args],
                      check=True, capture_output=True, **kw).stdout
    assert 'bin/iw' not in files
    assert b'wpa_supplicant' in arm('wpa_supplicant', '-v')
    assert b'wpa_cli' in arm('wpa_cli', '-v')
    for tool in ('bluealsa', 'bluealsa-cli', 'bluetoothd', 'dbus-daemon'):
        assert arm(tool, '--version')
    pulse = files['etc/pulse.raw']
    assert len(pulse) == 44100*4*2
    assert max(abs(x) for x, in struct.iter_unpack('<h', pulse)) == 1024
    hw = bytearray(1024)
    hw[:16] = b'HW CONFIG v3.8\0-'
    hw[16], hw[20], hw[21], hw[43], hw[58], hw[60] = 101, 14, 8, 10, 1, 1
    slot = stock(fixture)
    result = arm('radio-check', input=hw+slot)
    assert result.count(b' match\n') == 7 and b'Boot flags unavailable' in result
    hw[15], hw[24], hw[79], hw[52], hw[61] = 64, 3, 1, 5, 2
    assert b'touch=3 alternate_reset=1 ISD_light=1 active_high=1 FL_PWM=2' in arm(
        'radio-check', input=hw+slot)
    hw[52] = 4
    assert b'touch=3 alternate_reset=1 ISD_light=0 active_high=1 FL_PWM=2' in arm(
        'radio-check', input=hw+slot)
    # No real card, backup or proprietary Bluetooth bytes.
    lib = path/'synthetic/lib/firmware/rtlbt'
    lib.mkdir(parents=True)
    for name, size in [('fw', 58808), ('config', 33)]:
        (lib/('rtl8723d_'+name)).write_bytes(bytes(size))
    image = path/'disposable.img'
    sp.run(['mke2fs', '-q', '-t', 'ext4', '-d', path/'synthetic', '-F', image, '8M'], check=True)
    before = sha(image.read_bytes())
    for f in lib.iterdir():
        assert arm('debugfs', '-R', 'cat /lib/firmware/rtlbt/'+f.name, image) == f.read_bytes()
    assert sha(image.read_bytes()) == before
    for name in ('air-command', 'air-cycle', 'air-wifi', 'lease', 'air-audio'):
        arm('busybox', 'sh', '-n', path/'bin'/name)
    check_command(path, files)
    mock_cycle(files)
    from wifi import exercise as wifi
    wifi(files)
    from audio import exercise as audio
    audio(files)


def check_command(path, files):
    cycle = path/'dummy'
    cycle.write_text('#!/bin/sh\necho simulated >>calls\necho stopped\nexit 1\n')
    cycle.chmod(0o700)
    script = files['bin/air-command'].decode().replace('/tmp/air', str(path/'once')).replace(
        '/bin/air-cycle', str(cycle))
    def run(cmd):
        return sp.run(['sh', '-c', script], cwd=path, capture_output=True,
                      env=dict(os.environ, SSH_ORIGINAL_COMMAND=cmd))
    for refused in ('radios more', 'radio-check', 'ui', 'light', 'light-dark-once', 'head', 'p1'):
        assert run(refused).returncode
    result = run('radios')
    assert result.returncode == 1 and b'Cycle result 1' in result.stdout
    assert run('radios').returncode
    assert run('radio-result').stdout == result.stdout
    assert (path/'calls').read_text() == 'simulated\n'


def mock_cycle(files):
    # Execute the shipped shell logic with simulated system paths and buses.
    for fault in ('ok', 'wrong-board', 'bad-wifi', 'unknown-bt', 'wrong-sdio',
                  'link-failed', 'bad-hci', 'stuck', 'audio', 'wrong-rom', 'unchanged', 'no-pair'):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            for name in ('tmp/air', 'etc', 'lib/firmware/rtl_bt', 'sys/class/bluetooth/hci0',
                         'sys/class/net/wlan0', 'sys/class/udc/ci_hdrc.0', 'bin',
                         'sys/bus/platform/devices/radio-test', 'sys/bus/sdio/devices/mmc1:0001:1'):
                (p/name).mkdir(parents=True)
            sd = p/'sys/bus/sdio/devices/mmc1:0001:1'
            (sd/'vendor').write_text('0x024c')
            (sd/'device').write_text('0x1234' if fault == 'wrong-sdio' else '0xd723')
            (p/'sys/class/udc/ci_hdrc.0/state').write_text('configured')
            (p/'etc/bt.allow').write_text(''.join(f'{sha(b"test")} 4 rtl8723d_{name}\n'
                                                for name in ('fw', 'config')))
            if fault == 'unknown-bt':
                (p/'etc/bt.allow').write_bytes(files['etc/bt.allow'])
            def mock(name, code):
                target = p/'bin'/name
                target.write_text('#!/bin/sh\n'+code+'\n')
                target.chmod(0o700)
            mock('radio-command', 'echo Boot flags unavailable; echo HWCONFIG bWifi=14 bBT='+('7' if fault == 'wrong-board' else '8'))
            mock('ip', 'echo "$*" >>ip-log')
            mock('debugfs', 'printf test')
            mock('sha256sum', 'if [ "$1" = -c ]; then exit '+('1' if fault == 'bad-wifi' else '0')+
                 '; fi; exec /usr/bin/sha256sum "$@"')
            rom = '000b' if fault == 'wrong-rom' else '000d'
            fw = '000d8723' if fault == 'unchanged' else '00010001'
            mock('dmesg', f'''echo "hci0: RTL: examining hci_ver=08 hci_rev={rom} lmp_ver=08 lmp_subver=8723
hci0: RTL: rom_version status=0 version=2
hci0: RTL: loading rtl_bt/rtl8723ds_fw.bin
hci0: RTL: fw version 0x{fw}"''')
            mock('air-audio', 'read target; echo playback >>trace; exit '+('1' if fault == 'no-pair' else '0'))
            mock('bt-info', 'echo bt-query >>trace; exit '+('1' if fault == 'bad-hci' else '0'))
            mock('air-wifi', 'echo link >>trace; exit '+('1' if fault == 'link-failed' else '0'))
            mock('readlink', '''case "$2" in
                */driver/module) echo $PWD/sys/module/rtw88_8723ds ;;
                */hci0) echo /path/2024000.serial/serial0/hci0 ;;
                *) echo /path/2198000.mmc/mmc_host/mmc1/mmc1:0001/mmc1:0001:1 ;;
            esac''')
            mock('busybox', '''if [ "$1" = insmod ]; then
                echo "$2" >>trace
                if [ "$2" = /libra_air.ko ]; then echo ready >"$state"; fi
                exit 0
            fi
            exec "$@"''')
            mock('cat', '''if [ "$1" = "$state" ]; then
                if grep -q stop "$state"; then
                    echo "stopped=1 power=$stuck wlan=0 bt=0 fault=0"
                elif grep -q wifi "$state"; then echo "stopped=0 power=1 wlan=1 bt=0 fault=0"
                else echo "stopped=0 power=0 wlan=0 bt=0 fault=0"; fi
            else exec /bin/cat "$@"; fi''')
            script = files['bin/air-cycle'].decode()
            for prefix in ('/sys/', '/lib/firmware', '/etc/', '/tmp/air/', '/bin/radio-command', '/bin/air-wifi', '/bin/air-audio', '/dev/mmcblk0p1'):
                script = script.replace(prefix, tmp+prefix)
            state = p/'sys/bus/platform/devices/radio-test/cycle'
            mode = 'audio' if fault in ('audio', 'wrong-rom', 'unchanged', 'no-pair') else 'link'
            result = sp.run(['bash', '-c', script], cwd=p, capture_output=True,
                            env=dict(os.environ, PATH=tmp+'/bin:/usr/bin:/bin',
                                     state=str(state), SSH_ORIGINAL_COMMAND=mode, stuck=str(int(fault == 'stuck'))),
                            input=b'02:00:00:00:00:01\n')
            assert (result.returncode == 0) == (fault in ('ok', 'audio')), (fault, result.stdout, result.stderr)
            assert b'PRIVATE' not in result.stdout+result.stderr
            if fault in ('wrong-board', 'bad-wifi'):
                assert not (p/'trace').exists()
            else:
                assert state.read_text() == 'stop\n', (fault, result.stdout, result.stderr)
                trace = (p/'trace').read_text()
                if fault == 'unknown-bt':
                    assert 'hci_uart' not in trace and 'bt-query' not in trace
                if fault == 'wrong-sdio':
                    assert 'rtw88_8723ds.ko' not in trace
                if fault in ('ok', 'link-failed'):
                    assert 'bt-query' in trace

                if mode == 'audio':
                    assert 'link' not in trace and ' up' not in (p/'ip-log').read_text()
                    assert b'02:00:' not in result.stdout+result.stderr
                    assert ('playback' in trace) == (fault in ('audio', 'no-pair'))
                    if fault in ('wrong-rom', 'unchanged'):
                        assert 'bt-query' not in trace

"""Exercise the packaged launcher helpers under BusyBox ash without hardware."""
import lzma
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools'))
from mkcpio import walk

files = {name: data for name, *_, data in walk(lzma.decompress(
    (Path(sys.argv[1]) / 'integrated.cpio.xz').read_bytes()), 'integrated')}
ash = shutil.which('busybox')
peer = '02:00:00:00:00:01'


def exercise(tmp):
    p = Path(tmp)
    (p / 'air').mkdir()
    (p / 'queue').mkdir()
    os.mkfifo(p / 'queue/in')
    (p / 'udc').write_text('configured')
    (p/'pid').write_text(str(os.getpid()))
    (p/'panel').write_text('frames=100 busy=0 stopped=0 fault=0')
    env = dict(os.environ, PATH=tmp + ':' + os.environ['PATH'])

    def script(name, text):
        f = p / name
        f.write_text('#!' + ash + ' ash\n' + text)
        f.chmod(0o700)

    def source(name):
        s = files['bin/' + name].decode()
        for before, after in [('/bin/radio-ui', '/worker'), ('/radio-ui', '/queue'),
                              ('/tmp/ui.pid', '/pid'), ('/sys/class/misc/fb0/state','/panel'),
                              ('/bin/ricoh-read', '/energy'), ('/bin/air-cycle', '/cycle'),
                              ('/tmp/air', '/air'), ('/sys/class/udc/ci_hdrc.0/state', '/udc'),
                              ('/sys/bus/platform/devices/radio-test/cycle', '/state')]:
            s = s.replace(before, tmp + after)
        return s.replace('busybox chown 0:1000', ':').replace('usleep 100000', 'sleep 0.02')

    script('worker', source('radio-ui'))
    script('energy', 'test "$1" = energy')
    for kind in ('wifi', 'bt'):
        script('ui-' + kind, source('ui-wifi'))
    script('cycle', 'exec ' + tmp + '/"$SSH_ORIGINAL_COMMAND"-cycle "$@"')
    # No real adapter, DHCP socket or credentials.
    script('wpa_passphrase', 'cat >/dev/null; echo psk=' + 'a' * 64)
    script('wpa_supplicant', 'exec sleep 15')
    script('wpa_cli', '''case "$5" in
        ping) echo PONG ;;
        scan) echo OK ;;
        scan_results) printf 'x\\t2412\\t-43\\t[WPA2-PSK-CCMP][ESS]\\tTest AP\\n' ;;
        reconfigure) echo OK ;;
        status) echo wpa_state=COMPLETED ;;
        *) exit 1 ;;
    esac''')
    wlan = source('ui-wlan')
    script('dhcp', 'echo "10.1.1.2/24 10.1.1.1" >' + tmp + '/air/bound; exec sleep 15')
    script('ui-wifi-cycle', 'set -eu\nwait_for() { :; }\ntrap \'kill "$supplicant" "$dhcp"\' EXIT\n' +
           wlan.replace('busybox udhcpc', 'dhcp'))
    script('bluetoothctl', f'''case "$1" in
        show) echo '  Powered: yes' ;;
        devices) echo 'Device {peer} Test Sink' ;;
        info) echo 'Bonded: yes'; echo 0000110b-0000-1000-8000-00805f9b34fb ;;
        trust|pairable|--agent|--timeout) : ;;
        *) exit 1 ;;
    esac''')
    script('bluealsa-cli', '''printf 'Selected codec: SBC\\nFormat: S16_LE\\nChannels: 2\\nSampling: 44100 Hz\\nRunning: true\\n' ''')
    audio = source('air-audio')
    script('ui-bt-cycle', 'set -eu\n. ' + tmp + '/worker\nid=$1\n' +
           audio[audio.index('stage=discovery'):].replace('/etc/pulse.raw', '/dev/null'))

    def run(*args, data=None, ok=True):
        r = sp.run([p / ('ui-' + kind), *args], env=env, input=data, text=True,
                   capture_output=True, timeout=9)
        assert (r.returncode == 0) == ok, (args, r)
        return r.stdout

    kind = 'wifi'
    assert 'switch\toff' in run('status')
    with sp.Popen([p / 'worker'], env=env, stdout=sp.PIPE, text=True) as worker:
        try:
            (p/'udc').write_text('not attached')
            run('on', ok=False)
            assert worker.poll() is None
            (p/'udc').write_text('configured')
            (p/'air/exclusive').mkdir()
            run('on', ok=False)
            (p/'air/exclusive').rmdir()
            run('on')
            assert 'Test AP\t-43\twpa2\tnew' in run('scan')
            run('join', 'Test AP', data='synthetic only')
            assert 'ip\t10.1.1.2' in run('status') and 'COMPLETED' in run('status') and not (p / 'air/wpa').exists()
            run('disconnect')
            assert 'switch\toff' in run('status')
            kind = 'bt'
            run('power', 'on')
            if os.environ.get('LONG_SESSION'):
                (p/'state').write_text('')
                time.sleep(65)
                assert (p/'state').read_text() == 'renew\n'
            assert 'powered\tyes' in run('status')
            assert peer + '\tTest Sink\t-' in run('scan', '8')
            for verb in ['pair', 'trust', 'connect']:
                assert verb + ' ok' in run(verb, peer)
            assert 'connected' in run('paired')
            run('power', 'off')
            assert (p/'state').read_text() == 'renew\n'
            run('power', 'on')
            # Loss while active must end the cycle without killing the queue.
            (p/'udc').write_text('not attached')
            for _ in range(60):
                if not (p/'air/exclusive').exists():
                    break
                time.sleep(0.1)
            assert not (p/'air/exclusive').exists() and worker.poll() is None
            (p/'udc').write_text('configured')
            run('power', 'on')
            run('power', 'off')
            (p/'air/stop').touch()
            report = worker.communicate(timeout=4)[0]
            assert report.count('Radio result 0') == 4 and peer not in report and 'synthetic' not in report
            assert 'switch\toff' in run('status')
            run('scan', ok=False)
        finally:
            if worker.poll() is None:
                worker.kill()


with tempfile.TemporaryDirectory() as tmp:
    exercise(tmp)
print('WiFi to Bluetooth and Bluetooth restart passed')

# Exercise the packaged DHCP hook with fake ip and resolver destinations.
with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp)
    hook = files['bin/ui-lease'].decode().replace('/tmp/air', tmp).replace('/etc/resolv.conf', tmp+'/dns')
    hook = 'ip() { echo "$*" >>' + tmp + '/calls; }\n' + hook

    def event(action, ok=True, **fields):
        env = dict(interface='wlan0', ip='192.168.1.5', router='192.168.1.1',
                   mask='24', dns='192.168.1.1 192.168.1.2', lease='3600', PATH=os.environ['PATH'])
        env.update(fields)
        result = sp.run([ash, 'ash', '-c', hook, 'lease', action], env=env)
        assert (result.returncode == 0) == ok, (action, fields)

    for invalid in [dict(interface='usb0'), dict(ip='192.168.2.3', router='192.168.2.1'),
                    dict(mask='16'), dict(mask='0'), dict(ip='192.168.1.256'),
                    dict(ip='192.168.1.0'), dict(dns='1.1.1.1\nextra'), dict(lease='0'),
                    dict(router='192.168.3.1'), dict(ip='8.8.8.8', router='8.8.8.1')]:
        event('bound', False, **invalid)
    assert not (p/'calls').exists()
    event('bound')
    event('renew')
    assert (p/'dns').read_text() == 'nameserver 192.168.1.1\n'
    assert (p/'calls').read_text().count('route add default via 192.168.1.1 dev wlan0') == 1
    event('deconfig')
    assert not (p/'bound').exists() and not (p/'dns').read_text() and 'usb0' not in (p/'calls').read_text()
    print('Private DHCP, renewal, USB isolation and deconfiguration passed')

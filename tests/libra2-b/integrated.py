"""Exercise the packaged launcher helpers under BusyBox ash without hardware."""
import lzma
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools'))
from mkcpio import walk

files = {name: data for name, *_, data in walk(lzma.decompress(
    (Path(sys.argv[1]) / 'integrated.cpio.xz').read_bytes()), 'integrated')}
ash = shutil.which('busybox')
peer = '02:00:00:00:00:01'


def exercise(tmp, kind):
    p = Path(tmp)
    (p / 'air').mkdir()
    (p / 'queue').mkdir()
    os.mkfifo(p / 'queue/in')
    (p / 'udc').write_text('configured')
    env = dict(os.environ, PATH=tmp + ':' + os.environ['PATH'])

    def script(name, text):
        f = p / name
        f.write_text('#!' + ash + ' ash\n' + text)
        f.chmod(0o700)

    def source(name):
        s = files['bin/' + name].decode()
        for before, after in [('/bin/radio-ui', '/worker'), ('/radio-ui', '/queue'),
                              ('/bin/ricoh-read', '/energy'), ('/bin/air-cycle', '/cycle'),
                              ('/tmp/air', '/air'), ('/sys/class/udc/ci_hdrc.0/state', '/udc'),
                              ('/sys/bus/platform/devices/radio-test/cycle', '/state')]:
            s = s.replace(before, tmp + after)
        return s.replace('busybox chown 0:1000', ':').replace('usleep 100000', 'sleep 0.02')

    script('worker', source('radio-ui'))
    script('energy', 'test "$1" = energy')
    script('ui-' + kind, source('ui-wifi'))
    if kind == 'wifi':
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
        a, b = wlan.index('busybox timeout 8'), wlan.index('            [ -e', wlan.index('busybox timeout 8'))
        script('cycle', 'set -eu\nwait_for() { :; }\ntrap \'kill "$supplicant"\' EXIT\n' +
               wlan[:a] + ': >' + tmp + '/air/bound\n' + wlan[b:])
    else:
        script('bluetoothctl', f'''case "$1" in
            show) echo '  Powered: yes' ;;
            devices) echo 'Device {peer} Test Sink' ;;
            info) echo 'Bonded: yes'; echo 0000110b-0000-1000-8000-00805f9b34fb ;;
            trust|pairable|--agent|--timeout) : ;;
            *) exit 1 ;;
        esac''')
        script('bluealsa-cli', '''printf 'Selected codec: SBC\\nFormat: S16_LE\\nChannels: 2\\nSampling: 44100 Hz\\nRunning: true\\n' ''')
        audio = source('air-audio')
        script('cycle', 'set -eu\n. ' + tmp + '/worker\nid=$1\n' +
               audio[audio.index('stage=discovery'):].replace('/etc/pulse.raw', '/dev/null'))

    def run(*args, data=None, ok=True):
        r = sp.run([p / ('ui-' + kind), *args], env=env, input=data, text=True,
                   capture_output=True, timeout=9)
        assert (r.returncode == 0) == ok, (args, r)
        return r.stdout

    assert 'switch\toff' in run('status')
    with sp.Popen([p / 'worker'], env=env, stdout=sp.PIPE, text=True) as worker:
        try:
            if kind == 'wifi':
                run('on')
                assert 'Test AP\t-43\twpa2\tnew' in run('scan')
                run('join', 'Test AP', data='synthetic only')
                assert 'COMPLETED' in run('status') and not (p / 'air/wpa').exists()
                run('disconnect')
            else:
                run('power', 'on')
                assert 'powered\tyes' in run('status')
                assert peer + '\tTest Sink\t-' in run('scan', '8')
                for verb in ['pair', 'trust', 'connect']:
                    assert verb + ' ok' in run(verb, peer)
                assert 'connected' in run('paired')
                run('power', 'off')
            report = worker.communicate(timeout=4)[0]
            assert 'Radio result 0' in report and peer not in report and 'synthetic' not in report
            assert 'switch\toff' in run('status')
            run('scan', ok=False)
        finally:
            if worker.poll() is None:
                worker.kill()


for kind in ['wifi', 'bt']:
    with tempfile.TemporaryDirectory() as tmp:
        exercise(tmp, kind)
    print(kind, 'UI protocol passed')

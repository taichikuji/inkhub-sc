#!/usr/bin/env python3
"""Exercise the shipped shutdown functions with failed driver removal."""
import pathlib
import subprocess
import unittest

SOURCE = (pathlib.Path(__file__).resolve().parents[1] /
          'mainline/rootfs/etc/init.d/S47libra2-bluetooth').read_text()


def function(name):
    start = SOURCE.index(name + '() {')
    return SOURCE[start:SOURCE.index('\n}', start) + 2]


class Shutdown(unittest.TestCase):
    def run_shutdown(self, fail, cleanup=False):
        script = '''
say() { echo "$*"; }
stop_bluealsa() { echo audio-stopped; }
stop_bluetoothd() { echo daemon-stopped; }
stop_dbus() { echo bus-stopped; }
radio_down() { echo remove-attempt; return RADIO_RESULT; }
power_helper() { echo supply-released; }
LIBRA2_BT_POWER_HELPER=power_helper
BT_POWER_HELD=1
BT_STARTED=0
BT_STARTING_FILE=/dev/null/nonexistent
'''.replace('RADIO_RESULT', str(int(fail)))
        name = 'starting_end' if cleanup else 'stop'
        return subprocess.run(['sh', '-c', script + function(name) + '\n' + name],
                              text=True, capture_output=True)

    def test_failed_removal_refuses_off_and_keeps_supply(self):
        result = self.run_shutdown(True)
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn('supply-released', result.stdout)
        self.assertNotIn('Bluetooth is down', result.stdout)

    def test_success_releases_after_removal(self):
        result = self.run_shutdown(False)
        self.assertEqual(result.returncode, 0)
        self.assertLess(result.stdout.index('remove-attempt'),
                        result.stdout.index('supply-released'))
        self.assertIn('Bluetooth is down', result.stdout)

    def test_failed_start_cleanup_keeps_supply_when_removal_fails(self):
        self.assertNotIn('supply-released', self.run_shutdown(True, True).stdout)

    def test_successful_start_cleanup_releases_supply(self):
        self.assertIn('supply-released', self.run_shutdown(False, True).stdout)

    def test_restart_aborts_on_failed_stop(self):
        branch = SOURCE.split('restart | reload)\n', 1)[1].split(';;', 1)[0]
        result = subprocess.run(['sh', '-c',
                                 'stop() { return 1; }; start() { echo started; }; '
                                 'exec 8>/dev/null\n' + branch],
                                text=True, capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn('started', result.stdout)


if __name__ == '__main__':
    unittest.main()

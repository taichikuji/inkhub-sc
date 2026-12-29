#!/usr/bin/env python3
"""Ensure adding wake capability does not enable explicit-sleep touch wake."""
from pathlib import Path
import unittest
import subprocess
ROOT = Path(__file__).resolve().parents[1]


class TouchPolicy(unittest.TestCase):
    def run_usb_wait(self, value):
        probe = (ROOT / 'tools/kobo-touch-idle-probe.sh').read_text()
        function = 'wait_for_unplug() {' + probe.split('wait_for_unplug() {', 1)[1].split('\n}', 1)[0] + '\n}'
        script = '''set -eu
ac=mock
ticks=0
status() { echo "$1"; }
sleep() { ticks=$((ticks + 1)); }
cat() { if [ "$ticks" -lt 150 ]; then echo 1; else echo VALUE; fi; }
'''.replace('VALUE', value) + function + '\nwait_for_unplug\necho "ticks=$ticks"\n'
        return subprocess.run(['sh', '-c', script], text=True, capture_output=True)

    def test_wait_survives_more_than_ten_minutes(self):
        result = self.run_usb_wait('0')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('ticks=150', result.stdout)

    def test_unknown_usb_state_refuses_sleep(self):
        result = self.run_usb_wait('unknown')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('refusing sleep', result.stderr)

    def test_revalidates_after_unplug_before_suspend(self):
        probe = (ROOT / 'tools/kobo-touch-idle-probe.sh').read_text()
        after_wait = probe.split('\nwait_for_unplug\n', 1)[1]
        self.assertLess(after_wait.index('\npreflight\n'), after_wait.index('locked=1'))
        self.assertLess(after_wait.index('locked=1'), after_wait.index('old_console=$(cat'))
        self.assertIn('Failed during %s', probe)

    def test_probe_modes_are_explicit_and_console_is_controlled(self):
        probe = (ROOT / 'tools/kobo-touch-idle-probe.sh').read_text()
        self.assertIn('mode=${3:-touch}', probe)
        self.assertIn('case "$mode" in touch|explicit)', probe)
        self.assertIn('if [ "$mode" = touch ]; then\n    touch_owned=1', probe)
        self.assertIn('printf \'Y\\n\' > "$console"', probe)
        self.assertIn('printf \'%s\\n\' "$old_console" > "$console"', probe)

    def test_board_pairs_capability_and_disabled_policy(self):
        dts = (ROOT / 'mainline/dts/imx6sll-kobo-libra2.dts').read_text()
        touch = dts.split('touchscreen@10 {', 1)[1].split('};', 1)[0]
        self.assertIn('wakeup-source;', touch)
        self.assertIn('wakeup-disabled-on-boot;', touch)

    def test_transport_requires_capability_and_checks_failure(self):
        patch = (ROOT / 'mainline/patches/0049-hid-i2c-wake-capability-default-disabled.patch').read_text()
        self.assertIn('if (!device_can_wakeup(dev))', patch)
        self.assertIn('ret = device_set_wakeup_enable(dev, false);', patch)
        self.assertIn('+\t\tif (ret)\n+\t\t\treturn ret;', patch)

    def test_active_scan_is_opt_in_and_device_specific(self):
        patch = (ROOT / 'mainline/patches/0050-hid-i2c-elan-active-touch-wake.patch').read_text()
        for guard in ('!force_poweroff', '!ihid->is_panel_follower',
                      'hid->vendor == USB_VENDOR_ID_ELAN', 'hid->product == 0x0732',
                      'device_may_wakeup(&client->dev)', 'elan,active-touch-wakeup'):
            self.assertIn(guard, patch)
        self.assertIn('ihid->active_touch_wake = false;', patch)
        self.assertIn('enable_irq(client->irq);\n+\t\treturn 0;', patch)
        dts = (ROOT / 'mainline/dts/imx6sll-kobo-libra2.dts').read_text()
        self.assertIn('elan,active-touch-wakeup;', dts)


if __name__ == '__main__':
    unittest.main()

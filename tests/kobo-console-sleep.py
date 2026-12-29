#!/usr/bin/env python3
"""Run the startup policy against a fake console switch and model."""
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S45libra2-power'


class ConsoleSleep(unittest.TestCase):
    def run_policy(self, model, initial):
        source = SCRIPT.read_text().split('apply_console_sleep() {', 1)[1].split('\nstart() {', 1)[0]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            console = root / 'console'
            model_file = root / 'model'
            console.write_text(initial)
            model_file.write_bytes(model)
            source = source.replace('/sys/module/printk/parameters/console_suspend', str(console))
            source = source.replace('/proc/device-tree/model', str(model_file))
            subprocess.run(['sh'], input='say() { :; }\napply_console_sleep() {' + source + '\napply_console_sleep\n',
                           text=True, check=True)
            return console.read_text()

    def test_kobo_overrides_inherited_debug_retention(self):
        self.assertEqual(self.run_policy(b'Kobo Libra 2\0', 'N\n'), 'Y\n')

    def test_other_device_untouched(self):
        self.assertEqual(self.run_policy(b'reMarkable 2.0\0', 'N\n'), 'N\n')

    def test_already_enabled(self):
        self.assertEqual(self.run_policy(b'Kobo Libra 2\0', 'Y\n'), 'Y\n')


if __name__ == '__main__':
    unittest.main()

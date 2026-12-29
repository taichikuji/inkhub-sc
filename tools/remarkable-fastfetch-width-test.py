#!/usr/bin/env python3
"""Keep firmware names inside the shared reMarkable Terminal's value column."""
import json
from pathlib import Path
import subprocess
import unittest


class KernelWidth(unittest.TestCase):
    def test_real_firmware_names(self):
        source = (Path(__file__).parent / 'remarkable-fastfetch/config.jsonc').read_text()
        config = json.loads('\n'.join(line for line in source.splitlines()
                                      if not line.lstrip().startswith('//')))
        command = next(m['text'] for m in config['modules'] if m.get('key') == 'Kernel')
        for release, arch, expected in (
            ('6.12.49+git-imx93-tatsu-g2418a6dae57b', 'aarch64', '6.12.49 aarch64'),
            ('5.4.70-v1.6.3-rm11x', 'armv7l', '5.4.70-v1.6.3-rm11x armv7l'),
        ):
            with self.subTest(release=release):
                result = subprocess.check_output(
                    ['sh', '-c', 'uname() { case "$1" in -r) printf "%s" "$RELEASE";; '
                     '-m) printf "%s" "$ARCH";; esac; }; ' + command],
                    env={'RELEASE': release, 'ARCH': arch}, text=True)
                self.assertEqual(result, expected)
                self.assertLessEqual(len('Kernel: ' + result), 43)


if __name__ == '__main__':
    unittest.main()

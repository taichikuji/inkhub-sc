"""Linux-only integration test: account a real writer against temporary files."""
import pathlib
import re
import subprocess
import tempfile
import unittest

SOURCE = (pathlib.Path(__file__).resolve().parents[1] /
          'mainline/rootfs/usr/sbin/libra2-update').read_text()
FUNCTION = re.search(r'^write_system\(\) \{.*?^\}', SOURCE, re.M | re.S)[0]


@unittest.skipUnless(pathlib.Path('/proc/self/io').exists(), 'Linux process accounting required')
class Progress(unittest.TestCase):
    def run_writer(self, fail=False, proc='/proc'):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / 'source').write_bytes(b'x' * 1024 * 1024)
            for name, body in {
                'xzcat': '#!/bin/sh\nexec cat "$1"\n',
                'dd': '''#!/usr/bin/env python3
import sys, time, os
target = next(a[3:] for a in sys.argv if a.startswith('of='))
with open(target, 'wb', buffering=0) as out:
    while data := sys.stdin.buffer.read(65536):
        out.write(data)
        time.sleep(.15)
    os.fsync(out.fileno())
sys.exit(%d)
''' % (1 if fail else 0),
            }.items():
                (root / name).write_text(body)
                (root / name).chmod(0o755)
            script = FUNCTION + '''
export PATH="$1:$PATH"
PROC="$2"
p1xz="$1/source"
APPLY_PART="$1/destination"
APPLY_P1_PLAIN_SIZE=1048576
install_screen_state() { printf '%s|%s\\n' "$1" "$2"; }
apply_state() { :; }
write_system
'''
            result = subprocess.run(['sh', '-c', script, 'test', directory, proc],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual((root / 'destination').read_bytes(), (root / 'source').read_bytes())
            return result

    def test_bar_advances_from_real_written_bytes(self):
        result = self.run_writer()
        self.assertEqual(result.returncode, 0, result.stderr)
        values = [int(line.split('|')[0]) for line in result.stdout.splitlines()]
        self.assertGreater(len(set(values)), 1, result.stdout)
        self.assertEqual(values, sorted(values))
        self.assertTrue(all(5 <= value <= 34 for value in values))
        self.assertIn('Writing system:', result.stdout)

    def test_writer_failure_is_not_hidden_by_progress(self):
        self.assertNotEqual(self.run_writer(fail=True).returncode, 0)

    def test_missing_accounting_does_not_fail_the_write(self):
        result = self.run_writer(proc='/nonexistent-update-test-proc')
        self.assertEqual(result.returncode, 0)
        self.assertEqual(result.stdout, '')


if __name__ == '__main__':
    unittest.main()

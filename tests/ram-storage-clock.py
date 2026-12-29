import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]

class Clock(unittest.TestCase):
    def run_guard(self, governors='ondemand performance', maximum='996000', current='996000'):
        with tempfile.TemporaryDirectory() as directory:
            policy = Path(directory)
            for name, value in {'scaling_available_governors': governors,
                                'scaling_governor': 'ondemand',
                                'scaling_max_freq': maximum,
                                'scaling_cur_freq': current}.items():
                (policy / name).write_text(value)
            result = subprocess.run(['sh', str(ROOT / 'mainline/phase2/ram-storage-clock')],
                env={**os.environ, 'INKHUB_CLOCK_POLICY': directory}, capture_output=True, text=True)
            return result, (policy / 'scaling_governor').read_text().strip()

    def test_holds_performance(self):
        result, governor = self.run_guard()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(governor, 'performance')
        self.assertIn('996000 kHz', result.stdout)

    def test_missing_governor_refuses_without_change(self):
        result, governor = self.run_guard(governors='ondemand')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(governor, 'ondemand')

    def test_invalid_frequency_refuses(self):
        self.assertNotEqual(self.run_guard(maximum='broken')[0].returncode, 0)

    def test_clock_not_raised_refuses(self):
        self.assertNotEqual(self.run_guard(current='198000')[0].returncode, 0)

    def test_both_payloads_gate_before_display_and_storage(self):
        for payload in ['backup', 'finish']:
            init = (ROOT / f'mainline/phase2/{payload}/init').read_text()
            self.assertLess(init.index('/sbin/ram-storage-clock'), init.index('/etc/init.d/S20libra2-display start'))
            self.assertLess(init.index('say "gate passed"'), init.index('/sbin/ram-storage-clock'))
            build = (ROOT / f'scripts/in-container/build-{payload}-image.sh').read_text()
            self.assertIn('sbin/ram-storage-clock file mode=0755', build)

if __name__ == '__main__':
    unittest.main()

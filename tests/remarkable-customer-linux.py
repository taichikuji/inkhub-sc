#!/usr/bin/env python3
"""Exercise launcher prerequisites without SSH, a device, or host configuration."""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class Launcher(unittest.TestCase):
    def run_launcher(self, system='Linux', uid='1000', missing=None, old_python=False):
        with tempfile.TemporaryDirectory(prefix='inkhub-linux-launch-') as scratch:
            folder = Path(scratch) / 'Installer with spaces'
            folder.mkdir()
            shutil.copy2(ROOT / 'tools/remarkable-customer-linux.sh', folder / 'install.sh')
            (folder / 'device').write_text('remarkable-2\n')
            binaries = folder / 'bin'
            binaries.mkdir()
            scripts = {
                'dirname': '/usr/bin/dirname "$@"',
                'uname': f'echo {system}', 'id': f'echo {uid}',
                'cat': '/bin/cat "$@"', 'ssh': 'exit 0', 'minisign': 'exit 0',
                'python3': ('exit 1' if old_python else
                    'if [ "$3" = -c ]; then exit 0; fi\n'
                    '[ -z "${PYTHONPATH+x}" ] && [ -z "${PYTHONHOME+x}" ] || exit 9\n'
                    'printf "%s\\n" "$@"'),
            }
            for name, script in scripts.items():
                if name != missing:
                    path = binaries / name
                    path.write_text('#!/bin/sh\n' + script + '\n')
                    path.chmod(0o755)
            return subprocess.run(['/bin/sh', str(folder / 'install.sh')], text=True,
                capture_output=True, env={**os.environ, 'PATH': str(binaries),
                    'PYTHONPATH': '/untrusted', 'PYTHONHOME': '/untrusted'})

    def test_launch_is_isolated_and_model_specific(self):
        result = self.run_launcher()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(),
                         ['-I', '-B', 'tools/remarkable-customer-helper.py', '--device', 'remarkable-2'])

    def test_wrong_os(self):
        result = self.run_launcher(system='Darwin')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Use this installer on Linux', result.stderr)

    def test_root(self):
        result = self.run_launcher(uid='0')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('without sudo', result.stderr)

    def test_missing_dependencies(self):
        for dependency in ('python3', 'ssh', 'minisign'):
            with self.subTest(dependency=dependency):
                result = self.run_launcher(missing=dependency)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('Missing ' + dependency, result.stderr)

    def test_old_python(self):
        self.assertNotEqual(self.run_launcher(old_python=True).returncode, 0)


if __name__ == '__main__':
    unittest.main()

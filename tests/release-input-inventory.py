import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('inputs', Path(__file__).resolve().parents[1] / 'tools/release-input-inventory.py')
inputs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(inputs)


class ReleaseInputs(unittest.TestCase):
    def test_includes_kobo_build_inputs_without_private_or_hosted_roots(self):
        names = ['VERSION', 'layout.conf', 'test.sh', 'installer/preflight.sh',
                 'installer/harvest-bt-firmware.sh', 'kernel/libra2.fragment',
                 'kernel/patches/fixture.patch', 'web/storefront/private.ts',
                 'backups/device.key', '.git/config', 'docs/internal.md',
                 'mainline/src/target/output']
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in names:
                p = root / name
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text('1.0.0\n' if name == 'VERSION' else 'fixture\n')
            with patch.object(inputs.subprocess, 'check_output', side_effect=[
                    ('\0'.join(names) + '\0').encode(), 'a' * 40]):
                result = inputs.inventory(root)
            self.assertEqual({e['path'] for e in result['files']}, set(names[:7]))
            self.assertFalse(result['dependency_caches_recorded'])


if __name__ == '__main__':
    unittest.main()

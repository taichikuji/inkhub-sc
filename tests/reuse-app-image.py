"""Linux fixture images exercise actual ext4 extraction and image reuse."""
import importlib.util
import pathlib
import shutil
import subprocess
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location('reuse', pathlib.Path(__file__).resolve().parents[1] / 'tools/reuse-app-image.py')
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


@unittest.skipUnless(shutil.which('debugfs') and shutil.which('mke2fs'), 'ext4 tools required')
class Reuse(unittest.TestCase):
    def test_real_image(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = pathlib.Path(temporary)
            root = base / 'tree'
            root.mkdir()
            (root / 'app-version').write_text('APP_NAME=reader\nAPP_UPSTREAM=1\nAPP_STAMP=1\nAPP_VERSION=1 (build 1)\n')
            (root / 'app').write_bytes(b'actual application')
            (root / 'link').symlink_to('app')
            image = base / 'app.img'
            subprocess.run(['mke2fs', '-q', '-t', 'ext4', '-O', '^has_journal', '-d', str(root), '-F', str(image), '4096'], check=True, capture_output=True)
            original = image.read_bytes()
            (root / 'app-version').write_text('APP_NAME=reader\nAPP_UPSTREAM=1\nAPP_STAMP=2\nAPP_VERSION=1 (build 2)\n')
            self.assertTrue(MODULE.reuse(root, image))
            self.assertIn('build 1', (root / 'app-version').read_text())
            self.assertEqual(image.read_bytes(), original)
            (root / 'app').chmod(0o755)
            self.assertFalse(MODULE.reuse(root, image))
            (root / 'app').chmod(0o644)
            (root / 'app').write_bytes(b'changed application')
            self.assertFalse(MODULE.reuse(root, image))
            (root / 'app').unlink()
            self.assertFalse(MODULE.reuse(root, image))


if __name__ == '__main__':
    unittest.main()

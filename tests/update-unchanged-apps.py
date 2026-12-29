"""Drive the real OTA app planner against temporary images, without a device."""
import hashlib
import pathlib
import re
import subprocess
import tempfile
import unittest

SOURCE = (pathlib.Path(__file__).resolve().parents[1] /
          'mainline/rootfs/usr/sbin/libra2-update').read_text()
FUNCTIONS = '\n'.join(re.search(r'^' + name + r'\(\) \{.*?^\}',
                               SOURCE, re.M | re.S)[0]
                      for name in ('app_matches_release', 'write_apply_apps'))


class AppPlan(unittest.TestCase):
    def plan(self, data=b'original', ram=False, symlink=False, hash_failure=False):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            if data is not None:
                (root / 'reader.img').write_bytes(data)
            if symlink:
                (root / 'reader.img').rename(root / 'target')
                (root / 'reader.img').symlink_to(root / 'target')
            script = FUNCTIONS + '''
STAGE_DIR="$1"
APPS_DIR="$1"
RAM_INSTALL="$2"
MANIFEST=verified-fixture
apps_offered() { echo reader; }
require_app_stem() { :; }
app_on_card() { test -f "$APPS_DIR/$1.img"; }
app_num() { echo 8; }
app_str() {
 case "$3" in
 name) echo reader.img;; file) echo reader.img.xz;;
 plain_sha256) echo "$3_DIGEST";; title) echo Reader;;
 esac
}
say() { echo "$*"; }
die() { echo "$*" >&2; exit 1; }
''' .replace('$3_DIGEST', hashlib.sha256(b'original').hexdigest())
            if hash_failure:
                script += 'sha256sum() { return 1; }\n'
            script += 'write_apply_apps\n'
            result = subprocess.run(['sh', '-eu', '-c', script, 'test', directory,
                                     '1' if ram else '0'], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            return (root / 'apply-apps.conf').read_text(), result.stdout

    def test_identical_is_kept(self):
        plan, message = self.plan()
        self.assertEqual(plan, '')
        self.assertIn('0 to update; 1 unchanged', message)

    def test_same_size_changed_content_is_replaced(self):
        self.assertIn('reader.img.xz', self.plan(b'changed!')[0])

    def test_truncated_is_replaced(self):
        self.assertIn('reader.img.xz', self.plan(b'x')[0])

    def test_absent_stays_absent_on_ota(self):
        self.assertEqual(self.plan(None)[0], '')

    def test_ram_installs_even_identical_or_absent(self):
        for data in (b'original', None):
            self.assertIn('reader.img.xz', self.plan(data, ram=True)[0])

    def test_symlink_is_not_trusted(self):
        self.assertIn('reader.img.xz', self.plan(symlink=True)[0])

    def test_failed_hash_cannot_skip(self):
        self.assertIn('reader.img.xz', self.plan(hash_failure=True)[0])


if __name__ == '__main__':
    unittest.main()

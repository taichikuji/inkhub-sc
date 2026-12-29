"""Release-only hosting defaults must not require the private development repo."""
from pathlib import Path
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[1]


class PublicDestination(unittest.TestCase):
    def test_updater_and_publisher_share_public_repository(self):
        updater = (ROOT / 'mainline/rootfs/usr/sbin/libra2-update').read_text()
        publisher = (ROOT / 'tools/release.sh').read_text()
        self.assertIn('UPDATE_REPO="${LIBRA2_UPDATE_REPO:-juicecultus/inkhub-releases}"', updater)
        self.assertIn('DEFAULT_REPO="juicecultus/inkhub-releases"', publisher)
        self.assertNotIn('juicecultus/libra2-linuxos', updater)

    def test_public_target_does_not_require_a_private_commit(self):
        source = (ROOT / 'tools/release.sh').read_text()
        block = source.split('\tgh_cmd=(', 1)[1].split('\n\tif [ "${development}"', 1)[0]
        self.assertNotIn('--target', block.split('\n\t#', 1)[0])
        self.assertIn('if [ "${repo}" != "${DEFAULT_REPO}" ]; then', block)
        self.assertIn('--draft', block)

    def test_shell_syntax(self):
        for path in ('tools/release.sh', 'mainline/rootfs/usr/sbin/libra2-update'):
            subprocess.run(['bash', '-n', str(ROOT / path)], check=True)


if __name__ == '__main__':
    unittest.main()

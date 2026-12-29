import hashlib
import io
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'tools/release-clean-validate.sh'


def archive(path, files):
    with tarfile.open(path, 'w:gz') as tar:
        for name, data in files.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class CleanPrepare(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.deps = self.root / 'deps'
        self.deps.mkdir()
        upstream = self.root / 'upstream'
        upstream.mkdir()
        def git(*args):
            return subprocess.check_output(['git', '-C', str(upstream), *args], stderr=subprocess.DEVNULL, text=True).strip()
        git('init')
        (upstream / 'source.c').write_text('/* synthetic engine fixture */\n')
        git('add', 'source.c')
        git('-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid', 'commit', '-m', 'fixture')
        self.revision = git('rev-parse', 'HEAD')
        git('bundle', 'create', str(self.deps / 'crengine-upstream.bundle'), 'HEAD')
        font = b'font fixture'
        archive(self.deps / 'reader-font-fixtures.tar.gz', {'fonts/test/face.ttf': font})
        archive(self.deps / 'reader-dependency-archives.tar.gz', {})
        archive(self.deps / 'rust-vendor.tar.gz', {'rust-vendor/fixture/source.rs': b'// fixture'})
        self.sums()
        self.source = self.root / 'project.tar.gz'
        lock = (f'git crengine-ng fixture {self.revision} https://invalid.invalid/never-fetch\n'
                f'font test fixture {hashlib.sha256(font).hexdigest()} https://invalid.invalid/face.ttf\n')
        archive(self.source, {'inkhub-1.0.0/mainline/reader/sources.lock': lock.encode()})
        self.env = dict(os.environ, INKHUB_CLEAN_RELEASE_CONTAINER='yes',
                        INKHUB_CLEAN_TEST_REPO=str(self.root / 'repo'),
                        INKHUB_CLEAN_TEST_BUILD=str(self.root / 'build'))

    def sums(self):
        (self.deps / 'SHA256SUMS').write_text(''.join(
            digest(p) + '  ' + p.name + '\n' for p in self.deps.iterdir() if p.name != 'SHA256SUMS'))

    def run_prepare(self, checksum=None):
        return subprocess.run(['bash', str(SCRIPT), str(self.source), checksum or digest(self.source),
                               str(self.deps), '--prepare-only'], env=self.env, capture_output=True, text=True)

    def test_prepares_exact_bundle_fonts_and_vendor_without_network_or_compilation(self):
        result = self.run_prepare()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('RELEASE INPUTS VERIFIED', result.stdout)
        self.assertNotIn('clean engine build', result.stdout)
        self.assertEqual((self.root / 'build/reader/fonts/test/face.ttf').read_bytes(), b'font fixture')
        revision = subprocess.check_output(['git', '-C', str(self.root / 'build/reader/src/crengine-ng'),
                                            'rev-parse', 'HEAD'], text=True).strip()
        self.assertEqual(revision, self.revision)
        self.assertTrue((self.root / 'build/source-deps/rust-vendor/fixture/source.rs').is_file())

    def test_wrong_source_hash_and_dependency_hash_refused_before_extraction(self):
        self.assertNotEqual(self.run_prepare('0' * 64).returncode, 0)
        self.assertFalse((self.root / 'repo').exists())
        with (self.deps / 'rust-vendor.tar.gz').open('ab') as stream:
            stream.write(b'changed')
        self.assertNotEqual(self.run_prepare().returncode, 0)
        self.assertFalse((self.root / 'repo').exists())

    def test_nonempty_build_is_preserved_and_refused(self):
        build = self.root / 'build'
        build.mkdir()
        (build / 'keep').write_text('development state')
        result = self.run_prepare()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Refusing nonempty', result.stderr)
        self.assertEqual((build / 'keep').read_text(), 'development state')

    def test_missing_pinned_font_refused(self):
        archive(self.deps / 'reader-font-fixtures.tar.gz', {})
        self.sums()
        self.assertNotEqual(self.run_prepare().returncode, 0)


if __name__ == '__main__':
    unittest.main()

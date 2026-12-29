#!/usr/bin/env python3
import hashlib
import importlib.util
import io
from pathlib import Path
import tarfile
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('audit', Path(__file__).resolve().parents[1] / 'tools/release-source-audit.py')
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class SourceAudit(unittest.TestCase):
    def fixture(self, root, contents=b'source', include=True):
        lock = root / 'Cargo.lock'
        lock.write_text('[[package]]\nname="example"\nversion="1.0.0"\n'
                        'source="registry+https://github.com/rust-lang/crates.io-index"\n'
                        f'checksum="{hashlib.sha256(b"source").hexdigest()}"\n')
        cache = root / 'cache.tar.gz'
        with tarfile.open(cache, 'w:gz') as archive:
            if include:
                member = tarfile.TarInfo('cache/example-1.0.0.crate')
                member.size = len(contents)
                archive.addfile(member, io.BytesIO(contents))
        return cache, [lock]

    def test_valid_source_is_verified_but_not_publication_approved(self):
        with tempfile.TemporaryDirectory() as directory:
            result = audit.audit(*self.fixture(Path(directory)))
            self.assertEqual(result['registry_packages_verified'], 1)
            self.assertFalse(result['publication_approved'])

    def test_mismatch_is_reported(self):
        with tempfile.TemporaryDirectory() as directory:
            result = audit.audit(*self.fixture(Path(directory), b'changed'))
            self.assertEqual(result['mismatched'], ['example-1.0.0.crate'])

    def test_missing_can_be_satisfied_by_verified_supplement(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            cache, locks = self.fixture(root, include=False)
            self.assertEqual(audit.audit(cache, locks)['missing'], ['example-1.0.0.crate'])
            supplement = root / 'supplement'
            supplement.mkdir()
            (supplement / 'example-1.0.0.crate').write_bytes(b'source')
            self.assertEqual(audit.audit(cache, locks, supplement)['registry_packages_verified'], 1)


if __name__ == '__main__':
    unittest.main()

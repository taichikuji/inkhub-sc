import hashlib
import importlib.util
from pathlib import Path
import tarfile
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('source_export', Path(__file__).resolve().parents[1] / 'tools/release-source-export.py')
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class SourceExport(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / 'source.c').write_bytes(b'int main(void) { return 0; }\n')
        (self.root / 'private-notes.txt').write_text('Not selected for publication')
        self.entry = {'path': 'source.c', 'sha256': hashlib.sha256((self.root / 'source.c').read_bytes()).hexdigest(), 'mode': 0o644}
        self.inventory = {'schema': 1, 'release': '1.0.0_RC', 'files': [self.entry]}
        self.out = self.root / 'source.tar.gz'

    def test_exact_reviewed_files_only_and_deterministic(self):
        result = module.export(self.root, self.inventory, self.out)
        other = self.root / 'second.tar.gz'
        self.assertEqual(result, module.export(self.root, self.inventory, other))
        with tarfile.open(self.out) as tar:
            self.assertEqual(tar.getnames(), ['inkhub-1.0.0_RC/source.c'])
        self.assertEqual(self.out.read_bytes(), other.read_bytes())

    def test_changed_input_refused_before_output(self):
        (self.root / 'source.c').write_text('changed')
        with self.assertRaises(ValueError): module.export(self.root, self.inventory, self.out)
        self.assertFalse(self.out.exists())

    def test_existing_archive_preserved(self):
        self.out.write_bytes(b'keep me')
        with self.assertRaises(ValueError): module.export(self.root, self.inventory, self.out)
        self.assertEqual(self.out.read_bytes(), b'keep me')

    def test_private_and_escaping_paths_refused(self):
        for path in ['../secret', '/tmp/secret', '.git/config', '.env', 'x/.env.production', 'backups/file', 'id.key', 'x\\secret', 'a//b']:
            with self.subTest(path=path), self.assertRaises(ValueError): module.safe_path(path)

    def test_symlink_and_duplicate_refused(self):
        (self.root / 'linked.c').symlink_to('source.c')
        self.inventory['files'] = [{**self.entry, 'path': 'linked.c'}]
        with self.assertRaises(ValueError): module.export(self.root, self.inventory, self.out)
        self.inventory['files'] = [self.entry, self.entry]
        with self.assertRaises(ValueError): module.export(self.root, self.inventory, self.out)

    def test_empty_inventory_and_private_key_refused(self):
        self.inventory['files'] = []
        with self.assertRaises(ValueError): module.export(self.root, self.inventory, self.out)
        data = b'-----BEGIN OPENSSH PRIVATE KEY-----'
        (self.root / 'source.c').write_bytes(data)
        self.entry['sha256'] = hashlib.sha256(data).hexdigest()
        self.inventory['files'] = [self.entry]
        with self.assertRaises(ValueError): module.export(self.root, self.inventory, self.out)

    def test_explicit_internal_link_to_selected_source(self):
        (self.root / 'app').mkdir()
        (self.root / 'app/shared.c').symlink_to('../source.c')
        self.inventory['files'].append({'path': 'app/shared.c', 'type': 'symlink', 'target': '../source.c'})
        result = module.export(self.root, self.inventory, self.out)
        self.assertEqual(result['links'], 1)
        with tarfile.open(self.out) as tar:
            link = tar.getmember('inkhub-1.0.0_RC/app/shared.c')
            self.assertTrue(link.issym())
            self.assertEqual(link.linkname, '../source.c')

    def test_explicit_link_cannot_include_unselected_private_file(self):
        (self.root / 'linked').symlink_to('private-notes.txt')
        self.inventory['files'].append({'path': 'linked', 'type': 'symlink', 'target': 'private-notes.txt'})
        with self.assertRaisesRegex(ValueError, 'omitted'):
            module.export(self.root, self.inventory, self.out)
        self.assertFalse(self.out.exists())

    def test_explicit_escaping_link_refused(self):
        (self.root / 'linked').symlink_to('../outside')
        self.inventory['files'].append({'path': 'linked', 'type': 'symlink', 'target': '../outside'})
        with self.assertRaises(ValueError): module.export(self.root, self.inventory, self.out)


if __name__ == '__main__': unittest.main()

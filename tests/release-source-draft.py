import importlib.util
import json
from pathlib import Path
import tarfile
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    'source_draft', Path(__file__).resolve().parents[1] / 'tools/release-source-draft.py')
draft = importlib.util.module_from_spec(spec)
spec.loader.exec_module(draft)


class SourceDraft(unittest.TestCase):
    def test_version_names_inventory_and_archive_without_approving_publication(self):
        for version in ('1.0.0', '1.0.0_RC'):
            with self.subTest(version=version), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                (root / 'VERSION').write_text(version + '\n')
                (root / 'private-notes.txt').write_text('Keep private')
                (root / 'tools').mkdir()
                (root / 'tools/mockup-nickel.py').write_text('Internal only')
                recorded = {'files': [{'path': 'VERSION', 'mode': 0o644},
                                     {'path': 'tools/mockup-nickel.py', 'mode': 0o644}]}
                output = root / 'review'
                draft.draft(root, recorded, output)
                inventory = json.loads((output / 'inventory.json').read_text())
                self.assertEqual(inventory['release'], version)
                self.assertIs(inventory['publication_approved'], False)
                with tarfile.open(output / 'project-source-review.tar.gz') as archive:
                    self.assertEqual(archive.getnames(), [f'inkhub-{version}/VERSION'])
                    self.assertEqual(archive.extractfile(f'inkhub-{version}/VERSION').read(),
                                     (version + '\n').encode())

    def test_invalid_version_refused_before_creating_output(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for version in ('', '../1.0.0', '1.0.0\nprivate', 'release'):
                with self.subTest(version=version):
                    (root / 'VERSION').write_text(version)
                    output = root / 'review'
                    with self.assertRaisesRegex(ValueError, 'Invalid release version'):
                        draft.draft(root, {'files': []}, output)
                    self.assertFalse(output.exists())


if __name__ == '__main__':
    unittest.main()

#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('signer', Path(__file__).with_name('remarkable-customer-sign.py'))
signer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(signer)


class SigningTests(unittest.TestCase):
    def test_native_files_are_signed_before_bundle_without_following_links(self):
        with tempfile.TemporaryDirectory() as directory:
            app = Path(directory) / 'Installer.app'
            (app / 'Contents/Resources/lib').mkdir(parents=True)
            (app / 'Contents/Info.plist').write_text('fixture')
            library = app / 'Contents/Resources/lib/library.dylib'
            library.write_bytes(bytes.fromhex('cffaedfe') + b'fixture')
            (app / 'Contents/Resources/link').symlink_to(library)
            (app / 'Contents/Resources/script.py').write_text('print(1)')
            with patch.object(signer.subprocess, 'run') as run:
                signer.sign(app, 'test-identity')
            commands = [call.args[0] for call in run.call_args_list]
            self.assertEqual(len(commands), 3)
            self.assertEqual(commands[0][-1], str(library.resolve()))
            self.assertEqual(commands[1][-1], str(app.resolve()))
            for command in commands[:2]:
                self.assertIn('--timestamp', command)
                self.assertIn('runtime', command)
                self.assertNotIn('--deep', command)
            self.assertIn('--verify', commands[2])
            self.assertIn('--strict', commands[2])

    def test_non_app_is_refused_before_signing(self):
        with tempfile.TemporaryDirectory() as directory:
            with patch.object(signer.subprocess, 'run') as run:
                with self.assertRaises(ValueError):
                    signer.sign(Path(directory), 'test')
                run.assert_not_called()


if __name__ == '__main__':
    unittest.main()

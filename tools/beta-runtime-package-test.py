#!/usr/bin/env python3
"""Ensure OTA carries the same display protocol implementation as the launcher."""
import hashlib
import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('runtime', Path(__file__).with_name('beta-runtime-package.py'))
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)

class DisplayHelpers(unittest.TestCase):
    def test_each_architecture_requires_and_packages_its_display_helper(self):
        for platform, helper in [('remarkable-1', 'remarkable-vendor-bridge'),
                                 ('remarkable-paper-pure', 'paper-pure-bridge')]:
            with self.subTest(platform=platform), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                for name in runtime.NAMES:
                    (root/name).write_bytes(b'fixture')
                sums = ''.join(hashlib.sha256(b'fixture').hexdigest()+'  '+name+'\n' for name in runtime.NAMES)
                (root/'SHA256SUMS').write_text(sums)
                argv = ['runtime', str(root), str(root/'update.inkhub'), '--key', str(root/'key'),
                        '--build', '1', '--platform', platform]
                with patch.object(sys, 'argv', argv), patch.object(runtime.builder, 'package') as pack:
                    with self.assertRaisesRegex(ValueError, 'Missing fresh runtime: '+helper):
                        runtime.main()
                    pack.assert_not_called()
                    (root/helper).write_bytes(b'fixture')
                    (root/'SHA256SUMS').write_text(sums+hashlib.sha256(b'fixture').hexdigest()+'  '+helper+'\n')
                    def inspect(source, *args):
                        self.assertEqual((source/'bin'/helper).read_bytes(), b'fixture')
                        self.assertEqual(len(list((source/'bin').iterdir())),len(runtime.NAMES)+1)
                    pack.side_effect=inspect
                    runtime.main()
                    pack.assert_called_once()

if __name__ == '__main__': unittest.main()

#!/usr/bin/env python3
"""Package-builder architecture checks; no signing key, build or device needed."""
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('package_builder', Path(__file__).with_name('remarkable-package.py'))
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


def elf(bits, machine, endian=1):
    header = bytearray(20)
    header[:4] = b'\x7fELF'
    header[4:7] = bytes((bits, endian, 1))
    header[18:20] = machine.to_bytes(2, 'little')
    return bytes(header)


class Architecture(unittest.TestCase):
    def build(self, data, platform, accepted):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / 'source'
            (source / 'bin').mkdir(parents=True)
            (source / 'bin/program').write_bytes(data)
            output = root / 'result.tar'

            def fake_sign(args, **kwargs):
                # Only the signing boundary is replaced. The real builder
                # still validates, hashes, manifests and archives the input.
                self.assertEqual(args[0], 'minisign')
                Path(args[args.index('-x') + 1]).write_text('test signature')

            with patch.object(builder.subprocess, 'run', side_effect=fake_sign) as sign:
                args = (source, output, root / 'unused.key', 'runtime', 'inkhub',
                        'test', 1, 'InkHub', 'Architecture fixture', 'Tools', platform)
                if accepted:
                    manifest = builder.package(*args)
                    self.assertEqual(manifest['platform'], platform)
                    self.assertTrue(output.is_file())
                    sign.assert_called_once()
                else:
                    with self.assertRaisesRegex(ValueError, 'ELF architecture'):
                        builder.package(*args)
                    sign.assert_not_called()
                    self.assertFalse(output.exists())

    def test_each_family_accepts_only_its_elf(self):
        for platform, expected in [('remarkable-1', (1, 40)), ('remarkable-paper-pure', (2, 183))]:
            for bits, machine in [(1, 40), (2, 183), (2, 62), (1, 183), (2, 40)]:
                with self.subTest(platform=platform, bits=bits, machine=machine):
                    self.build(elf(bits, machine), platform, (bits, machine) == expected)

    def test_truncated_and_big_endian_elf_are_refused_before_signing(self):
        for data in (b'\x7fELF', elf(2, 183)[:19], elf(2, 183, 2)):
            with self.subTest(data=data):
                self.build(data, 'remarkable-paper-pure', False)

    def test_shared_scripts_remain_portable(self):
        for platform in ('remarkable-1', 'remarkable-paper-pure'):
            with self.subTest(platform=platform):
                self.build(b'#!/bin/sh\nexit 0\n', platform, True)


if __name__ == '__main__':
    unittest.main()

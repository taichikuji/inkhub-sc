#!/usr/bin/env python3
"""Exercise the real RAM receiver against temporary regular files only."""
import pathlib
import subprocess
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]

class Receive(unittest.TestCase):
    def test_protocol(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            binary = root / 'receive'
            subprocess.run(['cc', '-Wall', '-Wextra', '-Werror',
                            str(ROOT/'mainline/phase2/install/receive.c'), '-o', str(binary)], check=True)
            def run(data, folder):
                folder.mkdir()
                return subprocess.run([str(binary), str(folder)], input=data, capture_output=True, timeout=5)
            payload = bytes(range(256))*400
            valid = run(b'PUT bundle '+str(len(payload)).encode()+b'\n'+payload+b'END\n', root/'valid')
            self.assertEqual(valid.returncode, 0, valid.stderr)
            self.assertEqual(valid.stdout, b'READY\nSAVED\nDONE\n')
            self.assertEqual((root/'valid/release.tar').read_bytes(), payload)
            for i, message in enumerate([b'PUT ../escape 1\nx', b'PUT manifest -1\n',
                    b'PUT manifest 0\n', b'PUT signature 16385\n', b'PUT bundle 999999999999999999999\n',
                    b'PUT manifest 1 extra\nx', b'PUT manifest 10\nshort', b'X'*200+b'\n']):
                folder = root/str(i)
                result = run(message, folder)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(list(folder.iterdir()), [], (message, result.stdout))
            stale = root/'stale'; stale.mkdir()
            (stale/'incoming.part').write_bytes(b'keep')
            result = subprocess.run([str(binary), str(stale)], input=b'PUT manifest 1\nx', capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual((stale/'incoming.part').read_bytes(), b'keep')

if __name__ == '__main__': unittest.main()

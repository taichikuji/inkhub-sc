import json
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]

class Protocol(unittest.TestCase):
    def test_bounded_protocol_cannot_invoke_writes(self):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory)/'proof'
            subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-o', str(binary),
                str(ROOT/'mainline/phase2/install/serial-proof.c')], check=True)
            result = subprocess.run([str(binary), '--stdio'], input=b'HELLO\nPING\nINSTALL\n'+b'x'*300+b'\nPING\nHELLO\0\n', capture_output=True, check=True)
            replies = [json.loads(line) for line in result.stdout.splitlines()]
            self.assertEqual(replies[0]['writes'], False)
            self.assertEqual(replies[1], {'pong': True})
            self.assertEqual(replies[2], {'error': 'unsupported-command'})
            self.assertEqual(replies[3], {'error': 'line-too-long'})
            self.assertEqual(replies[4], {'pong': True})
            self.assertEqual(replies[5], {'error': 'line-too-long'})

if __name__ == '__main__': unittest.main()

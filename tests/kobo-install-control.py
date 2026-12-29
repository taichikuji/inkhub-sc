#!/usr/bin/env python3
"""Controller state tests. The worker is a fixture; no mounts or devices."""
from pathlib import Path
import select
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]

class Control(unittest.TestCase):
    def test_states(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            worker = root/'worker'
            worker.write_text('#!/bin/sh\ncase "$1" in\nreceive) echo RECEIVING; read -r line; [ "$line" = END ] || exit 1; echo DONE;;\ninstall) sleep 0.1; exit 0;;\nesac\n')
            worker.chmod(0o755)
            binary = root/'control'
            subprocess.run(['cc', '-Wall', '-Wextra', '-Werror',
                f'-DWORKER="{worker}"', f'-DINSTALL_LOG="{root}/log"',
                str(ROOT/'mainline/phase2/install/control.c'), '-o', str(binary)], check=True)
            with subprocess.Popen([str(binary), '--stdio'], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, bufsize=0) as process:
                def line():
                    self.assertTrue(select.select([process.stdout], [], [], 3)[0], 'response timed out')
                    return process.stdout.readline().decode().strip()
                def send(command):
                    process.stdin.write((command+'\n').encode())
                    return line()
                self.assertIn('"protocol":2', send('HELLO'))
                self.assertEqual(send('INSTALL'), 'ERROR command-or-state')
                self.assertEqual(send('REBOOT'), 'ERROR command-or-state')
                self.assertEqual(send('RECEIVE'), 'RECEIVING')
                self.assertEqual(send('END'), 'DONE')
                self.assertEqual(send('STATUS'), '{"state":"received"}')
                self.assertEqual(send('INSTALL'), 'INSTALLING')
                self.assertEqual(send('INSTALL'), 'ERROR command-or-state')
                time.sleep(.2)
                self.assertEqual(send('STATUS'), '{"state":"installed"}')
                self.assertEqual(send('RECEIVE'), 'ERROR command-or-state')
                self.assertEqual(send('X'*200), 'ERROR line')
                self.assertIn('"protocol":2', send('HELLO'))
                process.stdin.close()
                self.assertEqual(process.wait(timeout=3), 0)

if __name__ == '__main__': unittest.main()

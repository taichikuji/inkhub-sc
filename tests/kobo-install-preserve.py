#!/usr/bin/env python3
"""RAM state preservation uses a temporary source but a canonical restore root."""
from pathlib import Path
import os
import re
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]

class Preserve(unittest.TestCase):
    def test_canonical_restore_and_failed_copy(self):
        script = (ROOT/'mainline/rootfs/usr/sbin/libra2-update').read_text()
        function = re.search(r'^preserve_caches\(\) \{.*?^\}', script, re.M|re.S).group()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old = root/'old/var/lib/libra2'
            old.mkdir(parents=True)
            (old/'preferences').write_text('keep my settings')
            harness = r'''
set -eu
APPLY_PRESERVE_DIR="$FIXTURE/preserved"
APPLY_STATE_ROOT="$FIXTURE/old/var/lib/libra2"
STAGE_DIR="$FIXTURE"
PRESERVE_FORMAT=1
APPLY_BUILD=1122
APPLY_VERSION=0.9.0-beta.1
apply_log() { :; }
mode_of() { echo 644; }
size_bytes() { wc -c <"$1" | tr -d ' '; }
mb_of() { echo 1; }
if [ "${FAIL_COPY:-0}" = 1 ]; then cp() { return 1; }; fi
'''+function+'\npreserve_caches\nprintf "%s" "${PRESERVED_MB}"\n'
            env = {**os.environ, 'FIXTURE': str(root), 'APPLY_RAM_INSTALL': '1'}
            result = subprocess.run(['sh'], input=harness, text=True, capture_output=True, env=env, timeout=5)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, '1')
            manifest = (root/'preserved/manifest').read_text()
            self.assertIn('root\t/var/lib/libra2\n', manifest)
            self.assertIn('end\t1\t16\n', manifest)
            self.assertEqual((root/'preserved/tree/preferences').read_text(), 'keep my settings')
            result = subprocess.run(['sh'], input=harness, text=True, capture_output=True,
                                    env={**env, 'FAIL_COPY': '1'}, timeout=5)
            self.assertEqual(result.stdout, '')
            self.assertFalse((root/'preserved/manifest').exists())

if __name__ == '__main__': unittest.main()

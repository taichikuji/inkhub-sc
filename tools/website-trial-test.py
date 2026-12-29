#!/usr/bin/env python3
"""Exercise the real trial shell against a fake service manager and package worker."""
import os
import pathlib
import subprocess
import tempfile
import unittest

TOOLS = pathlib.Path(__file__).resolve().parent
FAKE = '''#!/usr/bin/env python3
import os, pathlib, sys
r=pathlib.Path(os.environ['INKHUB_TRIAL_ROOT'])
a=sys.argv[1:]; name=pathlib.Path(sys.argv[0]).name
with (r/'calls').open('a') as f: f.write(name+' '+' '.join(a)+'\\n')
if name=='flock': sys.exit(0)
if name=='sleep': sys.exit(0)
if name=='systemctl':
    if a==['start','inkhub.service']:
        (r/'active').touch(); (r/'run/package-ready').write_text('ready')
    if a==['stop','inkhub.service']: (r/'active').unlink(missing_ok=True)
    if a[:1]==['is-active']: sys.exit(0 if (r/'active').exists() else 1)
if name=='package-worker':
    if a[0]=='activate':
        (r/'packages/pending.json').write_text('pending')
        if os.environ.get('FAIL_ACTIVATE'): sys.exit(1)
    if a[0] in ('commit','recover'): (r/'packages/pending.json').unlink(missing_ok=True)
'''


class Trial(unittest.TestCase):
    def run_trial(self, decision='', pending=False, fail=False, finish=False, owned=False):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            for d in ('startup', 'packages', 'run/website-ab12', 'fakebin', 'sysrun'):
                (root/d).mkdir(parents=True)
            for name in ('systemctl', 'flock', 'sleep'):
                path = root/'fakebin'/name
                path.write_text(FAKE); path.chmod(0o755)
            worker = root/'startup/package-worker'
            worker.write_text(FAKE); worker.chmod(0o755)
            (root/'model').write_text('reMarkable 2.0\0')
            (root/'active').touch()
            (root/'packages/result').write_text('Old failed update message')
            (root/'run/website-ab12/decision').write_text(decision)
            if pending: (root/'packages/pending.json').write_text('unrelated')
            if owned: (root/'run/website-ab12/owned').touch()
            env = dict(os.environ, PATH=f'{root}/fakebin:'+os.environ['PATH'],
                       INKHUB_TRIAL_ROOT=str(root), INKHUB_TRIAL_RUN=str(root/'sysrun'),
                       INKHUB_MODEL_FILE=str(root/'model'))
            if fail: env['FAIL_ACTIVATE']='1'
            script = 'website-trial-finish.sh' if finish else 'website-trial.sh'
            args = ['ab12'] if finish else ['runtime-inkhub-123', 'ab12']
            result = subprocess.run(['sh', str(TOOLS/'remarkable-startup'/script), *args],
                                    env=env, capture_output=True, timeout=60)
            status = root/'run/website-ab12/status'
            if status.exists() and status.read_text().strip() == 'installed':
                self.assertEqual((root/'packages/result').read_text(), 'Update installed.\n')
            return (result.returncode, status.read_text().strip() if status.exists() else '',
                    (root/'calls').read_text(), (root/'packages/pending.json').exists())

    def test_install_is_explicit(self):
        code, state, calls, pending = self.run_trial('install')
        self.assertEqual((code, state, pending), (0, 'installed', False))
        self.assertIn('package-worker commit', calls)
        self.assertNotIn('package-worker recover', calls)

    def test_return_restores(self):
        _, state, calls, pending = self.run_trial('restore')
        self.assertEqual((state, pending), ('restored', False))
        self.assertIn('package-worker recover', calls)
        self.assertNotIn('package-worker commit', calls)

    def test_timeout_restores(self):
        _, state, calls, pending = self.run_trial()
        self.assertEqual((state, pending), ('restored', False))
        self.assertEqual(calls.count('sleep 1\n'), 600)
        self.assertNotIn('package-worker commit', calls)

    def test_partial_activation_restores(self):
        code, state, calls, pending = self.run_trial(fail=True)
        self.assertEqual((code, state, pending), (1, 'restored', False))
        self.assertIn('package-worker recover', calls)

    def test_existing_transaction_is_not_ours(self):
        for finish in (False, True):
            _, _, calls, pending = self.run_trial(pending=True, finish=finish)
            self.assertTrue(pending)
            self.assertNotIn('package-worker', calls)
            self.assertNotIn('systemctl stop', calls)

    def test_killed_trial_backstop(self):
        _, state, calls, pending = self.run_trial(pending=True, finish=True, owned=True)
        self.assertEqual((state, pending), ('restored', False))
        self.assertIn('package-worker recover', calls)


if __name__ == '__main__': unittest.main()

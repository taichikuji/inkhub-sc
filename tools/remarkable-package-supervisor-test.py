#!/usr/bin/env python3
"""Check update supervision with disposable files and mocked system services."""
import os
import pathlib
import subprocess
import tempfile

SOURCE = pathlib.Path(__file__).with_name('remarkable-startup')/'package-apply.sh'


def check(kind, failure, model='reMarkable 1.0'):
    with tempfile.TemporaryDirectory(prefix='inkhub-supervisor-') as tmp:
        root = pathlib.Path(tmp)
        for name in ('startup', 'packages', 'run', 'mockbin'):
            (root/name).mkdir()
        script = SOURCE.read_text().replace('root=/home/root/inkhub-dev', f'root={root}')
        (root/'model').write_text(model)
        script = script.replace('/run/systemd/system', str(root/'units')).replace('/run/inkhub-package-trial', str(root/'trial'))
        (root/'apply.sh').write_text(script)
        worker = root/'startup/package-worker'
        worker.write_text('''#!/bin/sh
set -eu
printf '%s\\n' "$1" >> "$TEST_ROOT/worker.log"
case "$1" in
 activate) printf 'pending' > "$TEST_ROOT/packages/pending.json"; if [ "$FAIL" = signal ]; then kill -TERM "$PPID"; fi; [ "$FAIL" != activate ] ;;
 commit) [ "$FAIL" != commit ]; rm "$TEST_ROOT/packages/pending.json" ;;
 recover) rm -f "$TEST_ROOT/packages/pending.json" ;;
esac
''')
        worker.chmod(0o755)
        systemctl = root/'mockbin/systemctl'
        systemctl.write_text('''#!/bin/sh
printf '%s\\n' "$*" >> "$TEST_ROOT/system.log"
case "$1 $2" in
 'show inkhub-stock-recovery.service') printf '%s\\n' "$TEST_ROOT/units/inkhub-stock-recovery.service.d/package-trial.conf" ;;
 'start inkhub.service') [ "$FAIL" = startup ] || printf ready > "$TEST_ROOT/run/package-ready" ;;
esac
exit 0
''')
        systemctl.chmod(0o755)
        for name in ('sleep', 'flock'):
            p = root/'mockbin'/name
            p.write_text('#!/bin/sh\nexit 0\n')
            p.chmod(0o755)
        env = dict(os.environ, TEST_ROOT=str(root), FAIL=failure, INKHUB_MODEL_FILE=str(root/'model'), PATH=str(root/'mockbin')+':'+os.environ['PATH'])
        result = subprocess.run(['sh', str(root/'apply.sh'), kind, '123-456'], env=env, capture_output=True, text=True)
        success = failure == ''
        assert (result.returncode == 0) == success, (failure, result.stderr)
        assert (root/'run/package-result-123-456').read_text().strip() == ('success' if success else 'failed')
        assert not (root/'packages/pending.json').exists()
        if failure == 'startup':
            assert 'previous version was restored' in (root/'packages/result').read_text()
        assert not (root/'units/inkhub-stock-recovery.service.d/package-trial.conf').exists()
        log = (root/'system.log').read_text()
        assert 'stop inkhub-power.service' in log and 'start inkhub-power.service' in log
        workerlog = (root/'worker.log').read_text()
        assert ('recover' in workerlog) != success
        if kind.startswith('app-'):
            assert 'stop inkhub.service' not in log
        if model == 'reMarkable Tatsu':
            assert 'show inkhub-stock-recovery.service' not in log
        assert not (root/'trial').exists()
        print(f'{model}: {kind} {failure or "success"}: passed')


if __name__ == '__main__':
    for model in ('reMarkable 1.0', 'reMarkable 2.0', 'reMarkable Tatsu'):
        for kind in ('app-fixture-1', 'runtime-inkhub-1'):
            for failure in ('', 'activate', 'commit', 'signal') + (('startup',) if kind.startswith('runtime') else ()):
                check(kind, failure, model)

# A Type=oneshot supervisor is "activating" for its entire installation.
# An ordinary boot without that supervisor must recover an interrupted update.
if __name__ == '__main__':
    for state in ('active', 'activating', 'inactive', 'failed'):
        with tempfile.TemporaryDirectory(prefix='inkhub-startup-recovery-') as tmp:
            root = pathlib.Path(tmp)
            for name in ('bin', 'startup', 'packages', 'mockbin'):
                (root/name).mkdir()
            (root/'packages/pending.json').write_text('{}')
            (root/'build-epoch').write_text('1')
            for path, body in ((root/'startup/package-worker', 'printf recovered > "$TEST_ROOT/recovered"'),
                               (root/'bin/remarkable-session', 'printf started > "$TEST_ROOT/started"'),
                               (root/'mockbin/systemctl', f'printf "ActiveState={state}\\n"')):
                path.write_text('#!/bin/sh\n'+body+'\n')
                path.chmod(0o755)
            source = SOURCE.with_name('session.sh').read_text().replace('root=/home/root/inkhub-dev', f'root={root}')
            (root/'session.sh').write_text(source)
            subprocess.run(['sh', str(root/'session.sh')], check=True,
                           env=dict(os.environ, TEST_ROOT=str(root), INKHUB_REMARKABLE_ROOT=str(root), PATH=str(root/'mockbin')+':'+os.environ['PATH']))
            assert (root/'started').exists()
            assert (root/'recovered').exists() == (state not in ('active', 'activating'))
            print(f'startup {state}: passed')

#!/usr/bin/env python3
"""Private bench check: try, verify every runtime file, restore, try and commit.

Uses the same backend and tablet transaction as the browser helper. This is
runtime acceptance, not a replacement for fresh-install or browser acceptance.
"""
import argparse
import importlib.util
import json
from pathlib import Path
import time

spec = importlib.util.spec_from_file_location('helper', Path(__file__).with_name('remarkable-web-helper.py'))
helper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helper)


def wait(backend, wanted):
    deadline = time.monotonic() + 120
    while time.monotonic() < deadline:
        state = backend.status()
        if state == wanted:
            print(state, flush=True)
            return
        if state in ('failed', 'recovery-required'):
            raise RuntimeError(state)
        time.sleep(2)
    raise RuntimeError('Timed out waiting for ' + wanted + '; uncommitted trial retains its rollback timer')


def hashes(backend):
    # Filenames come from the locally verified, signed runtime package.
    import shlex
    paths = [helper.ROOT + '/' + entry['path'] for entry in backend.manifest['files']]
    result = backend.ssh('sha256sum ' + ' '.join(map(shlex.quote, paths)), timeout=120)
    return dict((name.removeprefix(helper.ROOT + '/'), digest)
                for digest, name in (line.split(None, 1) for line in result.splitlines()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--device', choices=helper.MODELS, required=True)
    parser.add_argument('--host', required=True)
    parser.add_argument('--ssh-config', type=Path, required=True)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--public-key', type=Path, required=True)
    parser.add_argument('--version', required=True)
    parser.add_argument('--report', type=Path, required=True)
    args = parser.parse_args()
    if args.report.exists():
        raise ValueError('Report already exists')
    args.sha256 = helper.digest(args.candidate)
    backend = helper.Backend(args)
    print(backend.preflight(), flush=True)
    before = hashes(backend)
    expected = {entry['path']: entry['sha256'] for entry in backend.manifest['files']}
    print(backend.start(), flush=True)
    wait(backend, 'trying')
    if hashes(backend) != expected:
        raise RuntimeError('Trial files differ; allow rollback')
    backend.decide('restore')
    wait(backend, 'restored')
    if hashes(backend) != before:
        raise RuntimeError('Restored files differ')
    print(backend.start(), flush=True)
    wait(backend, 'trying')
    if hashes(backend) != expected:
        raise RuntimeError('Second trial files differ; allow rollback')
    backend.decide('install')
    wait(backend, 'installed')
    if hashes(backend) != expected:
        raise RuntimeError('Installed files differ')
    backend.ssh('test ! -e ' + helper.ROOT + '/packages/pending.json; systemctl is-active --quiet inkhub.service')
    result = dict(device=args.device, version=args.version, build=backend.manifest['build'],
                  candidate_sha256=args.sha256, verified_files=len(expected),
                  trial=True, rollback=True, install=True,
                  scope='runtime backend only; browser, fresh install and reboot remain separate checks')
    with args.report.open('x') as stream:
        json.dump(result, stream, indent=2)
        stream.write('\n')
    print(json.dumps(result), flush=True)


if __name__ == '__main__':
    main()

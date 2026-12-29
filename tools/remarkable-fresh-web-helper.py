#!/usr/bin/env python3
"""Private reMarkable fresh-install acceptance helper; shared browser protocol."""
import argparse
import http.server
import importlib.util
import json
from pathlib import Path, PurePosixPath
import re
import secrets
import shlex
import shutil
import subprocess
import sys
import tempfile

TOOLS = Path(__file__).resolve().parent
WINDOWS = sys.platform == 'win32'


def module(name, file):
    spec = importlib.util.spec_from_file_location(name, TOOLS / file)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


web = module('web_helper', 'remarkable-web-helper.py')
kit = module('release_kit', 'remarkable-release-kit.py')


def verified_manifest_bytes(path, key, verifier):
    if not WINDOWS:
        # Preserve the macOS/Linux verifier invocation and behaviour.
        subprocess.run([verifier, '-Vm', str(path), '-p', str(key)],
                       stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=10)
        return path.read_bytes()
    # The official Windows Minisign uses narrow file arguments. Python opens
    # Unicode source paths and supplies a Unicode cwd via CreateProcessW; the
    # verifier only sees fixed ASCII filenames. Resolve the executable before
    # changing its cwd, never searching inside the temporary directory.
    executable = str(Path(verifier).resolve()) if Path(verifier).is_absolute() else shutil.which(verifier)
    if not executable:
        raise FileNotFoundError('Signature verifier not found')
    executable = str(Path(executable).resolve())
    raw = path.read_bytes()
    signature = path.with_name(path.name + '.minisig').read_bytes()
    public_key = key.read_bytes()
    with tempfile.TemporaryDirectory(prefix='inkhub-signature-') as temporary:
        staging = Path(temporary)
        (staging / 'manifest.json').write_bytes(raw)
        (staging / 'manifest.json.minisig').write_bytes(signature)
        (staging / 'release.pub').write_bytes(public_key)
        subprocess.run([executable, '-Vm', 'manifest.json', '-p', 'release.pub'],
                       cwd=staging, stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=10)
    # Parse the verified snapshot, not a second read of a mutable input path.
    return raw


def verified_manifest(path, key, device='remarkable-1', expected_version=None, *, verifier='minisign'):
    # Pin the requested release independently of the signed document. A valid
    # signature on an older candidate must not silently select that candidate.
    expected_version = web.release_version(expected_version)
    value = json.loads(verified_manifest_bytes(path, key, verifier))
    kit_device = 'remarkable-paper-pure' if device == 'paper-pure' else device
    if (value.get('schema'), value.get('kind'), value.get('device'), value.get('model'), value.get('version')) != (
            1, 'fresh-install-kit', kit_device, web.MODELS[device][0], expected_version):
        raise ValueError('Expected the signed ' + expected_version + ' candidate for the selected model')
    archive_name = value['archive']
    if (not isinstance(archive_name, str) or
            not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9._-]*\.tar\.gz', archive_name)):
        raise ValueError('Archive must be beside its manifest')
    archive = path.parent / archive_name
    if archive.stat().st_size != value['size'] or web.digest(archive) != value['sha256']:
        raise ValueError('Archive differs from the signed manifest')
    for entry in value['entries']:
        name = PurePosixPath(entry['path'])
        if name.is_absolute() or '..' in name.parts or str(name) != entry['path'] or not name.parts:
            raise ValueError('Unsafe manifest path')
        if any(ord(c) < 32 for c in str(name)):
            raise ValueError('Unsafe manifest path')
        if entry['type'] == 'symlink':
            target = PurePosixPath(entry['target'])
            depth = len(name.parts) - 1
            if target.is_absolute(): raise ValueError('Absolute link')
            for part in target.parts:
                depth += -1 if part == '..' else 1
                if depth < 0: raise ValueError('Escaping link')
        elif entry['type'] not in ('directory', 'file'):
            raise ValueError('Unsupported entry type')
    kit.verify_archive(archive, value['entries'])
    return value, archive


class Backend(web.Backend):
    fresh = True

    def __init__(self, args):
        self.args = args
        self.manifest, args.candidate = verified_manifest(
            args.manifest, args.public_key, args.device, getattr(args, 'version', None),
            verifier=getattr(args, 'verifier', 'minisign'))
        args.sha256 = self.manifest['sha256']
        if not re.fullmatch('[a-zA-Z0-9][a-zA-Z0-9_.-]*', args.host):
            raise ValueError('Use a configured SSH host alias')
        self.trial_started = False

    def preflight(self):
        facts = self.ssh("set -eu; tr -d '\\000' </proc/device-tree/model; echo; uname -m; "
                         "grep '^IMG_VERSION=' /etc/os-release; "
                         "systemctl is-active --quiet xochitl.service; "
                         f"test ! -e {web.ROOT}; test ! -L {web.ROOT}; "
                         "for base in /etc/systemd/system /usr/lib/systemd/system /run/systemd/system; do "
                         "for unit in inkhub.service inkhub-power.service inkhub-select.service inkhub-stock-recovery.service inkhub-paper-pure-boot.service; do "
                         'test ! -e "$base/$unit"; test ! -L "$base/$unit"; done; '
                         'test ! -e "$base/xochitl.service.d/90-inkhub.conf"; done')
        if facts.splitlines() != [*web.MODELS[self.args.device], 'IMG_VERSION="3.28.0.172"']:
            raise RuntimeError('Fresh test requires the verified stock model and firmware')
        available = int(self.ssh('df -k /home').splitlines()[-1].split()[-3]) * 1024
        size = sum(e['size'] for e in self.manifest['entries'] if e['type'] == 'file')
        if available < size + self.args.candidate.stat().st_size + 128*1024*1024:
            raise RuntimeError('Insufficient free space for transfer, extraction and recovery; nothing changed')
        return 'Stock device is ready. Try keeps stock startup unchanged until Install is confirmed.'

    def start(self):
        self.preflight()
        if web.digest(self.args.candidate) != self.args.sha256:
            raise RuntimeError('Candidate changed since pairing')
        self.nonce = secrets.token_hex(16)
        self.directory = '/home/root/inkhub-install-' + self.nonce
        self.ssh('umask 077; mkdir ' + self.directory)
        self.upload(self.args.candidate, 'candidate.tar.gz')
        self.upload(TOOLS / 'remarkable-startup/fresh-trial.sh', 'fresh-trial.sh')
        actual = self.ssh('sha256sum ' + self.directory + '/candidate.tar.gz').split()[0]
        if actual != self.args.sha256:
            raise RuntimeError('Transfer read-back checksum failed; stock remains running')
        # The entire tar's signature, inventory and path safety were verified
        # locally. Matching read-back bytes are extracted only into a new tree.
        self.ssh(f'set -eu; mkdir {web.ROOT}; tar -xzf {self.directory}/candidate.tar.gz '
                 f'--strip-components=1 -C {web.ROOT}', timeout=600)
        self.ssh(f'printf "starting\\n" > {self.directory}/status')
        command = ['systemd-run', '--unit=inkhub-fresh-trial-' + self.nonce, '--collect',
                   '--property=RuntimeMaxSec=900', '--property=TimeoutStopSec=60',
                   '--property=ExecStopPost=/bin/sh ' + self.directory + '/fresh-trial.sh ' + self.directory + ' finish',
                   '/bin/sh', self.directory + '/fresh-trial.sh', self.directory]
        self.trial_started = True
        self.ssh(shlex.join(command))
        return 'Starting temporary InkHub. A reboot or unconfirmed timeout returns to stock.'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--device', choices=web.MODELS, default='remarkable-1')
    parser.add_argument('--host', required=True)
    parser.add_argument('--ssh-config', type=Path, required=True)
    parser.add_argument('--manifest', type=Path, required=True)
    parser.add_argument('--public-key', type=Path, required=True)
    parser.add_argument('--version', help='Exact expected version; defaults to checkout VERSION')
    parser.add_argument('--origin', default='http://127.0.0.1:3108')
    parser.add_argument('--port', type=int, default=17641)
    args = parser.parse_args()
    if not re.fullmatch(r'http://127\.0\.0\.1:[0-9]{1,5}', args.origin):
        parser.error('Only an explicit local development origin is accepted')
    backend = Backend(args)
    server = http.server.ThreadingHTTPServer(('127.0.0.1', args.port), web.Handler)
    server.origin, server.session = args.origin, web.Session(backend)
    print('Fresh ' + args.device + ' acceptance helper. Pair within five minutes: ' + server.session.code, flush=True)
    server.serve_forever()


if __name__ == '__main__': main()

#!/usr/bin/env python3
"""Local-only beta upgrade helper. No passwords, arbitrary shell or fresh installs."""
import argparse
import hashlib
import http.server
import json
import pathlib
import re
import secrets
import shlex
import subprocess
import tarfile
import tempfile
import threading
import time

ROOT = '/home/root/inkhub-dev'
MODELS = {'remarkable-1': ('reMarkable 1.0', 'armv7l'),
          'remarkable-2': ('reMarkable 2.0', 'armv7l'),
          'paper-pure': ('reMarkable Tatsu', 'aarch64')}


def digest(path):
    with open(path, 'rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def release_version(expected=None):
    if expected is None:
        expected = (pathlib.Path(__file__).resolve().parents[1] / 'VERSION').read_text().strip()
    if not isinstance(expected, str) or not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(?:[._+-][A-Za-z0-9._+-]+)?', expected):
        raise ValueError('Invalid expected release version')
    return expected


def verify_candidate(path, expected, key, device, expected_version=None):
    expected_version = release_version(expected_version)
    if not re.fullmatch('[0-9a-f]{64}', expected) or digest(path) != expected:
        raise ValueError('Candidate checksum does not match')
    with tarfile.open(path, 'r:') as archive:
        members = archive.getmembers()
        if len({m.name for m in members}) != len(members) or any(not m.isfile() for m in members):
            raise ValueError('Candidate contains duplicate names or non-files')
        meta = archive.getmember('manifest.json')
        sig = archive.getmember('manifest.minisig')
        if meta.size > 4*1024*1024 or sig.size > 4096:
            raise ValueError('Candidate metadata too large')
        with tempfile.TemporaryDirectory(prefix='inkhub-signature-') as tmp:
            metadata = pathlib.Path(tmp)/'manifest.json'
            signature = pathlib.Path(tmp)/'manifest.minisig'
            metadata.write_bytes(archive.extractfile(meta).read())
            signature.write_bytes(archive.extractfile(sig).read())
            subprocess.run(['minisign', '-Vm', str(metadata), '-x', str(signature), '-p', str(key)],
                           stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=10)
            raw = metadata.read_bytes()
            manifest = json.loads(raw)
        platform = 'remarkable-paper-pure' if device == 'paper-pure' else 'remarkable-1'
        if (manifest.get('platform'), manifest.get('kind'), manifest.get('id'), manifest.get('version')) != (
                platform, 'runtime', 'inkhub', expected_version):
            raise ValueError('Not the selected device’s requested runtime version')
        # The device worker independently verifies every payload file before activation.
        manifest['_key'] = f'runtime-inkhub-{manifest["build"]}-{hashlib.sha256(raw).hexdigest()[:16]}'
        return manifest


class Backend:
    def __init__(self, args):
        self.args = args
        self.manifest = verify_candidate(args.candidate, args.sha256, args.public_key,
                                         args.device, getattr(args, 'version', None))
        if not re.fullmatch('[a-zA-Z0-9][a-zA-Z0-9_.-]*', args.host):
            raise ValueError('Use a configured SSH host alias')
        self.nonce = secrets.token_hex(16)
        self.directory = f'{ROOT}/run/website-{self.nonce}'
        self.trial_started = False
        self.verified_archive = None

    def ssh(self, command, stream=None, timeout=30):
        result = subprocess.run(['ssh', '-F', str(self.args.ssh_config),
                                 '-oBatchMode=yes', '-oStrictHostKeyChecking=yes',
                                 '-oConnectTimeout=8', self.args.host, command],
                                stdin=stream or subprocess.DEVNULL, capture_output=True, timeout=timeout)
        if result.returncode:
            raise RuntimeError('Device operation failed: ' + result.stderr.decode(errors='replace')[-1000:])
        return result.stdout.decode().strip()

    def preflight(self):
        facts = self.ssh("set -eu; tr -d '\\000' </proc/device-tree/model; echo; uname -m; "
                         f"test -x {ROOT}/startup/package-worker; "
                         f"test ! -e {ROOT}/packages/pending.json; "
                         'systemctl is-active inkhub.service; '
                         "test \"$(systemctl show inkhub-package-apply.service -p ActiveState --value)\" != active")
        if facts.splitlines()[:2] != list(MODELS[self.args.device]):
            raise RuntimeError('Connected device is not the selected model and architecture')
        free_line = self.ssh('df -k /home').splitlines()[-1].split()
        available = int(free_line[-3])*1024
        payload = sum(item['size'] for item in self.manifest['files'])
        # Archive, extracted stage, replacement scratch, old backup and margin.
        # Deliberately conservative; the worker also checks exact live sizes.
        required = self.args.candidate.stat().st_size + 4*payload + 64*1024*1024
        if available < required:
            raise RuntimeError(f'Not enough free space for a safe trial: {available//1048576} MiB available; '
                               f'{required//1048576} MiB reserved for transfer and rollback. No files changed.')
        return 'Ready to try the beta on this existing InkHub installation.'

    def upload(self, source, name):
        with open(source, 'rb') as stream:
            self.ssh(f'umask 077; cat > {self.directory}/{name}', stream, timeout=600)

    def upload_candidate(self):
        # A second Try uses the exact archive already read back on this device.
        # Revalidate it before linking; every trial still runs package-worker check.
        previous = self.verified_archive
        if previous:
            valid = self.ssh(f'if test -f {previous} && test ! -L {previous}; then sha256sum {previous}; fi')
            if valid.split()[:1] == [self.args.sha256]:
                self.ssh(f'ln {previous} {self.directory}/candidate.tar')
                return
        self.upload(self.args.candidate, 'candidate.tar')

    def start(self):
        self.preflight()
        if digest(self.args.candidate) != self.args.sha256:
            raise RuntimeError('Candidate changed since pairing')
        self.nonce = secrets.token_hex(16)
        self.directory = f'{ROOT}/run/website-{self.nonce}'
        self.trial_started = False
        self.ssh(f'umask 077; mkdir {self.directory}')
        # Powerd's idle timer must not suspend midway through a large upload.
        # A tablet-side bounded service restores it even if the helper vanishes.
        guard = 'inkhub-website-transfer-'+self.nonce
        self.ssh(shlex.join(['systemd-run', '--unit='+guard, '--collect',
                             '--property=ExecStartPre=/bin/systemctl stop inkhub-power.service',
                             '--property=ExecStopPost=/bin/systemctl start inkhub-power.service',
                             '--property=RuntimeMaxSec=900', '/bin/sleep', '900']))
        try:
            self.upload_candidate()
            scripts = pathlib.Path(__file__).resolve().parent/'remarkable-startup'
            for name in ('website-trial.sh', 'website-trial-finish.sh'):
                self.upload(scripts/name, name)
            remote_hash = self.ssh(f'sha256sum {self.directory}/candidate.tar').split()[0]
            if remote_hash != self.args.sha256:
                raise RuntimeError('Uploaded candidate failed read-back checksum')
            self.verified_archive = self.directory + '/candidate.tar'
            checked = json.loads(self.ssh(f'{ROOT}/startup/package-worker check {self.directory}/candidate.tar', timeout=600))
            identity = checked.get('staged', '')
            if identity != self.manifest['_key']:
                raise RuntimeError('Verified package identity differs from candidate')
        finally:
            self.ssh('systemctl stop '+guard+'.service')
        command = ['systemd-run', '--unit=inkhub-package-apply', '--collect',
                   '--property=RuntimeMaxSec=900', '--property=TimeoutStopSec=60',
                   '--property=ExecStopPost=/bin/sh '+self.directory+'/website-trial-finish.sh '+self.nonce,
                   '/bin/sh', self.directory+'/website-trial.sh', identity, self.nonce]
        # Mark before dispatch: a lost SSH reply must not enable a second activation.
        self.trial_started = True
        self.ssh(shlex.join(command))
        return 'Starting the temporary beta. Keep USB connected.'

    def status(self):
        if not self.trial_started: return None
        value = self.ssh(f'cat {self.directory}/status')
        if value not in ('starting', 'trying', 'installed', 'restored', 'failed', 'recovery-required'):
            raise RuntimeError('Unrecognised trial state')
        return value

    def decide(self, decision):
        if self.status() != 'trying':
            raise RuntimeError('The device is not running an active trial')
        self.ssh(f'set -C; printf %s {decision} > {self.directory}/decision')
        return 'Waiting for the device to ' + ('keep the beta.' if decision == 'install' else 'restore the previous version.')


class Session:
    def __init__(self, backend):
        self.backend = backend
        self.code = secrets.token_urlsafe(18)
        self.expires = time.monotonic()+300
        self.token = None
        self.sequence = 0
        self.busy = False
        self.state = 'unpaired'
        self.message = 'Pair this computer to continue.'
        self.lock = threading.Lock()

    def request(self, path, body, authorization):
        with self.lock:
            if path == '/pair':
                if self.token or time.monotonic() > self.expires or not secrets.compare_digest(str(body.get('code', '')), self.code):
                    raise ValueError('Pairing code invalid, expired or already used')
                if body.get('device') != self.backend.args.device:
                    raise ValueError('Helper was started for a different device')
                self.token = secrets.token_urlsafe(32)
                self.expires = time.monotonic()+3600
                self.state = 'paired'
                return {'token': self.token, 'sequence': 0}
            if not self.token or time.monotonic() > self.expires or not secrets.compare_digest(authorization, 'Bearer '+self.token):
                raise ValueError('Pair with the helper first')
            if path == '/status':
                return {'state': self.state, 'message': self.message, 'busy': self.busy,
                        'sequence': self.sequence,
                        'device': self.backend.args.device, 'version': self.backend.manifest['version'],
                        'fresh': getattr(self.backend, 'fresh', False)}
            if path != '/action' or body.get('sequence') != self.sequence+1 or self.busy:
                raise ValueError('Operation out of order or already running')
            action = body.get('action')
            allowed = {'preflight': ('paired', 'ready', 'restored'), 'try': ('ready',),
                       'install': ('trying',), 'restore': ('trying',)}
            if self.state not in allowed.get(action, ()):
                raise ValueError('Action is not available in this state')
            self.sequence += 1
            self.busy = True
            self.message = {'preflight': 'Checking the connected device.',
                            'try': 'Transferring and verifying the signed beta. Keep USB connected.',
                            'install': 'Confirming installation on the device.',
                            'restore': 'Restoring the previous runtime.'}[action]
            threading.Thread(target=self.perform, args=(action,), daemon=True).start()
            return {'sequence': self.sequence}

    def perform(self, action):
        try:
            if action == 'preflight':
                message = self.backend.preflight(); state = 'ready'
            elif action == 'try':
                message = self.backend.start(); state = 'starting'
            else:
                message = self.backend.decide(action); state = 'deciding'
            with self.lock: self.state, self.message = state, message
            if action == 'try':
                while True:
                    time.sleep(2)
                    state = self.backend.status()
                    if state is None: continue
                    with self.lock:
                        if self.state != 'deciding' or state != 'trying': self.state = state
                        messages = {
                            'trying': 'Check the beta on the device. Install keeps it; Return or timeout restores the previous version.',
                            'installed': 'The device committed the beta runtime. Full release acceptance is still pending.',
                            'restored': 'The device restored the previous runtime.',
                            'failed': 'The trial failed. Inspect the device before trying again.',
                            'recovery-required': 'The device needs recovery inspection. Do not start another installation.',
                        }
                        if getattr(self.backend, 'fresh', False):
                            messages.update({
                                'trying': 'InkHub is running temporarily. Install makes it the default; Return, timeout or a reboot starts stock again.',
                                'installed': 'InkHub startup is installed. Restart to verify it; stock notebooks remain untouched.',
                                'restored': 'The stock reMarkable interface is running. Trial data has been preserved.',
                            })
                        if state in messages: self.message = messages[state]
                        if state == 'trying': self.busy = False
                    if state in ('installed', 'restored', 'failed', 'recovery-required'): break
        except Exception as error:
            with self.lock:
                self.state = 'error'
                self.message = str(error)+' Any unconfirmed trial will roll back on the device.'
        finally:
            with self.lock: self.busy = False


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_): pass  # Pairing codes and tokens never enter access logs.

    def trusted(self):
        return (self.headers.get('Host') == f'127.0.0.1:{self.server.server_port}' and
                self.headers.get('Origin') == self.server.origin)

    def reply(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        if self.trusted():
            self.send_header('Access-Control-Allow-Origin', self.server.origin)
            self.send_header('Access-Control-Allow-Methods', 'POST, OPTIONS')
            self.send_header('Access-Control-Allow-Headers', 'Authorization, Content-Type')
            self.send_header('Access-Control-Allow-Private-Network', 'true')
        self.send_header('Cache-Control', 'no-store')
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers(); self.wfile.write(data)

    def do_OPTIONS(self):
        self.reply(200 if self.trusted() else 403, {})

    def do_POST(self):
        if not self.trusted(): return self.reply(403, {'error': 'Origin or host refused'})
        try:
            length = int(self.headers.get('Content-Length', '0'))
            if not 0 < length <= 4096 or self.headers.get('Transfer-Encoding') or self.headers.get('Content-Type') != 'application/json':
                raise ValueError('Expected a small JSON request')
            self.connection.settimeout(5)
            body = json.loads(self.rfile.read(length))
            if not isinstance(body, dict): raise ValueError('Expected an object')
            result = self.server.session.request(self.path, body, self.headers.get('Authorization', ''))
            self.reply(200, result)
        except (ValueError, TimeoutError) as error:
            self.reply(400, {'error': str(error)})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--device', choices=MODELS, required=True)
    parser.add_argument('--host', required=True)
    parser.add_argument('--ssh-config', type=pathlib.Path, required=True)
    parser.add_argument('--candidate', type=pathlib.Path, required=True)
    parser.add_argument('--sha256', required=True)
    parser.add_argument('--public-key', type=pathlib.Path, required=True)
    parser.add_argument('--version', help='Exact expected version; defaults to checkout VERSION')
    parser.add_argument('--origin', default='http://127.0.0.1:3108')
    parser.add_argument('--port', type=int, default=17641)
    args = parser.parse_args()
    if not re.fullmatch(r'http://127\.0\.0\.1:[0-9]{1,5}', args.origin):
        parser.error('Beta helper accepts only an explicit loopback development origin')
    backend = Backend(args)
    server = http.server.ThreadingHTTPServer(('127.0.0.1', args.port), Handler)
    server.origin, server.session = args.origin, Session(backend)
    print(f'Beta helper for {args.device}. Pair within five minutes: {server.session.code}', flush=True)
    print('Existing InkHub only. Try writes rollback-protected runtime files; Install confirms them.', flush=True)
    server.serve_forever()


if __name__ == '__main__': main()

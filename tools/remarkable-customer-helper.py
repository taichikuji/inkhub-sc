#!/usr/bin/env python3
"""Customer-facing local entry point; requires an assembled, signed release kit.

The distributable bundles Python, minisign, these modules and the selected kit.
The browser receives a one-use pairing code, never the SSH password.
"""
import argparse
import http.server
import os
from pathlib import Path
import sys
import types

import importlib.util


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(filename))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


fresh = load('customer_fresh', 'remarkable-fresh-web-helper.py')
transport = load('customer_transport', 'remarkable-customer-ssh.py')
ORIGIN = 'https://einkhub.com'


class Backend(fresh.Backend):
    def __init__(self, args, connection):
        self.connection = connection
        super().__init__(args)

    def ssh(self, command, stream=None, timeout=30):
        return self.connection.run(command, stream, timeout)


def serve(backend):
    with http.server.ThreadingHTTPServer(('127.0.0.1', 17641), fresh.web.Handler) as server:
        server.origin = ORIGIN
        server.session = fresh.web.Session(backend)
        print('\nConnected. Leave this window open while using the installer.', flush=True)
        print('Open ' + ORIGIN + '/install/' + backend.args.device, flush=True)
        print('Pairing code (valid for five minutes): ' + server.session.code, flush=True)
        server.serve_forever()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--device', required=True, choices=fresh.web.MODELS)
    parsed = parser.parse_args()
    if not sys.stdin.isatty():
        parser.error('Open the InkHub installer in Terminal to connect securely.')
    root = Path(__file__).resolve().parents[1]
    # The packager pins this independently of the signed kit. Never let an
    # older signed manifest choose the version that we expect to install.
    version = fresh.web.release_version((root / 'VERSION').read_text().strip())
    args = types.SimpleNamespace(device=parsed.device, host='customer',
                                 manifest=root / 'release/manifest.json',
                                 public_key=root / 'release.pub', version=version)
    # Verify the selected kit before requesting access to the device.
    fresh.verified_manifest(args.manifest, args.public_key, args.device, version)
    # All models use the same USB IP; keep their trusted identities separate.
    # A replacement device of the same model still triggers a host-key warning.
    if sys.platform == 'darwin':
        state = Path.home() / 'Library/Application Support/InkHub Installer/SSH'
    elif sys.platform.startswith('linux'):
        configured = Path(os.environ.get('XDG_STATE_HOME', ''))
        base = configured if configured.is_absolute() else Path.home() / '.local/state'
        state = base / 'inkhub-installer/ssh'
    else:
        parser.error('This installer supports Apple silicon Mac and Linux.')
    state = state / parsed.device
    connection = transport.CustomerSSH(state)
    try:
        print('Connect only the reMarkable you want to install, using USB.')
        print('OpenSSH will ask you to confirm its identity and enter its SSH password.')
        print('Your password stays on this computer and is not saved by InkHub.')
        connection.connect()
        backend = Backend(args, connection)
        print(backend.preflight(), flush=True)
        serve(backend)
    finally:
        connection.close()


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        print('\nInstaller closed. An unconfirmed trial returns to stock automatically.')
    except Exception:
        # Third-party exception details can include local connection information.
        print('The installer could not continue. Check the device, USB connection and release files.', file=sys.stderr)
        sys.exit(1)

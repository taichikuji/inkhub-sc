#!/usr/bin/env python3
"""Local OpenSSH connection for a customer installer launched in Terminal.

The device password and first-use host-key confirmation belong to OpenSSH's
terminal, not to the website or the helper's HTTP protocol.
"""
from pathlib import Path
import os
import stat
import subprocess
import tempfile


class CustomerSSH:
    HOST = 'root@10.11.99.1'

    def __init__(self, state_directory):
        directory = Path(state_directory).expanduser()
        if directory.is_symlink():
            raise ValueError('SSH state directory must not be a symbolic link')
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        info = directory.stat()
        if info.st_uid != os.getuid() or stat.S_IMODE(info.st_mode) & 0o077:
            raise ValueError('SSH state directory must be private to your account')
        self.known_hosts = directory / 'known_hosts'
        # O_NOFOLLOW prevents an existing link from redirecting host-key storage.
        descriptor = os.open(self.known_hosts, os.O_CREAT | os.O_APPEND | os.O_WRONLY |
                             os.O_NOFOLLOW, 0o600)
        try:
            info = os.fstat(descriptor)
            if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid() or stat.S_IMODE(info.st_mode) & 0o077:
                raise ValueError('SSH host-key file must be private to your account')
        finally:
            os.close(descriptor)
        self.temporary = tempfile.TemporaryDirectory(prefix='inkhub-ssh-')
        self.socket = str(Path(self.temporary.name) / 'connection')
        self.connected = False

    def options(self):
        return ['/usr/bin/ssh', '-F', '/dev/null', '-S', self.socket,
                '-oConnectTimeout=10', '-oConnectionAttempts=1',
                '-oServerAliveInterval=15', '-oServerAliveCountMax=3',
                '-oClearAllForwardings=yes', '-oPermitLocalCommand=no',
                '-oForwardAgent=no', '-oForwardX11=no',
                '-oGlobalKnownHostsFile=/dev/null',
                # OpenSSH parses this option as a whitespace-separated list even
                # when subprocess passes it as one argv entry.
                '-oUserKnownHostsFile="' + str(self.known_hosts).replace('\\', '\\\\').replace('"', '\\"') + '"']

    def connect(self):
        if self.connected:
            raise RuntimeError('Already connected')
        # No pipes/capture here: only the user and OpenSSH handle credentials.
        # No key or agent is offered from the developer's environment.
        subprocess.run(self.options() + [
            '-M', '-N', '-f', '-oControlPersist=no',
            '-oStrictHostKeyChecking=ask', '-oBatchMode=no',
            '-oPreferredAuthentications=keyboard-interactive,password',
            '-oPubkeyAuthentication=no', '-oIdentityAgent=none',
            '-oNumberOfPasswordPrompts=3', self.HOST], check=True)
        self.connected = True

    def run(self, command, stream=None, timeout=30):
        if not self.connected:
            raise RuntimeError('Connect to the device first')
        # If the master disappeared, fail closed instead of opening a second
        # connection with different credentials or prompting from a web action.
        result = subprocess.run(self.options() + [
            '-oControlMaster=no', '-oBatchMode=yes',
            '-oStrictHostKeyChecking=yes', '-oProxyCommand=false',
            self.HOST, command], stdin=stream or subprocess.DEVNULL,
            capture_output=True, timeout=timeout)
        if result.returncode:
            raise RuntimeError('The device connection was interrupted. Reconnect in the local installer.')
        return result.stdout.decode().strip()

    def close(self):
        try:
            if self.connected:
                subprocess.run(self.options() + ['-O', 'exit', self.HOST],
                               stdin=subprocess.DEVNULL, capture_output=True, timeout=10)
        finally:
            self.connected = False
            self.temporary.cleanup()

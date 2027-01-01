"""Prompt locally. Send only SSID hex and the WPA2 key over pinned USB SSH."""
import getpass
import hashlib
import subprocess
import sys
import warnings


def payload(ssid, password):
    name = ssid.encode('utf-8')
    if not 1 <= len(name) <= 32 or not 8 <= len(password) <= 63 or not all(
            32 <= ord(ch) <= 126 for ch in password):
        raise ValueError('Expected a 1-32 byte SSID and an 8-63 printable ASCII WPA2 passphrase.')
    key = hashlib.pbkdf2_hmac('sha1', password.encode('ascii'), name, 4096, 32)
    return (name.hex()+'\n'+key.hex()+'\n').encode('ascii')


if __name__ == '__main__':
    if len(sys.argv) != 2 or not sys.stdin.isatty():
        sys.exit('Run python3 -B connect.py OWNER_KEY in a terminal after the USB status check.')
    warnings.simplefilter('error', getpass.GetPassWarning)
    try:
        data = payload(getpass.getpass('Own 2.4 GHz WPA2 network name (hidden): '),
                       getpass.getpass('WiFi passphrase (hidden): '))
    except (ValueError, EOFError, KeyboardInterrupt, getpass.GetPassWarning):
        sys.exit('Input cancelled or invalid. No data sent.')
    sys.exit(subprocess.run(['ssh', '-F', '/dev/null', '-T', '-o', 'IdentitiesOnly=yes',
                             '-o', 'StrictHostKeyChecking=yes', '-o', 'UserKnownHostsFile=./try.hosts',
                             '-i', sys.argv[1], 'root@192.168.2.2', 'link'], input=data).returncode)

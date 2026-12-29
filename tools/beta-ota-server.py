#!/usr/bin/env python3
"""Serve only a selected signed release to the local bench network.

No directory listings, uploads, backups, device commands or private keys.
The manifest is served unchanged; devices still verify its signature and hashes.
"""
import argparse
import hashlib
import http.server
import ipaddress
import json
from pathlib import Path
import subprocess
import urllib.parse

def release_files(root, key):
    root = root.resolve(strict=True)
    manifest = root/'manifest.json'
    subprocess.run(['minisign', '-Vm', str(manifest), '-p', str(key),
                    '-x', str(root/'manifest.json.minisig')], check=True, capture_output=True)
    data = json.loads(manifest.read_text())
    assets = data['artefacts']
    name = assets['bundle_name']
    if not name or Path(name).name != name or name.startswith('.'):
        raise ValueError('Invalid bundle name')
    bundle = root/name
    if bundle.resolve(strict=True).parent != root or not bundle.is_file():
        raise ValueError('Bundle must be in the selected release directory')
    with bundle.open('rb') as stream:
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    if bundle.stat().st_size != assets['bundle_size'] or digest != assets['bundle_sha256']:
        raise ValueError('Bundle does not match the signed manifest')
    return {p.name: p for p in (manifest, root/'manifest.json.minisig', bundle)}

def handler(files):
    class Release(http.server.BaseHTTPRequestHandler):
        def do_GET(self): self.serve(False)
        def do_HEAD(self): self.serve(True)
        def serve(self, head):
            peer = ipaddress.ip_address(self.client_address[0])
            if not (peer.is_private or peer.is_loopback):
                self.send_error(403); return
            url = urllib.parse.urlsplit(self.path)
            path = files.get(url.path.removeprefix('/')) if not url.query else None
            if path is None:
                self.send_error(404); return
            size = path.stat().st_size
            start, end, status = 0, size-1, 200
            value = self.headers.get('Range')
            if value:
                import re
                match = re.fullmatch(r'bytes=(\d+)-(\d*)', value)
                if not match:
                    self.send_error(416); return
                start = int(match[1]); end = min(int(match[2]), end) if match[2] else end
                if start > end or start >= size:
                    self.send_error(416); return
                status = 206
            self.send_response(status)
            self.send_header('Content-Type', 'application/octet-stream')
            self.send_header('Content-Length', str(end-start+1))
            self.send_header('Cache-Control', 'no-store')
            self.send_header('Accept-Ranges', 'bytes')
            if status == 206: self.send_header('Content-Range', f'bytes {start}-{end}/{size}')
            self.end_headers()
            if head: return
            try:
                with path.open('rb') as source:
                    source.seek(start); remaining = end-start+1
                    while remaining:
                        chunk = source.read(min(1048576, remaining))
                        if not chunk: break
                        self.wfile.write(chunk); remaining -= len(chunk)
            except (BrokenPipeError, ConnectionResetError): pass
    return Release

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('release', type=Path)
    parser.add_argument('--key', type=Path, required=True)
    parser.add_argument('--bind', required=True, help='This computer’s private Wi-Fi address')
    parser.add_argument('--port', type=int, default=3110)
    args = parser.parse_args()
    bind = ipaddress.ip_address(args.bind)
    if not (bind.is_private or bind.is_loopback) or bind.is_unspecified:
        parser.error('Bind to one explicit private or loopback address, not all interfaces')
    files = release_files(args.release, args.key)
    server = http.server.ThreadingHTTPServer((args.bind, args.port), handler(files))
    print(f'Signed test feed: http://{args.bind}:{args.port}/manifest.json', flush=True)
    server.serve_forever()

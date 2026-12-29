#!/usr/bin/env python3
"""Private, explicitly selected signed reMarkable OTA candidate, no directory access."""
import argparse
import http.server
import ipaddress
import json
from pathlib import Path
import sys

import importlib.util
spec = importlib.util.spec_from_file_location('helper', Path(__file__).with_name('remarkable-web-helper.py'))
helper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helper)

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('candidate', type=Path)
    p.add_argument('--sha256', required=True)
    p.add_argument('--key', type=Path, required=True)
    p.add_argument('--device', choices=helper.MODELS, required=True)
    p.add_argument('--bind', required=True)
    p.add_argument('--port', type=int, default=3112)
    a = p.parse_args()
    ip = ipaddress.IPv4Address(a.bind)
    if not ip.is_private or ip.is_unspecified: p.error('Use one private network address')
    manifest = helper.verify_candidate(a.candidate, a.sha256, a.key, a.device)
    feed = json.dumps(dict(schema=1, platform=manifest['platform'], build=manifest['build'],
        version=manifest['version'], size=a.candidate.stat().st_size,
        url=f'http://{a.bind}:{a.port}/candidate.inkhub')).encode()
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            peer = ipaddress.ip_address(self.client_address[0])
            if not peer.is_private: self.send_error(403); return
            if self.path == '/latest.json':
                self.send_response(200); self.send_header('Content-Length', str(len(feed)))
                self.send_header('Content-Type', 'application/json'); self.end_headers(); self.wfile.write(feed)
            elif self.path == '/candidate.inkhub':
                self.send_response(200); self.send_header('Content-Length', str(a.candidate.stat().st_size))
                self.send_header('Content-Type', 'application/octet-stream'); self.end_headers()
                try:
                    with a.candidate.open('rb') as source:
                        while chunk := source.read(1024*1024): self.wfile.write(chunk)
                except (BrokenPipeError, ConnectionResetError): pass
            else: self.send_error(404)
    print(f'Private OTA listing: http://{a.bind}:{a.port}/latest.json', flush=True)
    http.server.ThreadingHTTPServer((a.bind, a.port), Handler).serve_forever()

if __name__ == '__main__': main()

#!/usr/bin/env python3
"""Run the OPDS helper against local TLS redirects; never contact public servers."""
import http.server
import os
from pathlib import Path
import ssl
import subprocess
import tempfile
import threading

REPO = Path(__file__).resolve().parents[2]
with tempfile.TemporaryDirectory(prefix='inkhub-opds-tls-') as scratch:
    root = Path(scratch)
    for name in ['server', 'untrusted']:
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes',
                        '-keyout', str(root/f'{name}.key'), '-out', str(root/f'{name}.crt'),
                        '-days', '1', '-subj', '/CN=localhost',
                        '-addext', 'subjectAltName=DNS:localhost'],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    hits = []

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            hits.append((self.server.server_port, self.path))
            if self.path in ['/secure', '/downgrade']:
                target = secure if self.path == '/secure' else plain
                scheme = 'https' if self.path == '/secure' else 'http'
                self.send_response(302)
                self.send_header('Location', f'{scheme}://localhost:{target.server_port}/body')
                self.end_headers()
            else:
                body = b'complete catalogue or book'
                self.send_response(200)
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)

    plain = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    secure = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(root/'server.crt', root/'server.key')
    secure.socket = context.wrap_socket(secure.socket, server_side=True)
    for server in [plain, secure]:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    (root/'route').write_text('Iface Destination Gateway Flags RefCnt Use Metric Mask MTU Window IRTT\nlo 00000000 0100007F 0003 0 0 0 00000000 0 0 0\n')
    env = dict(os.environ, LIBRA2_OPDS_LAYOUT=str(REPO/'layout.conf'),
               LIBRA2_OPDS_ROUTE=str(root/'route'), LIBRA2_OPDS_CA_BUNDLE=str(root/'server.crt'),
               LIBRA2_OPDS_PROGRESS_SECONDS='0.05', LIBRA2_OPDS_FEED_TIMEOUT='5',
               LIBRA2_OPDS_CONNECT_TIMEOUT='5', NO_PROXY='*', no_proxy='*')
    count = 0
    try:
        for verb in ['fetch', 'download']:
            for path, scheme, server, succeeds, trusted in [
                ('/body', 'https', secure, True, True),
                ('/secure', 'https', secure, True, True),
                ('/downgrade', 'https', secure, False, True),
                ('/body', 'https', secure, False, False),
                ('/body', 'http', plain, True, True),
            ]:
                hits.clear()
                dest = root/f'result-{count}'
                this_env = dict(env, LIBRA2_OPDS_CA_BUNDLE=str(root/('server.crt' if trusted else 'untrusted.crt')))
                result = subprocess.run(['sh', str(REPO/'mainline/rootfs/usr/sbin/libra2-opds'),
                                         verb, f'{scheme}://localhost:{server.server_port}{path}', str(dest)],
                                        env=this_env, capture_output=True, text=True, timeout=15)
                assert (result.returncode == 0) == succeeds, (verb, path, result.stderr)
                assert dest.exists() == succeeds, (verb, path, 'destination publication')
                assert not Path(str(dest)+'.part').exists(), 'partial file left behind'
                if succeeds:
                    assert dest.read_bytes() == b'complete catalogue or book'
                if path == '/downgrade':
                    assert not any(port == plain.server_port for port, _ in hits), 'cleartext server was contacted'
                if not trusted:
                    assert not hits, 'untrusted TLS server received an HTTP request'
                count += 1
        print(f'OPDS TLS: {count} real helper cases passed, including no cleartext contact on downgrade')
    finally:
        for server in [plain, secure]:
            server.shutdown()
            server.server_close()

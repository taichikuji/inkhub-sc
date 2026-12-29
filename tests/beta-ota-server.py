#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import tempfile
import threading
import unittest
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('ota', ROOT/'tools/beta-ota-server.py')
ota = importlib.util.module_from_spec(spec); spec.loader.exec_module(ota)

class Server(unittest.TestCase):
    def test_only_allowlisted_files_and_ranges(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'manifest.json'; path.write_bytes(b'0123456789')
            server = ota.http.server.ThreadingHTTPServer(('127.0.0.1', 0), ota.handler({'manifest.json': path}))
            thread = threading.Thread(target=server.serve_forever); thread.start()
            url = f'http://127.0.0.1:{server.server_port}'
            try:
                with urllib.request.urlopen(url+'/manifest.json') as response:
                    self.assertEqual(response.read(), b'0123456789')
                request = urllib.request.Request(url+'/manifest.json', headers={'Range': 'bytes=3-6'})
                with urllib.request.urlopen(request) as response:
                    self.assertEqual(response.status, 206); self.assertEqual(response.read(), b'3456')
                for target in ['/', '/private.key', '/../manifest.json', '/manifest.json?other=1']:
                    with self.assertRaises(urllib.error.HTTPError) as raised:
                        urllib.request.urlopen(url+target)
                    self.assertEqual(raised.exception.code, 404)
            finally:
                server.shutdown(); thread.join(); server.server_close()

if __name__ == '__main__': unittest.main()

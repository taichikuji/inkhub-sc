#!/usr/bin/env python3
"""Real temporary signatures and local HTTPS; no release keys or devices."""
import hashlib
import http.server
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import ssl
import subprocess
import sys
import tarfile
import tempfile
import threading
import unittest
from unittest.mock import patch
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]


def module(name, filename):
    spec = importlib.util.spec_from_file_location(name, ROOT / 'tools' / filename)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


feed = module('ota_feed', 'remarkable-ota-feed.py')
builder = module('package_builder', 'remarkable-package.py')


class Feed(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not shutil.which('minisign') or not shutil.which('openssl'):
            raise RuntimeError('Tests require minisign and openssl; signature checks must not be skipped')
        cls.temp = tempfile.TemporaryDirectory(prefix='inkhub-ota-test-')
        cls.root = Path(cls.temp.name)
        cls.key, cls.pub = cls.root / 'secret.key', cls.root / 'public.key'
        subprocess.run(['minisign', '-G', '-W', '-s', str(cls.key), '-p', str(cls.pub)],
                       check=True, capture_output=True)
        cls.source = cls.root / 'source'
        (cls.source / 'bin').mkdir(parents=True)
        (cls.source / 'bin/remarkable-session').write_bytes(b'#!/bin/sh\nexit 0\n')
        (cls.source / 'bin/remarkable-session').chmod(0o755)
        cls.package = cls.root / 'release.inkhub'
        cls.manifest = builder.package(cls.source, cls.package, cls.key, 'runtime', 'inkhub',
                                       '1.0.0', 100, 'InkHub', 'Runtime fixture', 'Tools')

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def archive(self, manifest=None, transform=None):
        """Re-sign intentionally malformed manifests; keep payload mutations unsigned."""
        with tarfile.open(self.package, 'r:') as tar:
            members = [(m.name, tar.extractfile(m).read()) for m in tar]
        if manifest is not None:
            raw = manifest if isinstance(manifest, bytes) else json.dumps(manifest).encode()
            path = self.root / 'manifest.json'
            path.write_bytes(raw)
            subprocess.run(['minisign', '-Sm', str(path), '-s', str(self.key), '-x',
                            str(self.root / 'signature')], check=True, capture_output=True)
            members[:2] = [('manifest.json', raw), ('manifest.minisig', (self.root / 'signature').read_bytes())]
        if transform:
            members = transform(members)
        output = self.root / 'mutated.inkhub'
        with tarfile.open(output, 'w', format=tarfile.USTAR_FORMAT) as tar:
            for name, raw in members:
                info = tarfile.TarInfo(name)
                info.size = len(raw)
                tar.addfile(info, io.BytesIO(raw))
        return output

    def test_real_signature_feed_and_both_armv7_devices(self):
        for device in ('remarkable-1', 'remarkable-2'):
            result = feed.make_feed(self.package, self.pub, device, 'https://updates.example/v100.inkhub')
            self.assertEqual(result, dict(schema=1, platform='remarkable-1', version='1.0.0',
                                         build=100, size=self.package.stat().st_size,
                                         url='https://updates.example/v100.inkhub'))
        with self.assertRaisesRegex(ValueError, 'selected device'):
            feed.verify_package(self.package, self.pub, 'remarkable-paper-pure')
        pure = self.archive(dict(self.manifest, platform='remarkable-paper-pure'))
        self.assertEqual(feed.verify_package(pure, self.pub, 'remarkable-paper-pure')['build'], 100)

    def test_tampering_missing_extra_duplicate_and_reordered_members(self):
        mutations = [lambda m: m[:2] + [(m[2][0], b'x' * len(m[2][1]))],
                     lambda m: m[:2], lambda m: m + [('payload/bin/extra', b'x')],
                     lambda m: m + m[2:], lambda m: [m[1], m[0], m[2]],
                     lambda m: [m[0], (m[1][0], b'bad signature'), m[2]]]
        for mutate in mutations:
            with self.subTest(mutate=mutate):
                with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                    feed.verify_package(self.archive(transform=mutate), self.pub, 'remarkable-1')

    def test_untrusted_signature(self):
        key, pub = self.root / 'other.key', self.root / 'other.pub'
        subprocess.run(['minisign', '-G', '-W', '-s', str(key), '-p', str(pub)],
                       check=True, capture_output=True)
        with self.assertRaises(subprocess.CalledProcessError):
            feed.verify_package(self.package, pub, 'remarkable-1')

    def test_worker_boundaries_even_when_manifest_is_signed(self):
        for path in ('startup/session.sh', 'preferences/ota-url', 'package-keys/primary.pub',
                     'apps/game/bin/app', '../bin/app', 'bin//app', 'bin/../app'):
            manifest = dict(self.manifest, files=[dict(self.manifest['files'][0], path=path)])
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, 'runtime path'):
                feed.verify_package(self.archive(manifest), self.pub, 'remarkable-1')
        for updates in ({'build': True}, {'build': 0}, {'build': 2**64}, {'schema': True},
                        {'kind': 'fresh-install-kit'}, {'version': 'x' * 41}, {'files': []}):
            with self.subTest(updates=updates), self.assertRaises(ValueError):
                feed.verify_package(self.archive(dict(self.manifest, **updates)), self.pub, 'remarkable-1')
        raw = json.dumps(self.manifest).replace('"build": 100', '"build": 100, "build": 101').encode()
        with self.assertRaisesRegex(ValueError, 'Duplicate JSON'):
            feed.verify_package(self.archive(raw), self.pub, 'remarkable-1')

    def test_tar_links_extensions_and_truncation_are_refused(self):
        for kind in (tarfile.SYMTYPE, tarfile.LNKTYPE, tarfile.DIRTYPE, tarfile.XHDTYPE):
            output = self.root / 'invalid.inkhub'
            info = tarfile.TarInfo('manifest.json')
            info.type = kind
            output.write_bytes(info.tobuf() + bytes(1024))
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                feed.verify_package(output, self.pub, 'remarkable-1')
        output.write_bytes(self.package.read_bytes()[:530])
        with self.assertRaises(ValueError):
            feed.verify_package(output, self.pub, 'remarkable-1')

    def test_sizes_modes_duplicate_and_conflicting_paths(self):
        entry = self.manifest['files'][0]
        cases = [[dict(entry, mode=0o4755)], [dict(entry, size=feed.MAX_PAYLOAD + 1)],
                 [entry, entry], [entry, dict(entry, path=entry['path'] + '/child')],
                 [dict(entry, sha256='x' * 64)]]
        for files in cases:
            with self.subTest(files=files), self.assertRaises(ValueError):
                feed.verify_package(self.archive(dict(self.manifest, files=files)), self.pub, 'remarkable-1')
        oversized = self.root / 'oversized.inkhub'
        with oversized.open('wb') as stream:
            stream.truncate(feed.MAX_ARCHIVE + 1)
        with self.assertRaisesRegex(ValueError, 'bounded regular archive'):
            feed.verify_package(oversized, self.pub, 'remarkable-1')
        info = tarfile.TarInfo('manifest.json')
        info.size = 1024 * 1024 + 1
        oversized.write_bytes(info.tobuf() + bytes(1024))
        with self.assertRaisesRegex(ValueError, 'worker limits'):
            feed.verify_package(oversized, self.pub, 'remarkable-1')

    def test_url_policy(self):
        for url in ('http://example.com/x', 'file:///x', 'https:///x', 'https://a@b/x',
                    'https://a/x\n', 'https://a/x#fragment', 'https://a\\b/x', 'https://a:bad/x'):
            with self.subTest(url=url), self.assertRaises(ValueError):
                feed.https_url(url)

    def test_cli_generates_once_and_does_not_overwrite(self):
        output = self.root / 'latest.json'
        args = [sys.executable, str(ROOT / 'tools/remarkable-ota-feed.py'), 'generate',
                str(self.package), str(output), '--public-key', str(self.pub),
                '--device', 'remarkable-2', '--package-url', 'https://updates.example/runtime.inkhub']
        subprocess.run(args, check=True, capture_output=True)
        raw = output.read_bytes()
        self.assertLessEqual(len(raw), 65536)
        self.assertNotEqual(subprocess.run(args, capture_output=True).returncode, 0)
        self.assertEqual(output.read_bytes(), raw)

    def test_direct_https_transport_and_redirect_refusal(self):
        cert, key = self.root / 'tls.crt', self.root / 'tls.key'
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes',
                        '-keyout', str(key), '-out', str(cert), '-days', '1', '-subj', '/CN=localhost',
                        '-addext', 'subjectAltName=DNS:localhost'], check=True, capture_output=True)
        requests = []
        bodies = {}

        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                requests.append(self.path)
                if self.path == '/redirect':
                    self.send_response(302)
                    self.send_header('Location', '/must-not-follow')
                    self.end_headers()
                    return
                self.send_response(404 if self.path == '/missing' else 200)
                if self.path == '/encoded':
                    self.send_header('Content-Encoding', 'gzip')
                self.end_headers()
                self.wfile.write(bodies.get(self.path, b'wrong' if self.path == '/corrupt' else b'abc'))

        server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cert, key)
        server.socket = context.wrap_socket(server.socket, server_side=True)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        original = urllib.request.build_opener
        trusted = ssl.create_default_context(cafile=str(cert))
        base = f'https://localhost:{server.server_port}'
        digest = hashlib.sha256(b'abc').hexdigest()
        try:
            with patch.object(feed.urllib.request, 'build_opener',
                              side_effect=lambda handler: original(urllib.request.HTTPSHandler(context=trusted), handler)):
                feed.check_download(base + '/good', 3, digest)
                for path, size in (('/redirect', 3), ('/corrupt', 5), ('/good', 2),
                                   ('/good', 4), ('/missing', 3), ('/encoded', 3)):
                    with self.subTest(path=path, size=size):
                        with self.assertRaises((ValueError, urllib.error.HTTPError)) as raised:
                            feed.check_download(base + path, size, digest)
                        if isinstance(raised.exception, urllib.error.HTTPError):
                            raised.exception.close()
            # Drive both actual CLI phases against the TLS server, including
            # the complete signed runtime rather than only a small byte fixture.
            listing = self.root / 'hosted.json'
            common = [sys.executable, str(ROOT / 'tools/remarkable-ota-feed.py')]
            options = ['--device', 'remarkable-2', '--public-key', str(self.pub)]
            subprocess.run(common + ['generate', str(self.package), str(listing)] + options
                           + ['--package-url', base + '/runtime.inkhub'], check=True, capture_output=True)
            bodies['/latest.json'] = listing.read_bytes()
            bodies['/runtime.inkhub'] = self.package.read_bytes()
            args = common + ['check', str(self.package), str(listing)] + options + ['--feed-url', base + '/latest.json']
            environment = dict(os.environ, SSL_CERT_FILE=str(cert))
            subprocess.run(args, env=environment, check=True, capture_output=True)
            bodies['/latest.json'] += b' '
            self.assertNotEqual(subprocess.run(args, env=environment, capture_output=True).returncode, 0)
            bodies['/latest.json'] = listing.read_bytes()
            for changes in ({'build': 101}, {'schema': True}, {'build': 100.0}):
                value = dict(json.loads(bodies['/latest.json']), **changes)
                listing.write_text(json.dumps(value))
                before = len(requests)
                self.assertNotEqual(subprocess.run(args, env=environment, capture_output=True).returncode, 0)
                self.assertEqual(len(requests), before, 'Reject inconsistent local metadata before fetching')
            self.assertNotIn('/must-not-follow', requests)
        finally:
            server.shutdown()
            server.server_close()
            thread.join()


if __name__ == '__main__':
    unittest.main()

#!/usr/bin/env python3
import http.client
import importlib.util
import json
import io
import pathlib
import threading
import tarfile
import tempfile
import time
import types
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('helper', pathlib.Path(__file__).with_name('remarkable-web-helper.py'))
helper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helper)


class Security(unittest.TestCase):
    def test_retry_reuses_only_an_archive_with_matching_readback(self):
        backend = helper.Backend.__new__(helper.Backend)
        backend.args = types.SimpleNamespace(sha256='a'*64, candidate='local.tar')
        backend.directory = helper.ROOT + '/run/website-new'
        backend.verified_archive = helper.ROOT + '/run/website-old/candidate.tar'
        with patch.object(backend, 'ssh', side_effect=['a'*64+'  candidate.tar', '']) as ssh, patch.object(backend, 'upload') as upload:
            backend.upload_candidate()
            upload.assert_not_called()
            self.assertTrue(ssh.call_args.args[0].startswith('ln '))
        for result in ('', 'b'*64+'  candidate.tar'):
            with patch.object(backend, 'ssh', return_value=result), patch.object(backend, 'upload') as upload:
                backend.upload_candidate()
                upload.assert_called_once_with('local.tar', 'candidate.tar')

    def test_runtime_release_pin_accepts_rc_and_rejects_old_candidate(self):
        with tempfile.TemporaryDirectory() as directory:
            candidate = pathlib.Path(directory) / 'runtime.tar'
            for version in ('1.0.0_RC', '0.9.0-beta.1'):
                raw = json.dumps({'platform': 'remarkable-paper-pure', 'kind': 'runtime',
                                  'id': 'inkhub', 'version': version, 'build': 10}).encode()
                with tarfile.open(candidate, 'w') as archive:
                    for name, data in [('manifest.json', raw), ('manifest.minisig', b'fixture')]:
                        entry = tarfile.TarInfo(name); entry.size = len(data)
                        archive.addfile(entry, io.BytesIO(data))
                with patch.object(helper.subprocess, 'run') as signature:
                    if version == '1.0.0_RC':
                        result = helper.verify_candidate(candidate, helper.digest(candidate), 'key.pub', 'paper-pure', '1.0.0_RC')
                        self.assertEqual(result['version'], version)
                    else:
                        with self.assertRaisesRegex(ValueError, 'requested runtime'):
                            helper.verify_candidate(candidate, helper.digest(candidate), 'key.pub', 'paper-pure', '1.0.0_RC')
                    signature.assert_called_once()

    def test_version_is_an_explicit_release_not_an_arbitrary_string(self):
        for value in ('latest', '', '../1.0.0', '1.0.0\n', None):
            if value is None:
                self.assertEqual(helper.release_version(), (pathlib.Path(__file__).resolve().parents[1] / 'VERSION').read_text().strip())
            else:
                with self.assertRaises(ValueError): helper.release_version(value)

    def setUp(self):
        self.backend = types.SimpleNamespace(args=types.SimpleNamespace(device='paper-pure'),
                                             manifest={'version': '0.9.0-beta.1'})
        self.session = helper.Session(self.backend)

    def pair(self):
        return self.session.request('/pair', {'device': 'paper-pure', 'code': self.session.code}, '')['token']

    def test_wrong_device_does_not_consume_code(self):
        with self.assertRaises(ValueError):
            self.session.request('/pair', {'device': 'remarkable-2', 'code': self.session.code}, '')
        self.assertTrue(self.pair())

    def test_code_is_one_use(self):
        self.pair()
        with self.assertRaises(ValueError): self.pair()

    def test_code_expires(self):
        self.session.expires = time.monotonic()-1
        with self.assertRaises(ValueError): self.pair()

    def test_resumed_token_reads_state_and_sequence_without_repairing_or_replaying(self):
        auth = 'Bearer '+self.pair()
        with patch.object(threading.Thread, 'start') as start:
            self.session.request('/action', {'action': 'preflight', 'sequence': 1}, auth)
            self.session.busy = False
            self.session.state = 'ready'
            status = self.session.request('/status', {}, auth)
            self.assertEqual(status['state'], 'ready')
            self.assertEqual(status['sequence'], 1)
            self.session.request('/action', {'action': 'try', 'sequence': 2}, auth)
            self.assertEqual(start.call_count, 2)
            with self.assertRaises(ValueError):
                self.session.request('/action', {'action': 'try', 'sequence': 2}, auth)
        with self.assertRaises(ValueError): self.pair()

    def test_token_required(self):
        self.pair()
        for token in ('', 'Bearer wrong'):
            with self.assertRaises(ValueError): self.session.request('/status', {}, token)

    def test_no_arbitrary_commands_or_replay(self):
        auth = 'Bearer '+self.pair()
        with self.assertRaises(ValueError): self.session.request('/action', {'action': 'shell', 'sequence': 1}, auth)
        with patch.object(threading.Thread, 'start'):
            self.session.request('/action', {'action': 'preflight', 'sequence': 1}, auth)
        self.session.busy = False
        with self.assertRaises(ValueError): self.session.request('/action', {'action': 'preflight', 'sequence': 1}, auth)

    def test_install_requires_trial(self):
        auth = 'Bearer '+self.pair()
        with self.assertRaises(ValueError): self.session.request('/action', {'action': 'install', 'sequence': 1}, auth)

    def test_low_space_refuses_before_upload(self):
        backend = helper.Backend.__new__(helper.Backend)
        backend.args = types.SimpleNamespace(device='paper-pure', candidate=types.SimpleNamespace(
            stat=lambda: types.SimpleNamespace(st_size=100)))
        backend.manifest = {'files': [{'size': 100}]}
        with patch.object(backend, 'ssh', side_effect=[
                'reMarkable Tatsu\naarch64\nactive',
                'Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/home 1000 900 100 90% /home']) as remote:
            with self.assertRaisesRegex(RuntimeError, 'Not enough free space'):
                backend.preflight()
            self.assertEqual(remote.call_count, 2)

    def test_restore_can_be_followed_by_another_checked_trial(self):
        auth = 'Bearer '+self.pair()
        self.session.state = 'restored'
        with patch.object(threading.Thread, 'start'):
            self.assertEqual(self.session.request('/action', {'action': 'preflight', 'sequence': 1}, auth), {'sequence': 1})

    def test_host_origin_and_payload_checks(self):
        server = helper.http.server.ThreadingHTTPServer(('127.0.0.1', 0), helper.Handler)
        server.origin = 'http://127.0.0.1:3108'
        server.session = self.session
        thread = threading.Thread(target=server.serve_forever, daemon=True); thread.start()
        try:
            def send(origin, host=None, content_type='application/json'):
                connection = http.client.HTTPConnection('127.0.0.1', server.server_port)
                headers = {'Origin': origin, 'Content-Type': content_type}
                if host: headers['Host'] = host
                connection.request('POST', '/pair', json.dumps({'device': 'paper-pure', 'code': self.session.code}), headers)
                response = connection.getresponse(); response.read(); connection.close()
                return response.status, response.getheader('Access-Control-Allow-Origin')
            self.assertEqual(send('https://evil.example'), (403, None))
            self.assertEqual(send(server.origin, 'evil.example'), (403, None))
            self.assertEqual(send(server.origin, content_type='text/plain')[0], 400)
            self.assertEqual(send(server.origin), (200, server.origin))
        finally:
            server.shutdown(); server.server_close(); thread.join()


if __name__ == '__main__': unittest.main()

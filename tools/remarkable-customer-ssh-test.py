#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('customer_ssh', Path(__file__).with_name('remarkable-customer-ssh.py'))
ssh = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ssh)


class CustomerTransport(unittest.TestCase):
    def test_openssh_preserves_spaces_in_host_key_path(self):
        with tempfile.TemporaryDirectory() as root:
            transport = ssh.CustomerSSH(Path(root) / 'Application Support' / 'SSH' / 'paper-pure')
            try:
                result = subprocess.run(transport.options() + ['-G', transport.HOST],
                                        capture_output=True, text=True, check=True)
                line = next(line for line in result.stdout.splitlines()
                            if line.startswith('userknownhostsfile '))
                self.assertEqual(line, 'userknownhostsfile ' + str(transport.known_hosts))
            finally: transport.close()

    def test_helper_separates_models_at_shared_usb_address(self):
        source = Path(__file__).with_name('remarkable-customer-helper.py').read_text()
        self.assertIn("/ parsed.device", source)

    def test_customer_helper_links_to_public_device_page(self):
        source = Path(__file__).with_name('remarkable-customer-helper.py').read_text()
        self.assertIn("ORIGIN = 'https://einkhub.com'", source)
        self.assertIn("print('Open ' + ORIGIN + '/install/' + backend.args.device", source)
        self.assertNotIn('/account/installer-test', source)

    def test_authentication_stays_in_terminal_without_agent_or_keys(self):
        with tempfile.TemporaryDirectory() as root:
            transport = ssh.CustomerSSH(Path(root) / 'state')
            try:
                with patch.object(ssh.subprocess, 'run') as run:
                    transport.connect()
                    args = run.call_args.args[0]
                    self.assertIn('-oStrictHostKeyChecking=ask', args)
                    self.assertIn('-oPubkeyAuthentication=no', args)
                    self.assertIn('-oIdentityAgent=none', args)
                    self.assertNotIn('capture_output', run.call_args.kwargs)
                    self.assertNotIn('input', run.call_args.kwargs)
            finally:
                with patch.object(ssh.subprocess, 'run'): transport.close()

    def test_lost_master_cannot_fall_back_to_a_new_connection(self):
        with tempfile.TemporaryDirectory() as root:
            transport = ssh.CustomerSSH(Path(root) / 'state')
            transport.connected = True
            try:
                with patch.object(ssh.subprocess, 'run', return_value=subprocess.CompletedProcess([], 255, b'', b'private diagnostic')) as run:
                    with self.assertRaisesRegex(RuntimeError, 'interrupted') as error:
                        transport.run('true')
                    self.assertNotIn('private diagnostic', str(error.exception))
                    self.assertIn('-oProxyCommand=false', run.call_args.args[0])
                    self.assertIn('-oBatchMode=yes', run.call_args.args[0])
            finally:
                with patch.object(ssh.subprocess, 'run'): transport.close()

    def test_refuses_shared_state_and_symlinks(self):
        with tempfile.TemporaryDirectory() as root:
            state = Path(root) / 'state'
            state.mkdir(mode=0o755)
            with self.assertRaisesRegex(ValueError, 'private'): ssh.CustomerSSH(state)
            state.chmod(0o700)
            (state / 'known_hosts').symlink_to(Path(root) / 'elsewhere')
            with self.assertRaises(OSError): ssh.CustomerSSH(state)
            linked = Path(root) / 'linked'
            linked.symlink_to(state)
            with self.assertRaisesRegex(ValueError, 'symbolic'): ssh.CustomerSSH(linked)

    def test_unconnected_commands_are_refused(self):
        with tempfile.TemporaryDirectory() as root:
            transport = ssh.CustomerSSH(Path(root) / 'state')
            try:
                with patch.object(ssh.subprocess, 'run') as run:
                    with self.assertRaisesRegex(RuntimeError, 'Connect'): transport.run('true')
                    run.assert_not_called()
            finally: transport.close()


if __name__ == '__main__': unittest.main()

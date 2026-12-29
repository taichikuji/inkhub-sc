import importlib.util
from pathlib import Path
import tempfile
import tarfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('kit', Path(__file__).resolve().parents[1] / 'tools/remarkable-release-kit.py')
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)


class Inventory(unittest.TestCase):
    def test_refreshes_helpers_and_preserves_board_service(self):
        for device in kit.MODELS:
            with self.subTest(device=device), tempfile.TemporaryDirectory() as d:
                root = Path(d)
                payload = root / 'payload'
                startup = root / 'tools/remarkable-startup'
                startup.mkdir(parents=True)
                (payload / 'startup').mkdir(parents=True)
                (payload / 'bin').mkdir()
                (payload / 'fonts').mkdir()
                noto = root / 'mainline/src/libra2-launcher2/libra2-ui/fonts/Noto-OFL.txt'
                noto.parent.mkdir(parents=True)
                noto.write_text('current Noto licence')
                (payload / 'fonts/Noto-OFL.txt').write_text('stale licence')
                weather = root / 'br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-weather'
                weather.parent.mkdir(parents=True)
                weather.write_bytes(b'current-weather')
                (payload / 'bin/libra2-weather').write_bytes(b'stale-weather')
                for name in ('session.sh', 'inkhub.service', 'inkhub-stock-recovery.service'):
                    (payload / 'startup' / name).write_text('stale')
                    (payload / 'startup' / name).chmod(0o644)
                    (startup / name).write_text('current-' + name)
                for suffix in ('pure', 'rm2'):
                    (startup / ('inkhub.service.' + suffix)).write_text(suffix)
                (startup / 'inkhub-stock-recovery.service.rm2').write_text('rm2-recovery')
                pure = device == 'remarkable-paper-pure'
                outputs = root / 'out' / ('paper-pure' if pure else 'remarkable1')
                outputs.mkdir(parents=True)
                for name in ('libra2-powerd', 'remarkable-power-request', 'libra2-orientd',
                             'remarkable-boot-key', 'remarkable-display-init', 'paper-pure-bridge'):
                    (outputs / name).write_bytes(b'current-helper')
                (payload / 'bin/paper-pure-bridge').write_bytes(b'stale-bridge')
                cargo = root / 'mainline/src/libra2-launcher2/target/armv7-unknown-linux-gnueabihf/fast'
                (cargo / 'examples').mkdir(parents=True)
                for name, relative in (('remarkable-boot-chooser', 'examples/remarkable-boot-chooser'),
                                       ('remarkable-touch-capture', 'remarkable-touch-capture')):
                    (cargo / relative).write_bytes(b'current-' + name.encode())
                    (payload / 'bin' / name).write_bytes(b'stale')
                worker = outputs / ('package-assets/package-worker' if pure else 'package-worker')
                worker.parent.mkdir(exist_ok=True)
                worker.write_bytes(b'current-worker')
                (root / 'out/remarkable2').mkdir(exist_ok=True)
                for name in ('remarkable-boot-touch', 'remarkable2-fb-neutral', 'remarkable-vendor-bridge'):
                    (root / 'out/remarkable2' / name).write_bytes(b'current-helper')
                if device == 'remarkable-2':
                    (payload / 'bin/remarkable-vendor-bridge').write_bytes(b'stale-vendor-bridge')
                target = 'aarch64-unknown-linux-gnu' if pure else 'armv7-unknown-linux-gnueabihf'
                binding = root / 'out/koreader' / target / 'libinkhub_koreader.so'
                binding.parent.mkdir(parents=True)
                binding.write_bytes(b'current-binding')
                (payload / 'app-assets/libra2-koreader/koreader/libs').mkdir(parents=True)
                with patch.object(kit, 'ROOT', root):
                    refreshed = kit.refresh_helpers(payload, device)
                expected = 'pure' if pure else 'rm2' if device == 'remarkable-2' else 'current-inkhub.service'
                self.assertEqual((payload / 'startup/inkhub.service').read_text(), expected)
                self.assertEqual((payload / 'startup/session.sh').read_text(), 'current-session.sh')
                self.assertEqual((payload / 'startup/package-worker').read_bytes(), b'current-worker')
                self.assertEqual((payload / 'bin/libra2-powerd').stat().st_mode & 0o777, 0o755)
                self.assertEqual((payload / 'fonts/Noto-OFL.txt').read_text(), 'current Noto licence')
                self.assertEqual((payload / 'fonts/Noto-OFL.txt').stat().st_mode & 0o777, 0o644)
                self.assertEqual((payload / 'bin/libra2-weather').read_bytes(), b'current-weather')
                for path, record in refreshed.items():
                    self.assertEqual(record['sha256'], kit.audit.digest(root / record['source']))
                    self.assertEqual(record['sha256'], kit.audit.digest(payload / path))
                if pure:
                    self.assertEqual((payload / 'bin/paper-pure-bridge').read_bytes(), b'current-helper')
                    (outputs / 'paper-pure-bridge').unlink()
                    with patch.object(kit, 'ROOT', root), self.assertRaisesRegex(ValueError, 'paper-pure-bridge'):
                        kit.refresh_helpers(payload, device)
                elif device == 'remarkable-2':
                    self.assertEqual((payload / 'bin/remarkable-vendor-bridge').read_bytes(), b'current-helper')
                    for name in ('remarkable-boot-chooser', 'remarkable-touch-capture'):
                        self.assertEqual((payload / 'bin' / name).read_bytes(), b'current-' + name.encode())
                    (cargo / 'examples/remarkable-boot-chooser').unlink()
                    with patch.object(kit, 'ROOT', root), self.assertRaisesRegex(ValueError, 'remarkable-boot-chooser'):
                        kit.refresh_helpers(payload, device)
                    (payload / 'bin/remarkable-boot-chooser').unlink()
                    (payload / 'bin/remarkable-touch-capture').unlink()
                    # Optional tools absent from this staging tree are not added.
                    with patch.object(kit, 'ROOT', root):
                        kit.refresh_helpers(payload, device)
                    self.assertFalse((payload / 'bin/remarkable-boot-chooser').exists())

    def test_records_bytes_mode_and_internal_link(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / 'bin').mkdir()
            (root / 'bin/app').write_bytes(b'example')
            (root / 'bin/app').chmod(0o755)
            (root / 'alias').symlink_to('bin/app')
            entries = {e['path']: e for e in kit.inventory(root)}
            self.assertEqual(entries['bin/app']['size'], 7)
            self.assertEqual(entries['bin/app']['mode'], 0o755)
            self.assertEqual(entries['alias']['target'], 'bin/app')

    def test_refuses_external_and_dangling_links(self):
        for target in ('/etc/passwd', '../elsewhere', 'missing'):
            with self.subTest(target=target), tempfile.TemporaryDirectory() as d:
                root = Path(d)
                (root / 'alias').symlink_to(target)
                with self.assertRaises(ValueError):
                    kit.inventory(root)

    def test_refuses_control_characters(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / 'bad\nname').write_text('x')
            with self.assertRaises(ValueError):
                kit.inventory(root)

    def test_archive_readback_detects_changed_bytes(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d) / 'payload'
            root.mkdir()
            (root / 'app').write_bytes(b'good')
            entries = kit.inventory(root)
            archive = Path(d) / 'candidate.tar.gz'
            with tarfile.open(archive, 'w:gz') as tar:
                tar.add(root / 'app', arcname='payload/app')
            kit.verify_archive(archive, entries)
            (root / 'app').write_bytes(b'evil')
            with tarfile.open(archive, 'w:gz') as tar:
                tar.add(root / 'app', arcname='payload/app')
            with self.assertRaises(ValueError):
                kit.verify_archive(archive, entries)


if __name__ == '__main__':
    unittest.main()

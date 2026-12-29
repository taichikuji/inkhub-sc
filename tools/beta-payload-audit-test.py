#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('audit', Path(__file__).with_name('beta-payload-audit.py'))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class Audit(unittest.TestCase):
    def test_kobo_checks_card_apps_and_calibre_not_just_p1(self):
        with tempfile.TemporaryDirectory() as directory:
            root, cards, binaries = (Path(directory) / x for x in ('p1', 'cards', 'built'))
            binaries.mkdir()
            for app in (*module.APPS, 'reader', 'listen', 'calibred', 'launcher2'):
                name = f'libra2-{app}'
                if app in ('calibred', 'launcher2'):
                    target = root / 'usr/bin' / name
                elif app in ('reader', 'files'):
                    target = root / 'apps' / app / name
                else:
                    target = cards / app / name
                target.parent.mkdir(parents=True, exist_ok=True)
                self.binary(target)
                self.binary(binaries / name)
            self.assertTrue(module.audit(root, binaries, 'kobo-libra2', cards)['passed'])
            self.assertFalse(module.audit(root, binaries, 'kobo-libra2')['passed'])
            (root / 'authorized_keys').touch()
            self.assertTrue(module.audit(root, binaries, 'kobo-libra2', cards)['passed'])
            (root / 'authorized_keys').write_text('a bench key')
            self.assertFalse(module.audit(root, binaries, 'kobo-libra2', cards)['passed'])
            (root / 'authorized_keys').unlink()
            approved = binaries / 'bench.pub'
            approved.write_text('ssh-ed25519 test-public-key\n')
            installed_key = root / 'root/.ssh/authorized_keys'
            installed_key.parent.mkdir(parents=True)
            installed_key.write_bytes(approved.read_bytes())
            self.assertFalse(module.audit(root, binaries, 'kobo-libra2', cards)['passed'])
            self.assertTrue(module.audit(root, binaries, 'kobo-libra2', cards, approved)['passed'])
            installed_key.write_text('different key\n')
            self.assertFalse(module.audit(root, binaries, 'kobo-libra2', cards, approved)['passed'])
            installed_key.unlink()
            (cards / 'localsend/libra2-localsend').unlink()
            self.assertIn('localsend', str(module.audit(root, binaries, 'kobo-libra2', cards)['errors']))
            self.binary(cards / 'localsend/libra2-localsend')
            (root / 'usr/bin/libra2-calibred').unlink()
            self.assertIn('calibred', str(module.audit(root, binaries, 'kobo-libra2', cards)['errors']))

    def test_missing_localsend_stale_and_wrong_arch_are_not_silent(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'payload'
            binaries = Path(directory) / 'built'
            (root / 'bin').mkdir(parents=True)
            binaries.mkdir()
            for name in (*module.APPS, 'reader', 'calibred'):
                self.binary(root / 'bin' / f'libra2-{name}')
                self.binary(binaries / f'libra2-{name}')
            self.binary(root / 'bin/remarkable-session')
            self.binary(binaries / 'remarkable-session')
            self.assertTrue(module.audit(root, binaries, 'remarkable-2')['passed'])
            (root / 'bin/libra2-localsend').unlink()
            self.assertIn('localsend', str(module.audit(root, binaries, 'remarkable-2')['errors']))
            self.binary(root / 'bin/libra2-localsend')
            (root / 'bin/libra2-reader').write_bytes(b'old')
            report = module.audit(root, binaries, 'remarkable-2')
            self.assertIn('Stale application', str(report['errors']))
            self.assertIn('architecture', str(report['errors']))
            self.binary(root / 'bin/libra2-reader')
            (root / 'panel.wbf').write_bytes(b'private')
            self.assertFalse(module.audit(root, binaries, 'remarkable-2')['passed'])
            self.assertFalse(module.audit(root, binaries, 'remarkable-paper-pure')['passed'])

    @staticmethod
    def binary(path):
        elf = bytearray(20)
        elf[:6] = b'\x7fELF\x01\x01'
        elf[18] = 40
        path.write_bytes(elf)
        path.chmod(0o755)


if __name__ == '__main__':
    unittest.main()

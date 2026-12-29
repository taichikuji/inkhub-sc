#!/usr/bin/env python3
"""Host-only wrapper, patch and staging contract tests. No tablet access."""
import importlib.util
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time
import unittest
import zipfile
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('assets',ROOT/'tools/remarkable-koreader-assets.py')
assets=importlib.util.module_from_spec(spec)
spec.loader.exec_module(assets)

class Contracts(unittest.TestCase):
    def test_real_package_trees_pass_the_normal_package_contract(self):
        pkg_spec=importlib.util.spec_from_file_location('package',ROOT/'tools/remarkable-package.py')
        pkg=importlib.util.module_from_spec(pkg_spec);pkg_spec.loader.exec_module(pkg)
        for arch,platform in [('aarch64','remarkable-paper-pure'),('armv7','remarkable-1')]:
            source=ROOT/f'out/koreader/package-{arch}'
            if not source.exists(): self.skipTest('Assemble the two package trees first')
            with tempfile.TemporaryDirectory(prefix='inkhub-ko-package-test-') as temp:
                temp=Path(temp)
                def test_signature(args,**kwargs):
                    self.assertEqual(args[0],'minisign')
                    Path(args[args.index('-x')+1]).write_text('TEST ONLY, NOT A VALID SIGNATURE\n')
                with patch.object(pkg.subprocess,'run',test_signature):
                    manifest=pkg.package(source,temp/'test-only.tar',temp/'unused-key','app','koreader',
                                         '2026.07.1',1,'KOReader','PDFs, comics and more formats','Reading',platform)
                self.assertGreater(len(manifest['files']),1000)
                self.assertTrue(any(f['path']=='apps/koreader/assets/koreader/COPYING' for f in manifest['files']))
                other='remarkable-1' if platform=='remarkable-paper-pure' else 'remarkable-paper-pure'
                with self.assertRaisesRegex(ValueError,'ELF architecture'):
                    pkg.package(source,temp/'wrong.tar',temp/'unused-key','app','koreader',
                                '2026.07.1',1,'KOReader','PDFs','Reading',other)

    def test_patch_context_is_exact(self):
        self.assertEqual(assets.replace('abc','b','B'),'aBc')
        with self.assertRaises(ValueError): assets.replace('abab','a','x')

    def test_supervised_devices_do_not_start_the_stock_sleep_monitor(self):
        for product, *_ in assets.RELEASES.values():
            archive=ROOT/f'out/downloads/koreader-{product}-{assets.VERSION}.zip'
            if not archive.exists(): self.skipTest('Pinned release archive not cached')
            with tempfile.TemporaryDirectory(prefix='inkhub-ko-device-test-') as scratch:
                tree=Path(scratch)
                with zipfile.ZipFile(archive) as source:
                    for rel in ['frontend/device/remarkable/device.lua', 'reader.lua',
                                'frontend/ui/elements/common_exit_menu_table.lua']:
                        dest=tree/rel;dest.parent.mkdir(parents=True,exist_ok=True)
                        dest.write_bytes(source.read('koreader/'+rel))
                (tree/'ffi').mkdir()
                assets.patch(tree)
                device=(tree/'frontend/device/remarkable/device.lua').read_text()
                self.assertEqual(device.count('self.input:open("fake_events")'),1)
                self.assertIn('if os.getenv("INKHUB_KOREADER") ~= "1" then\n'
                              '        self.input:open("fake_events")\n    end',device)

    def wrapper(self,body):
        scratch=tempfile.TemporaryDirectory(prefix='inkhub-ko-test-')
        self.addCleanup(scratch.cleanup)
        root=Path(scratch.name)
        ko=root/'assets/koreader';ko.mkdir(parents=True)
        (ko/'reader.lua').touch()
        (ko/'luajit').write_text('#!/bin/sh\n'+body)
        (ko/'luajit').chmod(0o755)
        env=dict(os.environ,LIBRA2_APP_DIR=str(root/'assets'),LIBRA2_DATA_DIR=str(root/'data'),
                 INKHUB_REMARKABLE_ROOT=str(root),LIBRA2_APP_READY_FILE=str(root/'ready'))
        return root,env

    def test_exit_codes_are_not_swallowed(self):
        for code in [0,1,70,71,86,87,88]:
            root,env=self.wrapper(f'exit {code}\n')
            result=subprocess.run(['sh',str(ROOT/'tools/remarkable-koreader/koreader-launch.sh')],env=env)
            self.assertEqual(result.returncode,code)

    def test_environment_and_file_argument(self):
        root,env=self.wrapper('test "$KO_DONT_GRAB_INPUT:$KO_DONT_MANAGE_NETWORK:$INKHUB_KOREADER" = 1:1:1 || exit 9\n'
                              'test "$2" = "$LIBRA2_OPEN" || exit 10\n')
        env['LIBRA2_OPEN']=str(root/'a book.pdf')
        result=subprocess.run(['sh',str(ROOT/'tools/remarkable-koreader/koreader-launch.sh')],env=env)
        self.assertEqual(result.returncode,0)

    def test_restart_is_bounded(self):
        _,env=self.wrapper('exit 85\n')
        result=subprocess.run(['sh',str(ROOT/'tools/remarkable-koreader/koreader-launch.sh')],env=env,timeout=3)
        self.assertEqual(result.returncode,85)

    def test_signals_reach_child_and_wait_is_retried(self):
        root,env=self.wrapper('trap "echo park >> signals" USR1\ntrap "echo wake >> signals" USR2\n'
                              'trap "echo saved >> signals; exit 0" TERM\necho ready > running\nwhile :; do sleep 0.05; done\n')
        process=subprocess.Popen(['sh',str(ROOT/'tools/remarkable-koreader/koreader-launch.sh')],env=env)
        self.addCleanup(lambda:process.kill() if process.poll() is None else None)
        ko=root/'assets/koreader'
        deadline=time.monotonic()+3
        while not (ko/'running').exists() and time.monotonic()<deadline: time.sleep(.02)
        self.assertTrue((ko/'running').exists())
        for sig in [signal.SIGUSR1,signal.SIGUSR2,signal.SIGTERM]:
            process.send_signal(sig);time.sleep(.15)
        self.assertEqual(process.wait(timeout=3),0)
        self.assertEqual((ko/'signals').read_text().splitlines(),['park','wake','saved'])

if __name__=='__main__': unittest.main()

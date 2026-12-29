#!/usr/bin/env python3
"""Small structural guards for the helper/owner contract; no tablet access."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]


class BridgeContract(unittest.TestCase):
    def test_vendor_driver_is_pinned_separately_for_each_model(self):
        source = (ROOT / 'tools/paper-pure-bridge.cpp').read_text()
        self.assertIn('reMarkable 2.0\\0', source)
        self.assertIn('QByteArray("reMarkable 2.0\\0", 15)', source)
        self.assertIn('reMarkable Tatsu\\0', source)
        self.assertIn('4f8a352a45550679bef3e5a800393e7289cbb43377e33b42ceed23f89ca6b831', source)
        self.assertIn('00994ef287cc69fdedfdf9ae8fb05bb99e8e3c1b2d06d9b3eff804afe80f5588', source)
        self.assertLess(source.index('expectedHash.isEmpty()'), source.index('QGuiApplication app'))
        self.assertLess(source.index('hash.result().toHex() != expectedHash'), source.index('QGuiApplication app'))

    def test_fontconfig_alias_is_only_exposed_to_the_helper(self):
        adapter = (ROOT / 'mainline/src/libra2-launcher2/inkhub-platform-linux/src/paper_pure.rs').read_text()
        self.assertIn('command.env("LD_LIBRARY_PATH", path)', adapter)
        unit = (ROOT / 'tools/remarkable-startup/inkhub.service.rm2').read_text()
        self.assertIn('InaccessiblePaths=-/usr/lib/libfontconfig.so.1', unit)
        self.assertIn('BindReadOnlyPaths=/usr/lib/libfontconfig.so.1:/run/inkhub-vendor-libs/libfontconfig.so.1', unit)
        self.assertNotIn('Environment=LD_LIBRARY_PATH', unit)

    def test_a_drive_holds_a_wake_lock_until_its_queue_drains(self):
        # 23 September 2026: stock's autosleep stays on, so a drive must not
        # be frozen between taking a frame and the queue draining.
        source = (ROOT / 'tools/paper-pure-bridge.cpp').read_text()
        self.assertIn('qgetenv("INKHUB_KERNEL_WAKE_LOCK")', source)
        take = source.index('bridgeWakeLock(true);')
        self.assertLess(take, source.index('marker = requested; updating = true;'))
        done = source.index('reply(QByteArray("DONE ")')
        self.assertLess(done, source.index('bridgeWakeLock(false);'))
        self.assertIn('inkhub-paper-pure-bridge 30000000000', source)

    def test_wake_does_not_show_the_old_sleep_surface(self):
        source = (ROOT / 'tools/paper-pure-bridge.cpp').read_text()
        update = source.index('fields[0] == "UPDATE"')
        show = source.index('view.showFullScreen()')
        end = source.index('} else { app.exit(4); }', update)
        self.assertLess(update, show)
        self.assertLess(show, end)
        self.assertEqual(source.count('view.showFullScreen()'), 1)
        self.assertLess(source.index('surface->copies != before + 1'), show)
        self.assertNotIn('starting ?', source)

    def test_copy_ack_and_drive_completion_are_separate(self):
        source = (ROOT / 'tools/paper-pure-bridge.cpp').read_text()
        update = source[source.index('fields[0] == "UPDATE"'):]
        self.assertLess(update.index('surface->copies != before + 1'),
                        update.index('reply("OK "'))
        self.assertIn('QByteArray("DONE ")', source)
        self.assertIn('reply("READY 3\\n")', source)
        adapter = (ROOT / 'mainline/src/libra2-launcher2/inkhub-platform-linux/src/paper_pure.rs').read_text()
        self.assertIn('reply == "READY 3"', adapter)
        self.assertIn('libc::MSG_PEEK | libc::MSG_DONTWAIT', adapter)

    def test_full_refresh_is_scheduled_before_publishing_the_new_frame(self):
        source = (ROOT / 'tools/paper-pure-bridge.cpp').read_text()
        update = source[source.index('fields[0] == "UPDATE"'):]
        self.assertIn('fields[0] == "FULL"', update)
        self.assertLess(update.index('invokeMethod(framebuffer, "scheduleGhostRemoval"'),
                        update.index('root->setProperty("serial", serial)'))
        self.assertIn('if (full &&', update)


if __name__ == '__main__':
    unittest.main()

"""Focused regression for the real USB helper's radio pause/resume path."""
import pathlib
import re
import subprocess
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
SOURCE = (ROOT / "mainline/rootfs/usr/sbin/libra2-usb").read_text()


class RadioHandoff(unittest.TestCase):
    def test_radio_log_is_released_and_only_paused_services_resume(self):
        names = ["daemon_init", "daemon_words", "app_root", "app_label",
                 "scan_holders", "pause_system_holders", "resume_system_holders"]
        functions = "\n".join(re.search(
            rf"^{name}\(\) \{{.*?^\}}", SOURCE, re.M | re.S).group()
            for name in names)
        declarations = "\n".join(re.search(rf"^{name}=.*$", SOURCE, re.M).group()
                                 for name in ["SYSTEM_DAEMONS", "RADIOD_INIT"])
        with tempfile.TemporaryDirectory(prefix="inkhub-radio-test-") as tmp:
            root = pathlib.Path(tmp)
            daemon = root / "radiod"
            daemon.write_text('''#!/bin/sh
echo "$1" >> "$TEST_ROOT/calls"
case "$1" in
stop) rm "$TEST_ROOT/proc/7777/fd/1" ;;
start) ln -s "$TEST_ROOT/card/radio.log" "$TEST_ROOT/proc/7777/fd/1" ;;
esac
''')
            daemon.chmod(0o755)
            fixture = root / "proc/7777/fd"
            fixture.mkdir(parents=True)
            (fixture.parent / "comm").write_text("libra2-radiod\n")
            (fixture / "1").symlink_to(root / "card/radio.log")
            script = declarations + "\n" + functions + '''
say() { :; }
PROC="$TEST_ROOT/proc"
MP="$TEST_ROOT/card"
APPS_DIR="$TEST_ROOT/apps"
APPS_USER_DIR="$TEST_ROOT/apps-user"
RUN_DIR="$TEST_ROOT/run"
PAUSED="$RUN_DIR/paused"
scan_holders
[ "$HOLD_SYSTEM" = libra2-radiod ]
[ -z "$HOLD_OTHER" ]
pause_system_holders
[ "$(cat "$PAUSED")" = libra2-radiod ]
scan_holders || true
[ -z "$HOLD_ALL" ]
resume_system_holders
[ ! -e "$PAUSED" ]
scan_holders
[ "$HOLD_SYSTEM" = libra2-radiod ]
resume_system_holders
'''
            import os
            subprocess.run(["/bin/sh", "-ec", script], check=True,
                           env={**os.environ, "TEST_ROOT": tmp,
                                "LIBRA2_USB_RADIOD_INIT": str(daemon)})
            self.assertEqual((root / "calls").read_text(), "stop\nstart\n")


if __name__ == "__main__":
    unittest.main()

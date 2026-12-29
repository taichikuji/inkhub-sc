"""Exercise the RAM install screen without a device or partition writes."""
import pathlib
import re
import subprocess
import tempfile
import unittest

SOURCE = (pathlib.Path(__file__).resolve().parents[1] /
          "mainline/rootfs/usr/sbin/libra2-update").read_text()
FUNCTIONS = "\n".join(re.search(r"^" + name + r"\(\) \{.*?^\}", SOURCE,
                              re.M | re.S)[0] for name in (
    "install_screen_state", "install_screen_draw", "install_screen_start",
    "install_screen_stop"))


class Screen(unittest.TestCase):
    def run_shell(self, body, renderer='printf "%s\\n" "$*" >>"$STAGE_DIR/calls"'):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / "bin").mkdir()
            fbink = root / "bin/install-screen"
            fbink.write_text("#!/bin/sh\n" + renderer + "\n")
            fbink.chmod(0o755)
            # Replace only the hardware-existence check in the test copy.
            functions = FUNCTIONS.replace('[ -e /dev/fb0 ]', '[ -d "${STAGE_DIR}" ]')
            result = subprocess.run(["sh", "-ec", functions + '\nexport STAGE_DIR="$1"\n'
                                     'INSTALL_SCREEN_PID=""\n' + body, "test", directory],
                                    capture_output=True, text=True, timeout=25)
            self.assertEqual(result.returncode, 0, result.stderr)
            return (root / "calls").read_text() if (root / "calls").exists() else ""

    def test_milestone_is_written_atomically(self):
        self.run_shell('INSTALL_SCREEN_PID=1; install_screen_state 35 "Checking the written system"; '
                       'test "$(head -1 "$STAGE_DIR/screen")" = 35; '
                       'test ! -e "$STAGE_DIR/screen.new"')

    def test_worker_draws_bar_and_stops_before_next_owner(self):
        calls = self.run_shell('install_screen_start; sleep 1; install_screen_stop; '
                               'before=$(wc -l <"$STAGE_DIR/calls"); sleep 1; '
                               'test "$before" = "$(wc -l <"$STAGE_DIR/calls")"')
        self.assertIn('Writing the system', calls)
        self.assertIn('--progress 5 ', calls)

    def test_failed_renderer_does_not_fail_installer(self):
        self.run_shell('install_screen_draw 35 0 Checking', 'exit 1')

    def test_unwritable_status_does_not_fail_installer(self):
        self.run_shell('INSTALL_SCREEN_PID=1; mkdir "$STAGE_DIR/screen.new"; '
                       'install_screen_state 35 "Checking the written system"')

    def test_stalled_renderer_is_bounded(self):
        self.run_shell('install_screen_draw 35 0 Checking', 'exec sleep 30')

    def test_takeover_is_after_quiesce_and_staging_is_before_exec(self):
        stage = SOURCE[SOURCE.index('stage2_main() {'):]
        self.assertLess(stage.index('quiesce_for_write "${QUIESCE_MP}"'),
                        stage.index('|| install_screen_start'))
        self.assertLess(SOURCE.index('cp /usr/bin/libra2-splash'),
                        SOURCE.index('exec "${STAGE_DIR}/bin/busybox"'))
        self.assertIn('install_screen_stop; thaw_quiesced; resume_held', stage)
        self.assertLess(stage.index('install_screen_state 35'), stage.index('if ! verify_system'))
        self.assertLess(stage.index('apply_state installed'), stage.index('install_screen_draw 100'))


if __name__ == '__main__':
    unittest.main()

"""Exercise the actual shutdown prelude without signals or a framebuffer."""
import pathlib
import subprocess
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "mainline/rootfs/etc/init.d/S21libra2-splash"


class ShutdownFace(unittest.TestCase):
    def test_portable_preparation_success_and_timeout(self):
        body = SCRIPT.read_text().split("prepare_off_face() {", 1)[1].split("\n}\n", 1)[0]
        with tempfile.TemporaryDirectory() as scratch:
            helper = pathlib.Path(scratch) / "helper.sh"
            body = body.replace("/usr/bin/libra2-launcher2 --prepare-off-face", 'sh "$HELPER"')
            for command, succeeds in [("exit 0", True), ("exec sleep 30", False)]:
                helper.write_text(command + "\n")
                result = subprocess.run(["sh", "-c", "prepare_off_face() {\n" + body + "\n}\nprepare_off_face"],
                                        env={"PATH": "/usr/bin:/bin", "HELPER": str(helper)},
                                        capture_output=True, timeout=8)
                self.assertEqual(result.returncode == 0, succeeds)

    def run_prelude(self, helper_ok):
        code = SCRIPT.read_text().split("stop() {", 1)[1].split("\n\t# --explicit HERE", 1)[0]
        with tempfile.TemporaryDirectory() as scratch:
            base = pathlib.Path(scratch)
            face = base / "off.pgm"
            face.write_text("stale 30%")
            proc = base / "proc/123"
            (proc / "fd").mkdir(parents=True)
            (proc / "comm").write_text("libra2-reader\n")
            (proc / "fd/1").symlink_to("/dev/fb0")
            code = code.replace("/proc/[0-9]*", str(base / "proc/[0-9]*"))
            code = code.replace('/proc/"$pid"', str(base / 'proc') + '/"$pid"')
            stub = '''
pidof() { echo 456; }
kill() { echo "signal $*"; }
sleep() { echo "grace $*"; }
say() { echo "$*"; }
prepare_off_face() {
    test ! -e "$FACE_OFF" || exit 91
    echo "prepare bounded"
    echo 'fresh 2%' > "$FACE_OFF"
    return HELPER_RESULT
}
'''.replace("HELPER_RESULT", "0" if helper_ok else "1")
            result = subprocess.run(["sh", "-c", stub + code],
                                    env={"PATH": "/usr/bin:/bin", "FACE_OFF": str(face)},
                                    text=True, capture_output=True, check=True)
            self.assertLess(result.stdout.index("signal -STOP 456"), result.stdout.index("signal -TERM 123"))
            self.assertLess(result.stdout.index("signal -STOP 123"), result.stdout.index("prepare bounded"))
            self.assertEqual(face.read_text() if face.exists() else None,
                             "fresh 2%\n" if helper_ok else None)

    def test_current_face_after_writers_stop(self):
        self.run_prelude(True)

    def test_failed_helper_does_not_leave_stale_or_partial_face(self):
        self.run_prelude(False)

    def test_helper_precedes_framebuffer_open(self):
        source = (ROOT / "mainline/src/libra2-launcher2/libra2-launcher/src/lib.rs").read_text().split("pub fn main()", 1)[1]
        helper = source.split("let startup", 1)[0]
        self.assertIn('Some("--prepare-off-face")', helper)
        self.assertIn("face_power()", helper)
        self.assertNotIn("off_face_is_current", helper)
        self.assertNotIn("Framebuffer::open", helper)

    def test_live_full_charge_keeps_the_plugged_bolt(self):
        source = (ROOT / "mainline/src/libra2-launcher2/libra2-ui/ui/icons.slint").read_text()
        gauge = source.split("export component BatteryGauge", 1)[1]
        self.assertIn('root.status == "Full" || root.status == "Not charging"', gauge)
        self.assertIn("if root.plugged: Solid", gauge)
        self.assertNotIn('if root.status == "Full": Glyph', gauge)
        self.assertIn("size: root.size; tone: Theme.ink;", gauge)
        self.assertIn("clip: true;", gauge)
        self.assertNotIn("background: Theme.ink", gauge)


if __name__ == "__main__":
    unittest.main()

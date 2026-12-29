"""Host tests for the bench recorder's data retention and lifecycle."""
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time
import unittest


class RecorderTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.build = tempfile.TemporaryDirectory()
        cls.binary = Path(cls.build.name) / "recorder"
        subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror",
                        str(Path(__file__).with_name("kmsg-record.c")),
                        "-o", str(cls.binary)], check=True)

    @classmethod
    def tearDownClass(cls):
        cls.build.cleanup()

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def run_record(self, data, name="capture"):
        source = self.root / "input"
        source.write_bytes(data)
        directory = self.root / name
        result = subprocess.run([str(self.binary), str(source), str(directory)],
                                capture_output=True, timeout=5)
        return result, directory

    def test_exact_small_capture_and_private_permissions(self):
        data = b"6,123,456,-;diagnostic marker\n"
        result, directory = self.run_record(data)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((directory / "kernel.0.log").read_bytes(), data)
        self.assertEqual((directory / "kernel.1.log").stat().st_size, 0)
        self.assertEqual(directory.stat().st_mode & 0o777, 0o700)
        self.assertEqual((directory / "kernel.0.log").stat().st_mode & 0o777, 0o600)

    def test_rotation_retains_latest_data_with_fixed_bound(self):
        # Eleven full reads: slot 0 contains chunks 8..10, slot 1 chunks 4..7.
        chunks = [bytes([i]) * 65536 for i in range(11)]
        result, directory = self.run_record(b"".join(chunks))
        self.assertEqual(result.returncode, 0, result.stderr)
        files = [p.read_bytes() for p in sorted(directory.iterdir())]
        self.assertEqual(files, [b"".join(chunks[8:]), b"".join(chunks[4:8])])
        self.assertLessEqual(sum(map(len, files)), 512 * 1024)

    def test_reuse_refused_without_erasing_evidence(self):
        _, directory = self.run_record(b"original")
        result, _ = self.run_record(b"replacement")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual((directory / "kernel.0.log").read_bytes(), b"original")

    def test_bad_input_creates_no_evidence_directory(self):
        directory = self.root / "capture"
        result = subprocess.run([str(self.binary), str(self.root / "absent"),
                                 str(directory)], capture_output=True, timeout=5)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(directory.exists())

    def test_checkpoints_append_and_refuse_overflow(self):
        _, directory = self.run_record(b"kernel\n")
        def mark(label):
            return subprocess.run([str(self.binary), "--mark", str(directory), label],
                                  capture_output=True, timeout=5)
        self.assertEqual(mark("before-radio-stop").returncode, 0)
        self.assertEqual(mark("after-radio-stop").returncode, 0)
        log = directory / "checkpoints.log"
        self.assertEqual(log.read_bytes(), b"before-radio-stop\nafter-radio-stop\n")
        self.assertNotEqual(mark("invalid\nline").returncode, 0)
        self.assertNotEqual(mark("x" * 256).returncode, 0)
        log.write_bytes(b"x" * 65536)
        self.assertNotEqual(mark("overflow").returncode, 0)
        self.assertEqual(log.stat().st_size, 65536)

    def test_sigterm_ends_blocking_read_and_keeps_written_record(self):
        fifo = self.root / "fifo"
        os.mkfifo(fifo)
        directory = self.root / "capture"
        process = subprocess.Popen([str(self.binary), str(fifo), str(directory)])
        try:
            writer = os.open(fifo, os.O_WRONLY)
            try:
                os.write(writer, b"before-stop\n")
                log = directory / "kernel.0.log"
                deadline = time.monotonic() + 3
                while not log.exists() or log.stat().st_size != 12:
                    self.assertLess(time.monotonic(), deadline)
                    time.sleep(0.01)
                process.send_signal(signal.SIGTERM)
                self.assertEqual(process.wait(timeout=3), 0)
                self.assertEqual(log.read_bytes(), b"before-stop\n")
            finally:
                os.close(writer)
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()


if __name__ == "__main__":
    unittest.main()

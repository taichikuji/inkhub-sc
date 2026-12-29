#!/usr/bin/env python3
"""Check the reMarkable 2's tap tool on the Air, with no tablet in the room.

Four things: the y mirror, the frame bytes, the dry run and the argument
shapes. The frames below are written in THIS controller's shape and not
the easy one - Parade pt_mt, protocol B, ABS_MT_SLOT, ABS_MT_TRACKING_ID,
ABS_MT_POSITION_X and ABS_MT_POSITION_Y closed by SYN_REPORT, and NO
BTN_TOUCH (docs/ports/remarkable-2.md, the input node inventory of
16 September 2026) - so a tool that wrote a Kobo's frames would fail here
rather than pass quietly.

    python3 tools/remarkable2-tap-test.py
"""
import importlib.util
import pathlib
import struct
import subprocess
import sys
import unittest

REPO = pathlib.Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location(
    "rm2tap", REPO / "tools/remarkable2-tap.py")
rm2tap = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rm2tap)

EV_SYN, EV_KEY, EV_ABS = 0x00, 0x01, 0x03
BTN_TOUCH = 0x14a
ABS_MT_SLOT, ABS_MT_POSITION_X = 0x2f, 0x35
ABS_MT_POSITION_Y, ABS_MT_TRACKING_ID = 0x36, 0x39


def records(frame):
    """The frame's input_event records, as (type, code, value) triples."""
    assert len(frame) % 16 == 0, "a frame is whole 16 byte records"
    return [struct.unpack_from("<IIHHi", frame, off)[2:]
            for off in range(0, len(frame), 16)]


class Mirror(unittest.TestCase):
    def test_y_is_mirrored_and_x_is_not(self):
        # mirror_x false, mirror_y true, from inkhub-platform's REMARKABLE2.
        self.assertEqual(rm2tap.mirror(0, 0), (0, 1871))
        self.assertEqual(rm2tap.mirror(1403, 1871), (1403, 0))
        self.assertEqual(rm2tap.mirror(700, 936), (700, 935))

    def test_the_mirror_is_its_own_inverse(self):
        for x, y in ((0, 0), (12, 1700), (1403, 5), (702, 936)):
            self.assertEqual(rm2tap.mirror(*rm2tap.mirror(x, y)), (x, y))


class Frames(unittest.TestCase):
    def test_one_record_is_sixteen_bytes_on_thirty_two_bit_arm(self):
        record = rm2tap.ev(EV_ABS, ABS_MT_POSITION_X, 703)
        self.assertEqual(len(record), 16)
        # Two 32-bit words of time, then type u16, code u16, value i32.
        self.assertEqual(record[:8], b"\0" * 8)
        self.assertEqual(struct.unpack_from("<HHi", record, 8),
                         (EV_ABS, ABS_MT_POSITION_X, 703))

    def test_a_negative_value_is_signed(self):
        self.assertEqual(struct.unpack_from("<HHi", rm2tap.ev(EV_ABS, ABS_MT_TRACKING_ID, -1), 8),
                         (EV_ABS, ABS_MT_TRACKING_ID, -1))

    def test_the_landing_is_slot_id_x_y_then_syn(self):
        self.assertEqual(records(rm2tap.down_frame(703, 1200, 4242)), [
            (EV_ABS, ABS_MT_SLOT, 0),
            (EV_ABS, ABS_MT_TRACKING_ID, 4242),
            (EV_ABS, ABS_MT_POSITION_X, 703),
            (EV_ABS, ABS_MT_POSITION_Y, 1200),
            (EV_SYN, 0, 0),
        ])

    def test_the_lift_is_a_tracking_id_of_minus_one_then_syn(self):
        self.assertEqual(records(rm2tap.up_frame()), [
            (EV_ABS, ABS_MT_TRACKING_ID, -1),
            (EV_SYN, 0, 0),
        ])

    def test_no_frame_carries_btn_touch(self):
        frames = rm2tap.tap_frames(100, 200, 0.05, 7)
        frames += rm2tap.swipe_frames(100, 200, 300, 400, 0.05, 7)
        for frame, _ in frames:
            for kind, code, _value in records(frame):
                self.assertNotEqual(kind, EV_KEY, "this controller sends no EV_KEY")
                self.assertNotEqual(code, BTN_TOUCH)

    def test_a_tap_is_a_landing_two_one_pixel_moves_and_a_lift(self):
        frames = rm2tap.tap_frames(703, 1200, 0.4, 7)
        self.assertEqual(len(frames), 4)
        self.assertEqual([pause for _f, pause in frames], [0.05, 0.05, 0.4, 0.0])
        self.assertEqual(records(frames[1][0]), [
            (EV_ABS, ABS_MT_POSITION_X, 704),
            (EV_ABS, ABS_MT_POSITION_Y, 1200),
            (EV_SYN, 0, 0),
        ])
        self.assertEqual(records(frames[2][0]), [
            (EV_ABS, ABS_MT_POSITION_X, 704),
            (EV_ABS, ABS_MT_POSITION_Y, 1201),
            (EV_SYN, 0, 0),
        ])
        self.assertEqual(records(frames[3][0])[0], (EV_ABS, ABS_MT_TRACKING_ID, -1))

    def test_a_swipe_is_ten_steps_landing_on_the_end_point(self):
        frames = rm2tap.swipe_frames(100, 200, 200, 400, 0.05, 7)
        self.assertEqual(len(frames), 12)  # landing, ten moves, lift
        self.assertEqual(records(frames[1][0])[0], (EV_ABS, ABS_MT_POSITION_X, 110))
        self.assertEqual(records(frames[1][0])[1], (EV_ABS, ABS_MT_POSITION_Y, 220))
        last_move = records(frames[10][0])
        self.assertEqual(last_move[0], (EV_ABS, ABS_MT_POSITION_X, 200))
        self.assertEqual(last_move[1], (EV_ABS, ABS_MT_POSITION_Y, 400))
        self.assertEqual(records(frames[11][0])[0], (EV_ABS, ABS_MT_TRACKING_ID, -1))

    def test_the_payload_prefixes_each_frame_with_its_length_and_pause(self):
        frames = [(rm2tap.up_frame(), 0.25)]
        blob = rm2tap.payload(frames)
        self.assertEqual(blob[:6], b"000032")
        self.assertEqual(blob[6:14], b"   0.250")
        self.assertEqual(blob[14:], rm2tap.up_frame())


class Building(unittest.TestCase):
    def test_a_tap_is_mirrored_before_it_is_written(self):
        a = rm2tap.parse_args(["702", "1770"])
        frames, what = rm2tap.build(a, tid=11)
        self.assertIn("(702,101) node", what)
        self.assertEqual(records(frames[0][0])[2], (EV_ABS, ABS_MT_POSITION_X, 702))
        self.assertEqual(records(frames[0][0])[3], (EV_ABS, ABS_MT_POSITION_Y, 101))

    def test_a_swipe_mirrors_both_ends(self):
        a = rm2tap.parse_args(["700", "1500", "--swipe", "700", "500"])
        frames, what = rm2tap.build(a, tid=11)
        self.assertIn("(700,371) -> (700,1371) node", what)
        self.assertEqual(len(frames), 12)

    def test_the_ssh_command_carries_the_key_the_host_and_the_node(self):
        cmd = rm2tap.ssh_command("/k/ey", "root@10.11.99.1", "/dev/input/event2")
        self.assertEqual(cmd[:3], ["ssh", "-i", "/k/ey"])
        self.assertIn("BatchMode=yes", cmd)
        self.assertEqual(cmd[-2], "root@10.11.99.1")
        self.assertIn("of=/dev/input/event2", cmd[-1])


class Arguments(unittest.TestCase):
    def test_the_defaults_are_this_board(self):
        a = rm2tap.parse_args(["10", "20"])
        self.assertEqual(a.key, "~/.ssh/libra2_ed25519")
        self.assertEqual(a.host, "root@10.11.99.1")
        self.assertEqual(a.node, "/dev/input/event2")
        self.assertEqual(a.hold, 0.05)
        self.assertIsNone(a.swipe)
        self.assertFalse(a.dry_run)

    def test_hold_and_swipe_are_read(self):
        a = rm2tap.parse_args(["10", "20", "--hold", "1.5", "--swipe", "30", "40"])
        self.assertEqual(a.hold, 1.5)
        self.assertEqual(a.swipe, [30, 40])

    def test_a_point_off_the_panel_is_refused(self):
        for bad in (["1404", "0"], ["0", "1872"], ["-1", "0"], ["0", "-1"],
                    ["0", "0", "--swipe", "1404", "0"], ["0", "0", "--hold", "-1"]):
            with self.assertRaises(SystemExit):
                with open("/dev/null", "w") as quiet:
                    stderr, sys.stderr = sys.stderr, quiet
                    try:
                        rm2tap.parse_args(bad)
                    finally:
                        sys.stderr = stderr


class DryRun(unittest.TestCase):
    def test_the_dry_run_prints_hex_and_starts_no_ssh(self):
        # Run it as a program, so a subprocess it started would be its own.
        out = subprocess.run(
            [sys.executable, str(REPO / "tools/remarkable2-tap.py"),
             "702", "1770", "--dry-run"],
            capture_output=True, text=True, check=True).stdout
        self.assertIn("dry run, nothing written", out)
        self.assertIn("(702,101) node", out)
        lines = [line for line in out.splitlines() if line.startswith("  frame ")]
        self.assertEqual(len(lines), 4)
        landing = bytes.fromhex(lines[0].rsplit(": ", 1)[1])
        self.assertEqual(records(landing)[0], (EV_ABS, ABS_MT_SLOT, 0))
        self.assertEqual(records(landing)[3], (EV_ABS, ABS_MT_POSITION_Y, 101))

    def test_the_dry_run_of_a_swipe_prints_twelve_frames(self):
        out = subprocess.run(
            [sys.executable, str(REPO / "tools/remarkable2-tap.py"),
             "700", "1500", "--swipe", "700", "500", "--dry-run"],
            capture_output=True, text=True, check=True).stdout
        lines = [line for line in out.splitlines() if line.startswith("  frame ")]
        self.assertEqual(len(lines), 12)


if __name__ == "__main__":
    unittest.main(verbosity=2)

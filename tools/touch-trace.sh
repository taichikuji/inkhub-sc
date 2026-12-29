#!/bin/sh
#
# touch-trace.sh - round 5b'' passive trace of the touch delivery path.
#
# Runs ON THE DEVICE, over the foreground ssh session, on the mainline
# kernel (#16 or later: i2c-hid transport bound, 04F3:0732 enumerated).
# It captures everything the delivery-path memo (DEVIATIONS item 161)
# needs to place the silent drop. Every CAPTURE here is a passive
# read; the one piece of bus traffic the script causes is a side
# effect of holding the event nodes, not a capture (see below).
#
#   1. the HID report descriptor, from sysfs (report_descriptor is
#      served from the kernel's cached copy, hid-core.c:2259-2286:
#      reading it causes no bus traffic)
#   2. the same descriptor parsed, from HID debugfs rdesc
#      (hid-debug.c:3654,:3816)
#   3. the HID debugfs events stream across a touch window: the tap
#      sits at the TOP of __hid_input_report (hid-core.c:2157-2158),
#      before report-ID validation, so it shows every report the
#      transport hands up, including ones hid-core then drops
#   4. every /dev/input/event* node across the same window
#   5. the hid-over-i2c line of /proc/interrupts before and after
#
# Why the event nodes are held open during the window: the i2c-hid
# transport discards every report while no consumer has the device
# open (I2C_HID_STARTED test, i2c-hid-core.c:575; the bit is only set
# by i2c_hid_open via hid_hw_open, i2c-hid-core.c:843-849). That drop
# is BEFORE the debugfs tap. An events file read with no evdev node
# open would come back empty for that boring reason, so the readers
# double as the experiment's control.
#
# Holding the nodes is NOT free of bus traffic, stated honestly: the
# first open runs hid_hw_open -> mt_on_hid_hw_open -> mt_set_modes
# (hid-core.c:2466-2485, hid-multitouch.c:2105-2108), and killing the
# readers runs the close path's mt_set_modes(LATENCY_HIGH,
# REPORT_NONE) (hid-core.c:2495-2506, hid-multitouch.c:2110-2118):
# SET_REPORT feature writes on the bus both times. The section 27
# evdev capture already exercised exactly this open/close pair, so it
# is field-precedented; the closing burst is also a pre-registered
# wedge watch item (DEVIATIONS item 162): if the device leaves the
# network at the "readers terminated" line, the close-path SET_REPORT
# is convicted of the section 27 death.
#
# What is NOT here, on purpose: the hid-multitouch input-mode feature
# report cannot be read passively: the only readback is a GET_REPORT
# on the bus, and hid-multitouch's one sysfs attr is "quirks"
# (hid-multitouch.c:494,:501). Locating the Input Mode feature report
# in the captured descriptor is bench work on capture 1. /dev/hidraw
# is not used and does not exist in this kernel (CONFIG_HIDRAW unset;
# DEVIATIONS item 162).
#
# Capture discipline (the section 27 rule): this script runs in the
# foreground and holds the session. The per-node readers are its own
# child processes, terminated with kill and then reaped with wait
# before the script reads a single result: nothing is left running
# past the session, and every capture file is accounted for. The
# deprecated pattern was backgrounded subshells whose survival was
# never verified; the wait loop here is the verification.
#
# Usage:
#   touch-trace.sh [--window SECONDS] [--out DIR]
#
#   --window N   how long to touch the glass (default 20)
#   --out DIR    where captures land (default /tmp/touch-trace.<epoch>)
#
# Interpretation is pre-registered in DEVIATIONS item 163. The two
# lines of it:
#   - events file SHOWS reports while evdev stays empty: the drop is
#     in hid-core routing or hid-multitouch; the report ID against
#     the captured descriptor names which.
#   - events file EMPTY while the IRQ counter moved (nodes held
#     open): the drop is BEFORE the debugfs tap: the ret_size
#     family inside i2c-hid (i2c-hid-core.c:536-570) or the
#     zero-payload "empty report" drop just above the tap
#     (hid-core.c:2150-2153).
#
# POSIX sh, busybox-clean.
set -u

me="touch-trace.sh"
window=20
outdir=""

while [ $# -gt 0 ]; do
	case "$1" in
	--window)
		window="${2:?--window needs a value}"
		shift 2
		;;
	--out)
		outdir="${2:?--out needs a value}"
		shift 2
		;;
	-h | --help)
		sed -n '2,/^# POSIX/p' "$0" | sed 's/^# \{0,1\}//'
		exit 0
		;;
	*)
		echo "${me}: unknown argument $1 (try --help)" >&2
		exit 2
		;;
	esac
done

[ -n "${outdir}" ] || outdir="/tmp/touch-trace.$(date +%s)"
mkdir -p "${outdir}" || exit 1

say() { printf '%s\n' "${me}: $*"; }

# --- step 0: find the device --------------------------------------------
# The hid device is a child of the i2c client; its name encodes
# bus:vendor:product (BUS_I2C = 0x18, so 0018:04F3:0732.NNNN).
hiddev=""
for d in /sys/bus/hid/devices/0018:04F3:0732.*; do
	[ -e "${d}" ] && hiddev="${d}" && break
done
if [ -z "${hiddev}" ]; then
	say "no 0018:04F3:0732.* under /sys/bus/hid/devices: is this the mainline boot with i2c-hid bound?"
	say "listing what is there instead:"
	ls /sys/bus/hid/devices/ 2>/dev/null || say "  (no hid bus at all)"
	exit 1
fi
say "hid device: ${hiddev}"

# --- step 1: debugfs ----------------------------------------------------
if ! grep -q ' /sys/kernel/debug debugfs ' /proc/mounts; then
	say "mounting debugfs"
	mount -t debugfs debugfs /sys/kernel/debug || exit 1
fi
hiddbg="/sys/kernel/debug/hid/$(basename "${hiddev}")"
if [ ! -d "${hiddbg}" ]; then
	say "no ${hiddbg}; HID debugfs did not register (unexpected: CONFIG_DEBUG_FS=y builds hid-debug.o)"
	exit 1
fi

# --- step 2: passive pre-window captures --------------------------------
# Capture 1 closes the round's stated gap: the report descriptor has
# never been read on this project (the section 27 hidraw attempt died
# before any capture).
cat "${hiddev}/report_descriptor" >"${outdir}/rdesc.bin"
say "report descriptor: $(wc -c <"${outdir}/rdesc.bin") bytes -> rdesc.bin"
if command -v hexdump >/dev/null 2>&1; then
	hexdump -C "${outdir}/rdesc.bin" >"${outdir}/rdesc.hex"
fi
cat "${hiddbg}/rdesc" >"${outdir}/rdesc.txt"
cat /proc/bus/input/devices >"${outdir}/input-devices.txt"
dmesg >"${outdir}/dmesg-before.txt"
grep 'hid-over-i2c' /proc/interrupts >"${outdir}/irq-before.txt"
say "irq before: $(cat "${outdir}/irq-before.txt")"

# --- step 3: the touch window -------------------------------------------
# Readers are children of this foreground script; see the capture
# discipline note in the header.
pids=""
n=0
for ev in /dev/input/event*; do
	[ -e "${ev}" ] || continue
	cat "${ev}" >"${outdir}/$(basename "${ev}").bin" &
	pids="${pids} $!"
	n=$((n + 1))
done
cat "${hiddbg}/events" >"${outdir}/events.txt" &
pids="${pids} $!"

say "holding ${n} event nodes and the debugfs events stream"
say ">>> TOUCH THE GLASS NOW, continuously, for ${window} seconds <<<"
sleep "${window}"

for p in ${pids}; do
	kill "${p}" 2>/dev/null
done
for p in ${pids}; do
	wait "${p}" 2>/dev/null
done
say "all readers terminated and reaped"

# --- step 4: post-window captures ---------------------------------------
grep 'hid-over-i2c' /proc/interrupts >"${outdir}/irq-after.txt"
dmesg >"${outdir}/dmesg-after.txt"
sync

# --- step 5: the summary the decision table reads ------------------------
say "irq after:  $(cat "${outdir}/irq-after.txt")"
say "capture sizes:"
for f in "${outdir}"/event*.bin "${outdir}/events.txt"; do
	[ -e "${f}" ] || continue
	say "  $(basename "${f}"): $(wc -c <"${f}") bytes"
done
say "done; bring back the whole of ${outdir}"
say "decision table: DEVIATIONS item 163 (events non-empty -> hid-core/hid-multitouch arm; events empty with counter moving -> pre-tap arm: i2c-hid ret_size family or zero-payload)"

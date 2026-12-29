#!/usr/bin/env bash
#
# Round 5c-1: libra2-input, the launcher's evdev layer, on the build host.
#
# The helper's whole value is the decode: raw input_event streams in, one
# action token out. That half has no ioctls in it, so "libra2-input parse"
# runs it against synthetic streams built here with python's struct module:
# the section 28 event grammar (ABS_X/ABS_Y, BTN_TOUCH, the KEY_F23/F24
# gpio keycodes) replayed byte for byte, with the axis ranges section 28
# measured (X 45..1666, Y 55..1235). Classification uses the events' OWN
# timestamps, which is what makes every assertion here deterministic.
#
# The stream packer assumes an LP64 host (struct timeval = two longs =
# 16 bytes, then u16 u16 s32): true on x86_64 and arm64, the only benches
# this repo has ever run on.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WORK=/tmp/libra2-input-test

heading "what is tested here is what goes in the image"

build_sh="$(cat "${REPO}/tests/input/build.sh")"
# Matching literal script text, so the single quotes are the point.
# shellcheck disable=SC2016
assert_contains "the host build compiles the shipped source" "${build_sh}" \
	'src="${repo}/mainline/src/libra2-input/libra2-input.c"'
builder="$(cat "${REPO}/scripts/in-container/build-p1-image.sh")"
assert_contains "and the p1 build cross-compiles that same file" "${builder}" \
	"mainline/src/libra2-input/libra2-input.c"
assert_contains "statically, for a static-musl rootfs" "${builder}" \
	"arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -O2 -static"

heading "the helper compiles clean"

buildlog="$(mktemp)"
if bin="$(bash "${REPO}/tests/input/build.sh" "${REPO}" "${WORK}" 2>"${buildlog}")"; then
	pass "libra2-input.c builds with -Wall -Wextra -Werror"
	if [ -s "${buildlog}" ]; then
		fail "the build printed something, and -Werror means it should not have"
		sed 's/^/          /' "${buildlog}"
	else
		pass "and printed nothing at all"
	fi
else
	fail "libra2-input would not compile"
	sed 's/^/          /' "${buildlog}"
	rm -f "${buildlog}"
	finish
	exit
fi
rm -f "${buildlog}"

heading "the decode, against synthetic section-28 streams"

# events PY-SPEC... -> binary stream on stdout. Each spec is
# "sec usec type code value" (decimal).
mkstream() {
	python3 -c '
import struct, sys
out = bytearray()
for spec in sys.argv[1:]:
    sec, usec, t, c, v = (int(x) for x in spec.split())
    out += struct.pack("qqHHi", sec, usec, t, c, v)
sys.stdout.buffer.write(bytes(out))
' "$@"
}

# decode PY-SPEC... -> the helper output for that stream, section 28 axis
# ranges (X 45..1666, Y 55..1235).
decode() {
	mkstream "$@" | "${bin}" parse 45 1666 55 1235
}

# EV_KEY=1 EV_ABS=3; ABS_X=0 ABS_Y=1; BTN_TOUCH=330; KEY_F23=193 KEY_F24=194.

assert_eq "a tap reports where the finger last was, in axis percent" \
	"tap 49 3" \
	"$(decode "10 0 3 0 855" "10 0 3 1 100" "10 0 1 330 1" "10 200000 1 330 0")"

assert_eq "tap at the axis maxima clamps to 99" \
	"tap 99 99" \
	"$(decode "10 0 3 0 1666" "10 0 3 1 1235" "10 0 1 330 1" "10 100000 1 330 0")"

assert_eq "tap at the axis minima reads 0" \
	"tap 0 0" \
	"$(decode "10 0 3 0 45" "10 0 3 1 55" "10 0 1 330 1" "10 100000 1 330 0")"

assert_eq "a BTN_TOUCH release with no position seen says nothing" \
	"" "$(decode "10 0 1 330 1" "10 100000 1 330 0")"

assert_eq "pagedown pressed 300ms is short" \
	"key pagedown short" \
	"$(decode "20 0 1 194 1" "20 300000 1 194 0")"

assert_eq "pageup held 799ms is still short (the boundary is 800)" \
	"key pageup short" \
	"$(decode "30 0 1 193 1" "30 799000 1 193 0")"

assert_eq "pageup held exactly 800ms is long" \
	"key pageup long" \
	"$(decode "30 0 1 193 1" "30 800000 1 193 0")"

assert_eq "pagedown held 2s is long" \
	"key pagedown long" \
	"$(decode "40 0 1 194 1" "42 0 1 194 0")"

assert_eq "a release with no recorded press is ignored (a previous invocation consumed it)" \
	"" "$(decode "50 0 1 193 0")"

assert_eq "autorepeat (value 2) does not restart the press clock" \
	"key pagedown long" \
	"$(decode "60 0 1 194 1" "60 500000 1 194 2" "61 0 1 194 0")"

assert_eq "the cover switch (EV_SW SW_LID, on the same gpio-keys node) says nothing" \
	"" "$(decode "70 0 5 0 1" "70 100000 5 0 0")"

assert_eq "a stray KEY_POWER on a watched node says nothing (the power key is the system's)" \
	"" "$(decode "71 0 1 116 1" "71 100000 1 116 0")"

assert_eq "two actions in one stream come out in order" \
	"key pagedown short
key pageup long" \
	"$(decode "80 0 1 194 1" "80 100000 1 194 0" "81 0 1 193 1" "82 0 1 193 0")"

heading "round 7d: the stamp capture cannot be lost on the way out"

# The round 7d brief carried "stamp block-buffers stdout and loses it on
# SIGTERM" as a known defect. It does not reproduce on the flown image: driven
# on the dev unit with stdout on a file and two injected key events, all 70
# bytes were in the file BEFORE the kill (DEVIATIONS 244). What is asserted
# here is the guarantee, not the mechanism, because line buffering is a mode
# any future edit can change without noticing and the failure would be a
# silently short capture.
src="$(cat "${REPO}/mainline/src/libra2-input/libra2-input.c")"
assert_contains "stamp still asks for line buffering" "${src}" \
	"setvbuf(stdout, NULL, _IOLBF, 0)"
# And does not rely on it: the runner ends a window with a signal, so the
# signal is an exit path, not an error.
assert_contains "SIGTERM ends the loop rather than killing the process" \
	"${src}" "signal(SIGTERM, stamp_stop)"
assert_contains "SIGINT does too, so an interactive run loses nothing either" \
	"${src}" "signal(SIGINT, stamp_stop)"
assert_contains "the handler touches nothing but a sig_atomic_t flag" "${src}" \
	"static volatile sig_atomic_t stamp_stopping"
assert_contains "and the stream is flushed on the way out" "${src}" \
	"fflush(stdout)"
# A node that vanishes mid-capture (rmmod, unbind) reports POLLERR for ever
# and never POLLIN. Spinning on that would burn the very core whose speed the
# capture exists to measure.
assert_contains "a node that goes away is closed, not spun on" "${src}" \
	"POLLERR | POLLHUP | POLLNVAL"

heading "the modes refuse bad invocations"

assert_refuses "no arguments is usage, not a crash" "${bin}"
assert_refuses "an unknown find class refuses" "${bin}" find frobnicator
assert_refuses "powerwait needs a positive hold time" "${bin}" powerwait /dev/null 0

heading "round 14g: keywait, the verb for a key whose meaning is already decided"

# The Libra 2's power key cannot report a hold: bd71828-pwrkey is an IRQ-only
# gpio-keys button (.gpio = -1) with no debounce_interval, so the kernel sends
# its press and its release in the same instant - measured at thirty
# microseconds apart on the dev unit, build 294. The PMIC measures the hold
# itself and mainline patch 0031 reports the answer as KEY_POWER2, so what
# S46libra2-powerkey needs is not a timer but a wait for one key code.
assert_contains "keywait exists" "${src}" \
	"static int cmd_keywait(const char *path, unsigned int code)"
assert_contains "and it is in the usage text" "${src}" \
	"libra2-input keywait DEV CODE"
assert_contains "it prints the code it waited for, not a meaning" "${src}" \
	'printf("key %u press\n", code)'
# Policy stays in the scripts: this program says what arrived, never what it
# was for, which is the rule this file has followed since round 5c-1.
assert_contains "and the header still says policy is the caller's" "${src}" \
	"POLICY stays in the scripts"
# powerwait survives, unused by the image, and the header says why rather than
# leaving the next reader to wonder which verb is current.
assert_contains "the header says why powerwait is no longer used here" "${src}" \
	"NOTHING ON THIS DEVICE USES THIS ANY MORE"
# A press is value 1. Repeats and releases are not what is being waited for,
# and on this button the release arrives in the same instant anyway.
assert_contains "only a press satisfies it" "${src}" \
	"ev.value != 1"

assert_refuses "keywait refuses a non-numeric code" "${bin}" keywait /dev/null KEY_POWER2
assert_refuses "keywait refuses code 0, which nothing reports" "${bin}" keywait /dev/null 0
assert_refuses "keywait refuses a code above KEY_MAX" "${bin}" keywait /dev/null 768
assert_refuses "keywait refuses trailing rubbish" "${bin}" keywait /dev/null 356x
assert_refuses "keywait needs a device and a code" "${bin}" keywait /dev/null

# A code inside the range on a node that cannot be opened is a failure with a
# message, not a hang and not a silent success.
if out="$("${bin}" keywait /nonexistent/node 356 2>&1)"; then
	fail "keywait on a missing node succeeded"
else
	assert_contains "keywait says which node it could not open" "${out}" \
		"cannot open /nonexistent/node"
fi

finish

#!/usr/bin/env bash
#
# Round 34a: a Bluetooth page turner, end to end, on the device.
#
# WHY THIS FILE IS DIFFERENT FROM EVERY OTHER TEST HERE. The rest of the suite
# runs in Docker against synthetic trees and stub programs, and that is enough
# for nearly everything: what a key code means is a table, and what happens
# when a node appears or goes is four decisions, and both are walked without
# hardware by the Rust tests in libra2-ui/src/input.rs. What CANNOT be walked
# there is the chain between the kernel and the glass - a HID device arriving,
# hid-generic binding it, an event node appearing under /dev/input, the
# launcher's inotify watch waking on it, the node being opened, and a key press
# coming out as a page turn. Every link in that is the kernel's or the running
# launcher's, and none of it exists in a container.
#
# uhid is what makes it testable at all, and it is the same door bluetoothd's
# hog plugin uses for a real BLE remote: a program that opens /dev/uhid creates
# a HID device the kernel cannot tell from a clip-on turner. The addendum of
# 7 September 2026 that put page turners in this round said so and named this
# as the proof, "and a physical turner on the bench is a nice-to-have, not a
# gate", because there is no turner on the bench.
#
# HOW TO RUN IT. On the device, with the launcher running and Bluetooth on:
#
#     LIBRA2_UHID=/tmp/uhid-turner \
#     LIBRA2_LAUNCHER_LOG=/mnt/onboard/libra2-linux/log/launcher.log \
#     REPO=/tmp/repo sh tests/53c-page-turner-uhid.sh
#
# uhid-turner is built by tests/uhid/build.sh --arm and copied over; it is not
# in the image, deliberately, because a tool that can invent key presses is not
# something to leave lying about on a reader's device.
#
# ANYWHERE ELSE IT SKIPS, and says which of the three things it wanted was
# missing rather than passing on a machine that proved nothing. The one part it
# always runs is the compile: the source has to build clean with -Werror
# wherever this suite runs, so a broken instrument is found in the container
# rather than at the bench.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

heading "the instrument compiles"

buildlog="$(mktemp)"
if command -v cc >/dev/null 2>&1; then
	if bin="$(bash "${REPO}/tests/uhid/build.sh" "${REPO}" /tmp/libra2-uhid-test 2>"${buildlog}")"; then
		pass "uhid-turner.c builds with -Wall -Wextra -Werror"
		if [ -s "${buildlog}" ]; then
			fail "the build printed something, and -Werror means it should not have"
			sed 's/^/          /' "${buildlog}"
		else
			pass "and printed nothing at all"
		fi
		# The usage text lists the keys, and the list is the round's own
		# set: a key quietly dropped from the instrument would make the
		# on-device leg below silently weaker.
		keys="$("${bin}" --help 2>&1)"
		for k in KEY_VOLUMEUP KEY_VOLUMEDOWN KEY_UP KEY_DOWN KEY_LEFT KEY_RIGHT \
			KEY_PAGEUP KEY_PAGEDOWN KEY_SPACE KEY_ENTER; do
			assert_contains "it can press ${k}" "${keys}" "${k}"
		done
		# And one that is NOT in the set, which is what proves the other
		# half of the mapping: a key input.rs does not read is ignored
		# and logged once rather than guessed at.
		assert_contains "and KEY_ESC, which is not a page turn" "${keys}" "KEY_ESC"
	else
		fail "uhid-turner.c would not compile"
		sed 's/^/          /' "${buildlog}"
	fi
else
	skip "no C compiler here to build uhid-turner"
fi
rm -f "${buildlog}"

# The ARM build is what actually goes to the device, and it has to be static:
# this rootfs has no dynamic loader at all.
build_sh="$(cat "${REPO}/tests/uhid/build.sh")"
assert_contains "the arm build is static" "${build_sh}" "-static"
assert_contains "and cross-compiles with the toolchain the image uses" \
	"${build_sh}" "arm-linux-gnueabihf-gcc"

# It must NOT be in the image. Checked rather than trusted, because the
# temptation to add one line to the p1 builder is exactly how a test tool ends
# up on a reader's device.
p1="$(cat "${REPO}/scripts/in-container/build-p1-image.sh" 2>/dev/null)"
assert_not_contains "the p1 image builder does not ship it" "${p1}" "uhid-turner"

heading "a page turner that is not there, on the device"

# THE THREE GATES, each named on its own so a skip says which one to fix.
UHID="${LIBRA2_UHID:-}"
LOG="${LIBRA2_LAUNCHER_LOG:-}"

if [ ! -e /dev/uhid ]; then
	skip "no /dev/uhid here: this leg runs on the device, with Bluetooth switched on so S47 has modprobed uhid"
	finish
	exit
fi
if [ -z "${UHID}" ] || [ ! -x "${UHID}" ]; then
	skip "no uhid-turner: build it with 'tests/uhid/build.sh --arm', copy it over, and point LIBRA2_UHID at it"
	finish
	exit
fi
if [ -z "${LOG}" ] || [ ! -f "${LOG}" ]; then
	skip "no launcher log: point LIBRA2_LAUNCHER_LOG at the running launcher's log on the card"
	finish
	exit
fi

# WHAT IS READ IS WHAT THE LOG GAINED, and not the whole of it. The launcher
# has been running for a while and has said plenty; the only lines this test
# may look at are the ones that arrive after this mark.
before="$(wc -c <"${LOG}")"
name="uhid-turner $$"

# The whole KOReader set, plus KEY_ESC, which is not in it. One press each.
#
# The order matters for exactly one assertion: KEY_PAGEDOWN is first, so the
# once-per-device line that names the first key to map names a key whose
# direction is not in doubt.
"${UHID}" --name "${name}" \
	KEY_PAGEDOWN,KEY_PAGEUP,KEY_VOLUMEDOWN,KEY_VOLUMEUP,KEY_DOWN,KEY_UP,KEY_RIGHT,KEY_LEFT,KEY_SPACE,KEY_ENTER,KEY_ESC \
	>/tmp/uhid-turner.out 2>&1
status=$?
assert_eq "uhid-turner created the device and pressed every key" "0" "${status}"
if [ "${status}" -ne 0 ]; then
	sed 's/^/          /' /tmp/uhid-turner.out
fi

# The launcher writes through a buffer and the panel is slow. Give the lines a
# bounded moment to land, the same way tests/53 waits for its little kernel.
i=0
while [ "${i}" -lt 50 ]; do
	if tail -c "+$((before + 1))" "${LOG}" 2>/dev/null | grep -q "page turner"; then
		break
	fi
	sleep 0.2
	i=$((i + 1))
done
after="$(tail -c "+$((before + 1))" "${LOG}" 2>/dev/null)"

# 1. HOTPLUG. The node did not exist when the launcher started, so a launcher
#    that reads /dev/input once has nothing here at all. This line is the whole
#    of round 34a's inotify watch, proved from outside the process.
assert_contains "the launcher opened the node that appeared" "${after}" "${name}"
assert_contains "and read it as a page turner on KOReader's key set" "${after}" \
	"read as a remote, on KOReader's key set"

# 2. THE MAPPING. The first key that mapped is named once per device, with the
#    direction it produced, which is what turns "a key arrived" into "a page
#    turned" from outside the process.
assert_contains "the first mapped key turned a page, and the log says which way" \
	"${after}" "KEY_PAGEDOWN turns the page forward"

# 3. THE KEY THAT IS NOT ONE. KEY_ESC is not in the set and must be ignored,
#    said once, rather than guessed at.
assert_contains "a key outside the set is ignored and named" "${after}" \
	"is not one this reads"
esc_lines="$(printf '%s\n' "${after}" | grep -c "is not one this reads")"
assert_eq "and said once for this device, not once per press" "1" "${esc_lines}"

# 4. AND THE NODE GOING AWAY. uhid-turner exits, the kernel takes the device
#    down, and the launcher drops it rather than reading from a descriptor
#    whose device has gone.
i=0
while [ "${i}" -lt 50 ]; do
	if tail -c "+$((before + 1))" "${LOG}" 2>/dev/null | grep -q "is no longer read"; then
		break
	fi
	sleep 0.2
	i=$((i + 1))
done
after="$(tail -c "+$((before + 1))" "${LOG}" 2>/dev/null)"
assert_contains "the node going away is noticed and the reader dropped" \
	"${after}" "is no longer read"

finish

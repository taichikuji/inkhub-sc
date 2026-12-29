#!/usr/bin/env bash
#
# Round 8d: libra2-orientd itself, running, on the build host.
#
# tests/61-orientd-core.sh covers the decisions. Between it and the device sits
# orientd.c: the poll loop, the sysfs reads, the atomic write and rename, the
# /proc scan that finds the launcher, the signal, and the bytes that go out of
# the uinput node. None of that is reachable from a unit test, and all of it is
# code that can be wrong.
#
# So the daemon is built for the host and run for real, against a /sys/bus/iio
# tree built here whose raw files are rewritten to turn the imaginary device, a
# real background process wearing the launcher's name in a /proc tree built
# here, and a fifo standing in for /dev/uinput with a real reader process on
# the other end of it. Turning the device is "printf > in_accel_x_raw"; what
# the daemon did about it is checked by looking at the file it published, the
# mark the fake launcher's trap left, and the bytes the reader collected.
#
# THE UINPUT STAND-IN, and why it is a flag rather than a fallback. A build
# host has no /dev/uinput and no right to create input devices, so the daemon
# takes -R, which writes the event records to whatever -U names and skips the
# UI_DEV_CREATE sequence. It is a flag because the alternative - skipping the
# ioctls when they fail - would make a device whose real uinput node was broken
# look exactly like a working one. The daemon says "TEST MODE" in its log every
# time it is used, and this file asserts that it does.
#
# Every wait here is bounded and polled rather than slept through, so a broken
# daemon fails in a second or two rather than hanging the suite.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WORK=/tmp/libra2-orientd-test
DAEMON="${WORK}/libra2-orientd"

heading "the daemon builds for the host"

buildlog="$(mktemp)"
if bash "${REPO}/tests/orientd/build.sh" "${REPO}" "${WORK}" >/dev/null 2>"${buildlog}"; then
	pass "orientd.c builds with -Wall -Wextra -Werror"
else
	fail "the daemon would not compile"
	sed 's/^/          /' "${buildlog}"
	rm -f "${buildlog}"
	finish
	exit
fi
rm -f "${buildlog}"
assert_ok "the daemon runs and prints its version" "${DAEMON}" -V
assert_ok "and its usage" "${DAEMON}" -h

heading "it refuses to run with no sensor"

# Without an IIO device there is nothing to poll, and a process sitting in a
# loop finding nothing would be a daemon pretending to watch the device. Loud
# and fatal; S48libra2-orientd logs it and carries on booting.
empty="$(mktemp -d)"
mkdir -p "${empty}/sys/bus/iio/devices"
out="$("${DAEMON}" -r "${empty}" -l /dev/null -o /dev/null 2>&1)"
status=$?
assert_ne "it exits non-zero" "0" "${status}"
assert_contains "and says there is no accelerometer" "${out}" "no accelerometer under"
assert_contains "and names both driver names it looked for" "${out}" "kx122-accel"
assert_contains "the unpatched one too" "${out}" "kx022-accel"
assert_contains "and why that is fatal" "${out}" "there is nothing to do"
rm -rf "${empty}"

heading "the daemon, running"

fake="$(mktemp -d)"
iio="${fake}/sys/bus/iio/devices/iio:device0"
mkdir -p "${iio}" "${fake}/proc" "${fake}/run" "${fake}/log"

printf 'kx122-accel\n' >"${iio}/name"
# The device tree's own matrix. Everything below is written in the CHIP's
# frame and comes out in the device's, exactly as it does on the glass.
printf '0, -1, 0; -1, 0, 0; 0, 0, -1\n' >"${iio}/in_accel_mount_matrix"
printf '0.009806\n' >"${iio}/in_accel_scale"

# Turn the imaginary device. The arguments are CHIP axes in units of g, and the
# mapping from a position to a chip axis is the vendor driver's bPCB=101 tilt
# table (docs/orientation-survey.md 1.4): the part reports +1g on whichever
# chip axis is pointing up.
#
#   portrait, keys right   chip -X up      turn -1 0 0
#   portrait, keys left    chip +X up      turn 1 0 0
#   landscape, keys down   chip +Y up      turn 0 1 0
#   landscape, keys up     chip -Y up      turn 0 -1 0
#   flat, face up          chip -Z up      turn 0 0 -1
#
# WRITTEN THROUGH A RENAME, and that is not fussiness. A plain "> file"
# truncates before awk writes, so for a moment the attribute is zero bytes
# long - and a real sysfs attribute is never seen half-written, so a harness
# that produced one would be making the daemon answer for something the
# hardware cannot do. It showed up as a spurious read failure in the log.
#
# The three files are still written one at a time, and the daemon can read
# between two of them. That much DOES happen on the device, and the
# three-sample hold is what makes it harmless.
write_axis() {
	awk -v v="$2" 'BEGIN { printf "%d\n", v * 9.80665 / 0.009806 }' \
		>"${iio}/.raw.new"
	mv "${iio}/.raw.new" "${iio}/in_accel_$1_raw"
}

turn() {
	write_axis x "$1"
	write_axis y "$2"
	write_axis z "$3"
}

# Start flat and face up, which is a device on a table and decides nothing.
turn 0 0 -1

# THE FAKE LAUNCHER. A real process, because the daemon really does send it a
# real signal, and a hand-built /proc entry so the daemon's scan can find it
# under the root prefix the rest of this test already uses.
#
# The cmdline is written the way the kernel writes one - argv separated by NULs
# - and it is /usr/bin/libra2-launcher2 with its directory on, because the
# daemon matches on the BASENAME of argv[0]. Matching there rather than on comm
# is the point: comm is capped at fifteen characters, so the real launcher
# appears in /proc as "libra2-launcher", which is a different program's name
# (measured on the dev unit, 2026-09-01).
(
	trap 'printf "signalled\n" >>"${fake}/log/usr1"' USR1
	while :; do
		sleep 0.2
	done
) &
launcher_pid=$!
mkdir -p "${fake}/proc/${launcher_pid}"
printf '/usr/bin/libra2-launcher2\0--flag\0' >"${fake}/proc/${launcher_pid}/cmdline"

# THE UINPUT NODE AND A READER ON IT.
#
# A fifo rather than a regular file, because a regular file would accept the
# writes whether or not anything on the other side could make sense of them,
# and what is being checked here is a stream somebody else reads. fd 8 is held
# open read-write by this shell so that neither end ever blocks and the daemon's
# non-blocking open finds a reader already there; the reader itself is a
# separate cat, which is as close to an evdev consumer as a fifo gets. It
# drains into a capture file so the assertions can look at the stream without
# blocking on it.
mkfifo "${fake}/uinput"
exec 8<>"${fake}/uinput"
cat <&8 >"${fake}/capture" &
reader_pid=$!

log="${fake}/log/orientation.log"

"${DAEMON}" \
	-r "${fake}" \
	-d /sys/bus/iio/devices \
	-o "${fake}/run/libra2-orientation" \
	-L libra2-launcher2 \
	-U "${fake}/uinput" \
	-R \
	-t 100 \
	-l "${log}" \
	>"${fake}/log/stderr" 2>&1 &
daemon_pid=$!

cleanup() {
	kill "${daemon_pid}" 2>/dev/null
	kill "${launcher_pid}" 2>/dev/null
	kill "${reader_pid}" 2>/dev/null
	wait "${daemon_pid}" "${launcher_pid}" "${reader_pid}" 2>/dev/null
	exec 8>&- 2>/dev/null
	rm -rf "${fake}"
}
trap cleanup EXIT

# wait_for FILE PATTERN [SECONDS] - poll rather than sleep, so a working daemon
# costs milliseconds and a broken one fails quickly.
wait_for() {
	local f="$1" pat="$2" limit="${3:-15}" i=0
	while [ "${i}" -lt $((limit * 10)) ]; do
		if [ -f "${f}" ] && grep -q -- "${pat}" "${f}"; then
			return 0
		fi
		sleep 0.1
		i=$((i + 1))
	done
	return 1
}

# The MSC_RAW values seen on the wire so far, in order, as two-digit hex.
#
# Each emission is 32 bytes: an EV_MSC MSC_RAW record and a SYN_REPORT, both
# 16 bytes of the device's own input_event layout. Byte 12 of the first is the
# low byte of the value, which is the rotation code.
codes_seen() {
	od -An -v -tu1 "${fake}/capture" 2>/dev/null |
		tr -s ' ' '\n' | grep -v '^$' |
		awk 'NR % 32 == 13 { printf "%02x ", $1 }'
}

# wait_stream EXPECTED [SECONDS] - until the whole stream so far is EXACTLY
# EXPECTED.
#
# The whole stream and not a substring, deliberately. "has 0x1c in it somewhere"
# would be satisfied by the face code the daemon emits at startup, so an
# assertion written that way passes before the thing it is waiting for has
# happened. Each step below states the entire sequence to date, which also
# means a daemon that emitted one code too many fails at the next step rather
# than at the end.
wait_stream() {
	local want="$1" limit="${2:-15}" i=0
	while [ "${i}" -lt $((limit * 10)) ]; do
		if [ "$(codes_seen)" = "${want}" ]; then
			return 0
		fi
		sleep 0.1
		i=$((i + 1))
	done
	return 1
}

if wait_for "${log}" "libra2-orientd .* starting" 15; then
	pass "the daemon started and said so in its log"
else
	fail "the daemon never wrote a startup line"
	printf '          %s\n' "$(tail -5 "${log}" 2>/dev/null)"
	printf '          %s\n' "$(tail -5 "${fake}/log/stderr" 2>/dev/null)"
fi

logtext="$(cat "${log}" 2>/dev/null)"
assert_contains "it found the accelerometer and named it" "${logtext}" "named kx122-accel"
assert_contains "it read the mount matrix out of sysfs rather than assuming one" \
	"${logtext}" "mount matrix 0 -1 0 / -1 0 0 / 0 0 -1"
assert_contains "it says the numbers it is classifying with" "${logtext}" \
	"dead band 32 degrees, hysteresis 15 degrees, 3 samples of hold"
# The test mode has to be loud, or a build that shipped with -R set would look
# exactly like one that did not.
assert_contains "and it says out loud that it is in the uinput test mode" \
	"${logtext}" "TEST MODE"
assert_not_contains "and the uinput node opened, so the stream is real" \
	"${logtext}" "no rotation events will be emitted"

heading "a device lying on a table decides nothing at all"

sleep 1
if [ -e "${fake}/run/libra2-orientation" ]; then
	fail "it published an orientation for a device lying flat"
	printf '          %s\n' "$(cat "${fake}/run/libra2-orientation")"
else
	pass "no orientation file, because flat is not one of the four"
fi
if [ -e "${fake}/log/usr1" ]; then
	fail "and it woke the launcher about it"
else
	pass "and the launcher was left alone"
fi
assert_contains "though it does know which way up the thing is lying" \
	"$(cat "${log}")" "lying face up"
# And it says so on the wire, because the vendor kernel does. KOReader
# discards FRONT and BACK (input.lua:1336-1338); a listener that wants them
# should be able to have them.
if wait_stream "1c " 15; then
	pass "and 0x1c, the vendor's FRONT, is the one thing it emits about it"
else
	fail "a device lying face up emitted [$(codes_seen)] rather than just 1c"
fi

heading "picking it up in portrait publishes, signals and emits"

turn -1 0 0
if wait_for "${fake}/run/libra2-orientation" "^portrait-right$" 15; then
	pass "the orientation was published to the state file"
	assert_eq "and it is one line, one token, nothing else" \
		"portrait-right" "$(cat "${fake}/run/libra2-orientation")"
	assert_eq "one line and no more" "1" \
		"$(wc -l <"${fake}/run/libra2-orientation" | tr -d ' ')"
else
	fail "no orientation file appeared"
	printf '          %s\n' "$(tail -8 "${log}" 2>/dev/null)"
fi

if wait_for "${fake}/log/usr1" "signalled" 15; then
	pass "and the launcher was signalled about it"
else
	fail "the launcher was never signalled"
	printf '          %s\n' "$(tail -8 "${log}" 2>/dev/null)"
fi
assert_contains "the log names the process it found and the signal it sent" \
	"$(cat "${log}")" "SIGUSR1 sent to libra2-launcher2 (pid ${launcher_pid})"

# The temporary file the write goes through must not be left lying about: a
# reader woken by the signal looks for one name, and a stray second one in the
# same directory is a thing nobody reaps.
if [ -e "${fake}/run/libra2-orientation.new" ]; then
	fail "the atomic write left its temporary file behind"
else
	pass "and the temporary it renames from is gone"
fi

heading "and the bytes the reader picked up are the ones KOReader reads"

# THIS IS THE ASSERTION THE WHOLE UINPUT PATH EXISTS FOR. KOReader's
# gyroTranslation turns EV_MSC MSC_RAW 0x17..0x1a into DEVICE_ROTATED_*; if any
# of the numbers below is wrong, a book stops following the device and nothing
# else in this tree would notice.
if wait_stream "1c 18 " 15; then
	pass "0x18, the vendor's PORTRAIT_UP, reached the reader"
else
	fail "nothing, or the wrong thing, came out of the uinput node: [$(codes_seen)]"
fi

# The portrait record, field by field, so the layout is proven once rather than
# assumed by every assertion after it. It is the SECOND record on the wire: the
# first is the face code from the device lying on the table at startup.
first="$(od -An -v -j 32 -N 32 -tu1 "${fake}/capture" 2>/dev/null | tr -s ' ' | sed 's/^ //;s/ $//' | tr '\n' ' ')"
# shellcheck disable=SC2086
set -- ${first}
if [ "$#" -lt 32 ]; then
	fail "the reader collected only $# bytes of the first 32"
else
	assert_eq "the timeval is zeroed for uinput to fill in" "0 0 0 0 0 0 0 0" \
		"$1 $2 $3 $4 $5 $6 $7 $8"
	assert_eq "EV_MSC" "4" "$9"
	assert_eq "and the type's high byte is zero" "0" "${10}"
	assert_eq "MSC_RAW" "3" "${11}"
	assert_eq "and the code's high byte is zero" "0" "${12}"
	assert_eq "the value is 0x18" "24" "${13}"
	assert_eq "and it is a 32-bit little-endian value" "0 0 0" "${14} ${15} ${16}"
	assert_eq "the second event is EV_SYN SYN_REPORT 0" "0 0 0 0" \
		"${25} ${26} ${27} ${28}"
fi
assert_contains "and the log says which code went out" "$(cat "${log}")" \
	"MSC_RAW 0x18 emitted (portrait-right)"

heading "turning it over changes all three, and holding it still changes nothing"

rm -f "${fake}/log/usr1"
turn 1 0 0
if wait_for "${fake}/run/libra2-orientation" "^portrait-left$" 15; then
	pass "the file follows the device over"
else
	fail "the file did not follow"
	printf '          %s\n' "$(tail -8 "${log}" 2>/dev/null)"
fi
if wait_for "${fake}/log/usr1" "signalled" 15; then
	pass "and the launcher was told again"
else
	fail "the launcher was not told about the second turn"
fi
if wait_stream "1c 18 17 " 15; then
	pass "and 0x17, PORTRAIT_DOWN, went out with it"
else
	fail "the second turn emitted nothing: [$(codes_seen)]"
fi

# ON EVERY CHANGE AND NEVER OTHERWISE. A daemon that republished every poll
# would flash the whole panel four times a second, because SIGUSR1 to the
# launcher means "draw one whole frame".
#
# COUNTED, not tested for presence. The fake launcher's trap is asynchronous:
# it appends when the shell gets round to running the handler, which can be
# after the daemon has logged the signal as sent. Deleting the file and
# checking it did not come back would race with a write that was already
# owed.
settle_signals() {
	sleep 0.5
	wc -l <"${fake}/log/usr1" 2>/dev/null | tr -d ' ' || printf '0'
}
before_sig="$(settle_signals)"
before="$(codes_seen)"
sleep 1.5
assert_eq "a device held still signals nothing at all" "${before_sig}" \
	"$(settle_signals)"
assert_eq "and emits nothing either" "${before}" "$(codes_seen)"

heading "the two landscapes are published as themselves, not folded into portrait"

# The LAUNCHER holds its portrait through these, having no landscape layout of
# its own, but that is the launcher's decision to make from the token. The
# daemon's job is to say what the device is doing, and KOReader does lay a book
# out in landscape, so both tokens have to reach the file.
turn 0 1 0
if wait_for "${fake}/run/libra2-orientation" "^landscape-buttons-down$" 15; then
	pass "chip +Y up publishes landscape-buttons-down"
else
	fail "the landscape token never appeared"
	printf '          %s\n' "$(tail -8 "${log}" 2>/dev/null)"
fi
if wait_stream "1c 18 17 19 " 15; then
	pass "and 0x19, LANDSCAPE_RIGHT, went out"
else
	fail "no landscape code was emitted: [$(codes_seen)]"
fi

turn 0 -1 0
if wait_for "${fake}/run/libra2-orientation" "^landscape-buttons-up$" 15; then
	pass "chip -Y up publishes landscape-buttons-up"
else
	fail "the other landscape never appeared"
fi
if wait_stream "1c 18 17 19 1a " 15; then
	pass "and 0x1a, LANDSCAPE_LEFT, went out"
else
	fail "the other landscape code was not emitted: [$(codes_seen)]"
fi

heading "putting it down does not clear the orientation"

# The reader lying down. The file keeps the last real orientation - the device
# has not been turned, it has been put on a table - and the face code goes out
# on the wire instead, which is what the vendor does and what KOReader
# discards.
before_sig="$(settle_signals)"
turn 0 0 -1
if wait_stream "1c 18 17 19 1a 1c " 15; then
	pass "0x1c, the vendor's FRONT, went out for a device lying face up"
else
	fail "no face code was emitted: [$(codes_seen)]"
fi
assert_eq "and the file still holds the last orientation the reader chose" \
	"landscape-buttons-up" "$(cat "${fake}/run/libra2-orientation" 2>/dev/null)"
assert_eq "and the launcher was not woken, because nothing changed" \
	"${before_sig}" "$(settle_signals)"

heading "the whole stream, in order"

# Six changes, six codes, in the order they happened and with nothing between
# them. This is the assertion that catches a daemon that emits twice per change
# or emits on a poll. The first and last are the face code, from the device
# lying on the table at the beginning and at the end.
assert_eq "exactly the six codes the six changes asked for" \
	"1c 18 17 19 1a 1c " "$(codes_seen)"

heading "the sensor going away is survived and said once, not four times a second"

rm -f "${iio}/in_accel_x_raw"
sleep 1.5
n="$(grep -c "cannot read a sample" "${log}" 2>/dev/null || true)"
if [ "${n:-0}" -eq 1 ]; then
	pass "a sensor that stopped answering is complained about exactly once"
else
	fail "the read failure was logged ${n:-0} times in a second and a half"
fi
turn 0 0 -1
if wait_for "${log}" "reading again after" 15; then
	pass "and it says when the readings come back"
else
	fail "it never noticed the sensor return"
fi

heading "--probe prints what the six-position check needs"

probe="$("${DAEMON}" -r "${fake}" -P 2>&1)"
assert_contains "the device it found" "${probe}" "iio:device0"
assert_contains "the matrix it is applying" "${probe}" "0 -1 0 / -1 0 0 / 0 0 -1"
assert_contains "the raw chip vector" "${probe}" "chip"
assert_contains "and the same vector in the device's frame" "${probe}" "device"
assert_contains "the magnitude, which is what catches a scale that is wrong" \
	"${probe}" "magnitude"
assert_contains "and the decision, in the launcher's own words" "${probe}" "decision"

heading "-n decides and publishes nothing"

dry="$(mktemp -d)"
mkdir -p "${dry}/run"
turn -1 0 0
"${DAEMON}" -r "${fake}" -d /sys/bus/iio/devices -o "${dry}/run/orientation" \
	-L libra2-launcher2 -U "${fake}/uinput" -R -t 100 -n \
	>"${dry}/out" 2>&1 &
dry_pid=$!
i=0
while [ "${i}" -lt 30 ] && ! grep -q "dry run, not writing" "${dry}/out" 2>/dev/null; do
	sleep 0.1
	i=$((i + 1))
done
kill "${dry_pid}" 2>/dev/null
wait "${dry_pid}" 2>/dev/null
if [ -e "${dry}/run/orientation" ]; then
	fail "dry run wrote the state file anyway"
else
	pass "dry run writes nothing"
fi
dryout="$(cat "${dry}/out" 2>/dev/null)"
assert_contains "and says what it would have written" "${dryout}" "dry run, not writing"
assert_contains "and what it would have emitted" "${dryout}" "dry run, not emitting"
rm -rf "${dry}"

heading "it stops cleanly"

kill "${daemon_pid}" 2>/dev/null
i=0
while kill -0 "${daemon_pid}" 2>/dev/null && [ "${i}" -lt 100 ]; do
	sleep 0.1
	i=$((i + 1))
done
if kill -0 "${daemon_pid}" 2>/dev/null; then
	fail "the daemon is still running after SIGTERM"
else
	pass "SIGTERM stops it"
fi
assert_contains "and it says how many samples it saw on the way out" "$(cat "${log}")" \
	"stopping after"

heading "the init script"

INIT="${REPO}/mainline/rootfs/etc/init.d/S48libra2-orientd"
assert_file "S48libra2-orientd exists" "${INIT}"
init="$(cat "${INIT}" 2>/dev/null || true)"
# Matching literal script text, so the single quotes are the point: what is
# being asserted is that the init script passes ${PIDFILE} and not its value.
# shellcheck disable=SC2016
assert_contains "it starts the daemon in the background" "${init}" '"${DAEMON}" -B'
# shellcheck disable=SC2016
assert_contains "and hands it the pidfile" "${init}" '-p "${PIDFILE}"'
# shellcheck disable=SC2016
assert_contains "and the launcher name from layout.conf" "${init}" \
	'-L "${POWER_LAUNCHER_PROCESS}"'
# The switch is what decides whether this runs at all: auto rotate off means no
# daemon, not a daemon nobody listens to.
assert_contains "it reads the auto-rotate switch" "${init}" 'SWITCH_FILE'
assert_contains "and does not start when it is off" "${init}" 'auto rotate is off'
# Absent means ON here, which is the opposite of the Bluetooth switch, because
# stock ships Reading orientation set to Auto rotate and ships Bluetooth off.
assert_contains "and an absent switch means on, which the script says out loud" \
	"${init}" "ABSENT MEANS ON"
# A file left by a session that ended badly would have the launcher turning the
# screen to a reading nobody has taken since the device came on.
assert_contains "a stale orientation file is cleared at boot" "${init}" \
	"cleared a leftover"
# shellcheck disable=SC2016
assert_contains "and the file goes when the daemon does" "${init}" \
	'rm -f "${ORIENTATION_FILE}"'

# ROUND 67: orientation.log has a bound, and the rotation happens at the one
# moment it can. The daemon is handed the file with -l and holds it open for
# its whole life, so a rotation while it is running would leave it writing into
# a file nobody can find - which is why launcher.log rotates in libra2-session
# rather than in the launcher.
assert_contains "orientation.log has the bound the whole system uses" "${init}" \
	"LOG_MAX_BYTES=262144"
# shellcheck disable=SC2016
assert_contains "and is set aside rather than truncated" "${init}" \
	'mv "${LOG_FILE}" "${LOG_FILE}.1"'
assert_contains "one generation, said out loud when it happens" "${init}" \
	"orientation.log had reached"
assert_contains "a card that will not take the rename is reported, not fatal" \
	"${init}" "could not be set aside"
# The order is the whole of it: rotate, then start the daemon that opens it.
rotate_at="$(grep -n '^	rotate$' "${INIT}" | head -1 | cut -d: -f1)"
# shellcheck disable=SC2016  # the literal script text, not its expansion
daemon_at="$(grep -n '"${DAEMON}" -B' "${INIT}" | head -1 | cut -d: -f1)"
if [ -n "${rotate_at}" ] && [ -n "${daemon_at}" ] && [ "${rotate_at}" -lt "${daemon_at}" ]; then
	pass "and start() rotates before it starts the daemon that holds the file"
else
	fail "the rotation is not in front of the daemon start (${rotate_at:-none}, ${daemon_at:-none})"
fi
# The house rule: nothing in an init script may block or fail the boot. It is
# start() that rcS runs, so it is start() that is read here - the usage branch
# at the bottom exits non-zero for a mistyped argument, which is a person at a
# prompt and not a boot.
start_body="$(awk '/^start\(\) \{/,/^\}/' "${INIT}")"
if grep -qE '(^|[^_[:alnum:]])(exit|die)([^_[:alnum:]]|$)' <<<"${start_body}"; then
	fail "start() has a path that fails the boot"
else
	pass "no path through start() fails the boot"
fi
assert_contains "and it ends by succeeding whatever happened" "${start_body}" "return 0"

heading "the ARM binary, when the rootfs has been built with it"

work="$(mktemp -d)"
if [ -f "${OUT}/rootfs.tar" ] &&
	tar -C "${work}" -xf "${OUT}/rootfs.tar" ./usr/sbin/libra2-orientd 2>/dev/null; then
	desc="$(file -b "${work}/usr/sbin/libra2-orientd" 2>/dev/null || echo missing)"
	assert_contains "libra2-orientd is ARM" "${desc}" "ARM"
	# The rootfs has no dynamic loader at all, so a dynamically linked
	# daemon would not run on the device even though it built.
	assert_contains "and statically linked" "${desc}" "statically linked"
else
	skip "no libra2-orientd in ${OUT}/rootfs.tar yet; run ./build.sh rootfs to build the package into the image"
fi
rm -rf "${work}"

finish

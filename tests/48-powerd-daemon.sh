#!/usr/bin/env bash
#
# Round 2b: libra2-powerd itself, running, on the build host.
#
# tests/46-powerd-core.sh covers the decisions and tests/47-power.sh covers the
# scripts. Between them sits powerd.c: the poll loop, the reads, the fork and
# exec of pm and poweroff, the /proc scan that finds the launcher, and the
# signal handling. None of that is reachable from a unit test, and all of it is
# code that can be wrong.
#
# So the daemon is built for the host and run for real, with named pipes
# standing in for the evdev nodes, a sysfs tree built here for the battery, two
# one-line scripts standing in for pm and poweroff, and a real background
# process wearing the launcher's name in a /proc tree built here. Synthetic
# 16-byte events go down the pipe and what the daemon does about them is
# checked by looking at what the stubs recorded.
#
# Round 7f: there is no fbink stub any more, because the daemon does not draw.
# A low battery writes a percentage to a file and sends SIGUSR2 to the
# launcher, and both halves are checked below - the file for its contents, the
# signal by giving the fake launcher a trap that leaves a mark.
#
# Every wait here is bounded and polled rather than slept through, so a broken
# daemon fails in a second or two rather than hanging the suite.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WORK=/tmp/libra2-powerd-test
DAEMON="${WORK}/libra2-powerd"

heading "the daemon builds for the host"

buildlog="$(mktemp)"
if bash "${REPO}/tests/powerd/build.sh" "${REPO}" "${WORK}" >/dev/null 2>"${buildlog}"; then
	pass "powerd.c builds with -Wall -Wextra -Werror"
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

heading "it refuses to run with nothing to watch"

# Without an input device there is no power key and no idle clock, so what is
# left is a battery monitor wearing a power manager's name. Loud and fatal;
# S45libra2-power logs it and carries on booting.
out="$("${DAEMON}" -i /nonexistent/event0 -l /dev/null -c /nonexistent 2>&1)"
status=$?
assert_ne "it exits non-zero" "0" "${status}"
assert_contains "and says the device could not be opened" "${out}" \
	"cannot open /nonexistent/event0"
assert_contains "and why that is fatal" "${out}" "there is nothing to do"

heading "the daemon, running"

fake="$(mktemp -d)"
mkdir -p "${fake}/sys/class/power_supply/battery" \
	"${fake}/sys/class/power_supply/ac" \
	"${fake}/sys/class/power_supply/usb" \
	"${fake}/proc/net" "${fake}/run" "${fake}/dev" "${fake}/bin" "${fake}/log"

echo 87 >"${fake}/sys/class/power_supply/battery/capacity"
echo Discharging >"${fake}/sys/class/power_supply/battery/status"
echo -215000 >"${fake}/sys/class/power_supply/battery/current_now"
echo 4121000 >"${fake}/sys/class/power_supply/battery/voltage_now"
echo 0 >"${fake}/sys/class/power_supply/ac/online"
echo 0 >"${fake}/sys/class/power_supply/usb/online"
# Only dropbear listening; a LISTEN socket must not count as a session.
printf '  sl  local_address rem_address   st\n   0: 00000000:0016 00000000:0000 0A 0\n' \
	>"${fake}/proc/net/tcp"
: >"${fake}/proc/net/tcp6"

# Named pipes rather than files: poll() on a regular file always says readable,
# which would spin. A pipe with a writer held open behaves like an evdev node.
mkfifo "${fake}/dev/event0" "${fake}/dev/event3"

for stub in pm poweroff; do
	cat >"${fake}/bin/${stub}" <<EOF
#!/bin/sh
printf '%s\n' "${stub} \$*" >>"${fake}/log/calls"
exit 0
EOF
	chmod 0755 "${fake}/bin/${stub}"
done

cat >"${fake}/power.conf" <<'CONF'
idle_minutes = never
power_off_minutes = never
poll_seconds = 1
battery_log_minutes = 1
resume_settle_ms = 0
debounce_ms = 0
CONF

powerlog="${fake}/log/power.log"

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
	# Recorded and kept alive: the daemon signals more than once (down, and
	# again on the way back up), and a launcher that died on the first one
	# would make the second look like a daemon that never sent it.
	trap 'printf "signalled\n" >>"${fake}/log/usr2"' USR2
	while :; do
		sleep 0.2
	done
) &
launcher_pid=$!
mkdir -p "${fake}/proc/${launcher_pid}"
printf '/usr/bin/libra2-launcher2\0--flag\0' >"${fake}/proc/${launcher_pid}/cmdline"

# Hold both pipes open, for two reasons. A writer that closes gives the daemon
# an end of file, which it quite rightly gives up on. And opening a pipe
# write-only BLOCKS until a reader arrives, which would deadlock against a
# daemon that has not started yet, so these are opened read-write: that never
# blocks, and it keeps a reader on the pipe for the whole test.
exec 8<>"${fake}/dev/event0"
exec 9<>"${fake}/dev/event3"

"${DAEMON}" \
	-c "${fake}/power.conf" \
	-l "${powerlog}" \
	-r "${fake}" \
	-I /run/libra2-nosuspend \
	-k /run/libra2-pm.lock \
	-P /sys/class/power_supply \
	-b battery -a ac -u usb \
	-m "${fake}/bin/pm" \
	-O "${fake}/bin/poweroff" \
	-w "${fake}/run/low-battery" \
	-L libra2-launcher2 \
	-i "${fake}/dev/event0" \
	-i "${fake}/dev/event3" \
	-p "${fake}/run/powerd.pid" \
	>"${fake}/log/stderr" 2>&1 &
daemon_pid=$!

cleanup() {
	exec 8>&- 2>/dev/null
	exec 9>&- 2>/dev/null
	kill "${daemon_pid}" 2>/dev/null
	wait "${daemon_pid}" 2>/dev/null
	kill "${launcher_pid}" 2>/dev/null
	wait "${launcher_pid}" 2>/dev/null
	rm -rf "${fake}"
}
trap cleanup EXIT

# wait_for FILE PATTERN [SECONDS] - poll rather than sleep, so a working
# daemon costs milliseconds and a broken one fails quickly.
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

# One 16-byte little-endian input_event down a pipe, the layout MEASURED on the
# device: two 32-bit timeval words, u16 type, u16 code, s32 value. TYPE CODE
# VALUE are decimal; the timestamp is zeros, because nothing in the daemon
# makes a timing decision from it.
#
# Written in a single call on purpose. evdev delivers whole events, and while
# the daemon copes with a read that lands mid-event, feeding it four separate
# fragments would be testing something the kernel never does.
send_event() {
	local fd="$1" type="$2" code="$3" value="$4" bytes=""
	local b
	for b in 0 0 0 0 0 0 0 0 \
		$((type & 255)) $(((type >> 8) & 255)) \
		$((code & 255)) $(((code >> 8) & 255)) \
		$((value & 255)) $(((value >> 8) & 255)) \
		$(((value >> 16) & 255)) $(((value >> 24) & 255)); do
		bytes="${bytes}$(printf '\\0%03o' "${b}")"
	done
	printf '%b' "${bytes}" >&"${fd}"
}

if wait_for "${powerlog}" "libra2-powerd .* starting" 15; then
	pass "the daemon started and said so in the power log"
else
	fail "the daemon never wrote a startup line"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
	printf '          %s\n' "$(tail -5 "${fake}/log/stderr" 2>/dev/null)"
fi

assert_contains "it logged the settings it is running with" \
	"$(cat "${powerlog}" 2>/dev/null)" "idle_minutes=never"
assert_contains "including the second timer" \
	"$(cat "${powerlog}" 2>/dev/null)" "power_off_minutes=never"
# The word the file used, read back in a sentence rather than as a zero.
assert_contains "and says in words what this device will do on its own" \
	"$(cat "${powerlog}" 2>/dev/null)" \
	"The device neither sleeps nor switches off on its own"
assert_contains "and names the marker that holds both timers off" \
	"$(cat "${powerlog}" 2>/dev/null)" \
	"Neither timer runs while the card is a drive on a computer."

# This tree's nodes carry no type attribute, which no real kernel does; it is
# the shape of a hand-built tree, and the fallback to the configured name is
# what keeps it from being a special case in the daemon. The daemon says which
# way it went either way.
if wait_for "${powerlog}" "mains: no power supply reports type Mains, so falling back to the configured name ac" 15; then
	pass "it says the mains node came from the configured name"
else
	fail "the daemon never said where the mains reading came from"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
if wait_for "${powerlog}" "usb: no power supply reports type USB, so falling back to the configured name usb" 15; then
	pass "and the same for the USB node"
else
	fail "the daemon never said where the USB reading came from"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
# Both nodes exist here and both read 0, so nothing is unknown and the daemon
# has nothing to complain about.
if grep -q "state is UNKNOWN" "${powerlog}" 2>/dev/null; then
	fail "the daemon called a supply unknown when both of them read fine"
else
	pass "and neither is called unknown, because both read"
fi

heading "the battery reading, in the shape the spec asks for"

# TIMESTAMP CAPACITY STATUS CURRENT_NOW VOLTAGE_NOW, raw sysfs values, one
# reading as soon as it starts rather than one interval later.
#
# READ OFF STDERR SINCE ROUND 67, and the section below says why. The reading
# is written the moment it is taken, to both places this daemon writes; what
# changed is that power.log's copy waits in the stdio buffer. This daemon is
# not detached, so stderr has every line as it happens, and the shape of the
# line is the same line either way.
if wait_for "${fake}/log/stderr" "87 Discharging -215000 4121000" 15; then
	pass "a battery reading is written at once, raw and five fields wide"
else
	fail "no battery reading appeared"
	printf '          %s\n' "$(cat "${fake}/log/stderr" 2>/dev/null)"
fi

line="$(grep -m1 -- "87 Discharging" "${fake}/log/stderr" 2>/dev/null)"
assert_eq "the reading has five fields" "5" "$(awk '{print NF}' <<<"${line}")"
if [[ "${line}" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}\  ]]; then
	pass "and starts with a timestamp"
else
	fail "the reading does not start with a timestamp: ${line}"
fi
f2="$(awk '{print $2}' <<<"${line}")"
if [[ "${f2}" =~ ^-?[0-9]+$ ]]; then
	pass "field 2 is a number, which is what makes a reading a reading"
else
	fail "field 2 of the reading is not a number: ${f2}"
fi

heading "round 67: the battery diary waits in the buffer for an event to carry it out"

# WHY: power.log is on vfat mounted `flush`, so every fflush is a FAT metadata
# storm, and the battery line lands every battery_log_minutes for the life of
# the device - 288 of them a day, each one flushed, on the one component in
# this device that wears out. The grammar of the file decides which lines wait:
# a number in field 2 is the diary and it can sit in the stdio buffer, a word
# in field 2 is an event and events go to the card at once.
#
# The reading above has been taken, and every event line written before it is
# already in the file, so this is the buffer and not a daemon that has not got
# there yet.
assert_contains "the event lines before it are on the card" \
	"$(cat "${powerlog}" 2>/dev/null)" "libra2-powerd"
if grep -q -- "87 Discharging -215000 4121000" "${powerlog}" 2>/dev/null; then
	fail "the battery reading was flushed to the card line by line"
else
	pass "and the reading itself is not on the card yet, which is the wear this round is about"
fi

heading "a short press of the power key asks pm to suspend"

# KEY_POWER is 116, EV_KEY is 1. Press then release, well under long_press_ms.
send_event 8 1 116 1
sleep 0.2
send_event 8 1 116 0
send_event 8 0 0 0

if wait_for "${fake}/log/calls" "^pm suspend$" 15; then
	pass "pm suspend was run"
else
	fail "pm was never asked to suspend"
	printf '          calls: %s\n' "$(cat "${fake}/log/calls" 2>/dev/null)"
	printf '          log:   %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "and the log says why" "$(cat "${powerlog}")" \
	"suspending, reason button"
assert_contains "and how long it was gone" "$(cat "${powerlog}")" "awake again after"

# ROUND 67, the other half of the section above: an event line flushes, and
# what it flushes is everything behind it. So the reading that was sitting in
# the buffer is on the card now, in its place in the order, carried out by the
# first thing that happened after it and costing no write of its own.
assert_contains "the buffered battery reading went to the card with it" \
	"$(cat "${powerlog}")" "87 Discharging -215000 4121000"
if [ "$(grep -c -- "87 Discharging -215000 4121000" "${powerlog}")" -ge 1 ] &&
	awk '/87 Discharging -215000 4121000/ { seen = 1 } /suspending, reason button/ { exit !seen }' \
		"${powerlog}"; then
	pass "and it is still in front of the press, which is where it happened"
else
	fail "the buffered reading came out after the event that flushed it"
fi

# ROUND 14O: THE PRESS AND THE EXEC ARE STAMPED, so the leg between a finger
# and pm is a number in the log rather than a guess.
#
# power.log carries pm's own monotonic stamp since round 14k and the launcher's
# since round 37; these two lines put the daemon on the same clock, in the same
# shape, so a press here and a frame in launcher.log subtract. Only these two
# lines carry it: the battery readings in this file have a number in field 2
# and that is the whole grammar of the log.
log="$(cat "${powerlog}")"
assert_contains "the press itself is stamped and named" "${log}" \
	"so this is a short press and a sleep starts here"
assert_contains "and the daemon says the hold is not its business" "${log}" \
	"came back up inside 2000 ms"
assert_contains "and the exec of pm is stamped too" "${log}" \
	"running ${fake}/bin/pm suspend, which is the next thing this process does"

press_line="$(grep -m1 -- "a short press and a sleep starts here" "${powerlog}")"
exec_line="$(grep -m1 -- "which is the next thing this process does" "${powerlog}")"
stamped_shape='^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2} \[[ ]*[0-9]+\.[0-9]{3}\] powerd: '
if [[ "${press_line}" =~ ${stamped_shape} ]]; then
	pass "the press line is the date, then the stamp, then the name"
else
	fail "the press line is not stamped the way the other logs are: ${press_line}"
fi
if [[ "${exec_line}" =~ ${stamped_shape} ]]; then
	pass "and so is the exec line"
else
	fail "the exec line is not stamped the way the other logs are: ${exec_line}"
fi

# The grammar this log has always had: field 2 of a battery reading is a
# number and nothing else in the file has one there. The stamp opens with a
# bracket, so it cannot be read as a reading.
for l in "${press_line}" "${exec_line}"; do
	f2="$(awk '{print $2}' <<<"${l}")"
	if [[ "${f2}" =~ ^-?[0-9]+$ ]]; then
		fail "a stamped line has a number in field 2, like a battery reading: ${l}"
	else
		pass "and it cannot be mistaken for a battery reading (field 2 is ${f2})"
	fi
done

# The press is stamped before the exec, and the two are a fraction of a second
# apart: the daemon acts on the release rather than waiting out a hold timer.
press_at="$(sed -n 's/.*\[ *\([0-9][0-9]*\.[0-9][0-9][0-9]\)\].*/\1/p' <<<"${press_line}")"
exec_at="$(sed -n 's/.*\[ *\([0-9][0-9]*\.[0-9][0-9][0-9]\)\].*/\1/p' <<<"${exec_line}")"
if [ -n "${press_at}" ] && [ -n "${exec_at}" ] &&
	awk -v a="${press_at}" -v b="${exec_at}" 'BEGIN { exit !(a <= b && b - a < 2) }'; then
	pass "the press is stamped at ${press_at} and pm at ${exec_at}, within two seconds of it"
else
	fail "the two stamps do not read as one clock: press ${press_at:-none}, pm ${exec_at:-none}"
fi

heading "shutting the sleep cover sleeps the device, opening it does not"

# EV_SW is 5 and SW_LID is 0. The cover arrives on the gpio-keys node, which is
# the same evdev device as the page buttons (key-cover is a sibling of
# key-pageup in mainline/dts/imx6sll-kobo-libra2.dts), so it is sent down the
# page-key pipe rather than a third one. That is not a convenience: it is the
# reason powerd needs no new input device to see the cover.
: >"${fake}/log/calls"
send_event 9 5 0 1
send_event 9 0 0 0

if wait_for "${fake}/log/calls" "^pm suspend$" 15; then
	pass "pm suspend was run when the cover was shut"
else
	fail "shutting the cover did not suspend"
	printf '          calls: %s\n' "$(cat "${fake}/log/calls" 2>/dev/null)"
	printf '          log:   %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "and the log names the cover, not the button" \
	"$(cat "${powerlog}")" "suspending, reason cover"

# Opening it is a wake, not a request. Nothing may be run.
: >"${fake}/log/calls"
send_event 9 5 0 0
send_event 9 0 0 0
sleep 2
if [ -s "${fake}/log/calls" ]; then
	fail "opening the cover ran something: $(cat "${fake}/log/calls")"
else
	pass "opening the cover runs nothing at all"
fi

# And a repeat of the state already held is not a second request. The kernel
# may re-report a switch at any time.
: >"${fake}/log/calls"
send_event 9 5 0 0
send_event 9 0 0 0
sleep 2
if [ -s "${fake}/log/calls" ]; then
	fail "a repeated open ran something: $(cat "${fake}/log/calls")"
else
	pass "and a repeat of the state it already holds decides nothing"
fi

heading "the sleep verb asks the running daemon, and refuses when there is none"

: >"${fake}/log/calls"
verbout="$("${DAEMON}" sleep -p "${fake}/run/powerd.pid" -l /dev/null 2>&1)"
status=$?
assert_eq "the verb exits 0 when there is a daemon to ask" "0" "${status}"
assert_contains "and says which pid it asked, and how it found it" "${verbout}" \
	"asked libra2-powerd (pid ${daemon_pid}, found by the pidfile)"

if wait_for "${fake}/log/calls" "^pm suspend$" 15; then
	pass "and the daemon really did suspend"
else
	fail "the verb was accepted but nothing suspended"
	printf '          log: %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "the daemon logged the signal" "$(cat "${powerlog}")" \
	"SIGUSR1: a sleep was asked for"
assert_contains "and the reason is the request, not a button nobody pressed" \
	"$(cat "${powerlog}")" "suspending, reason request"

# No daemon: refuse, and name the thing that does work by hand. The -r prefix
# points the /proc scan at this test's own tree, which holds only the fake
# launcher, so the fallback finds nothing either.
verbout="$("${DAEMON}" sleep -p "${fake}/run/nosuch.pid" -r "${fake}" -l /dev/null 2>&1)"
status=$?
assert_ne "the verb exits non-zero when there is nobody to ask" "0" "${status}"
assert_contains "and says so" "${verbout}" \
	"no libra2-powerd is running, so there is nothing to ask"
assert_contains "and names what still works by hand" "${verbout}" "pm suspend"

# The verb must not find ITSELF. It is the same binary under the same argv[0]
# as the daemon, so a scan that did not skip the caller would signal the
# process doing the asking, which on SIGUSR1 is fatal to a program with no
# handler installed yet.
if grep -q "asked libra2-powerd" <<<"${verbout}"; then
	fail "the verb signalled itself"
else
	pass "and it did not find itself in the scan"
fi

heading "round 14q: a sleep already on its way is not started a second time"

# THE RACE, from the bench of 6 September 2026. A press inside a book is the
# launcher's sleep: the reader parks, the launcher runs pm itself, and the park
# RELEASES the inhibitor hook, so the power key belongs to this daemon again
# while that pm is still tearing the device down. A second press in those two
# seconds was a fresh short press here, and the daemon started a second pm on
# top of the first: two suspend entries, two resumes, two restores and two
# gadget rebinds for one sleep.
#
# pm takes /run/libra2-pm.lock before it does anything and drops it on every
# path out. This daemon reads it before it runs pm at all, with no fork and no
# signal: the pid is the first field and the process is alive when /proc has a
# directory for it, which under -r is this test's own tree.
#
# The fake launcher is the holder. It is a real process with a real /proc entry
# in that tree, which is exactly the pair of questions the check asks.
lockfile="${fake}/run/libra2-pm.lock"
printf '%s deep [   281.091]\n' "${launcher_pid}" >"${lockfile}"

: >"${fake}/log/calls"
send_event 8 1 116 1
sleep 0.2
send_event 8 1 116 0
send_event 8 0 0 0

if wait_for "${powerlog}" "a sleep is already on its way, pid ${launcher_pid}" 15; then
	pass "the press is dropped and the daemon says whose sleep it is"
else
	fail "the daemon never said the lock was held"
	printf '          log: %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
sleep 1
if [ -s "${fake}/log/calls" ]; then
	fail "a press with the lock held still ran something: $(cat "${fake}/log/calls")"
else
	pass "and nothing was run: no second pm, no child, no window"
fi

drop_line="$(grep -m1 -- "a sleep is already on its way" "${powerlog}")"
assert_contains "the line names the lock it read" "${drop_line}" \
	"/run/libra2-pm.lock"
assert_contains "and which of the four reasons was dropped" "${drop_line}" \
	"so this button is dropped"
assert_contains "and says what two of them racing costs" "${drop_line}" \
	"two suspends, two resumes and two restores for one press"
if [[ "${drop_line}" =~ ${stamped_shape} ]]; then
	pass "and it is stamped like the press and the exec above it"
else
	fail "the dropped-sleep line is not stamped the way the others are: ${drop_line}"
fi
# The line this one replaces. "suspending, reason button" is written by the
# path that actually runs pm, and a dropped press must not claim it.
before_suspending="$(grep -c "suspending, reason" "${powerlog}")"

# THE COVER, on the same rule. A cover shut while a sleep is on its way is the
# same press arriving as a switch.
: >"${fake}/log/calls"
before_drops="$(grep -c "a sleep is already on its way" "${powerlog}")"
send_event 9 5 0 1
send_event 9 0 0 0
i=0
while [ "${i}" -lt 150 ]; do
	now_drops="$(grep -c "a sleep is already on its way" "${powerlog}")"
	[ "${now_drops}" -gt "${before_drops}" ] && break
	sleep 0.1
	i=$((i + 1))
done
if [ "${now_drops}" -gt "${before_drops}" ]; then
	pass "shutting the cover while a sleep is on its way is dropped too"
else
	fail "the cover was not dropped: the daemon said nothing"
	printf '          log: %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "and the line says it was the cover" \
	"$(tail -n 20 "${powerlog}")" "so this cover is dropped"
if [ -s "${fake}/log/calls" ]; then
	fail "the cover ran a second pm: $(cat "${fake}/log/calls")"
else
	pass "and it ran nothing either"
fi
# Put the cover back where the sections above left it, or the next close would
# be a repeat of a state already held.
send_event 9 5 0 0
send_event 9 0 0 0
sleep 1

# AND THE VERB, which is the same function and therefore the same rule. A
# program asking for a sleep while one is on its way is asking for the sleep
# that is already happening.
: >"${fake}/log/calls"
before_drops="$(grep -c "a sleep is already on its way" "${powerlog}")"
verbout="$("${DAEMON}" sleep -p "${fake}/run/powerd.pid" -l /dev/null 2>&1)"
assert_eq "the verb still exits 0: it asked, and something answered" "0" "$?"
i=0
while [ "${i}" -lt 150 ]; do
	now_drops="$(grep -c "a sleep is already on its way" "${powerlog}")"
	[ "${now_drops}" -gt "${before_drops}" ] && break
	sleep 0.1
	i=$((i + 1))
done
if [ "${now_drops}" -gt "${before_drops}" ]; then
	pass "a request while a sleep is on its way is dropped as well"
else
	fail "the verb was not dropped"
	printf '          log: %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "and the line says it was the request" \
	"$(tail -n 20 "${powerlog}")" "so this request is dropped"
if [ -s "${fake}/log/calls" ]; then
	fail "the verb ran a second pm: $(cat "${fake}/log/calls")"
else
	pass "and nothing was run for it"
fi

assert_eq "not one of the three claimed to be suspending anything" \
	"${before_suspending}" "$(grep -c "suspending, reason" "${powerlog}")"

# NOR DID ONE OF THEM CLAIM A SLEEP STARTS HERE (round 14q item 7). The press
# line is written below this check, so a press dropped for the lock costs the
# one line above it and nothing else.
assert_eq "and none of them said a sleep starts here either" "1" \
	"$(grep -c "a short press and a sleep starts here" "${powerlog}")"

# A LOCK WHOSE PID IS NOT RUNNING IS NOT A SLEEP. 999999 has no directory in
# this tree's /proc, which is how a lock left behind by a pm that was killed
# reads. pm takes such a lock over and says so; the daemon simply does not
# treat it as a sleep in progress.
printf '999999 deep [   100.000]\n' >"${lockfile}"
: >"${fake}/log/calls"
send_event 8 1 116 1
sleep 0.2
send_event 8 1 116 0
send_event 8 0 0 0
if wait_for "${fake}/log/calls" "^pm suspend$" 15; then
	pass "a lock with no process behind it does not stop a sleep"
else
	fail "a stale lock stopped the daemon sleeping the device"
	printf '          log: %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi

# AND WITH THE LOCK GONE IT IS THE ORDINARY PRESS AGAIN, which is the
# assertion that keeps the three above honest: they must fail for the lock and
# for nothing else.
rm -f "${lockfile}"
: >"${fake}/log/calls"
send_event 8 1 116 1
sleep 0.2
send_event 8 1 116 0
send_event 8 0 0 0
if wait_for "${fake}/log/calls" "^pm suspend$" 15; then
	pass "and with the lock gone the very same press sleeps the device"
else
	fail "a press with no lock at all did nothing"
	printf '          log: %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi

# The daemon reads that file and never writes it. pm owns it: it is taken with
# O_EXCL before the first thing a sleep does and removed on every path out of
# one, and two writers of one lock is how a lock ends up held by nobody.
if [ -e "${lockfile}" ]; then
	fail "the daemon created ${lockfile}, which is pm's file to write"
else
	pass "and the daemon never wrote a lock of its own"
fi

heading "round 14l: a sleep asked for inside the resume window is dropped"

# THE FAULT THIS CLOSES, from the working reader's power.log, 5 September 2026.
# The launcher runs "pm suspend" itself for a sleep that came from a book, so
# the press that ends that sleep arrives at a daemon which never heard about
# the cycle. It read as a fresh request: the device woke at 2579.481 and a
# second "pm suspend" started at 2579.638, 157 ms later.
#
# The daemon it takes to show that is a second one, because the daemon above
# runs with resume_settle_ms = 0 - it has to, or every press in this file would
# land in somebody else's window.
sdir="${fake}/settle"
mkdir -p "${sdir}/sys/class/power_supply/battery" \
	"${sdir}/sys/class/power_supply/ac" \
	"${sdir}/sys/class/power_supply/usb" \
	"${sdir}/proc/net" "${sdir}/run" "${sdir}/dev"
echo 87 >"${sdir}/sys/class/power_supply/battery/capacity"
echo Discharging >"${sdir}/sys/class/power_supply/battery/status"
echo 0 >"${sdir}/sys/class/power_supply/ac/online"
echo 0 >"${sdir}/sys/class/power_supply/usb/online"
: >"${sdir}/proc/net/tcp"
: >"${sdir}/proc/net/tcp6"
mkfifo "${sdir}/dev/event0"
cat >"${sdir}/pm" <<EOF
#!/bin/sh
printf 'pm %s\n' "\$*" >>"${sdir}/calls"
exit 0
EOF
chmod 0755 "${sdir}/pm"
cp "${sdir}/pm" "${sdir}/poweroff"

cat >"${sdir}/power.conf" <<'CONF'
idle_minutes = never
power_off_minutes = never
poll_seconds = 1
battery_log_minutes = 0
resume_settle_ms = 5000
debounce_ms = 0
CONF

exec 5<>"${sdir}/dev/event0"
"${DAEMON}" \
	-c "${sdir}/power.conf" -l "${sdir}/power.log" \
	-r "${sdir}" \
	-I /run/libra2-nosuspend \
	-P /sys/class/power_supply -b battery -a ac -u usb \
	-m "${sdir}/pm" -O "${sdir}/poweroff" \
	-w "${sdir}/run/low-battery" \
	-i "${sdir}/dev/event0" \
	-p "${sdir}/run/powerd.pid" \
	>>"${fake}/log/stderr" 2>&1 &
settle_pid=$!

if wait_for "${sdir}/power.log" "libra2-powerd .* starting" 15; then
	pass "the second daemon started, with a five second settle window"
else
	fail "the second daemon never wrote a startup line"
	printf '          %s\n' "$(tail -5 "${sdir}/power.log" 2>/dev/null)"
fi

# One press, one sleep. The pm stub returns at once, so the resume - and the
# window with it - starts the moment that call comes back.
send_event 5 1 116 1
send_event 5 1 116 0
send_event 5 0 0 0

if wait_for "${sdir}/calls" "^pm suspend$" 15; then
	pass "the press slept the device"
else
	fail "the press did not suspend"
	printf '          %s\n' "$(tail -5 "${sdir}/power.log" 2>/dev/null)"
fi

# THE PRESS THAT ENDED THAT SLEEP, arriving after it. This is the round's own
# event: on the working reader it was read as a new short press and a second
# sleep was requested 55 ms after the page came back.
send_event 5 1 116 1
send_event 5 1 116 0
send_event 5 0 0 0
sleep 1
assert_eq "the wake press did not sleep the device a second time" "1" \
	"$(grep -c '^pm suspend$' "${sdir}/calls" 2>/dev/null || echo 0)"

# And now the verb, inside the window. This is the request that used to be
# honoured, and honouring it is the device going straight back to sleep in the
# hand of somebody who has just woken it.
"${DAEMON}" sleep -p "${sdir}/run/powerd.pid" -l /dev/null >/dev/null 2>&1

if wait_for "${sdir}/power.log" "so it was dropped" 10; then
	pass "the daemon dropped it and said so in one line"
else
	fail "the request inside the window was not dropped"
	printf '          %s\n' "$(tail -5 "${sdir}/power.log" 2>/dev/null)"
fi
assert_contains "and the line says how long the window is" \
	"$(cat "${sdir}/power.log" 2>/dev/null)" \
	"asked for inside the 5000 ms after a resume"
assert_contains "and what it is for" \
	"$(cat "${sdir}/power.log" 2>/dev/null)" \
	"the press that ended the last sleep"
assert_eq "and pm was run once for this press, not twice" "1" \
	"$(grep -c '^pm suspend$' "${sdir}/calls" 2>/dev/null || echo 0)"
assert_not_contains "so no second sleep was even started" \
	"$(cat "${sdir}/power.log" 2>/dev/null)" "suspending, reason request"

# A window and not a refusal: past it, the verb is the verb again.
sleep 5.5
"${DAEMON}" sleep -p "${sdir}/run/powerd.pid" -l /dev/null >/dev/null 2>&1
if wait_for "${sdir}/power.log" "suspending, reason request" 10; then
	pass "and once the window has passed the same verb sleeps the device"
else
	fail "the verb stopped working altogether"
	printf '          %s\n' "$(tail -5 "${sdir}/power.log" 2>/dev/null)"
fi
assert_eq "which is the second pm run of this section" "2" \
	"$(grep -c '^pm suspend$' "${sdir}/calls" 2>/dev/null || echo 0)"

kill "${settle_pid}" 2>/dev/null
wait "${settle_pid}" 2>/dev/null
exec 5>&- 2>/dev/null

heading "round 14p: the key is ignored while the daemon's own pm is running"

# THE FAULT THIS CLOSES, from the working reader's power.log, 5 September 2026.
# A press that landed while the daemon's OWN "pm suspend" was still running was
# read as a new short press at 887.051, before pm's own "the launcher was told
# to repaint" at 887.153, and the daemon started a second sleep while the
# launcher was still drawing the wake. pm then reported that nothing had taken
# the sleep card within 1500 ms and drew the splash instead.
#
# The section above is the sleep somebody else ran. This is the one the daemon
# runs itself, which is the stretch it is blocked in waitpid for: the kernel
# holds the press in the evdev buffer for the whole of it, and what decides
# whether that press ends a sleep or starts one is when the daemon reads it.
#
# So this pm stub takes its time, which the two above do not. Everything sent
# to the pipe while the marker file exists is a press that arrived mid-sleep.
odir="${fake}/own"
mkdir -p "${odir}/sys/class/power_supply/battery" \
	"${odir}/sys/class/power_supply/ac" \
	"${odir}/sys/class/power_supply/usb" \
	"${odir}/proc/net" "${odir}/run" "${odir}/dev"
echo 87 >"${odir}/sys/class/power_supply/battery/capacity"
echo Discharging >"${odir}/sys/class/power_supply/battery/status"
echo 0 >"${odir}/sys/class/power_supply/ac/online"
echo 0 >"${odir}/sys/class/power_supply/usb/online"
: >"${odir}/proc/net/tcp"
: >"${odir}/proc/net/tcp6"
mkfifo "${odir}/dev/event0"

cat >"${odir}/pm" <<EOF
#!/bin/sh
printf 'pm %s\n' "\$*" >>"${odir}/calls"
: >"${odir}/pm-running"
sleep 2
rm -f "${odir}/pm-running"
exit 0
EOF
chmod 0755 "${odir}/pm"
cat >"${odir}/poweroff" <<EOF
#!/bin/sh
printf 'poweroff %s\n' "\$*" >>"${odir}/calls"
exit 0
EOF
chmod 0755 "${odir}/poweroff"

cat >"${odir}/power.conf" <<'CONF'
idle_minutes = never
power_off_minutes = never
poll_seconds = 1
battery_log_minutes = 0
resume_settle_ms = 3000
debounce_ms = 0
CONF

exec 4<>"${odir}/dev/event0"
"${DAEMON}" \
	-c "${odir}/power.conf" -l "${odir}/power.log" \
	-r "${odir}" \
	-I /run/libra2-nosuspend \
	-P /sys/class/power_supply -b battery -a ac -u usb \
	-m "${odir}/pm" -O "${odir}/poweroff" \
	-w "${odir}/run/low-battery" \
	-i "${odir}/dev/event0" \
	-p "${odir}/run/powerd.pid" \
	>>"${fake}/log/stderr" 2>&1 &
own_pid=$!

if wait_for "${odir}/power.log" "libra2-powerd .* starting" 15; then
	pass "a third daemon started, with a pm that takes two seconds"
else
	fail "the third daemon never wrote a startup line"
	printf '          %s\n' "$(tail -5 "${odir}/power.log" 2>/dev/null)"
fi

# THE SLEEP. One short press, and pm is now running for two seconds.
send_event 4 1 116 1
send_event 4 1 116 0
send_event 4 0 0 0

if wait_for "${odir}/calls" "^pm suspend$" 15; then
	pass "the press slept the device"
else
	fail "the press did not suspend"
	printf '          %s\n' "$(tail -5 "${odir}/power.log" 2>/dev/null)"
fi

# THE PRESS THAT ENDS IT, delivered while pm is still going. On the device this
# is the finger that woke the thing; here it is the same 16 bytes down the same
# pipe, and the daemon is blocked in waitpid either way.
if [ -f "${odir}/pm-running" ]; then
	pass "and pm is still running, which is when the wake press arrives"
else
	fail "the pm stub had already finished: this section proves nothing"
fi
send_event 4 1 116 1
send_event 4 1 116 0
send_event 4 0 0 0

if wait_for "${odir}/power.log" "arrived while .* suspend was running and were dropped" 15; then
	pass "the daemon dropped it and said so in one line"
else
	fail "the press inside the daemon's own sleep was not dropped"
	printf '          %s\n' "$(tail -8 "${odir}/power.log" 2>/dev/null)"
fi
own_log="$(cat "${odir}/power.log" 2>/dev/null)"
assert_contains "and the line counts the two halves of the press" "${own_log}" \
	"2 input event(s) arrived while"
assert_contains "and says what it would have cost to act on it" "${own_log}" \
	"starts a second sleep while the launcher is still drawing the wake"
assert_contains "and how long the key stays ignored after the child returns" \
	"${own_log}" "for the 3000 ms after it returns"
assert_eq "so only one sleep was ever started" "1" \
	"$(grep -c 'suspending, reason button' "${odir}/power.log" 2>/dev/null || echo 0)"
assert_eq "and pm was run once for that press, not twice" "1" \
	"$(grep -c '^pm suspend$' "${odir}/calls" 2>/dev/null || echo 0)"

# The drop line is stamped, like the press and the exec above it: it is the
# moment the events were read, so it subtracts against pm's own log.
drop_line="$(grep -m1 -- "arrived while" "${odir}/power.log")"
if [[ "${drop_line}" =~ ${stamped_shape} ]]; then
	pass "the drop line is stamped the way the other two are"
else
	fail "the drop line is not stamped: ${drop_line}"
fi

# AND THE SETTLE WINDOW BEHIND IT. The child has returned, so the window above
# is shut; the 3000 ms one is open, and a press inside it is dropped by the
# rule round 14l shipped, which until now did that silently.
send_event 4 1 116 1
send_event 4 1 116 0
send_event 4 0 0 0

if wait_for "${odir}/power.log" "inside the 3000 ms after a resume were dropped" 10; then
	pass "a press inside the settle after the child returned is dropped too"
else
	fail "the press inside the settle window was not dropped or not said"
	printf '          %s\n' "$(tail -8 "${odir}/power.log" 2>/dev/null)"
fi
assert_contains "and the line says why the daemon hears that press at all" \
	"$(cat "${odir}/power.log" 2>/dev/null)" \
	"reaches this daemon as well as the app in front"
assert_eq "and pm has still been run once" "1" \
	"$(grep -c '^pm suspend$' "${odir}/calls" 2>/dev/null || echo 0)"

# A WINDOW AND NOT A DEAF DAEMON. Past both halves, the key is the key.
sleep 3.5
send_event 4 1 116 1
send_event 4 1 116 0
send_event 4 0 0 0
i=0
while [ "${i}" -lt 100 ]; do
	[ "$(grep -c '^pm suspend$' "${odir}/calls" 2>/dev/null || echo 0)" -ge 2 ] && break
	sleep 0.1
	i=$((i + 1))
done
if [ "$(grep -c '^pm suspend$' "${odir}/calls" 2>/dev/null || echo 0)" -ge 2 ]; then
	pass "and a press after both windows sleeps the device again"
else
	fail "the daemon stopped answering the power key altogether"
	printf '          %s\n' "$(tail -8 "${odir}/power.log" 2>/dev/null)"
fi
assert_eq "which is the second pm run of this section" "2" \
	"$(grep -c '^pm suspend$' "${odir}/calls" 2>/dev/null || echo 0)"

kill "${own_pid}" 2>/dev/null
wait "${own_pid}" 2>/dev/null
exec 4>&- 2>/dev/null

# AND THE SAME THING WITH NO SETTLE WINDOW AT ALL, which is what proves the new
# window carries its own weight.
#
# The daemon above has resume_settle_ms = 3000, so a press dropped there could
# have been dropped by round 14l's rule a moment later instead. This one has
# the window switched off: the only thing between the wake press and a second
# sleep is the read that happens while the daemon's own pm is still open. The
# device this ships on runs 1000, but a setting is a setting and the rule must
# not depend on it.
zdir="${fake}/nosettle"
mkdir -p "${zdir}/sys/class/power_supply/battery" \
	"${zdir}/sys/class/power_supply/ac" \
	"${zdir}/sys/class/power_supply/usb" \
	"${zdir}/proc/net" "${zdir}/run" "${zdir}/dev"
echo 87 >"${zdir}/sys/class/power_supply/battery/capacity"
echo Discharging >"${zdir}/sys/class/power_supply/battery/status"
echo 0 >"${zdir}/sys/class/power_supply/ac/online"
echo 0 >"${zdir}/sys/class/power_supply/usb/online"
: >"${zdir}/proc/net/tcp"
: >"${zdir}/proc/net/tcp6"
mkfifo "${zdir}/dev/event0"
sed "s|${odir}|${zdir}|g" "${odir}/pm" >"${zdir}/pm"
chmod 0755 "${zdir}/pm"
sed "s|${odir}|${zdir}|g" "${odir}/poweroff" >"${zdir}/poweroff"
chmod 0755 "${zdir}/poweroff"
cat >"${zdir}/power.conf" <<'CONF'
idle_minutes = never
power_off_minutes = never
poll_seconds = 1
battery_log_minutes = 0
resume_settle_ms = 0
debounce_ms = 0
CONF

exec 3<>"${zdir}/dev/event0"
"${DAEMON}" \
	-c "${zdir}/power.conf" -l "${zdir}/power.log" \
	-r "${zdir}" \
	-I /run/libra2-nosuspend \
	-P /sys/class/power_supply -b battery -a ac -u usb \
	-m "${zdir}/pm" -O "${zdir}/poweroff" \
	-w "${zdir}/run/low-battery" \
	-i "${zdir}/dev/event0" \
	-p "${zdir}/run/powerd.pid" \
	>>"${fake}/log/stderr" 2>&1 &
nosettle_pid=$!

if wait_for "${zdir}/power.log" "libra2-powerd .* starting" 15; then
	pass "a fourth daemon started, with the settle window switched off"
else
	fail "the fourth daemon never wrote a startup line"
	printf '          %s\n' "$(tail -5 "${zdir}/power.log" 2>/dev/null)"
fi

send_event 3 1 116 1
send_event 3 1 116 0
send_event 3 0 0 0
if wait_for "${zdir}/calls" "^pm suspend$" 15; then
	pass "the press slept the device"
else
	fail "the press did not suspend"
	printf '          %s\n' "$(tail -5 "${zdir}/power.log" 2>/dev/null)"
fi

if [ -f "${zdir}/pm-running" ]; then
	pass "and pm is still running, so the wake press lands inside the sleep"
else
	fail "the pm stub had already finished: this section proves nothing"
fi
send_event 3 1 116 1
send_event 3 1 116 0
send_event 3 0 0 0

if wait_for "${zdir}/power.log" "arrived while .* suspend was running and were dropped" 15; then
	pass "the daemon dropped it with no settle window to fall back on"
else
	fail "the press was not dropped when resume_settle_ms is 0"
	printf '          %s\n' "$(tail -8 "${zdir}/power.log" 2>/dev/null)"
fi
assert_contains "and the line still says how long the key is ignored for" \
	"$(cat "${zdir}/power.log" 2>/dev/null)" "for the 0 ms after it returns"
sleep 1
assert_eq "and no second sleep was started" "1" \
	"$(grep -c '^pm suspend$' "${zdir}/calls" 2>/dev/null || echo 0)"

# And with the window at zero the very next press works at once, which is the
# whole of what a settle of 0 asks for.
send_event 3 1 116 1
send_event 3 1 116 0
send_event 3 0 0 0
i=0
while [ "${i}" -lt 100 ]; do
	[ "$(grep -c '^pm suspend$' "${zdir}/calls" 2>/dev/null || echo 0)" -ge 2 ] && break
	sleep 0.1
	i=$((i + 1))
done
assert_eq "and the next press sleeps the device again straight away" "2" \
	"$(grep -c '^pm suspend$' "${zdir}/calls" 2>/dev/null || echo 0)"

kill "${nosettle_pid}" 2>/dev/null
wait "${nosettle_pid}" 2>/dev/null
exec 3>&- 2>/dev/null

heading "round 14q: every resume the daemon can see opens the settle window"

# THE FAULT, from the bench of 6 September 2026, in a book. A press inside a
# book is the reader's own sleep, run through the launcher's pm: the reader
# parks, the inhibitor hook goes with it, and the power key is this daemon's
# again from that instant.
#
#   198.728  kernel:  suspend exit                       (about a second asleep)
#   198.791  powerd:  the power key came back up ... a sleep starts here
#   198.815  powerd:  running pm suspend         <- a second sleep, from the WAKE press
#   198.913  reader:  resumed, holds the hook again      <- 185 ms after the resume
#
# ROUND 14L'S NOTICE DID NOT FIRE, AND IT WAS THE THRESHOLD RATHER THAN THE
# ORDER. That notice has run in front of the events of its own pass since round
# 14l, which is the build the bench ran; the only gate left between the reading
# and the window was PD_FOREIGN_SLEEP_MS, half a second, and a sleep can be
# shorter than that. A suspend is a suspend, so any gap at all opens the window
# now.
#
# THE CLOCKS ARE FAKED HERE, and there is no honest alternative: a container
# cannot suspend. A small LD_PRELOAD shim adds the milliseconds written in a
# file to every CLOCK_BOOTTIME reading and leaves CLOCK_MONOTONIC alone, which
# is the shape a suspend leaves behind and the only shape it leaves. Raising
# the number in that file between two passes IS a sleep as far as this daemon
# can tell, which is exactly what the daemon has to decide from on the device.
gdir="${fake}/gap"
mkdir -p "${gdir}/sys/class/power_supply/battery" \
	"${gdir}/sys/class/power_supply/ac" \
	"${gdir}/sys/class/power_supply/usb" \
	"${gdir}/proc/net" "${gdir}/run" "${gdir}/dev"
echo 87 >"${gdir}/sys/class/power_supply/battery/capacity"
echo Discharging >"${gdir}/sys/class/power_supply/battery/status"
echo 0 >"${gdir}/sys/class/power_supply/ac/online"
echo 0 >"${gdir}/sys/class/power_supply/usb/online"
: >"${gdir}/proc/net/tcp"
: >"${gdir}/proc/net/tcp6"
mkfifo "${gdir}/dev/event0"
# The fake launcher is a real process; this tree needs its /proc entry, because
# that is the second half of the question the lock check asks.
mkdir -p "${gdir}/proc/${launcher_pid}"
cat >"${gdir}/pm" <<EOF
#!/bin/sh
printf 'pm %s\n' "\$*" >>"${gdir}/calls"
exit 0
EOF
chmod 0755 "${gdir}/pm"
cp "${gdir}/pm" "${gdir}/poweroff"

cat >"${gdir}/shim.c" <<'SHIM'
/*
 * A suspend, for a machine that cannot suspend.
 *
 * CLOCK_BOOTTIME counts the time a device spends asleep and CLOCK_MONOTONIC
 * does not, so the gap between them IS the sleep. This adds the milliseconds
 * in LIBRA2_TEST_BOOT_GAP_FILE to every boot-clock reading and touches nothing
 * else, so raising that number between two passes of the daemon's poll loop
 * looks exactly like a suspend that happened inside the poll and nothing else
 * looks like one. The file is read on every call rather than at load time,
 * which is the whole point: the number has to be able to change while the
 * daemon is running.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static int (*real_clock_gettime)(clockid_t, struct timespec *);

int clock_gettime(clockid_t clk, struct timespec *ts)
{
	int rc;

	if (real_clock_gettime == NULL) {
		real_clock_gettime = (int (*)(clockid_t, struct timespec *))
			dlsym(RTLD_NEXT, "clock_gettime");
		if (real_clock_gettime == NULL)
			return -1;
	}

	rc = real_clock_gettime(clk, ts);
	if (rc == 0 && clk == CLOCK_BOOTTIME) {
		const char *path = getenv("LIBRA2_TEST_BOOT_GAP_FILE");
		long long add = 0;

		if (path != NULL) {
			FILE *f = fopen(path, "r");

			if (f != NULL) {
				if (fscanf(f, "%lld", &add) != 1)
					add = 0;
				fclose(f);
			}
		}
		ts->tv_sec += add / 1000;
		ts->tv_nsec += (add % 1000) * 1000000L;
		if (ts->tv_nsec >= 1000000000L) {
			ts->tv_nsec -= 1000000000L;
			ts->tv_sec += 1;
		}
	}
	return rc;
}
SHIM

if "${CC:-cc}" -std=gnu99 -Wall -Wextra -Werror -shared -fPIC -O1 \
	-o "${gdir}/shim.so" "${gdir}/shim.c" -ldl 2>"${gdir}/shim.err"; then
	pass "the boot-clock shim builds, so a sleep can be handed to the daemon"
else
	fail "the boot-clock shim would not build: everything below it proves nothing"
	sed 's/^/          /' "${gdir}/shim.err"
fi
echo 0 >"${gdir}/gapms"

# poll_seconds is 60 so that the only passes this daemon takes are the ones
# this test gives it. A pass taken on a timer could read the gap before the
# event meant to land in the same pass as it, and the round's own assertion is
# about one pass rather than about two in a row.
cat >"${gdir}/power.conf" <<'CONF'
idle_minutes = never
power_off_minutes = never
poll_seconds = 60
battery_log_minutes = 0
resume_settle_ms = 1000
debounce_ms = 0
CONF

exec 6<>"${gdir}/dev/event0"
LD_PRELOAD="${gdir}/shim.so" LIBRA2_TEST_BOOT_GAP_FILE="${gdir}/gapms" \
	"${DAEMON}" \
	-v \
	-c "${gdir}/power.conf" -l "${gdir}/power.log" \
	-r "${gdir}" \
	-I /run/libra2-nosuspend \
	-k /run/libra2-pm.lock \
	-P /sys/class/power_supply -b battery -a ac -u usb \
	-m "${gdir}/pm" -O "${gdir}/poweroff" \
	-w "${gdir}/run/low-battery" \
	-i "${gdir}/dev/event0" \
	-p "${gdir}/run/powerd.pid" \
	>>"${fake}/log/stderr" 2>&1 &
gap_pid=$!

# -v writes one line per pass of the poll loop, which is how this section knows
# a pass has happened without sleeping on a guess. The line is written after
# the decision, so seeing it means the clocks for that pass were read a moment
# earlier and the next reading belongs to the next pass.
gap_passes() {
	local n
	n="$(grep -c "card shared" "${gdir}/power.log" 2>/dev/null || true)"
	printf '%s\n' "${n:-0}"
}
gap_wait_passes() {
	local want="$1" i=0
	while [ "${i}" -lt 200 ]; do
		[ "$(gap_passes)" -ge "${want}" ] && return 0
		sleep 0.1
		i=$((i + 1))
	done
	return 1
}
gap_drops() {
	local n
	n="$(grep -c "input event(s) inside the 1000 ms after a resume were dropped" \
		"${gdir}/power.log" 2>/dev/null || true)"
	printf '%s\n' "${n:-0}"
}

if wait_for "${gdir}/power.log" "libra2-powerd .* starting" 15; then
	pass "a fifth daemon started, with a faked boot clock and a one second window"
else
	fail "the fifth daemon never wrote a startup line"
	printf '          %s\n' "$(tail -5 "${gdir}/power.log" 2>/dev/null)"
fi

# ONE PASS TO TAKE THE FIRST CLOCK READING, which decides nothing because it has
# nothing to be compared with. EV_SYN is a frame separator rather than anything
# a person did, so it wakes the poll and changes no state.
send_event 6 0 0 0
if gap_wait_passes 1; then
	pass "it took a pass, and with it the reading the next gap is measured against"
else
	fail "the daemon never took a pass at all"
	printf '          %s\n' "$(tail -5 "${gdir}/power.log" 2>/dev/null)"
fi

# THE PRESS GOES DOWN WHILE THE DEVICE IS AWAKE. Without it the release below
# would be a release with no press behind it, which a different rule drops, and
# this section would prove nothing.
n="$(gap_passes)"
send_event 6 1 116 1
gap_wait_passes "$((n + 1))" || fail "the daemon never read the press going down"

# AND NOW 300 MS OF SLEEP, with the release in the same pass as the reading.
: >"${gdir}/calls"
echo 300 >"${gdir}/gapms"
send_event 6 1 116 0
send_event 6 0 0 0

if wait_for "${gdir}/power.log" "(300 ms of boot clock with the monotonic clock stopped" 15; then
	pass "300 ms of boot clock with the monotonic clock stopped is a sleep"
else
	fail "the daemon did not see a 300 ms sleep, which the old threshold would also have missed"
	printf '          %s\n' "$(tail -6 "${gdir}/power.log" 2>/dev/null)"
fi
if wait_for "${gdir}/power.log" "1 input event(s) inside the 1000 ms after a resume were dropped" 10; then
	pass "and the release in that same pass fell inside the window it opened"
else
	fail "the release in the pass that saw the gap was not dropped"
	printf '          %s\n' "$(tail -8 "${gdir}/power.log" 2>/dev/null)"
fi
sleep 0.5
if [ -s "${gdir}/calls" ]; then
	fail "the wake press slept the device a second time: $(cat "${gdir}/calls")"
else
	pass "so nothing was run: no second sleep for one press"
fi

# A one-millisecond rounding change must leave a real key press intact.
sleep 1.3
n="$(gap_passes)"
send_event 6 1 116 1
gap_wait_passes "$((n + 1))" || fail "the daemon never read the second press going down"
: >"${gdir}/calls"
echo 301 >"${gdir}/gapms"
send_event 6 1 116 0
send_event 6 0 0 0
if wait_for "${gdir}/calls" "^pm suspend$" 15; then
	pass "one millisecond of sampling jitter does not swallow a real press"
else
	fail "clock jitter swallowed the real power press"
fi
assert_eq "jitter adds no resume-drop summary" "1" "$(gap_drops)"
if grep -q "(1 ms of boot clock with the monotonic clock stopped" "${gdir}/power.log"; then
	fail "jitter was reported as sleep"
else
	pass "jitter is not reported as sleep"
fi

# THE CONTROL, which is what keeps both of those honest: no gap at all, the very
# same press, and the device sleeps.
sleep 1.3
n="$(gap_passes)"
send_event 6 1 116 1
gap_wait_passes "$((n + 1))" || fail "the daemon never read the third press going down"
: >"${gdir}/calls"
send_event 6 1 116 0
send_event 6 0 0 0
if wait_for "${gdir}/calls" "^pm suspend$" 15; then
	pass "with no gap at all the same release sleeps the device"
else
	fail "a press with no gap and no lock did nothing"
	printf '          %s\n' "$(tail -8 "${gdir}/power.log" 2>/dev/null)"
fi
assert_eq "and the window dropped nothing that time" "1" "$(gap_drops)"

heading "round 14q: pm's lock going away is a resume too"

# WHILE THE LOCK IS HELD the press is dropped where the sleep would have
# started, which is this round's first half. The instant it is dropped the
# other pm has finished its cycle and the app in front has not necessarily
# taken the key back: on the bench the reader retook the inhibitor hook 185 ms
# after the resume and the release of the press that woke the device arrived
# 63 ms after it, inside that gap and inside nobody's rule.
sleep 1.3
: >"${gdir}/calls"
drops_before="$(gap_drops)"

# The press goes down with no lock anywhere.
n="$(gap_passes)"
send_event 6 1 116 1
gap_wait_passes "$((n + 1))" || fail "the daemon never read the press going down"

# A LOCK PRESENT ON ONE PASS. The holder is the fake launcher: a real process
# with a real /proc entry in this tree, which is the pair of questions the
# check asks.
printf '%s deep [   281.091]\n' "${launcher_pid}" >"${gdir}/run/libra2-pm.lock"
n="$(gap_passes)"
send_event 6 0 0 0
gap_wait_passes "$((n + 1))" || fail "the daemon never took a pass with the lock held"

# AND GONE ON THE NEXT, with the release on that next pass.
rm -f "${gdir}/run/libra2-pm.lock"
send_event 6 1 116 0
send_event 6 0 0 0

if wait_for "${gdir}/power.log" "has finished and let go of /run/libra2-pm.lock" 15; then
	pass "the lock going away is a resume this daemon can see"
else
	fail "the daemon never noticed somebody else's sleep finishing"
	printf '          %s\n' "$(tail -8 "${gdir}/power.log" 2>/dev/null)"
fi
i=0
while [ "${i}" -lt 100 ]; do
	[ "$(gap_drops)" -gt "${drops_before}" ] && break
	sleep 0.1
	i=$((i + 1))
done
assert_eq "and the release on that pass fell inside the window the edge opened" \
	"$((drops_before + 1))" "$(gap_drops)"
assert_contains "the line says how long the key is ignored for" \
	"$(grep -m1 -- "has finished and let go of" "${gdir}/power.log")" \
	"the power key is ignored for 1000 ms"
sleep 0.5
if [ -s "${gdir}/calls" ]; then
	fail "the release after the lock went away slept the device: $(cat "${gdir}/calls")"
else
	pass "and no pm was run for it"
fi
assert_eq "and it did not claim a sleep starts here either" "2" \
	"$(grep -c "a short press and a sleep starts here" "${gdir}/power.log")"

# A WINDOW AND NOT A REFUSAL. Past it the same press is the reader's again,
# which is the assertion that keeps every drop above honest.
sleep 1.3
: >"${gdir}/calls"
send_event 6 1 116 1
send_event 6 1 116 0
send_event 6 0 0 0
if wait_for "${gdir}/calls" "^pm suspend$" 15; then
	pass "past the window the very same press sleeps the device"
else
	fail "the daemon stopped answering the power key altogether"
	printf '          %s\n' "$(tail -8 "${gdir}/power.log" 2>/dev/null)"
fi

# The daemon reads that lock every pass and never writes one.
if [ -e "${gdir}/run/libra2-pm.lock" ]; then
	fail "the daemon left a lock of its own behind, which is pm's file to write"
else
	pass "and it wrote no lock of its own while watching for one"
fi

kill "${gap_pid}" 2>/dev/null
wait "${gap_pid}" 2>/dev/null
exec 6>&- 2>/dev/null

heading "an ssh session over the cable is warned about before it is cut"

# A deliberate sleep does not wait for an ssh session to end: ssh_inhibits
# holds off the IDLE clock only, because the inhibitors exist to stop the
# device sleeping behind you rather than to stop you sleeping it. What is owed
# is that the log says what is about to be lost, and why it cannot be kept.
printf '  sl  local_address rem_address   st\n   0: 00000000:0016 00000000:0000 0A 0\n   1: 0100007F:0016 0100007F:C001 01 0\n' \
	>"${fake}/proc/net/tcp"
: >"${fake}/log/calls"
send_event 8 1 116 1
sleep 0.2
send_event 8 1 116 0
send_event 8 0 0 0

if wait_for "${powerlog}" "will be dropped" 15; then
	pass "the log warns that the session will be dropped"
else
	fail "nothing warned that an ssh session was about to be cut"
	printf '          log: %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "and says why it cannot be kept" "$(cat "${powerlog}")" \
	"the USB gadget re-enumerates across a suspend"
assert_contains "and that the link itself does come back" "$(cat "${powerlog}")" \
	"the link comes back but this connection does not"
if wait_for "${fake}/log/calls" "^pm suspend$" 15; then
	pass "and it sleeps anyway, because a press is a person deciding"
else
	fail "the ssh session stopped a deliberate press, which is not the policy"
fi

# Back to a listener only, so the sections after this one see the tree they
# were written against.
printf '  sl  local_address rem_address   st\n   0: 00000000:0016 00000000:0000 0A 0\n' \
	>"${fake}/proc/net/tcp"

heading "a press held past long_press_ms is left to the PMIC"

: >"${fake}/log/calls"
send_event 8 1 116 1
sleep 2.4
send_event 8 1 116 0
send_event 8 0 0 0
sleep 1.5
if grep -q "pm suspend" "${fake}/log/calls" 2>/dev/null; then
	fail "a long press suspended, and it should have been ignored"
else
	pass "a long press does nothing, because holding the button is the poweroff gesture"
fi

heading "the hook file stops even a deliberate press"

# ROUND 14Q ITEM 7: A PRESS THE DAEMON STOOD DOWN FROM SAYS SO, and does not
# claim a sleep. On the bench of 6 September 2026 this daemon wrote "a sleep
# starts here" at 195.659 while the reader in front held this very hook and the
# sleep was the launcher's, which is a line the log then has to take back. The
# sentence now belongs to the one place in the program where a sleep really
# does start, which is below the lock check in do_suspend.
: >"${fake}/log/calls"
: >"${fake}/run/libra2-nosuspend"
presses_before="$(grep -c "a short press and a sleep starts here" "${powerlog}")"
send_event 8 1 116 1
sleep 0.2
send_event 8 1 116 0
send_event 8 0 0 0
if wait_for "${powerlog}" "this daemon stood down" 15; then
	pass "the daemon says in one line that it stood down for the app in front"
else
	fail "the daemon said nothing at all about a press it stood down from"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
stood_line="$(grep -m1 -- "this daemon stood down" "${powerlog}")"
assert_contains "and the line names what is holding the key" "${stood_line}" \
	"the nosuspend hook file is held"
assert_contains "and says the app in front runs its own sleep" "${stood_line}" \
	"the app in front owns this key and runs its own sleep"
if [[ "${stood_line}" =~ ${stamped_shape} ]]; then
	pass "and it is stamped with the instant the release was read"
else
	fail "the stand-down line is not stamped like the others: ${stood_line}"
fi
assert_eq "and nothing claimed that a sleep starts here" "${presses_before}" \
	"$(grep -c "a short press and a sleep starts here" "${powerlog}")"
if wait_for "${powerlog}" "held off by the nosuspend hook file" 15; then
	pass "the daemon says the hook file is holding suspend off"
else
	fail "the daemon never noticed the hook file"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
if grep -q "pm suspend" "${fake}/log/calls" 2>/dev/null; then
	fail "it suspended anyway"
else
	pass "and did not run pm"
fi
rm -f "${fake}/run/libra2-nosuspend"

heading "a hook file whose holder has died is not a hold"

# PLATFORM SDK, LIFECYCLE: the inhibitor is scoped to the process that took
# it. An app that took the hook and was then killed leaves a file naming a
# pid that no longer runs, and the daemon must treat that file as absent
# rather than keep the device awake until a reboot: the same press the case
# above stood down from now sleeps. 4194305 is above every kernel's pid_max,
# so it can never be alive; the test's own pid is the live control.
: >"${fake}/log/calls"
printf '4194305\n' >"${fake}/run/libra2-nosuspend"
held_before="$(grep -c "held off by the nosuspend hook file" "${powerlog}")"
send_event 8 1 116 1
sleep 0.2
send_event 8 1 116 0
send_event 8 0 0 0
if wait_for "${fake}/log/calls" "pm suspend" 15; then
	pass "a press sleeps through a hook whose holder is gone"
else
	fail "the dead holder's hook still held the device awake"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_eq "and the daemon did not say the hook held it off" "${held_before}" \
	"$(grep -c "held off by the nosuspend hook file" "${powerlog}")"
rm -f "${fake}/run/libra2-nosuspend"
sleep 1
: >"${fake}/log/calls"
printf '%s\n' "$$" >"${fake}/run/libra2-nosuspend"
send_event 8 1 116 1
sleep 0.2
send_event 8 1 116 0
send_event 8 0 0 0
if wait_for "${powerlog}" "this daemon stood down" 15 && ! grep -q "pm suspend" "${fake}/log/calls"; then
	pass "and a hook naming a process that is running still holds"
else
	fail "a live holder's hook was not honoured"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
rm -f "${fake}/run/libra2-nosuspend"

heading "a settings row reaches the daemon: write the file, then the reload verb"

# This is the whole of how the launcher's two rows arrive (docs/apps.md section
# 7): the page writes power.conf on the card and runs "libra2-powerd reload".
# Nothing else is involved, and in particular the daemon is not restarted, so
# the idle clock and the resume settle window survive a settings change.
sed -i 's/^idle_minutes = never/idle_minutes = 42/' "${fake}/power.conf"
sed -i 's/^power_off_minutes = never/power_off_minutes = 90/' "${fake}/power.conf"

verbout="$("${DAEMON}" reload -p "${fake}/run/powerd.pid" -l /dev/null 2>&1)"
status=$?
assert_eq "the reload verb exits 0" "0" "${status}"
assert_contains "and says what it asked for" "${verbout}" \
	"asked libra2-powerd (pid ${daemon_pid}, found by the pidfile) to reread its settings"

if wait_for "${powerlog}" "SIGHUP: rereading" 15; then
	pass "the daemon says it is rereading"
else
	fail "the reload verb did nothing"
fi
if wait_for "${powerlog}" "idle_minutes=42" 15; then
	pass "and the new sleep timer took"
else
	fail "the reread did not pick up the change"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
if wait_for "${powerlog}" "power_off_minutes=90" 15; then
	pass "and so did the new power-off timer"
else
	fail "the reread did not pick up the second timer"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "and it says in words what the device will now do" \
	"$(cat "${powerlog}")" \
	"The device sleeps after 42 minutes with nobody using it, and switches off after 90."

# SIGHUP itself still works, because the verb is only a way of sending it and a
# field session has a shell.
sed -i 's/^idle_minutes = 42/idle_minutes = 43/' "${fake}/power.conf"
kill -HUP "${daemon_pid}"
if wait_for "${powerlog}" "idle_minutes=43" 15; then
	pass "and a plain SIGHUP does the same thing"
else
	fail "SIGHUP by hand did nothing"
fi

# A power off due no later than the sleep is not corrected, and not silent
# either: the likelier cause is two rows set the wrong way round.
sed -i 's/^power_off_minutes = 90/power_off_minutes = 5/' "${fake}/power.conf"
"${DAEMON}" reload -p "${fake}/run/powerd.pid" -l /dev/null >/dev/null 2>&1
if wait_for "${powerlog}" "will switch off rather than sleep" 15; then
	pass "a power-off timer shorter than the sleep timer is said out loud"
else
	fail "the daemon took two contradictory timers without a word"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
sed -i 's/^power_off_minutes = 5/power_off_minutes = never/' "${fake}/power.conf"
sed -i 's/^idle_minutes = 43/idle_minutes = never/' "${fake}/power.conf"
"${DAEMON}" reload -p "${fake}/run/powerd.pid" -l /dev/null >/dev/null 2>&1
wait_for "${powerlog}" "power_off_minutes=never" 15 || true

heading "the activity notice tells the daemon somebody is here"

# The verb and the signal, end to end. That the clock really moves is asserted
# in tests/46-powerd-core.sh, where a minute does not have to pass for it to be
# visible; what is checked here is that the notice reaches the running daemon
# at all, which is the half a unit test cannot see.
verbout="$("${DAEMON}" activity -p "${fake}/run/powerd.pid" -l /dev/null 2>&1)"
status=$?
assert_eq "the activity verb exits 0" "0" "${status}"
assert_contains "and says what it asked for" "${verbout}" \
	"asked libra2-powerd (pid ${daemon_pid}, found by the pidfile) to restart its idle timers"
if wait_for "${powerlog}" "Something told the device somebody is using it" 15; then
	pass "the daemon says both idle timers started again"
else
	fail "the activity notice never reached the daemon"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "and names the signal, so a wrapper author can send it by hand" \
	"$(cat "${powerlog}")" "SIGCONT"

# Said once and counted after that. These lines go to a log on a card that a
# device writes to for weeks, and a program poking this every minute would fill
# it with one sentence.
before_count="$(grep -c "Something told the device" "${powerlog}")"
"${DAEMON}" activity -p "${fake}/run/powerd.pid" -l /dev/null >/dev/null 2>&1
sleep 2
assert_eq "and it is not written out again for every notice" "${before_count}" \
	"$(grep -c "Something told the device" "${powerlog}")"

# And it must not have killed the daemon, which is the whole reason the signal
# is SIGCONT rather than another USR.
if kill -0 "${daemon_pid}" 2>/dev/null; then
	pass "and the daemon is still running, because SIGCONT cannot kill it"
else
	fail "the activity notice killed the daemon"
fi

# No daemon: refuse and say so, rather than looking like it worked.
verbout="$("${DAEMON}" activity -p "${fake}/run/nosuch.pid" -r "${fake}" -l /dev/null 2>&1)"
status=$?
assert_ne "the activity verb exits non-zero when there is nobody to ask" "0" "${status}"
assert_contains "and says so" "${verbout}" \
	"no libra2-powerd is running, so there is nothing to ask"

# A verb that is not one is a refusal with the name in it, not a silent daemon
# started with a stray argument.
verbout="$("${DAEMON}" wakeup -l /dev/null 2>&1)"
status=$?
assert_ne "an unknown verb exits non-zero" "0" "${status}"
assert_contains "and names the word it did not know" "${verbout}" \
	"there is no verb called wakeup"

heading "a low battery is published and signalled, and nothing is drawn"

: >"${fake}/log/calls"
rm -f "${fake}/log/usr2"
echo 4 >"${fake}/sys/class/power_supply/battery/capacity"
if wait_for "${fake}/run/low-battery" "^4$" 15; then
	pass "the percentage was published to the state file"
	assert_eq "and it is one line, the number, nothing else" \
		"4" "$(cat "${fake}/run/low-battery")"
else
	fail "no state file appeared"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
if wait_for "${fake}/log/usr2" "signalled" 15; then
	pass "and the launcher was signalled about it"
else
	fail "the launcher was never signalled"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
assert_contains "the log names the process it found and the signal it sent" \
	"$(cat "${powerlog}")" "SIGUSR2 sent to libra2-launcher2 (pid ${launcher_pid})"

# The temporary file the write goes through must not be left lying about: a
# reader woken by the signal looks for one name, and a stray second one in the
# same directory is a thing nobody reaps.
if [ -e "${fake}/run/low-battery.new" ]; then
	fail "the atomic write left its temporary file behind"
else
	pass "and the temporary it renames from is gone"
fi

# Nothing was drawn, and there is no drawing stub left to catch it: the
# assertion is that the daemon ran no command at all for a warning.
if [ -s "${fake}/log/calls" ]; then
	fail "the daemon ran a command to warn: $(cat "${fake}/log/calls")"
else
	pass "no command was run - the warning is a file and a signal, not a draw"
fi

# Once per percentage point on the way down, not once per poll.
rm -f "${fake}/log/usr2"
sleep 2.5
if [ -e "${fake}/log/usr2" ]; then
	fail "it signalled again at the same percentage"
else
	pass "and it does not signal again at the same percentage"
fi

heading "and the warning is withdrawn when the battery comes back"

rm -f "${fake}/log/usr2"
echo 50 >"${fake}/sys/class/power_supply/battery/capacity"
i=0
while [ -e "${fake}/run/low-battery" ] && [ "${i}" -lt 150 ]; do
	sleep 0.1
	i=$((i + 1))
done
if [ -e "${fake}/run/low-battery" ]; then
	fail "the state file outlived the low battery"
else
	pass "the state file was removed"
fi
if wait_for "${fake}/log/usr2" "signalled" 15; then
	pass "and the launcher was told to take the warning down"
else
	fail "the launcher was never told the battery had recovered"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi

# Once, on the edge. A healthy battery must not signal on every poll.
rm -f "${fake}/log/usr2"
sleep 2.5
if [ -e "${fake}/log/usr2" ]; then
	fail "it keeps signalling while the battery is fine"
else
	pass "and a healthy battery signals nothing at all"
fi

heading "a flat battery powers the device off, cleanly"

# Round 85: first with the tree's 4.121 V still there, which is not a flat
# pack on any Li-ion cell, so the voltage gate refuses and says so once.
: >"${fake}/log/calls"
echo 1 >"${fake}/sys/class/power_supply/battery/capacity"
if wait_for "${powerlog}" "capacity says 1% but voltage_now is 4121000 uV, which is not a flat pack" 15; then
	pass "1% at 4.121 V is refused as a gauge fault and said"
else
	fail "the voltage gate did not complain"
	printf '          %s\n' "$(tail -5 "${powerlog}" 2>/dev/null)"
fi
sleep 2.5
if [ -s "${fake}/log/calls" ]; then
	fail "poweroff ran on a pack at 4.121 V"
else
	pass "and nothing was powered off"
fi
assert_eq "the complaint is one line, not one per poll" "1" \
	"$(grep -c "not a flat pack" "${powerlog}")"

# Then at 3.6 V, which is.
echo 3600000 >"${fake}/sys/class/power_supply/battery/voltage_now"
if wait_for "${fake}/log/calls" "^poweroff" 15; then
	pass "poweroff was run"
else
	fail "the device was not powered off"
	printf '          %s\n' "$(cat "${fake}/log/calls" 2>/dev/null)"
fi
assert_contains "and the log says why, in words" "$(cat "${powerlog}")" \
	"while there is still charge to do it with"

# And it stops, rather than sitting there running poweroff every second.
i=0
while kill -0 "${daemon_pid}" 2>/dev/null && [ "${i}" -lt 100 ]; do
	sleep 0.1
	i=$((i + 1))
done
if kill -0 "${daemon_pid}" 2>/dev/null; then
	fail "the daemon is still running after asking for a poweroff"
	kill "${daemon_pid}" 2>/dev/null
else
	pass "and the daemon stopped, rather than asking again every second"
fi
assert_contains "with a closing line that counts what it did" \
	"$(cat "${powerlog}")" "button suspend(s)"
# Each way in is counted separately, because "it suspended twelve times" does
# not say whether the cover works.
assert_contains "and counts the cover separately" \
	"$(cat "${powerlog}")" "cover suspend(s)"
assert_contains "and the sleep verb separately again" \
	"$(cat "${powerlog}")" "requested suspend(s)"

heading "SIGTERM stops it cleanly"

: >"${fake}/log/calls"
"${DAEMON}" \
	-c "${fake}/power.conf" -l "${powerlog}" -r "${fake}" \
	-I /run/libra2-nosuspend -P /sys/class/power_supply \
	-b battery -a ac -u usb \
	-m "${fake}/bin/pm" -O /bin/true -w "${fake}/run/low-battery" \
	-i "${fake}/dev/event0" -p "${fake}/run/powerd.pid" \
	>>"${fake}/log/stderr" 2>&1 &
daemon_pid=$!

if wait_for "${fake}/run/powerd.pid" "[0-9]" 15; then
	pass "it wrote its pidfile"
	assert_eq "and the pid in it is right" "${daemon_pid}" \
		"$(cat "${fake}/run/powerd.pid")"
else
	fail "no pidfile appeared"
fi

kill -TERM "${daemon_pid}"
wait "${daemon_pid}"
status=$?
assert_eq "SIGTERM exits 0" "0" "${status}"
if [ -e "${fake}/run/powerd.pid" ]; then
	fail "the pidfile was left behind"
else
	pass "and the pidfile is cleaned up"
fi

heading "the mainline kernel's battery node is found by type"

# MEASURED on the dev unit, 2026-09-02, kernel 7.1.10: /sys/class/power_supply
# holds bd71828_ac (type Mains) and bd71828_bat (type Battery) and nothing
# else. There is no node called battery, and the pack has no capacity file at
# all until mainline patch 0023 adds one.
#
# That tree is what DEVIATIONS 296 is about: the daemon looked for the stock
# kernel's node name, found nothing, and reported an unknown percentage on
# every poll for ever, so the low-battery warning and the clean power-off
# could never fire. The tree above, with its node called "battery" and no type
# attribute anywhere, is the fallback path; this one is the device.
ml="${fake}/ml"
mkdir -p "${ml}/sys/class/power_supply/bd71828_bat" \
	"${ml}/sys/class/power_supply/bd71828_ac" \
	"${ml}/proc/net" "${ml}/run"
echo Battery >"${ml}/sys/class/power_supply/bd71828_bat/type"
echo Full >"${ml}/sys/class/power_supply/bd71828_bat/status"
echo 333 >"${ml}/sys/class/power_supply/bd71828_bat/current_now"
echo 4188000 >"${ml}/sys/class/power_supply/bd71828_bat/voltage_now"
echo Mains >"${ml}/sys/class/power_supply/bd71828_ac/type"
echo 1 >"${ml}/sys/class/power_supply/bd71828_ac/online"
: >"${ml}/proc/net/tcp"
: >"${ml}/proc/net/tcp6"

mllog="${fake}/log/mainline.log"
"${DAEMON}" \
	-c "${fake}/power.conf" -l "${mllog}" -r "${ml}" \
	-I /run/libra2-nosuspend -P /sys/class/power_supply \
	-b battery -a ac -u usb \
	-m "${fake}/bin/pm" -O /bin/true -w "${ml}/run/low-battery" \
	-i "${fake}/dev/event0" \
	>>"${fake}/log/stderr" 2>&1 &
ml_pid=$!

if wait_for "${mllog}" "reading bd71828_bat, the node whose type is Battery" 15; then
	pass "it found the node by type and named it in the log"
else
	fail "the daemon never said which battery node it settled on"
	printf '          %s\n' "$(tail -5 "${mllog}" 2>/dev/null)"
fi

# Loud, once, and specific about what stops working. Silence here is the whole
# defect: a percentage that is never read looks exactly like a healthy one.
if wait_for "${mllog}" "bd71828_bat has no capacity file" 15; then
	pass "and says out loud that this kernel offers no percentage"
else
	fail "a missing capacity file went unreported"
	printf '          %s\n' "$(tail -5 "${mllog}" 2>/dev/null)"
fi
assert_contains "naming what cannot happen without one" \
	"$(cat "${mllog}" 2>/dev/null)" \
	"nothing will power off at low_battery_off_percent"
assert_eq "and it says it once, not once per poll" "1" \
	"$(grep -c "has no capacity file" "${mllog}")"

# Off stderr, for the reason round 67 gives at the top of this file: the
# reading is written the moment it is taken, and its copy in the log file waits
# in the stdio buffer until an event or the daemon's own end carries it out.
# The end of this section is where the file is checked.
if wait_for "${fake}/log/stderr" "? Full 333 4188000" 15; then
	pass "the reading is still written, with the percentage as a question mark"
else
	fail "no battery reading appeared for the mainline node"
	printf '          %s\n' "$(tail -5 "${fake}/log/stderr" 2>/dev/null)"
fi

# And with patch 0023's capacity file in place, the same daemon reads it.
echo 63 >"${ml}/sys/class/power_supply/bd71828_bat/capacity"
if wait_for "${mllog}" "bd71828_bat reads 63% now" 15; then
	pass "a capacity file appearing is noticed and said"
else
	fail "the daemon did not notice the capacity file appear"
	printf '          %s\n' "$(tail -5 "${mllog}" 2>/dev/null)"
fi

# The point of the whole fix: the low-battery chain fires on a node whose name
# this daemon never knew.
echo 4 >"${ml}/sys/class/power_supply/bd71828_bat/capacity"
if wait_for "${ml}/run/low-battery" "^4$" 15; then
	pass "and a low battery on the mainline node publishes its percentage"
else
	fail "the low-battery state file never appeared for the mainline node"
	printf '          %s\n' "$(tail -5 "${mllog}" 2>/dev/null)"
fi

heading "and so is the mains node, so a charging device knows it is charging"

# DEVIATIONS 301 left this half undone: the mains node was still looked up by
# the name "ac", which this kernel does not have, so a device on the cable read
# as off it and would idle-suspend while charging.
if wait_for "${mllog}" "mains: reading bd71828_ac, the node whose type is Mains" 15; then
	pass "the mains node is found by type and named in the log"
else
	fail "the daemon never said which mains node it settled on"
	printf '          %s\n' "$(tail -5 "${mllog}" 2>/dev/null)"
fi

# There is no USB supply on this kernel at all. That is the daemon being unable
# to see the USB cable, which is not the same as the cable being out, and it
# says so in those words rather than quietly reporting a disconnection.
if wait_for "${mllog}" "usb: nothing here has a readable online file" 15; then
	pass "and an absent USB node is reported as unknown"
else
	fail "the missing USB node went unreported"
	printf '          %s\n' "$(tail -5 "${mllog}" 2>/dev/null)"
fi
assert_contains "in the words that say it is not a disconnection" \
	"$(cat "${mllog}" 2>/dev/null)" 'state is UNKNOWN and not "off the cable"'
assert_eq "and it says it once, not once per poll" "1" \
	"$(grep -c "nothing here has a readable online file" "${mllog}")"

kill "${ml_pid}" 2>/dev/null
wait "${ml_pid}" 2>/dev/null

# ROUND 67: AND THE ORDERLY END PUTS THE DIARY ON THE CARD. The readings above
# waited in the buffer while this daemon ran; SIGTERM is the stop this device
# gives it, and what a reader gets afterwards has to be the whole log rather
# than the whole log less the last few hours of battery.
assert_contains "the buffered readings are in the log once the daemon has stopped" \
	"$(cat "${mllog}" 2>/dev/null)" "? Full 333 4188000"
assert_contains "and so is the closing line, after them" \
	"$(cat "${mllog}" 2>/dev/null)" "stopping after"

heading "the on-cable answer comes from the mains node on mainline"

# The same tree, with the daemon talking. The verbose line is where the answer
# it acts on shows up, so this is the end of the chain: bd71828_ac reads 1, the
# USB node is not there, and the device is on power.
vlog="${fake}/log/verbose.log"
"${DAEMON}" -v \
	-c "${fake}/power.conf" -l "${vlog}" -r "${ml}" \
	-I /run/libra2-nosuspend -P /sys/class/power_supply \
	-b battery -a ac -u usb \
	-m "${fake}/bin/pm" -O /bin/true -w "${ml}/run/low-battery" \
	-i "${fake}/dev/event0" \
	>>"${fake}/log/stderr" 2>&1 &
v_pid=$!

if wait_for "${vlog}" "mains bd71828_ac yes, usb usb unknown, on power yes" 15; then
	pass "on the cable: the mains node answers and the device is on power"
else
	fail "the daemon did not read the mainline mains node as external power"
	printf '          %s\n' "$(tail -5 "${vlog}" 2>/dev/null)"
fi

# Unplug it. An answer that never changes would pass the assertion above and
# still be broken.
echo 0 >"${ml}/sys/class/power_supply/bd71828_ac/online"
if wait_for "${vlog}" "mains bd71828_ac no, usb usb unknown, on power no" 15; then
	pass "and unplugging it is seen, with USB still honestly unknown"
else
	fail "the daemon did not notice the cable come out"
	printf '          %s\n' "$(tail -5 "${vlog}" 2>/dev/null)"
fi

kill "${v_pid}" 2>/dev/null
wait "${v_pid}" 2>/dev/null

heading "round 85: the kernel's learned charge_full is copied to the card"

# Mainline patch 0045 publishes charge_full beside capacity. This daemon copies
# it to gauge.state, one self-checking line, only when it changes, and never
# while the card is a drive on a computer; S45libra2-power puts it back into
# the kernel at boot. Nothing is derived from it here: the rule of the section
# above stands.
mkdir -p "${ml}/onboard" "${ml}/run/libra2-usb"
echo 1500000 >"${ml}/sys/class/power_supply/bd71828_bat/charge_full"
gstate="${ml}/onboard/gauge.state"
glog="${fake}/log/gauge.log"
start_gauge_daemon() {
	"${DAEMON}" \
		-c "${fake}/power.conf" -l "${glog}" -r "${ml}" \
		-I /run/libra2-nosuspend -U /run/libra2-usb/syslog-off-card \
		-P /sys/class/power_supply -b battery -a ac -u usb \
		-m "${fake}/bin/pm" -O /bin/true -w "${ml}/run/low-battery" \
		-G "${gstate}" \
		-i "${fake}/dev/event0" \
		>>"${fake}/log/stderr" 2>&1 &
}
start_gauge_daemon
g_pid=$!
if wait_for "${glog}" "no gauge.state at ${gstate} yet" 15; then
	pass "a first start says there is no gauge.state yet"
else
	fail "the daemon did not say whether it found a gauge.state"
	printf '          %s\n' "$(tail -5 "${glog}" 2>/dev/null)"
fi
if wait_for "${gstate}" "^libra2-gauge 1 1500000 " 15; then
	pass "the kernel's charge_full appears on the card"
else
	fail "no gauge.state was written"
	printf '          %s\n' "$(tail -5 "${glog}" 2>/dev/null)"
fi
gline="$(cat "${gstate}" 2>/dev/null)"
assert_eq "the line has five fields" "5" "$(awk '{print NF}' <<<"${gline}")"
assert_eq "and its check is the seven-digit complement" "8499999" \
	"$(awk '{print $5}' <<<"${gline}")"
if [[ "$(awk '{print $4}' <<<"${gline}")" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}$ ]]; then
	pass "and a stamp in the log's own shape"
else
	fail "the stamp is not a timestamp: ${gline}"
fi
assert_contains "the save is an event line, on the card at once" \
	"$(cat "${glog}")" "gauge charge_full 1500000 uAh saved to ${gstate}"

# A learn: the kernel's figure changes, the card follows, the temporary goes.
echo 1612000 >"${ml}/sys/class/power_supply/bd71828_bat/charge_full"
if wait_for "${gstate}" "^libra2-gauge 1 1612000 " 15; then
	pass "a new charge_full is written to the card"
else
	fail "the changed charge_full never reached the card"
fi
assert_contains "and the log says what it was before" "$(cat "${glog}")" \
	"gauge charge_full 1612000 uAh (was 1500000) saved"
if [ -e "${gstate}.new" ]; then
	fail "the temporary ${gstate}.new was left behind"
else
	pass "the temporary is gone after the rename"
fi

# The same figure again: not rewritten. vfat mounted flush makes every write
# a metadata storm, and a learn is a handful of events a month.
g_mtime="$(stat -c %Y "${gstate}")"
g_content="$(cat "${gstate}")"
echo 1612000 >"${ml}/sys/class/power_supply/bd71828_bat/charge_full"
sleep 2.5
assert_eq "an unchanged charge_full leaves the file's mtime alone over two polls" \
	"${g_mtime}" "$(stat -c %Y "${gstate}")"
assert_eq "and its content" "${g_content}" "$(cat "${gstate}")"
assert_eq "two saves so far, no more" "2" "$(grep -c "powerd: gauge charge_full" "${glog}")"

# The card is a drive on a computer: the write waits, and says so once.
touch "${ml}/run/libra2-usb/syslog-off-card"
echo 1700000 >"${ml}/sys/class/power_supply/bd71828_bat/charge_full"
if wait_for "${glog}" "charge_full 1700000 uAh not saved, the card is shared" 15; then
	pass "a change while the card is shared is deferred and said"
else
	fail "the daemon did not say it was deferring the save"
	printf '          %s\n' "$(tail -5 "${glog}" 2>/dev/null)"
fi
sleep 2.5
assert_contains "and the card still holds the old figure" "$(cat "${gstate}")" "1612000"
assert_eq "said once, not once per poll" "1" "$(grep -c "the card is shared" "${glog}")"
rm -f "${ml}/run/libra2-usb/syslog-off-card"
if wait_for "${gstate}" "^libra2-gauge 1 1700000 " 15; then
	pass "and the write lands once the card is back"
else
	fail "the deferred write never landed"
fi

# A restart reads the card first, so an unchanged figure is not rewritten.
kill "${g_pid}" 2>/dev/null
wait "${g_pid}" 2>/dev/null
g_mtime="$(stat -c %Y "${gstate}")"
start_gauge_daemon
g_pid=$!
if wait_for "${glog}" "gauge.state holds 1700000 uAh" 15; then
	pass "a second start says what the card holds"
else
	fail "the second start did not read gauge.state"
	printf '          %s\n' "$(tail -5 "${glog}" 2>/dev/null)"
fi
sleep 2.5
assert_eq "and writes nothing while the kernel still says the same" \
	"${g_mtime}" "$(stat -c %Y "${gstate}")"
assert_eq "three saves in all" "3" "$(grep -c "powerd: gauge charge_full" "${glog}")"
kill "${g_pid}" 2>/dev/null
wait "${g_pid}" 2>/dev/null

# The diary keeps its shape beside all this: five fields, a number second.
gdiary="$(grep -E '^[^ ]+ [-0-9?]+ ' "${glog}" | head -1)"
if [ -n "${gdiary}" ]; then
	assert_eq "the battery diary line still has five fields" "5" "$(awk '{print NF}' <<<"${gdiary}")"
else
	fail "no battery diary line in the gauge daemon's log"
fi

# And the stock-name tree, whose kernel has no charge_full, says nothing about
# the gauge and writes no file: the daemon at the top of this file.
assert_not_contains "the stock tree's daemon saved nothing" "$(cat "${powerlog}")" \
	"gauge charge_full"
assert_not_contains "and deferred nothing" "$(cat "${powerlog}")" "the card is shared"
if [ -e "${fake}/sys/class/power_supply/battery/charge_full" ]; then
	fail "the stock tree grew a charge_full"
else
	pass "the stock tree has no charge_full, as that kernel has none"
fi

heading "the reMarkable 2's max77818 pair, running"

# THE BOARD THE PORT'S ROUND 7 TURNS THE TIMERS ON FOR. Its supplies were read
# on the unit on 17 September 2026 and they are a shape no other board here
# has: max77818_battery, type Battery, and max77818-charger, type USB, with no
# Mains node anywhere. So this daemon answers the cable question from a real
# supply on this board, where on the reMarkable 1 it has to read the USB
# controller instead. tests/powerd/test_core.c's test_remarkable2_power covers
# the reading half; this is the daemon running against the same tree and
# saying what it settled on.
rm2="${fake}/rm2"
mkdir -p "${rm2}/sys/class/power_supply/max77818_battery" \
	"${rm2}/sys/class/power_supply/max77818-charger" \
	"${rm2}/proc/device-tree" "${rm2}/proc/net" "${rm2}/run"
printf 'reMarkable 2.0' >"${rm2}/proc/device-tree/model"
echo Battery >"${rm2}/sys/class/power_supply/max77818_battery/type"
echo Charging >"${rm2}/sys/class/power_supply/max77818_battery/status"
echo 100 >"${rm2}/sys/class/power_supply/max77818_battery/capacity"
echo 26208 >"${rm2}/sys/class/power_supply/max77818_battery/current_now"
echo 4399062 >"${rm2}/sys/class/power_supply/max77818_battery/voltage_now"
echo 3438000 >"${rm2}/sys/class/power_supply/max77818_battery/charge_full"
echo 368634 >"${rm2}/sys/class/power_supply/max77818_battery/time_to_empty_now"
# The two vendor extensions, written disagreeing with the plain attributes
# beside them. Nothing in this daemon reads either.
echo 42.5 >"${rm2}/sys/class/power_supply/max77818_battery/capacity_hires"
echo 'Charger not connected' >"${rm2}/sys/class/power_supply/max77818_battery/status_ex"
echo USB >"${rm2}/sys/class/power_supply/max77818-charger/type"
echo 1 >"${rm2}/sys/class/power_supply/max77818-charger/online"
echo Charging >"${rm2}/sys/class/power_supply/max77818-charger/status"
echo 'USB-C connected' >"${rm2}/sys/class/power_supply/max77818-charger/status_ex"
: >"${rm2}/proc/net/tcp"
: >"${rm2}/proc/net/tcp6"

rm2log="${fake}/log/remarkable2.log"
"${DAEMON}" -v \
	-c "${fake}/power.conf" -l "${rm2log}" -r "${rm2}" \
	-I /run/libra2-nosuspend -P /sys/class/power_supply \
	-b battery -a ac -u usb \
	-m "${fake}/bin/pm" -O /bin/true -w "${rm2}/run/low-battery" \
	-i "${fake}/dev/event0" \
	>>"${fake}/log/stderr" 2>&1 &
rm2_pid=$!

if wait_for "${rm2log}" "battery: reading max77818_battery, the node whose type is Battery" 15; then
	pass "the pack is found by type and named in the log"
else
	fail "the daemon never said which battery node it settled on"
	printf '          %s\n' "$(tail -5 "${rm2log}" 2>/dev/null)"
fi
if wait_for "${rm2log}" "usb: reading max77818-charger, the node whose type is USB" 15; then
	pass "and so is the charger, which is this board's only cable answer"
else
	fail "the daemon never said which USB node it settled on"
	printf '          %s\n' "$(tail -5 "${rm2log}" 2>/dev/null)"
fi
if wait_for "${rm2log}" "mains ac unknown, usb max77818-charger yes, on power yes" 15; then
	pass "on the cable: the charger answers, mains is unknown, and the device is on power"
else
	fail "the daemon did not read the charger as external power"
	printf '          %s\n' "$(tail -5 "${rm2log}" 2>/dev/null)"
fi
assert_contains "with mains honestly unknown, because nothing here is type Mains" \
	"$(cat "${rm2log}" 2>/dev/null)" \
	'mains: nothing here has a readable online file'
# The percentage is the plain capacity and not capacity_hires, and the status
# is the plain status and not status_ex, which says the opposite.
assert_contains "the reading is the plain capacity and the plain status" \
	"$(cat "${rm2log}" 2>/dev/null)" "battery max77818_battery 100% Charging"
assert_not_contains "and nothing anywhere read capacity_hires" \
	"$(cat "${rm2log}" 2>/dev/null)" "42.5"
assert_not_contains "or status_ex" "$(cat "${rm2log}" 2>/dev/null)" \
	"Charger not connected"

# THE ci_hdrc FALLBACK IS NOT TAKEN HERE. The controller is put into the tree
# saying exactly what it says on a reMarkable 1 with no cable; the model gate
# refuses before it is looked at and the supply has already answered.
mkdir -p "${rm2}/sys/class/udc/ci_hdrc.0" \
	"${rm2}/sys/bus/platform/devices/ci_hdrc.0/power"
echo 'not attached' >"${rm2}/sys/class/udc/ci_hdrc.0/state"
echo suspended >"${rm2}/sys/bus/platform/devices/ci_hdrc.0/power/runtime_status"
sleep 6
assert_not_contains "the USB controller is never read on this board" \
	"$(cat "${rm2log}" 2>/dev/null)" "ci_hdrc.0"
assert_contains "and the cable is still in" "$(cat "${rm2log}" 2>/dev/null)" \
	"usb max77818-charger yes, on power yes"

# Unplug it. An answer that never changes would pass the assertions above and
# still be broken.
echo 0 >"${rm2}/sys/class/power_supply/max77818-charger/online"
echo Discharging >"${rm2}/sys/class/power_supply/max77818_battery/status"
if wait_for "${rm2log}" "usb max77818-charger no, on power no" 15; then
	pass "and the cable coming out is seen, from the charger and not the controller"
else
	fail "the daemon did not notice the charger go offline"
	printf '          %s\n' "$(tail -5 "${rm2log}" 2>/dev/null)"
fi

kill "${rm2_pid}" 2>/dev/null
wait "${rm2_pid}" 2>/dev/null

heading "the two timers, run for real, at a minute each"

# THE SMALLEST TIMER THIS DAEMON TAKES IS ONE MINUTE, so this section costs a
# minute of wall clock and there is no way round it that does not add a unit to
# the config for the sake of a test. The two daemons are therefore started
# together and waited on afterwards, so it is one minute and not two.
#
# What each one is for:
#
#   A   the sleep timer. A minute of nothing, and "pm suspend" is run with
#       "reason idle" in the log.
#   B   the power-off timer, and the card. The marker libra2-usb leaves is
#       there when it starts, so the expiry is held and said; taking the marker
#       away lets it through, and the device stops.
#   C   round 14i: the alarm. The same minute of nothing, with a power-off
#       timer five minutes out, and what pm is actually run with.
#   D   round 14i's first rule: the same again on a cable, where nothing is
#       armed because the power off does not fire there.
#   E   round 14i-2: both timers at a minute, on a cable. The power off is due
#       and held, and the sleep underneath it goes ahead anyway, which is what
#       build 317 did not do.
tdir="${fake}/timers"
for d in A B C D E; do
	mkdir -p "${tdir}/${d}/sys/class/power_supply/battery" \
		"${tdir}/${d}/sys/class/power_supply/ac" \
		"${tdir}/${d}/sys/class/power_supply/usb" \
		"${tdir}/${d}/proc/net" "${tdir}/${d}/run/libra2-usb" \
		"${tdir}/${d}/dev"
	echo 87 >"${tdir}/${d}/sys/class/power_supply/battery/capacity"
	echo Discharging >"${tdir}/${d}/sys/class/power_supply/battery/status"
	echo 0 >"${tdir}/${d}/sys/class/power_supply/ac/online"
	echo 0 >"${tdir}/${d}/sys/class/power_supply/usb/online"
	: >"${tdir}/${d}/proc/net/tcp"
	: >"${tdir}/${d}/proc/net/tcp6"
	mkfifo "${tdir}/${d}/dev/event0"
	cat >"${tdir}/${d}/calls.sh" <<EOF
#!/bin/sh
printf '%s\n' "\$(basename "\$0") \$*" >>"${tdir}/${d}/calls"
exit 0
EOF
	chmod 0755 "${tdir}/${d}/calls.sh"
	cp "${tdir}/${d}/calls.sh" "${tdir}/${d}/pm"
	cp "${tdir}/${d}/calls.sh" "${tdir}/${d}/poweroff"
done

cat >"${tdir}/A/power.conf" <<'CONF'
idle_minutes = 1
power_off_minutes = never
poll_seconds = 1
resume_settle_ms = 0
battery_log_minutes = 0
CONF
cat >"${tdir}/B/power.conf" <<'CONF'
idle_minutes = never
power_off_minutes = 1
poll_seconds = 1
resume_settle_ms = 0
battery_log_minutes = 0
CONF
# C and D are the same config: sleep at a minute, switch off at five. The only
# difference between them is the cable, which is the whole of round 14i's first
# rule.
for d in C D; do
	cat >"${tdir}/${d}/power.conf" <<'CONF'
idle_minutes = 1
power_off_minutes = 5
poll_seconds = 1
resume_settle_ms = 0
battery_log_minutes = 0
CONF
done

cat >"${tdir}/E/power.conf" <<'CONF'
idle_minutes = 1
power_off_minutes = 1
poll_seconds = 1
resume_settle_ms = 0
battery_log_minutes = 0
CONF

# The card is a computer's when B starts.
: >"${tdir}/B/run/libra2-usb/syslog-off-card"

# D and E are on a charger and C is not.
echo 1 >"${tdir}/D/sys/class/power_supply/ac/online"
echo 1 >"${tdir}/E/sys/class/power_supply/ac/online"

exec 6<>"${tdir}/A/dev/event0"
exec 7<>"${tdir}/B/dev/event0"
exec 4<>"${tdir}/C/dev/event0"
exec 3<>"${tdir}/D/dev/event0"
exec 8<>"${tdir}/E/dev/event0"

# Backgrounded inside a function, so $! after the call is the daemon's pid and
# the two variables can be plain names rather than something built with eval.
start_timer_daemon() {
	"${DAEMON}" \
		-c "${tdir}/$1/power.conf" -l "${tdir}/$1/power.log" \
		-r "${tdir}/$1" \
		-I /run/libra2-nosuspend \
		-U /run/libra2-usb/syslog-off-card \
		-P /sys/class/power_supply -b battery -a ac -u usb \
		-m "${tdir}/$1/pm" -O "${tdir}/$1/poweroff" \
		-w "${tdir}/$1/run/low-battery" \
		-i "${tdir}/$1/dev/event0" \
		-p "${tdir}/$1/run/powerd.pid" \
		>>"${fake}/log/stderr" 2>&1 &
}

start_timer_daemon A
timer_pid_A=$!
start_timer_daemon B
timer_pid_B=$!
start_timer_daemon C
timer_pid_C=$!
start_timer_daemon D
timer_pid_D=$!
start_timer_daemon E
timer_pid_E=$!

# A: a minute of nothing sleeps the device.
if wait_for "${tdir}/A/calls" "^pm suspend$" 150; then
	pass "a minute with nobody there ran pm suspend"
else
	fail "the sleep timer never fired"
	printf '          %s\n' "$(tail -5 "${tdir}/A/power.log" 2>/dev/null)"
fi
assert_contains "and the log says the idle clock was the reason" \
	"$(cat "${tdir}/A/power.log" 2>/dev/null)" "suspending, reason idle"
if grep -q "poweroff" "${tdir}/A/calls" 2>/dev/null; then
	fail "power_off_minutes = never powered the device off anyway"
else
	pass "and power_off_minutes = never switched nothing off"
fi

# B: the expiry is held while a computer has the card, and said once.
if wait_for "${tdir}/B/power.log" "held off by the card being a drive on a computer" 150; then
	pass "the power-off timer is held while the card is a drive on a computer"
else
	fail "the shared card did not hold the power-off timer"
	printf '          %s\n' "$(tail -5 "${tdir}/B/power.log" 2>/dev/null)"
fi
assert_contains "and the line says it was the power off that was held" \
	"$(cat "${tdir}/B/power.log" 2>/dev/null)" "a power off is due but held off by"
if [ -s "${tdir}/B/calls" ]; then
	fail "something ran while the card was shared: $(cat "${tdir}/B/calls")"
else
	pass "and nothing at all was run while it was held"
fi
assert_eq "the hold is logged once, not once per poll" "1" \
	"$(grep -c "held off by the card being a drive on a computer" "${tdir}/B/power.log")"

# The computer gives the card back, and the expiry that was waiting goes ahead.
rm -f "${tdir}/B/run/libra2-usb/syslog-off-card"
if wait_for "${tdir}/B/calls" "^poweroff" 60; then
	pass "and when the card comes back, the device switches off"
else
	fail "the power-off timer never fired after the card came back"
	printf '          %s\n' "$(tail -5 "${tdir}/B/power.log" 2>/dev/null)"
fi
blog="$(cat "${tdir}/B/power.log" 2>/dev/null)"
assert_contains "with a sentence a reader could act on" "${blog}" \
	"Nobody has used this device for 1 minutes, so it is switching off."
assert_contains "and the setting that decided it, in brackets" "${blog}" \
	"power_off_minutes=1"
if grep -q "pm suspend" "${tdir}/B/calls" 2>/dev/null; then
	fail "it slept as well as switching off"
else
	pass "and it did not sleep on the way, because idle_minutes was never"
fi

# It stops afterwards rather than running poweroff every second, and counts
# what it did on the way out.
i=0
while kill -0 "${timer_pid_B}" 2>/dev/null && [ "${i}" -lt 100 ]; do
	sleep 0.1
	i=$((i + 1))
done
if kill -0 "${timer_pid_B}" 2>/dev/null; then
	fail "the daemon is still running after asking for a poweroff"
else
	pass "the daemon stopped after the power off"
fi
assert_contains "and the closing line counts the timer poweroffs separately" \
	"$(cat "${tdir}/B/power.log" 2>/dev/null)" "timer poweroff(s)"

heading "round 14i: the daemon arms the alarm at the power-off deadline"

# C: sleep after one minute, switch off after five, no cable. What pm is run
# with is the whole of this round on the daemon's side, and the number is not
# approximate: five minutes less the one already spent away is 240 seconds.
if wait_for "${tdir}/C/calls" "^pm suspend --wake-in 240$" 150; then
	pass "the daemon runs pm suspend --wake-in 240, which is the deadline less the minute already away"
else
	fail "the daemon did not arm the alarm at the deadline"
	printf '          %s\n' "$(cat "${tdir}/C/calls" 2>/dev/null)"
	printf '          %s\n' "$(tail -5 "${tdir}/C/power.log" 2>/dev/null)"
fi
clog="$(cat "${tdir}/C/power.log" 2>/dev/null)"
assert_contains "and the log says so in minutes, before it happens" "${clog}" \
	"The device will wake itself in 4 minutes to switch off"
assert_contains "and the startup line says what the device will do overnight" \
	"${clog}" "The switch off happens while you are away"
# The depth is not the daemon's to change, and asking for standby would be a
# different sleep and a different power figure.
if grep -q -- "--standby" "${tdir}/C/calls" 2>/dev/null; then
	fail "the daemon asked pm for standby"
else
	pass "and it asked for no depth at all, so the sleep is still mem"
fi

# D: the same, on a charger. The power-off timer never fires on a cable, so
# waking the device at a deadline it could not act on would spend battery to do
# nothing.
if wait_for "${tdir}/D/calls" "^pm suspend$" 150; then
	pass "on a cable the daemon still sleeps at a minute"
else
	fail "the daemon did not sleep on the cable"
	printf '          %s\n' "$(tail -5 "${tdir}/D/power.log" 2>/dev/null)"
fi
if grep -q -- "--wake-in" "${tdir}/D/calls" 2>/dev/null; then
	fail "it armed an alarm on a cable: $(cat "${tdir}/D/calls")"
else
	pass "and armed no alarm, because the power off does not fire on a cable"
fi
assert_contains "and the log says which rule that was" \
	"$(cat "${tdir}/D/power.log" 2>/dev/null)" \
	"The device will not switch itself off while it is on a cable"

heading "round 14i-2: past the deadline on a cable, it still sleeps"

# E: both timers at a minute, on a charger. At the minute the power off is due
# AND held, and on build 317 that ended the pass: the device stood awake on the
# cable until it was unplugged. Both things have to be in this log.
if wait_for "${tdir}/E/power.log" "a power off is due but held off by external power" 150; then
	pass "the power off comes due on the cable and is held"
else
	fail "the power off was never held off by the cable"
	printf '          %s\n' "$(tail -5 "${tdir}/E/power.log" 2>/dev/null)"
fi
if wait_for "${tdir}/E/calls" "^pm suspend$" 150; then
	pass "and the sleep underneath the hold goes ahead anyway"
else
	fail "the device stood awake on the cable, which is the bug build 317 had"
	printf '          %s\n' "$(tail -8 "${tdir}/E/power.log" 2>/dev/null)"
fi
elog="$(cat "${tdir}/E/power.log" 2>/dev/null)"
assert_contains "with the ordinary idle reason, not one of its own" "${elog}" 	"suspending, reason idle"
assert_contains "and the startup line said it would" "${elog}" 	"On a cable it keeps sleeping on the"
# Still no alarm: the power off cannot fire on a cable, so there is no deadline
# worth waking the device at. Round 14i's rule, unchanged.
if grep -q -- "--wake-in" "${tdir}/E/calls" 2>/dev/null; then
	fail "it armed an alarm past the deadline on a cable: $(cat "${tdir}/E/calls")"
else
	pass "and armed no alarm, because the power off still does not fire there"
fi
if grep -q "poweroff" "${tdir}/E/calls" 2>/dev/null; then
	fail "it switched off on a cable: $(cat "${tdir}/E/calls")"
else
	pass "and it did not switch off, because a charger is a device somebody is charging"
fi
# It keeps doing it, which is the whole point. The second sleep is another
# minute out, because the resume gives the sleep timer its whole minute back.
e_sleeps() {
	grep -c "suspending, reason idle" "${tdir}/E/power.log" 2>/dev/null || true
}
i=0
while [ "$(e_sleeps)" -lt 2 ] && [ "${i}" -lt 1500 ]; do
	sleep 0.1
	i=$((i + 1))
done
if [ "$(e_sleeps)" -ge 2 ]; then
	pass "and it goes on sleeping on the timer rather than sleeping once and standing awake"
else
	fail "it slept once on the cable and then stood awake"
	printf '          %s\n' "$(tail -8 "${tdir}/E/power.log" 2>/dev/null)"
fi
# The hold is said once per stretch of being awake, not once per poll, so the
# log of a device left charging overnight stays readable.
assert_eq "the hold is logged once per stretch awake, not once per poll" "1" \
	"$(awk '/awake again after/ { exit } /held off by external power/ { n++ } END { print n + 0 }' "${tdir}/E/power.log")"
# And the counter says it out loud, where build 317's closing line said
# "0 idle suspend(s)" on a device that had been left on the charger for hours.
kill -TERM "${timer_pid_E}" 2>/dev/null
wait "${timer_pid_E}" 2>/dev/null
eclose="$(grep "^.*stopping after" "${tdir}/E/power.log" 2>/dev/null | tail -1)"
if grep -qE "[1-9][0-9]* idle suspend\(s\)" <<<"${eclose}"; then
	pass "and the closing line counts the idle suspends it made on the cable"
else
	fail "the closing line counted no idle suspends: ${eclose}"
fi
assert_contains "and no timer poweroff went with them" "${eclose}" "0 timer poweroff(s)"

kill "${timer_pid_A}" 2>/dev/null
wait "${timer_pid_A}" 2>/dev/null
kill "${timer_pid_B}" 2>/dev/null
wait "${timer_pid_B}" 2>/dev/null
# The closing line counts what each of them did, this round's counter included.
kill -TERM "${timer_pid_C}" 2>/dev/null
wait "${timer_pid_C}" 2>/dev/null
assert_contains "the closing line counts alarm resuspends of their own" \
	"$(cat "${tdir}/C/power.log" 2>/dev/null)" "alarm resuspend(s)"
kill "${timer_pid_D}" 2>/dev/null
wait "${timer_pid_D}" 2>/dev/null
exec 6>&- 2>/dev/null
exec 7>&- 2>/dev/null
exec 4>&- 2>/dev/null
exec 3>&- 2>/dev/null
exec 8>&- 2>/dev/null

heading "round 67: power.log is set aside at the bound, and the daemon writes on"

# WHY POWERD ROTATES ITS OWN LOG AND NOTHING ELSE DOES. Every other log on this
# device is rotated by the script that starts its writer, because every boot is
# a start; this daemon runs from boot to power off, so a rotation at start
# would happen once a week at best. power.log was therefore the one file on the
# card with no bound at all.
#
# The bound is 262144 bytes and there is one generation, which at about 60
# bytes a line and 288 lines a day is a fortnight in power.log and a month
# across the pair. It is checked where the file is written: at the open, and on
# the battery line, which is the only line written on a cadence.
rot="${fake}/rot"
# make_rot NAME - a tree of its own, so nothing here can disturb the sections
# above or each other.
make_rot() {
	local d="${rot}/$1"
	mkdir -p "${d}/sys/class/power_supply/battery" \
		"${d}/sys/class/power_supply/ac" \
		"${d}/sys/class/power_supply/usb" \
		"${d}/proc/net" "${d}/run" "${d}/dev"
	echo 87 >"${d}/sys/class/power_supply/battery/capacity"
	echo Discharging >"${d}/sys/class/power_supply/battery/status"
	echo -215000 >"${d}/sys/class/power_supply/battery/current_now"
	echo 4121000 >"${d}/sys/class/power_supply/battery/voltage_now"
	echo 0 >"${d}/sys/class/power_supply/ac/online"
	echo 0 >"${d}/sys/class/power_supply/usb/online"
	: >"${d}/proc/net/tcp"
	: >"${d}/proc/net/tcp6"
	mkfifo "${d}/dev/event0"
	# The stub records TWO things: that it ran, and what it inherited.
	#
	# Round 68b. The leak this second half catches is invisible from the
	# outside: the daemon holds power.log for life and forks pm on suspend
	# and on resume, pm restarts wifi, and on the bench wpa_supplicant was
	# found holding power.log.1 write-only on fd 3 - which pinned the card
	# and made Connect to computer refuse forever. The only place to see it
	# from is inside the child, so the child looks at its own descriptors.
	cat >"${d}/pm" <<EOF
#!/bin/sh
printf '%s\n' "pm \$*" >>"${d}/calls"
for fd in /proc/\$\$/fd/*; do
	t="\$(readlink "\${fd}" 2>/dev/null)" || continue
	[ -n "\${t}" ] && printf '%s\n' "\${t}" >>"${d}/inherited"
done
exit 0
EOF
	chmod 0755 "${d}/pm"
	cp "${d}/pm" "${d}/poweroff"
	cat >"${d}/power.conf" <<'CONF'
idle_minutes = never
power_off_minutes = never
poll_seconds = 1
battery_log_minutes = 1
resume_settle_ms = 0
debounce_ms = 0
CONF
}

# start_rot NAME - the daemon on that tree, in the background.
start_rot() {
	local d="${rot}/$1"
	"${DAEMON}" \
		-c "${d}/power.conf" -l "${d}/power.log" -r "${d}" \
		-I /run/libra2-nosuspend -k /run/libra2-pm.lock \
		-P /sys/class/power_supply -b battery -a ac -u usb \
		-m "${d}/pm" -O "${d}/poweroff" -w "${d}/run/low-battery" \
		-i "${d}/dev/event0" \
		>>"${d}/stderr" 2>&1 &
}

# filler BYTES FILE - a file of that many bytes, ending in a whole line, so the
# rotation moves something recognisable rather than a hole.
filler() {
	head -c "$1" /dev/zero | tr '\0' 'x' >"$2"
	printf 'THE-OLD-LOG\n' >>"$2"
}

# --- the bound reached while it is running ----------------------------------
#
# Just under it at the open, so the startup lines take it past and the first
# battery line is what finds it. That is the path a device actually takes: the
# daemon that fills this file is the daemon that has to notice.
make_rot near
filler 262000 "${rot}/near/power.log"
start_rot near
near_pid=$!
if wait_for "${rot}/near/power.log" "power.log had reached 262144 bytes" 20; then
	pass "the daemon set its own log aside while it was running"
else
	fail "power.log was never rotated"
	printf '          %s\n' "$(tail -3 "${rot}/near/stderr" 2>/dev/null)"
fi
assert_file "and power.log.1 is the file that filled up" "${rot}/near/power.log.1"
if grep -q "THE-OLD-LOG" "${rot}/near/power.log.1" 2>/dev/null; then
	pass "with the old lines in it"
else
	fail "power.log.1 is not the file that was set aside"
fi
# It was still under the bound when it opened, so this rotation is the battery
# path's and not the open's: the startup lines are on the far side of it.
if grep -q "libra2-powerd .* starting" "${rot}/near/power.log.1" 2>/dev/null; then
	pass "and this run's startup lines went with it, which is where the bound was crossed"
else
	fail "the rotation happened at the open rather than on the battery line"
fi
if [ "$(wc -c <"${rot}/near/power.log")" -lt 262144 ]; then
	pass "and power.log is a fresh file"
else
	fail "power.log is still the old one: $(wc -c <"${rot}/near/power.log")"
fi
# ONE GENERATION AND NO MORE: the old .1 is replaced, never added to.
assert_refuses "there is no second generation" \
	test -e "${rot}/near/power.log.2"

# AND THE STREAM STILL WORKS. A rotation that left the daemon writing into a
# file nobody can find is the failure this shape exists to avoid, so the next
# event line has to land in the new file.
exec 5<>"${rot}/near/dev/event0"
send_event 5 1 116 1
sleep 0.2
send_event 5 1 116 0
send_event 5 0 0 0
if wait_for "${rot}/near/power.log" "suspending, reason button" 15; then
	pass "and the next event line lands in the new power.log"
else
	fail "the daemon lost its log in the rotation"
	printf '          %s\n' "$(tail -3 "${rot}/near/stderr" 2>/dev/null)"
fi
# The battery reading that triggered the rotation is in the new file too: it
# was written after the rename and flushed out by the press.
assert_contains "with the reading that found the bound" \
	"$(cat "${rot}/near/power.log")" "87 Discharging"
# ROUND 68b, ON THE REOPENED STREAM. This press forked pm through the handle
# rotate_log opened, which is the second of the two fopen sites and the one the
# bench actually caught: the file wpa_supplicant was holding was power.log.1,
# this rename's own product. The child was told to write down what it
# inherited, so what it could see is a fact rather than an argument.
inherited="$(cat "${rot}/near/inherited" 2>/dev/null || true)"
if [ -n "${inherited}" ]; then
	pass "the forked child listed what it inherited"
else
	fail "the pm stub recorded no descriptors at all, so this proves nothing"
fi
assert_not_contains "and the reopened power.log is not among them" \
	"${inherited}" "/power.log"
kill -TERM "${near_pid}" 2>/dev/null
wait "${near_pid}" 2>/dev/null
exec 5>&- 2>/dev/null

# --- the bound already reached when it opens --------------------------------
#
# A daemon that starts on an oversized log rotates before it writes its first
# line, or the fortnight would start again from whatever it inherited.
make_rot open
filler 262200 "${rot}/open/power.log"
start_rot open
open_pid=$!
if wait_for "${rot}/open/power.log" "libra2-powerd .* starting" 15; then
	pass "the daemon started"
else
	fail "the daemon never started"
fi
assert_file "and the oversized log was set aside at the open" \
	"${rot}/open/power.log.1"
if grep -q "THE-OLD-LOG" "${rot}/open/power.log.1" 2>/dev/null; then
	pass "with the old lines in it"
else
	fail "power.log.1 is not the file that was set aside"
fi
if [ "$(wc -c <"${rot}/open/power.log")" -lt 262144 ]; then
	pass "and this run's lines are in a fresh power.log"
else
	fail "the startup lines went on the end of the old file"
fi
kill -TERM "${open_pid}" 2>/dev/null
wait "${open_pid}" 2>/dev/null

# --- a rename the card will not take ----------------------------------------
#
# A directory where power.log.1 should be, which fails the rename for root as
# well as for anybody else. What must happen is a complaint, ONCE, and a daemon
# that carries on appending to the oversized file: that is the lesser harm, and
# a rename attempted per battery line for the rest of the boot is the greater
# one.
#
# The open finds the bound and fails to rename; the first battery reading finds
# it again a moment later. Without the flag that gives up, the second is a
# second complaint, in the same second, which is what this counts.
make_rot stuck
filler 262200 "${rot}/stuck/power.log"
mkdir -p "${rot}/stuck/power.log.1/not-a-log"
start_rot stuck
stuck_pid=$!
if wait_for "${rot}/stuck/power.log" "could not be set aside" 15; then
	pass "a rename the card refuses is said out loud"
else
	fail "nothing was said about a rotation that could not happen"
	printf '          %s\n' "$(tail -3 "${rot}/stuck/stderr" 2>/dev/null)"
fi
if grep -q "this is said once" "${rot}/stuck/power.log" 2>/dev/null; then
	pass "and it says it will not be tried again"
else
	fail "the complaint does not say the rotation is given up on"
fi
# The press flushes the battery reading out, which is how the battery path is
# known to have run at all.
exec 5<>"${rot}/stuck/dev/event0"
send_event 5 1 116 1
sleep 0.2
send_event 5 1 116 0
send_event 5 0 0 0
if wait_for "${rot}/stuck/power.log" "suspending, reason button" 15; then
	pass "and the daemon keeps appending to the oversized log"
else
	fail "the daemon stopped writing after the failed rename"
fi
if grep -q "87 Discharging" "${rot}/stuck/power.log" 2>/dev/null; then
	pass "the battery path ran too, which is where the second attempt would have been"
else
	fail "no battery reading reached the oversized log"
fi
assert_eq "and the complaint was made exactly once" "1" \
	"$(grep -c "could not be set aside" "${rot}/stuck/power.log")"
if [ -d "${rot}/stuck/power.log.1" ]; then
	pass "and nothing was written over what was in the way"
else
	fail "the daemon removed what was standing where power.log.1 goes"
fi
kill -TERM "${stuck_pid}" 2>/dev/null
wait "${stuck_pid}" 2>/dev/null
exec 5>&- 2>/dev/null

heading "round 68b: the power log is not handed to what the daemon forks"

# THE FAULT THIS CLOSES, from the bench on 7 September 2026. Tapping Connect to
# computer refused with "wpa_supplicant libra2-launcher is still using
# /mnt/onboard", and wpa_supplicant was holding
# /mnt/onboard/libra2-linux/log/power.log.1 write-only on fd 3. It has no
# business with power.log at all: it inherited the descriptor. This daemon
# opens the log once and holds it for life, on suspend and on resume it forks
# pm, and pm restarts wifi - so wpa_supplicant is this daemon's grandchild, and
# a stream opened without O_CLOEXEC goes through both execs with it. The card
# was then pinned by the power manager's log, through a process libra2-usb has
# no way to stand down, so the handover could never happen.
#
# The section above catches the reopen inside rotate_log. This one catches the
# open at start, on a log that is nowhere near the bound, so no rotation has
# run and the descriptor under test is open_log's own.
make_rot fresh
start_rot fresh
fresh_pid=$!
if wait_for "${rot}/fresh/power.log" "libra2-powerd .* starting" 15; then
	pass "the daemon started and wrote its first line to the card"
else
	fail "the daemon never started"
	printf '          %s\n' "$(tail -3 "${rot}/fresh/stderr" 2>/dev/null)"
fi
assert_refuses "and nothing was rotated, so this is the open at start" \
	test -e "${rot}/fresh/power.log.1"

exec 5<>"${rot}/fresh/dev/event0"
send_event 5 1 116 1
sleep 0.2
send_event 5 1 116 0
send_event 5 0 0 0
if wait_for "${rot}/fresh/power.log" "suspending, reason button" 15; then
	pass "a press suspends, which is where pm is forked"
else
	fail "the daemon never forked pm"
	printf '          %s\n' "$(tail -3 "${rot}/fresh/stderr" 2>/dev/null)"
fi
if wait_for "${rot}/fresh/calls" "pm " 10; then
	pass "and pm really ran"
else
	fail "pm was never called, so there is no child to look at"
fi
# The child's own view. Every descriptor it inherited, by what it points at.
inherited="$(cat "${rot}/fresh/inherited" 2>/dev/null || true)"
if [ -n "${inherited}" ]; then
	pass "the child listed what it inherited"
else
	fail "the pm stub recorded no descriptors at all, so this proves nothing"
fi
assert_not_contains "and power.log is not one of them" "${inherited}" "/power.log"
# The stub is looking in the right place: the descriptors it DOES have are
# there to be seen, so an empty answer above would have been a broken stub and
# not a closed leak. fd 1 and fd 2 are the daemon's own, inherited exactly as
# the log would have been.
assert_contains "the stub can see the descriptors it does have" "${inherited}" \
	"${rot}/fresh/stderr"

# AND THE LOG STILL WORKS. A close-on-exec flag that had come with a mode
# string this libc did not take would show up as a daemon logging to stderr
# only, so what reaches the card is checked rather than assumed. Round 67's
# grammar is unchanged too: the event line flushes and carries the battery
# diary behind it out.
own_log="$(cat "${rot}/fresh/power.log" 2>/dev/null)"
assert_contains "the starting line is on the card" "${own_log}" "libra2-powerd"
assert_contains "the event line is on the card" "${own_log}" \
	"suspending, reason button"
assert_contains "and the battery diary behind it came out with it" "${own_log}" \
	"87 Discharging"
# Not detached, so every line goes to stderr as well as to the card; what
# would say the open failed is the one complaint open_log makes when it cannot
# get the file at all, and there is no line of that shape here.
assert_not_contains "and the open never fell back to stderr only" \
	"$(cat "${rot}/fresh/stderr" 2>/dev/null)" "cannot append to"
kill -TERM "${fresh_pid}" 2>/dev/null
wait "${fresh_pid}" 2>/dev/null
exec 5>&- 2>/dev/null

# THE SOURCE ITSELF, both sites. The assertions above are about a host build
# with glibc; the image is musl. Both honour the `e` mode flag, and this is
# what says the two fopen calls carry it at all, so a revert cannot pass by
# only being tested on one libc.
powerd_c="$(cat "${REPO}/br2-external/package/libra2-powerd/src/powerd.c")"
assert_eq "both fopen calls on the power log are close-on-exec" "2" \
	"$(grep -c 'log_stream = fopen(.*, "ae");' \
		"${REPO}/br2-external/package/libra2-powerd/src/powerd.c")"
assert_not_contains "and neither is left open to a child" "${powerd_c}" \
	'log_stream = fopen(log_path, "a");'
assert_not_contains "nor at the open" "${powerd_c}" \
	'log_stream = fopen(opts->log_path, "a");'

heading "--dump-config is the same parser the daemon runs on"

printf 'idle_minutes = 33\nnonsense = 1\n' >"${fake}/other.conf"
dump="$("${DAEMON}" --dump-config "${fake}/other.conf" 2>"${fake}/log/dumperr")"
assert_contains "the setting was taken" "${dump}" "idle_minutes=33"
assert_contains "the timer that was not set dumps its default" "${dump}" \
	"power_off_minutes=60"
printf 'idle_minutes = never\npower_off_minutes = never\n' >"${fake}/never.conf"
neverdump="$("${DAEMON}" --dump-config "${fake}/never.conf" 2>/dev/null)"
assert_contains "and a timer set to never dumps the word back" "${neverdump}" \
	"idle_minutes=never"
assert_contains "for both of them" "${neverdump}" "power_off_minutes=never"
assert_contains "and the defaults are there too" "${dump}" "wifi_on_suspend=down"
assert_contains "the bad line is complained about" \
	"$(cat "${fake}/log/dumperr")" 'no setting called "nonsense"'
if grep -q nonsense <<<"${dump}"; then
	fail "the complaint went to stdout and would corrupt the dump"
else
	pass "and the complaint went to stderr, leaving stdout as pure dump"
fi

finish

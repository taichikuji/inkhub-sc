#!/usr/bin/env bash
#
# S15libra2-cpufreq decides how fast this machine reacts, and round 7d measured
# what that is worth: the shipped ondemand defaults left the working-buffer
# build of a KOReader page turn at 350 ms on some turns and 155 ms on others,
# at random, and up_threshold=40 with io_is_busy=1 made it 155 ms on all of
# them (DEVIATIONS 245). A silent regression here is a device that gets slower
# and says nothing, so the script is driven against a synthetic sysfs tree
# rather than asserted about as text.
#
# Round 7d-2 reversed the round's one judgement call: the default is
# performance now, and ondemand with those tunables is what the one-word
# revert in cpufreq.conf selects (DEVIATIONS 273). That swap moved most of
# the assertions below rather than deleting them - under performance the
# script deliberately does NOT write the ondemand tunables, so every leg that
# exercises them now says GOVERNOR=ondemand out loud.
#
# It is driveable because it takes its two roots from the environment, the same
# way koreader-launch.sh does and for the same reason. Neither override exists
# on the device.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

script="${REPO}/mainline/rootfs/etc/init.d/S15libra2-cpufreq"

heading "the governor script exists where the p1 build looks for it"

assert_file "mainline/rootfs/etc/init.d/S15libra2-cpufreq" "${script}"
[ -f "${script}" ] || {
	finish
	exit
}

# It runs BEFORE S20libra2-display, so the display bring-up and everything
# after it is on the ramp policy rather than behind it. The number is the
# contract; a rename that reordered them would be silent.
case "${script}" in
*/S15libra2-cpufreq) pass "it sorts before S20libra2-display in rc.d order" ;;
*) fail "the script is not numbered S15: rc.d would run it after the display stack" ;;
esac

heading "the defaults are the measured ones"

body="$(cat "${script}")"
# Each of these is a number round 7d measured, not a preference. Changing one
# should mean changing the table in the header and the DEVIATIONS entry too,
# which is what these three assertions are for.
assert_contains "the governor default is schedutil (round 77)" "${body}" \
	"GOVERNOR=schedutil"
# The ondemand numbers stay in the file even though the default no longer
# reaches them: they are where the one-word revert lands, and a revert onto
# the shipped up_threshold of 95 would be a revert onto the 350 ms build.
assert_contains "up_threshold defaults to the measured 40" "${body}" \
	"ONDEMAND_UP_THRESHOLD=40"
assert_contains "io_is_busy defaults on, so the epub read is not read as idle" \
	"${body}" "ONDEMAND_IO_IS_BUSY=1"
# 20000 and not the spec's 10000, because the kernel refuses anything under
# 2 * TICK_NSEC and this kernel is CONFIG_HZ=100. Written rather than
# inherited: a value this script does not write is a value it does not know.
assert_contains "sampling_rate is written explicitly at the kernel's floor" \
	"${body}" "ONDEMAND_SAMPLING_RATE=20000"

heading "driven against a synthetic sysfs tree"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

# make_tree DIR [GOVERNOR]
#
# A cpufreq tree shaped like the device's: one policy under cpu0, and the
# shared ondemand tunables under cpufreq/ondemand. The starting values are the
# ones the dev unit boots with (DEVIATIONS 245): ondemand at up_threshold 95,
# io_is_busy 0, sampling_rate 20000.
make_tree() {
	local root="$1"
	rm -rf "${root}"
	mkdir -p "${root}/cpu0/cpufreq" "${root}/cpufreq/ondemand"
	printf '%s\n' "${2:-ondemand}" >"${root}/cpu0/cpufreq/scaling_governor"
	printf 'conservative ondemand userspace powersave performance schedutil\n' \
		>"${root}/cpu0/cpufreq/scaling_available_governors"
	printf '198000\n' >"${root}/cpu0/cpufreq/scaling_cur_freq"
	printf '95\n' >"${root}/cpufreq/ondemand/up_threshold"
	printf '0\n' >"${root}/cpufreq/ondemand/io_is_busy"
	printf '20000\n' >"${root}/cpufreq/ondemand/sampling_rate"
}

# run_start [CONF_CONTENTS] - run start() against ${work}/sys, print its output
run_start() {
	local conf="${work}/cpufreq.conf"
	rm -f "${conf}"
	if [ $# -gt 0 ]; then
		printf '%s\n' "$1" >"${conf}"
	fi
	LIBRA2_CPUFREQ_ROOT="${work}/sys" \
		LIBRA2_LAYOUT="${work}/no-such-layout.conf" \
		LIBRA2_CPUFREQ_CONF="${conf}" \
		sh "${script}" start 2>&1
	# The exit status is taken separately by the callers that care; the
	# house rule is that it is always 0, and there is an assertion for it.
}

# --- the default leg --------------------------------------------------------
make_tree "${work}/sys"
out="$(run_start)"
rc=$?
assert_eq "start() succeeds on a normal tree" "0" "${rc}"
assert_eq "the governor is set to schedutil" "schedutil" \
	"$(cat "${work}/sys/cpu0/cpufreq/scaling_governor")"
# And it must NOT touch the ondemand tunables on the way past. They are shared
# state under cpufreq/ondemand; writing them while performance is the governor
# would be this script reaching into a policy it is not running.
assert_eq "the ondemand tunables are left alone under schedutil" "95" \
	"$(cat "${work}/sys/cpufreq/ondemand/up_threshold")"
assert_contains "and it says why it left them" "${out}" "not this boot's business"

# --- the one-word revert ----------------------------------------------------
#
# One word in cpufreq.conf is the whole escape hatch from round 7d-2's
# judgement call, so it has to work, and it has to land on round 7d's TUNED
# ondemand rather than on the shipped defaults that left the build at 350 ms.
make_tree "${work}/sys"
out="$(run_start 'GOVERNOR=ondemand')"
rc=$?
assert_eq "the revert leg succeeds" "0" "${rc}"
assert_eq "cpufreq.conf can select ondemand" "ondemand" \
	"$(cat "${work}/sys/cpu0/cpufreq/scaling_governor")"
assert_eq "up_threshold is lowered to 40" "40" \
	"$(cat "${work}/sys/cpufreq/ondemand/up_threshold")"
assert_eq "io_is_busy is turned on" "1" \
	"$(cat "${work}/sys/cpufreq/ondemand/io_is_busy")"
assert_eq "sampling_rate is written, not merely inherited" "20000" \
	"$(cat "${work}/sys/cpufreq/ondemand/sampling_rate")"
assert_contains "and it says what it did" "${out}" "up_threshold"

# The order matters and is not decorative: the shared ondemand tunables live
# under cpufreq/ondemand, a directory that only exists once ondemand is the
# governor somewhere. Writing them first would be writing into a directory
# that is not there yet on a real boot.
gov_line="$(printf '%s\n' "${out}" | grep -n 'governor:' | head -1 | cut -d: -f1)"
up_line="$(printf '%s\n' "${out}" | grep -n 'up_threshold' | head -1 | cut -d: -f1)"
if [ -n "${gov_line}" ] && [ -n "${up_line}" ] && [ "${gov_line}" -lt "${up_line}" ]; then
	pass "the governor is set before the ondemand tunables"
else
	fail "the ondemand tunables were written before the governor was selected"
fi

# The former default stays available as a one-line rollback.
make_tree "${work}/sys"
out="$(run_start 'GOVERNOR=performance')"
assert_eq "explicit performance rollback works" "performance" \
    "$(cat "${work}/sys/cpu0/cpufreq/scaling_governor")"

# --- a governor the kernel does not have ------------------------------------
#
# Named, never taken on trust. Asking for one that is not in
# scaling_available_governors must leave the boot governor in place and say so,
# not write it and let the kernel refuse quietly.
make_tree "${work}/sys"
printf 'conservative ondemand userspace powersave performance\n' > "${work}/sys/cpu0/cpufreq/scaling_available_governors"
out="$(run_start 'GOVERNOR=schedutil')"
rc=$?
assert_eq "an unavailable governor is not fatal" "0" "${rc}"
assert_eq "and the boot governor is untouched" "ondemand" \
	"$(cat "${work}/sys/cpu0/cpufreq/scaling_governor")"
assert_contains "and it names what the kernel does have" "${out}" \
	"is not one of:"

# Schedutil must be selected when the test kernel actually provides it.
make_tree "${work}/sys"
printf 'conservative ondemand userspace powersave performance schedutil\n' \
    >"${work}/sys/cpu0/cpufreq/scaling_available_governors"
out="$(run_start 'GOVERNOR=schedutil')"
assert_eq "schedutil can be selected when available" "schedutil" \
    "$(cat "${work}/sys/cpu0/cpufreq/scaling_governor")"
assert_eq "schedutil leaves ondemand tunables alone" "95" \
    "$(cat "${work}/sys/cpufreq/ondemand/up_threshold")"
assert_contains "schedutil is reported explicitly" "${out}" "governor: schedutil"

# --- a hostile tunable value ------------------------------------------------
make_tree "${work}/sys"
out="$(run_start 'GOVERNOR=ondemand
ONDEMAND_UP_THRESHOLD=fast')"
assert_eq "a non-numeric up_threshold falls back to the default" "40" \
	"$(cat "${work}/sys/cpufreq/ondemand/up_threshold")"
assert_contains "and says so rather than writing rubbish to sysfs" "${out}" \
	"is not a whole number"
# The warning must not have been swallowed into the value it warns about:
# check_number answers through a variable precisely because say() prints.
assert_not_contains "the warning did not end up in the value" \
	"$(cat "${work}/sys/cpufreq/ondemand/up_threshold")" "libra2-cpufreq"

# --- a conf file that is not valid shell ------------------------------------
#
# `.` on a file with a syntax error does not fail, it ABORTS: dash exits 2 on
# the spot. rc.d ignores exit codes, so without the sh -n guard a single
# unterminated quote would leave the governor unset and the boot log silent.
make_tree "${work}/sys"
out="$(run_start 'GOVERNOR="unterminated')"
rc=$?
assert_eq "a broken conf file does not abort the script" "0" "${rc}"
# The built-in default is schedutil now, so "the defaults still reach the
# hardware" is read off the governor rather than off up_threshold.
assert_eq "the built-in defaults still reach the hardware" "schedutil" \
	"$(cat "${work}/sys/cpu0/cpufreq/scaling_governor")"
assert_contains "and the file is named as the problem" "${out}" \
	"is not valid shell"

# --- a knob the kernel refuses ----------------------------------------------
#
# A directory where the file should be is the cheapest way to make a write fail
# for root as well. The real case is the kernel's own EINVAL: sampling_rate
# below 2 * TICK_NSEC is rejected outright, which is how the round 7d spec's
# 10000 was found to be unsettable.
make_tree "${work}/sys"
rm -f "${work}/sys/cpufreq/ondemand/sampling_rate"
mkdir -p "${work}/sys/cpufreq/ondemand/sampling_rate"
out="$(run_start 'GOVERNOR=ondemand')"
rc=$?
assert_eq "a refused knob does not fail the boot" "0" "${rc}"
assert_contains "and the refusal is reported, not swallowed" "${out}" \
	"sampling_rate"
assert_eq "the other tunables still get written" "40" \
	"$(cat "${work}/sys/cpufreq/ondemand/up_threshold")"

# --- no cpufreq at all ------------------------------------------------------
rm -rf "${work}/sys"
mkdir -p "${work}/sys"
out="$(run_start)"
rc=$?
assert_eq "a kernel without cpufreq does not fail the boot" "0" "${rc}"
assert_contains "and it says there was nothing to set" "${out}" \
	"no cpufreq on this kernel"

# --- ondemand selected but no tunables directory ----------------------------
#
# The loud case: this is what a kernel with a different governor implementation
# looks like, and it is exactly the state the 350 ms build came from, so the
# message names the consequence rather than shrugging.
make_tree "${work}/sys"
rm -rf "${work}/sys/cpufreq/ondemand"
out="$(run_start 'GOVERNOR=ondemand')"
rc=$?
assert_eq "a missing tunables directory does not fail the boot" "0" "${rc}"
assert_contains "and it names what is lost" "${out}" "DEVIATIONS 231"

# --- round 67: cpufreq.log is set aside at the bound -------------------------
#
# The log lives on the card and this script appends to it on every boot, so it
# grew forever until this round. Driven rather than grepped: the layout this
# script reads is an override for exactly this reason, so a layout pointing at
# a temporary directory gives the real path code a real log to rotate.
logroot="${work}/card"
rm -rf "${logroot}"
mkdir -p "${logroot}/libra2-linux/log"
printf 'LOG_MOUNTPOINT=%s\nLOG_SUBDIR=libra2-linux\n' "${logroot}" \
	>"${work}/layout.conf"
cpulog="${logroot}/libra2-linux/log/cpufreq.log"

# run_start_logging - start() with the layout above, so say() and rotate() both
# land in this test's own directory.
run_start_logging() {
	make_tree "${work}/sys"
	LIBRA2_CPUFREQ_ROOT="${work}/sys" \
		LIBRA2_LAYOUT="${work}/layout.conf" \
		LIBRA2_CPUFREQ_CONF="${work}/no-such-conf" \
		sh "${script}" start 2>&1
}

# Under the bound: appended to and never moved. A rotation every boot would be
# this round making the wear worse rather than better.
printf 'a line from an earlier boot\n' >"${cpulog}"
before="$(wc -c <"${cpulog}")"
out="$(run_start_logging)"
rc=$?
assert_eq "start() succeeds with a log to write" "0" "${rc}"
if [ -e "${cpulog}.1" ]; then
	fail "a cpufreq.log under the bound was rotated"
else
	pass "a cpufreq.log under the bound is left where it is"
fi
if [ "$(wc -c <"${cpulog}")" -gt "${before}" ]; then
	pass "and this boot's lines were appended to it"
else
	fail "nothing was written to cpufreq.log at all"
fi

# At the bound: moved whole, one generation, and the boot carries on.
head -c 262144 /dev/zero | tr '\0' 'x' >"${cpulog}"
printf '\n' >>"${cpulog}"
rm -f "${cpulog}.1"
out="$(run_start_logging)"
rc=$?
assert_eq "start() still succeeds when it rotates" "0" "${rc}"
assert_contains "and says what it set aside" "${out}" "cpufreq.log had reached"
assert_file "cpufreq.log.1 is the file that filled up" "${cpulog}.1"
if [ "$(wc -c <"${cpulog}.1")" -gt 262144 ]; then
	pass "with the bytes that were in cpufreq.log in it"
else
	fail "cpufreq.log.1 is not the file that was set aside"
fi
if [ "$(wc -c <"${cpulog}")" -lt 262144 ]; then
	pass "and this boot's own lines are in a fresh cpufreq.log"
else
	fail "cpufreq.log was not started again"
fi
# One generation and no more: the second rotation replaces the first .1 rather
# than growing a chain of them on a card that has no room for one.
head -c 262144 /dev/zero | tr '\0' 'y' >"${cpulog}"
out="$(run_start_logging)"
if [ -e "${cpulog}.2" ]; then
	fail "a second generation appeared"
else
	pass "a second rotation replaces the first, one generation and no more"
fi
assert_contains "and the newest set-aside log is the newest one" \
	"$(head -c 8 "${cpulog}.1")" "yyyyyyyy"
rm -rf "${logroot}"

# --- stop ------------------------------------------------------------------
make_tree "${work}/sys"
LIBRA2_CPUFREQ_ROOT="${work}/sys" LIBRA2_LAYOUT="${work}/none" \
	LIBRA2_CPUFREQ_CONF="${work}/none" sh "${script}" stop >/dev/null 2>&1
rc=$?
assert_eq "stop() succeeds" "0" "${rc}"
assert_eq "and changes nothing: the governor is not put back" "ondemand" \
	"$(cat "${work}/sys/cpu0/cpufreq/scaling_governor")"

# --- the usage guard --------------------------------------------------------
if LIBRA2_CPUFREQ_ROOT="${work}/sys" LIBRA2_LAYOUT="${work}/none" \
	LIBRA2_CPUFREQ_CONF="${work}/none" \
	sh "${script}" wibble >/dev/null 2>&1; then
	fail "an unknown verb was accepted"
else
	pass "an unknown verb is refused"
fi

finish

#!/usr/bin/env bash
#
# Round 2b: power management, everything outside the C core.
#
# tests/46-powerd-core.sh covers the decisions. This covers what the image
# carries, what the scripts say they will do, and what they actually do when
# run against a sysfs tree built here in a temporary directory. No hardware:
# nothing in this file suspends anything.
#
# The assertions that matter most are the negative ones and the plan. S45 must
# not be able to hold up a boot, pm must refuse rather than half-suspend on a
# kernel that is not the one this was measured against, and "pm suspend
# --dry-run" must print exactly the sequence a real run performs, because the
# field test reads that plan before trusting it with the device.
#
# Nearly every assertion matches literal script text, so single quotes are the
# point throughout and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"

OVERLAY="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay"
S00="${OVERLAY}/etc/init.d/S00libra2-logs"
S45="${OVERLAY}/etc/init.d/S45libra2-power"
PM="${OVERLAY}/usr/sbin/pm"
BATTERY="${OVERLAY}/usr/sbin/battery"
TEMPLATE="${OVERLAY}/usr/share/libra2-linux/power.conf.example"
PKG="${REPO}/br2-external/package/libra2-powerd"

# ---------------------------------------------------------------------------

assert_ok "sleep deadline and battery discovery regressions" python3 "${REPO}/tests/powerd/test_sleep_helpers.py"

heading "layout.conf carries the power facts"

for v in POWER_STATE POWER_STATE_EXTENDED POWER_SLEEP_STATE POWER_STANDBY_STATE \
	POWER_SUSPEND_SETTLE_SECONDS POWER_RESUME_SETTLE_USEC \
	POWER_RTC_WALL_DIR POWER_RTC_WAKE_DIR POWER_RTC_WAKE_ALARM \
	POWER_RTC_WAKE_SINCE_EPOCH POWER_SUPPLY_DIR POWER_SUPPLY_BATTERY \
	POWER_SUPPLY_AC POWER_SUPPLY_USB POWER_NET_DIR POWER_INPUT_DEVICES \
	POWER_KEY_DEVICE POWER_INHIBIT_NAME POWER_LOG_NAME \
	POWER_LOW_BATTERY_NAME POWER_LAUNCHER_PROCESS \
	POWER_SLEEP_CARD_NAME POWER_SLEEP_CARD_ACK_NAME \
	POWER_SLEEP_CARD_WAIT_MS POWER_SLEEP_CARD_POLL_USEC \
	POWER_FRONTLIGHT_DIR POWER_FRONTLIGHT_STATE_NAME POWER_PM_LOCK_NAME \
	POWER_CONF_NAME POWER_GAUGE_STATE_NAME POWER_SSH_PORT POWER_SLEEP_AFTER_MINUTES \
	POWER_POWEROFF_AFTER_MINUTES USB_NET_DHCPD_CONF USB_NET_DHCPD_LEASES; do
	if [ -n "${!v:-}" ]; then
		pass "layout.conf defines ${v}=${!v}"
	else
		fail "layout.conf does not define ${v}"
	fi
done

# Measured on the dev device, 2026-08-29. If any of these drifts, the scripts
# and the ground truth in docs/plans/round-2b.md stop agreeing.
assert_eq "the NTX suspend flag is state-extended" \
	"/sys/power/state-extended" "${POWER_STATE_EXTENDED}"

# Addendum B. Deep sleep is mem and wakes only on the power button; standby is
# the only state an alarm can end. The two are not interchangeable and the
# scripts must not treat them as if they were.
assert_eq "deep sleep is suspend to RAM" "mem" "${POWER_SLEEP_STATE}"
assert_eq "and the scheduled-wake sleep is standby" "standby" "${POWER_STANDBY_STATE}"
assert_ne "which are two different states" "${POWER_SLEEP_STATE}" "${POWER_STANDBY_STATE}"

# The alarm trap: rtc0 keeps wall time and cannot wake anything; rtc1 is the
# SNVS RTC, is the only one that wakes the device, and counts from boot.
assert_eq "the waking RTC is rtc1" "/sys/class/rtc/rtc1" "${POWER_RTC_WAKE_DIR}"
assert_eq "its alarm is where alarms are written" \
	"/sys/class/rtc/rtc1/wakealarm" "${POWER_RTC_WAKE_ALARM}"
assert_eq "and its own clock is what they are computed from" \
	"/sys/class/rtc/rtc1/since_epoch" "${POWER_RTC_WAKE_SINCE_EPOCH}"

# Round 14. The sleep card is a request file plus an ack file, and the two must
# be different names: pm removes the ack before writing the request, so one
# name for both would delete the thing it was about to ask for.
assert_ne "the sleep card request and its ack are two different files" \
	"${POWER_SLEEP_CARD_NAME}" "${POWER_SLEEP_CARD_ACK_NAME}"

# The wait has to be longer than the launcher's own panel settle, or pm would
# give up on a card that was on its way. src/handover.rs pins SETTLE at 500 ms
# and asserts it there; this is the other end of that number.
if [ "${POWER_SLEEP_CARD_WAIT_MS}" -gt 500 ]; then
	pass "the sleep-card wait (${POWER_SLEEP_CARD_WAIT_MS}ms) outlasts the launcher's 500ms panel settle"
else
	fail "the sleep-card wait is ${POWER_SLEEP_CARD_WAIT_MS}ms, which is not longer than the launcher's 500ms settle"
fi
if [ "${POWER_SLEEP_CARD_POLL_USEC}" -gt 0 ] &&
	[ $((POWER_SLEEP_CARD_WAIT_MS * 1000 / POWER_SLEEP_CARD_POLL_USEC)) -ge 1 ]; then
	pass "and the poll interval divides into it at least once"
else
	fail "the poll interval does not divide into the wait, so pm would never look"
fi
assert_eq "rtc0 is named only as the wall clock" "/sys/class/rtc/rtc0" "${POWER_RTC_WALL_DIR}"
if grep -qE '^POWER_RTC_WAKE_(ALARM|SINCE_EPOCH)=.*rtc0' "${REPO}/layout.conf"; then
	fail "an alarm path points at rtc0, which cannot wake this device"
else
	pass "no alarm path points at rtc0"
fi
assert_eq "the power key node is event4, bd71828-pwrkey" \
	"/dev/input/event4" "${POWER_KEY_DEVICE}"
assert_eq "KOReader's settle before the mem write is 2 seconds" \
	"2" "${POWER_SUSPEND_SETTLE_SECONDS}"
assert_eq "and its wait after resume is 0.1 seconds" \
	"100000" "${POWER_RESUME_SETTLE_USEC}"
assert_eq "the tooling hook is the one the spec names" \
	"libra2-nosuspend" "${POWER_INHIBIT_NAME}"

# Round 14q. The lock one sleep holds while it is running, and it has to be a
# name of its own: pm removes it on every path out of a cycle, so a name shared
# with the hook file or with either sleep-card file would have one cycle
# deleting another file's meaning.
assert_eq "the sleep lock is the file the round names" \
	"libra2-pm.lock" "${POWER_PM_LOCK_NAME}"
for other in "${POWER_INHIBIT_NAME}" "${POWER_LOW_BATTERY_NAME}" \
	"${POWER_SLEEP_CARD_NAME}" "${POWER_SLEEP_CARD_ACK_NAME}" \
	"${POWER_FRONTLIGHT_STATE_NAME}"; do
	assert_ne "and it is not the same file as ${other}" "${other}" \
		"${POWER_PM_LOCK_NAME}"
done

# event1 is the accelerometer and event2 the USB-C controller. Watching either
# would mean a device on a table never idles.
assert_eq "powerd watches the touchscreen, the page buttons and the power key" \
	"/dev/input/event0 /dev/input/event3 /dev/input/event4" "${POWER_INPUT_DEVICES}"
assert_not_contains "and not the accelerometer" "${POWER_INPUT_DEVICES}" "event1"
assert_not_contains "and not the USB-C controller" "${POWER_INPUT_DEVICES}" "event2"

# There are no screen rows left, and that is the end of a three-round retreat.
# A row number only ever meant something to fbink, and the last writer to a row
# won while the earlier line disappeared, so each drawer needed one of its own.
# Round 6c retired the boot splash's rows and the WiFi line's, round 7c took
# pm's, and round 7f took the daemon's low-battery warning - the last one -
# and turned it into a state file the launcher reads. Asserted as an absence,
# the way round 6c asserted the splash marker's, because a row reappearing
# here would mean a drawer had reappeared with it.
rows="$(grep -cE '^[A-Z_]*SPLASH_ROW=' "${REPO}/layout.conf")"
assert_eq "layout.conf defines no screen row at all" "0" "${rows}"

# What replaced it. The file and the process name are settings rather than
# constants in C for the same reason every other path here is: one source of
# truth, and a test can point the daemon somewhere else.
assert_eq "the low-battery hook is the one docs/apps.md names" \
	"libra2-low-battery" "${POWER_LOW_BATTERY_NAME}"
assert_eq "and the process signalled about it is the launcher binary" \
	"libra2-launcher2" "${POWER_LAUNCHER_PROCESS}"

s45_src="$(cat "${S45}" 2>/dev/null || true)"
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "S45 hands the daemon the hook file" "${s45_src}" \
	'-w "${LOW_BATTERY_FILE}"'
# shellcheck disable=SC2016  # ditto
assert_contains "and the process to signal about it" "${s45_src}" \
	'-L "${POWER_LAUNCHER_PROCESS}"'
assert_not_contains "and no longer hands it an fbink to draw with" "${s45_src}" \
	"FBINK="
# shellcheck disable=SC2016  # ditto
assert_contains "it clears a stale hook file at boot, like the nosuspend one" \
	"${s45_src}" 'rm -f "${LOW_BATTERY_FILE}"'

# The daemon's own source: the draw is gone and what replaced it is named.
powerd_src="$(cat "${PKG}/src/powerd.c" 2>/dev/null || true)"
if grep -qE '\(char \*\)"-[a-zA-Z]"' <<<"${powerd_src}"; then
	fail "the daemon builds an fbink argv again"
else
	pass "the daemon builds no fbink argv any more"
fi
assert_contains "it publishes the percentage instead" "${powerd_src}" \
	"low_battery_file"
assert_contains "and signals the launcher about it" "${powerd_src}" "SIGUSR2"

heading "Buildroot builds the daemon"

defconfig="$(cat "${REPO}/br2-external/configs/kobo_libra2_defconfig")"
assert_contains "the defconfig selects it" "${defconfig}" "BR2_PACKAGE_LIBRA2_POWERD=y"

assert_file "the package has a Config.in" "${PKG}/Config.in"
assert_file "the package has a .mk" "${PKG}/libra2-powerd.mk"
assert_file "the source is in the tree" "${PKG}/src/powerd.c"
assert_file "the core is a separate translation unit" "${PKG}/src/powerd_core.c"
assert_file "and so is the I/O layer" "${PKG}/src/powerd_sysfs.c"
assert_contains "the external tree sources the package" \
	"$(cat "${REPO}/br2-external/Config.in")" "package/libra2-powerd/Config.in"

mk="$(cat "${PKG}/libra2-powerd.mk")"
assert_contains "it is built from this repository, not downloaded" "${mk}" \
	"LIBRA2_POWERD_SITE_METHOD = local"
assert_contains "and linked static, said out loud rather than assumed" "${mk}" "-static"

if [ -f "${OUT}/buildroot.config" ]; then
	assert_contains "the build that ran had it" "$(cat "${OUT}/buildroot.config")" \
		"BR2_PACKAGE_LIBRA2_POWERD=y"
else
	skip "out/buildroot.config is missing; run ./build.sh rootfs"
fi

heading "the image carries the daemon and the tools"

if [ ! -f "${OUT}/rootfs.tar" ]; then
	skip "out/rootfs.tar is missing; run ./mkrootfs.sh"
else
	manifest="$(cat "${OUT}/rootfs-manifest.txt")"
	for p in ./usr/sbin/libra2-powerd ./usr/sbin/pm ./usr/sbin/battery \
		./etc/init.d/S45libra2-power \
		./usr/share/libra2-linux/power.conf.example; do
		assert_contains "rootfs contains ${p}" "${manifest}" " ${p}"
	done

	work="$(mktemp -d)"
	trap 'rm -rf "${work}"' EXIT
	tar --extract --file "${OUT}/rootfs.tar" --directory "${work}" \
		./usr/sbin/libra2-powerd ./usr/sbin/pm ./usr/sbin/battery \
		./etc/init.d/S45libra2-power ./bin/busybox \
		./usr/share/libra2-linux/power.conf.example 2>/dev/null

	desc="$(file -b "${work}/usr/sbin/libra2-powerd" 2>/dev/null || echo missing)"
	assert_contains "libra2-powerd is ARM" "${desc}" "ARM"
	assert_contains "libra2-powerd is statically linked" "${desc}" "statically linked"

	for f in ./usr/sbin/pm ./usr/sbin/battery ./etc/init.d/S45libra2-power \
		./usr/sbin/libra2-powerd; do
		mode="$(awk -v want="${f}" '$NF == want {print $1}' <<<"${manifest}")"
		assert_eq "${f} is mode 0755 in the image" "-rwxr-xr-x" "${mode}"
	done

	if cmp -s "${TEMPLATE}" "${work}/usr/share/libra2-linux/power.conf.example"; then
		pass "the config example in the image matches the one in the overlay"
	else
		fail "the config example in the image has drifted from the overlay"
	fi

	applets="$(strings "${work}/bin/busybox" || true)"
	for a in usleep killall head tail sync date printf; do
		assert_contains "busybox provides ${a}" "${applets}" "${a}"
	done

	# The daemon has to be able to say who it is: pm finds it by comm.
	#
	# strings is captured rather than piped into grep. Under "set -o
	# pipefail", grep -q exits on the first match, strings dies of SIGPIPE,
	# and the pipeline reports 141 - so a binary that DOES contain the
	# string reads as a failure. It cost twenty minutes here; it is written
	# down so it costs nobody else any.
	powerd_strings="$(strings "${work}/usr/sbin/libra2-powerd" || true)"
	if grep -q "libra2-powerd" <<<"${powerd_strings}"; then
		pass "the binary carries its own name, which is how pm status finds it"
	else
		fail "the binary does not contain its own name"
	fi

	# The binary in the image has to be built from the source in the tree.
	#
	# Buildroot's "local" site method does not notice that a source file
	# changed, so a second run happily reuses .stamp_built and ships the
	# previous binary. That happened during this round, with an image whose
	# daemon was two edits behind. tar preserves mtimes, so the check is
	# simply: is anything in the package newer than what came out of it.
	newest=0
	newest_file=""
	for f in "${PKG}/src"/*.c "${PKG}/src"/*.h "${PKG}/src/Makefile"; do
		[ -f "${f}" ] || continue
		m="$(stat -c %Y "${f}")"
		if [ "${m}" -gt "${newest}" ]; then
			newest="${m}"
			newest_file="${f}"
		fi
	done
	built="$(stat -c %Y "${work}/usr/sbin/libra2-powerd" 2>/dev/null || echo 0)"
	if [ "${built}" -ge "${newest}" ]; then
		pass "the daemon in the image was built after the last source change"
	else
		fail "the daemon in the image is older than ${newest_file#"${REPO}"/} - rerun ./mkrootfs.sh, the image has a stale binary in it"
	fi
fi

heading "round 14i-2: the version says the binary behaves differently"

# The patch bump, and it is a behaviour change with no command line to show for
# it, which is exactly the kind the version exists for. A 0.6.0 device left on
# the charger past power_off_minutes stood awake until the cable came out; a
# 0.6.1 one keeps sleeping on the idle timer, which is what stock does and what
# power.conf.example promises.
assert_contains "the package version is 0.6.3" "${mk}" \
	"LIBRA2_POWERD_VERSION = 0.6.3"
assert_contains "and the mk says what changed under it" "${mk}" "0.6.1 in round 14i-2"
assert_contains "including that only the cable falls through" "${mk}" \
	"The cable is the only hold that falls through"
assert_contains "and that no alarm goes with the sleep it falls through to" "${mk}" \
	"the power off still does not fire on a cable"

heading "round 14i: the version says the binary behaves differently"

# Round 14i is a behaviour bump as well, and a bigger one: the daemon runs a
# different command. Every sleep it can arm an alarm for is asked for as
# "pm suspend --wake-in N", so a 0.6.0 device wakes itself at the power-off
# deadline where a 0.5.1 device on the same image waited to be woken. There is
# nothing else a field session could tell the two apart by.
assert_contains "and the mk still carries what 0.6.0 changed" "${mk}" \
	"0.6.0 in round 14i"
assert_contains "including that the daemon now runs a different command" "${mk}" \
	"pm suspend --wake-in N"
assert_contains "and that the sleep is still mem" "${mk}" "the sleep is still mem"

heading "round 14g: the version says the binary behaves differently"

# The house rule for this package: two builds that do not behave the same must
# not answer "libra2-powerd -V" with the same number. Round 14g is the first
# bump that is behaviour rather than the command line - no verb, no option and
# no config key changed - and that makes it the one most worth asserting,
# because there is nothing else a field session could tell the two apart by.
#
# What changed: KEY_POWER2 exists (mainline patch 0031 puts the BD71828's own
# mid push on it), the daemon counts it as activity and nothing else, and it
# drops a KEY_POWER arriving within PD_MIDPUSH_TAIL_MS of one. DEVIATIONS 382.
assert_contains "and the mk still carries what 0.5.1 changed" "${mk}" \
	"0.5.1 in round 14g"
assert_contains "including that the image has to be rebuilt for it to mean anything" \
	"${mk}" "The image must be rebuilt"

# The core's half, asserted here as well as in tests/46 because this is the
# file that reads the shipped IMAGE: a rootfs built from a source tree that
# does not have the drop in it would pass every assertion in tests/46.
core_c_47="$(cat "${PKG}/src/powerd_core.c")"
core_h_47="$(cat "${PKG}/src/powerd_core.h")"
assert_contains "the daemon knows the mid push by name" "${core_h_47}" \
	"#define PD_KEY_POWER2 356"
assert_contains "and drops the tail of one" "${core_c_47}" \
	"now_ms - c->last_midpush_ms < PD_MIDPUSH_TAIL_MS"

# S46 is the other owner of the same node, and the two halves have to agree on
# the number. A key code that matched in one file and not the other would be a
# device that reports the push and does nothing about it.
S46="${REPO}/mainline/rootfs/etc/init.d/S46libra2-powerkey"
assert_file "the power-key watcher exists" "${S46}"
s46_txt="$(cat "${S46}" 2>/dev/null || true)"
assert_contains "S46 waits on the same key code" "${s46_txt}" "KEY_POWER2=356"
assert_contains "with the helper verb written for it" "${s46_txt}" \
	'libra2-input keywait "${dev}" "${KEY_POWER2}"'
# The hold it used to time is gone from the CODE, not left behind as a second
# rule that fires at a different moment. The header still names the old call,
# because a script that changed mechanism without saying so is worse than one
# that did not change, so these two read the code with the comments stripped.
# shellcheck disable=SC2001  # a regex sed handles and bash expansion does not
s46_code="$(sed 's/#.*//' <<<"${s46_txt}")"
assert_not_contains "and no longer times a hold of its own" "${s46_code}" "HOLD_MS"
assert_not_contains "nor calls powerwait" "${s46_code}" "libra2-input powerwait"
# The bench still owes the threshold, and the placeholder has to survive until
# it is filled in: a number nobody measured must not quietly become one.
assert_contains "S46 carries the bench placeholder for the chip's threshold" \
	"${s46_txt}" "measured on build 300"

heading "the build cannot ship a stale daemon"

build_rootfs="$(cat "${REPO}/scripts/in-container/build-rootfs.sh")"
assert_contains "the build forces the local package to be rebuilt" "${build_rootfs}" \
	"libra2-powerd-rebuild"
assert_contains "and says why that is not paranoia" "${build_rootfs}" \
	"Buildroot's stamps do not notice"

heading "the device-side scripts parse and lint"

for s in "${S45}" "${PM}" "${BATTERY}"; do
	rel="${s#"${REPO}"/}"
	if out="$(busybox sh -n "${s}" 2>&1)"; then
		pass "busybox sh -n ${rel}"
	else
		fail "busybox sh -n ${rel}: ${out}"
	fi
	# Kobo's busybox 1.31 tr prints nothing at all for a POSIX class, so
	# anything that runs on the device has to use literal ranges.
	#
	# Capture, then match a herestring, never `sed ... | grep -q`; the
	# twin of this assertion at tests/20-script-syntax.sh carries the full
	# reasoning. Short version: under pipefail that pipeline can report
	# 141, the `if` then takes the else branch, and the assertion PASSES a
	# script that violates the rule (DEVIATIONS 208/210).
	stripped="$(sed 's/#.*//' "${s}")"
	if grep -qE "tr[^|]*\[:(print|alnum|alpha|digit|space|upper|lower|punct):\]" \
		<<<"${stripped}"; then
		fail "${rel} passes a POSIX character class to tr"
	else
		pass "${rel} uses no tr character class"
	fi
	if [ -x "${s}" ]; then
		pass "${rel} is executable"
	else
		fail "${rel} is not executable (mode $(stat -c%a "${s}"))"
	fi
done

heading "S45 runs after WiFi and cannot hold up a boot"

order="$(find "${OVERLAY}/etc/init.d" -maxdepth 1 -name 'S*' -printf '%f\n' | sort)"
expected="S00libra2-logs
S30libra2-usbnet
S40libra2-wifi
S45libra2-power"
assert_eq "the init scripts are in the intended order" "${expected}" "${order}"

s45="$(cat "${S45}")"
assert_contains "S45 handles start" "${s45}" "start)"
assert_contains "S45 handles stop" "${s45}" "stop)"
assert_contains "S45 handles restart" "${s45}" "restart"
assert_not_contains "S45 does not set -e" "${s45}" "set -e"
assert_contains "the daemon is started in the background" "${s45}" '"${DAEMON}" -B'
assert_contains "with a pidfile so stop can find it" "${s45}" '-p "${PIDFILE}"'
assert_contains "every path comes from layout.conf" "${s45}" '-P "${POWER_SUPPLY_DIR}"'
# ROUND 14f: NOT the input devices. layout.conf's POWER_INPUT_DEVICES is
# event0/event3/event4, measured on the stock 4.1.15 kernel, and under mainline
# those numbers point somewhere else entirely: event0 is gpio-keys, event1 is
# the power key, event2 is the touchscreen, and event3 to event8 are further
# HID interfaces of the same touch controller
# (docs/display-perf/round7k-pt-flown-b199/koreader.log:51-60). A different
# mainline boot had gpio-keys on event3 and the power key on event8, so it is
# not even stable within the kernel. Watching that list would have meant a
# daemon with no power key and no touch, sleeping the device in front of a
# reader turning pages by tapping. So the nodes are found by capability, the
# rule everything else in this system already followed (DEVIATIONS 175, 376).
assert_contains "the input nodes are found by capability, not by number" \
	"${s45}" '"${FINDER}" find "${what}"'
assert_contains "and it asks for all three kinds a person uses" "${s45}" \
	"for what in touch pagekeys powerkey"
assert_contains "the same node answering twice is not watched twice" "${s45}" \
	'*" ${d} "*) continue ;;'
assert_contains "a daemon that would watch nothing is not started at all" \
	"${s45}" "has NOT been started"
assert_contains "and it says why that is the safe direction" "${s45}" \
	"slept the device out from under one"
# POWER_INPUT_DEVICES survives as the ONE case where the numbers are right:
# the stock rootfs, run by hand before a flash, which has no libra2-input on it
# and whose kernel is the one those numbers were measured on.
assert_contains "layout.conf's numbers are the pre-flash stock fallback" \
	"${s45}" 'for d in ${POWER_INPUT_DEVICES}'
assert_contains "and that fallback says out loud that it is stock's" "${s45}" \
	"those numbers are the STOCK kernel's and are wrong under mainline"
assert_contains "a missing daemon is survivable" "${s45}" "no power management this boot"
assert_contains "and it says what that costs" "${s45}" "it will just never sleep"

# ROUND 14Q: the daemon is handed the sleep lock, and a stale one is cleared at
# boot with the other three files a half-finished cycle can leave behind.
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "S45 hands the daemon the lock pm holds while it sleeps" "${s45}" \
	'-k "${PM_LOCK_FILE}"'
# shellcheck disable=SC2016  # ditto
assert_contains "joined from layout.conf's own name for it" "${s45}" \
	'PM_LOCK_FILE="${RUN_DIR}/${POWER_PM_LOCK_NAME}"'
# shellcheck disable=SC2016  # ditto
assert_contains "and a stale one is cleared at boot with the other run files" \
	"${s45}" '"${PM_LOCK_FILE}"; do'

heading "round 14h: cable_wakes, and stock is what the default follows"

# THE MECHANISM this setting exists for, MEASURED on the dev unit, build 300,
# 2026-09-03: pulling the USB cable out of a sleeping device woke it at once
# and pushing it back in woke it again. The BD71828's children all sit behind
# ONE interrupt line, that line is a wake source because the power key needs it
# to be, and the charger's dcin-in and dcin-out were left unmasked across every
# suspend.
#
# THE DEFAULT IS YES AND THAT IS THE POINT OF THIS HEADING. Justin's stock
# Libra 2 was tested on the same bench and does the same thing, so a cable wake
# is the hardware's behaviour and this OS follows it. What round 14h changed is
# that the switch now works.
assert_contains "S45 defaults cable_wakes to yes" "${s45}" "CFG_cable_wakes=yes"
assert_contains "and says the default is stock's own behaviour" "${s45}" \
	"YES IS THE DEFAULT, AND THE REASON IS PARITY"
assert_contains "and that stock was tested rather than assumed" "${s45}" \
	"Justin's stock Libra 2 was"
assert_contains "the write only happens when the key says no" "${s45}" \
	"printf 'disabled\\n' >\"\${w}\""
assert_contains "and the switch is the charger's own" "${s45}" \
	"/sys/bus/platform/devices/bd71828-power."
assert_contains "with the instance number left as a glob" "${s45}" \
	'CHARGER_WAKEUP_GLOB="/sys/bus/platform/devices/bd71828-power.*/power/wakeup"'
assert_contains "and it says why a glob rather than a number" "${s45}" \
	"not stable across kernels"
assert_contains "it says which patch makes the write mean anything" "${s45}" \
	"MAINLINE PATCH 0032"
assert_contains "and what the write did before that patch existed" "${s45}" \
	'read back "disabled" and changed nothing at all'
assert_contains "it names what stays a wake source either way" "${s45}" \
	"THE RTC, THE POWER KEY AND THE SLEEP COVER STAY WAKE SOURCES either way"
assert_contains "and what turning it off costs" "${s45}" \
	"noticed the next time it wakes"
assert_contains "and that charging is not one of those costs" "${s45}" \
	"Charging is unaffected either way"
assert_contains "the call is made from start()" "${s45}" \
	"	apply_cable_wakes"

# PARSED, NEVER SOURCED. power.conf is on a FAT partition anyone can write from
# any computer, so sourcing it would hand this script to whoever last plugged
# the device in.
assert_contains "S45 says it parses rather than sources" "${s45}" \
	"PARSED AND NEVER SOURCED"
if grep -qE '^[[:space:]]*\.[[:space:]]+"\$\{POWER_CONF\}"' <<<"${s45}"; then
	fail "S45 sources power.conf"
else
	pass "S45 never sources power.conf"
fi

# Non-fatal, like everything else in this script. A charger that can still wake
# the device is a device that wakes as stock does; a boot that stopped here
# would be a device with no way in.
cw_body="$(awk '/^apply_cable_wakes\(\) \{/{f=1} f{print} /^\}/{if(f)exit}' <<<"${s45}")"
if [ -z "${cw_body}" ]; then
	fail "could not find apply_cable_wakes() in S45libra2-power"
elif grep -qE '^[[:space:]]*return 1$' <<<"${cw_body}"; then
	fail "apply_cable_wakes() can return non-zero, and start() calls it"
else
	pass "apply_cable_wakes() always returns success"
fi
assert_contains "a write that fails is logged rather than swallowed" "${cw_body}" \
	"could not write"
assert_contains "and so is a kernel with no such switch on it" "${cw_body}" \
	"left as the driver set it"
assert_contains "and the default path says what it is leaving alone" "${cw_body}" \
	"which is what stock does"

# The order in start() matters: the setting is in force before the daemon that
# will ask for the first sleep exists.
cw_line="$(grep -n "^	apply_cable_wakes$" <<<"${s45}" | head -1 | cut -d: -f1)"
launch_line="$(grep -n "^	launch &$" <<<"${s45}" | head -1 | cut -d: -f1)"
if [ -n "${cw_line}" ] && [ -n "${launch_line}" ] && [ "${cw_line}" -lt "${launch_line}" ]; then
	pass "cable_wakes is applied before the daemon is started"
else
	fail "apply_cable_wakes is at ${cw_line:-nowhere} and launch at ${launch_line:-nowhere}"
fi

heading "round 14h: the cable_wakes parser, run against real files"

# S45's parser is fenced between markers for the same reason pm's attribution
# is: it is lifted out and run here, because running the whole init script
# would start a daemon. The fence's contract is that it needs POWER_CONF and
# nothing else.
cwdir="$(mktemp -d)"
sed -n '/# --- CABLE-WAKES BEGIN ---/,/# --- CABLE-WAKES END ---/p' \
	"${S45}" >"${cwdir}/cable.sh"
if [ ! -s "${cwdir}/cable.sh" ]; then
	fail "S45 has no CABLE-WAKES fence: the parser cannot be tested"
else
	pass "the cable_wakes parser lifts out of S45 between its markers"
fi
for outsider in say pid_alive find_inputs launch start stop; do
	if grep -qE "^[[:space:]]*${outsider}[[:space:]]*$" "${cwdir}/cable.sh"; then
		fail "the fenced parser calls ${outsider}, which is defined outside it"
	else
		pass "the fenced parser does not call ${outsider}"
	fi
done

# The runner sources the fenced parser in a fresh busybox shell each time and
# prints the setting and the complaint, so nothing carries over between cases.
cw_run() {
	printf '. "%s"\nPOWER_CONF="%s"\nread_cable_wakes\nprintf "%%s|%%s" "${CFG_cable_wakes}" "${CABLE_WAKES_COMPLAINT}"\n' \
		"${cwdir}/cable.sh" "$1" >"${cwdir}/run.sh"
	busybox sh "${cwdir}/run.sh" 2>&1
}
cw_says() {
	printf '%s' "$1" >"${cwdir}/power.conf"
	cw_run "${cwdir}/power.conf"
}

assert_eq "no file at all means yes" "yes|" "$(cw_run "${cwdir}/no-such-file")"
assert_eq "an empty file means yes" "yes|" "$(cw_says "")"
assert_eq "the shipped example, every line commented, means yes" "yes|" \
	"$(cw_run "${TEMPLATE}")"
assert_eq "cable_wakes = no turns it off" "no|" "$(cw_says 'cable_wakes = no
')"
assert_eq "and so does every other spelling of no" "no|" "$(cw_says 'cable_wakes=off
')"
assert_eq "spacing and tabs do not matter" "no|" \
	"$(cw_says '   cable_wakes	 =	 0   
')"
printf 'cable_wakes = no\r\n' >"${cwdir}/power.conf"
assert_eq "a CRLF line still applies, because the file is edited elsewhere" "no|" \
	"$(cw_run "${cwdir}/power.conf")"
assert_eq "a commented line is not a setting" "yes|" "$(cw_says '#cable_wakes = no
')"
assert_eq "and neither is one that mentions the key in prose" "yes|" \
	"$(cw_says '# set cable_wakes to no if you like
')"
assert_eq "a value it cannot read keeps yes and says so" \
	'yes|power.conf: cable_wakes wants yes or no, got "sometimes" - keeping yes' \
	"$(cw_says 'cable_wakes = sometimes
')"
assert_eq "the last line wins, like every other key in this file" "no|" \
	"$(cw_says 'cable_wakes = yes
cable_wakes = no
')"
# The other settings in the file are not this parser's business and must not
# confuse it.
assert_eq "a whole realistic file is read correctly" "no|" "$(cw_says '# power settings
idle_minutes = 25
suspend_on_power = no
cable_wakes = no
poll_seconds = 5
')"
rm -rf "${cwdir}"

heading "round 14h: pm knows cable_wakes without owning it"

pm_src_14h="$(cat "${PM}")"
assert_contains "pm lists it as another reader's key" "${pm_src_14h}" \
	'CFG_FOREIGN_KEYS="cable_wakes"'
assert_contains "and says whose it is" "${pm_src_14h}" \
	"KEYS THAT BELONG TO ANOTHER READER"
# It must NOT be in the dump: that dump is compared line for line against the
# daemon's own further down this file, and the daemon does not know the key.
if grep -qE "printf 'cable_wakes=" <<<"${pm_src_14h}"; then
	fail "pm dumps cable_wakes: the dump is compared against the daemon's, which has no such key"
else
	pass "pm does not dump cable_wakes"
fi

start_body="$(awk '/^start\(\) \{/{f=1} f{print} /^\}/{if(f)exit}' <<<"${s45}")"
if [ -z "${start_body}" ]; then
	fail "could not find start() in S45libra2-power"
elif grep -qE '^[[:space:]]*return 1$' <<<"${start_body}"; then
	fail "start() can return non-zero and stop the boot sequence"
else
	pass "start() always returns success, whatever happens to the daemon"
fi

# Round 14f split the daemon start out of start(): the capability scan can wait
# up to ten seconds for the input nodes to appear, and nothing here may hold a
# boot up, so start() backgrounds launch() and returns. The house rule has to
# hold for both halves, and the finder needs a pidfile of its own or a stop in
# that window kills nothing and the scan starts a daemon behind it.
assert_contains "the scan and the start are backgrounded off the boot path" \
	"${s45}" "launch &"
assert_contains "the scan has a pidfile of its own" "${s45}" \
	"FINDER_PIDFILE="
assert_contains "and stop kills it before it can start a daemon" "${s45}" \
	"stopped the input scan before it started a daemon"
launch_body="$(awk '/^launch\(\) \{/{f=1} f{print} /^\}/{if(f)exit}' <<<"${s45}")"
if [ -z "${launch_body}" ]; then
	fail "could not find launch() in S45libra2-power"
elif grep -qE '^[[:space:]]*return 1$' <<<"${launch_body}"; then
	fail "launch() can return non-zero, and start() backgrounds it"
else
	pass "launch() always returns success too"
fi

# The stock rootfs has no /run, and these scripts get run by hand on it during
# pre-flash testing. DEVIATIONS.md item 28.
assert_contains "S45 picks the run directory at run time" "${s45}" "if [ -d /run ]; then"
assert_contains "with /var/run as the fallback" "${s45}" "RUN_DIR=/var/run"
assert_contains "pm does the same" "$(cat "${PM}")" "RUN_DIR=/var/run"

# A hook file left behind by a session that ended badly would keep the device
# awake for ever with nothing on screen to say why.
assert_contains "S45 clears a stale hook file at boot" "${s45}" \
	"cleared a leftover"

heading "pm draws the splash, and nothing through fbink"

# Round 7c: pm's two lines of fbink text are gone. What goes on the panel
# before a suspend is the full-screen splash, drawn by libra2-splash, and
# nothing at all goes on it afterwards. tests/36-splash.sh has the ordering
# and the reasoning; what is asserted here is that the old calls have not
# crept back, because on this driver an fbink call made while the launcher
# holds /dev/fb0 latches the panel away from deferred-io for good.
pm_src="$(cat "${PM}")"
# shellcheck disable=SC2001  # a regex sed handles and bash expansion does not
pm_code="$(sed 's/#.*//' <<<"${pm_src}")"
assert_contains "pm draws the splash" "${pm_code}" "libra2-splash"
assert_not_contains "and calls fbink nowhere" "${pm_code}" "fbink "

heading "pm cites KOReader, including where it now disagrees with it"

for cite in "state-extended" "gSleep_Mode_Suspend" \
	"frontend/device/kobo/device.lua" \
	"traumatic memories" "HACK: wait a bit" \
	"bInSuspend"; do
	assert_contains "pm cites ${cite}" "${pm_src}" "${cite}"
done
# KOReader's wakeup_count dance is commented out in KOReader's own source,
# because it is broken on kernels of this vintage. Transcribing it would be
# transcribing a bug.
assert_contains "and says why wakeup_count is not transcribed" "${pm_src}" \
	"wakeup_count"
assert_not_contains "so nothing writes to wakeup_count" "${pm_code}" \
	"/sys/power/wakeup_count"

# The divergence, which is the thing a reader most needs told.
assert_contains "pm says the NTX flag is off by default" "${pm_src}" \
	"THE NTX FLAG IS OFF BY DEFAULT"
assert_contains "and that this diverges from KOReader and Nickel" "${pm_src}" \
	"straight divergence from KOReader"
assert_contains "and what was measured" "${pm_src}" "REFUSE the following mem write"
assert_contains "and points at the deviation record" "${pm_src}" \
	"DEVIATIONS.md item 50"

# The alarm epoch trap, which is the other thing that silently produces
# nothing at all if you get it wrong.
assert_contains "pm says rtc1 runs its own epoch" "${pm_src}" "RUNS ITS OWN EPOCH"
# The trap survived round 14i intact: what changed is which sleeps an alarm can
# end, not which clock an alarm is computed against.
assert_contains "and that the trap outlived the round that moved the depth" \
	"${pm_src}" "it survived the measurement above intact"
assert_contains "and that the two RTCs do not keep the same time" "${pm_src}" \
	"they do not keep the same time"
if grep -qE 'date \+%s.*WAKE_IN|WAKE_IN.*date \+%s' <<<"${pm_code}"; then
	fail "pm computes an alarm from the wall clock, which rtc1 does not use"
else
	pass "no alarm is computed from the wall clock"
fi
assert_contains "the alarm comes from since_epoch" "${pm_src}" \
	'base=$(read_first_line "${POWER_RTC_WAKE_SINCE_EPOCH}")'

# The 0-first write is required by the kernel, not superstition.
assert_contains "the wakealarm is cleared before it is armed" "${pm_src}" \
	"clear any alarm still armed"
assert_contains "and pm says why" "${pm_src}" "EBUSY"

heading "round 14i: the alarm no longer picks the depth"

# THE MEASUREMENT THAT MOVED IT. Both RTCs were measured ending a mem suspend
# on this kernel on 2026-09-03, twice each, which is the opposite of what round
# 2b measured on the stock 4.1.15 kernel and what this file was written from.
# So --wake-in arms an alarm and leaves the depth alone, and --standby is what
# is left of the old behaviour.
assert_contains "--standby is the only thing that selects standby" "${pm_src}" \
	'if [ "${STANDBY}" -eq 1 ]; then'
assert_contains "and it is the flag, not the alarm, that does it" "${pm_src}" \
	'--standby) STANDBY=1 ;;'
assert_contains "everything else is deep" "${pm_src}" 'SLEEP_STATE="${POWER_SLEEP_STATE}"'
assert_contains "pm says which depth it is using" "${pm_src}" "suspend plan, state"
assert_contains "pm carries the measurement that moved it" "${pm_src}" \
	"BOTH RTCs end a deep sleep here"
assert_contains "with the kernel and build it was taken on" "${pm_src}" \
	"build 311, kernel 7.1.10"
assert_contains "and both interrupt numbers" "${pm_src}" "pm_wakeup_irq 254"
assert_contains "and it says what it used to claim and where that came from" \
	"${pm_src}" "was measured on the STOCK"
assert_contains "pm says what actually ends a sleep with no alarm on it" \
	"${pm_src}" "the power button, the sleep cover and the USB cable end this sleep"
assert_contains "and what it says when an alarm is armed" "${pm_src}" \
	"an alarm is armed for"
assert_contains "and why --standby is still here at all" "${pm_src}" \
	"the round 2b figure is reproduced"
if grep -qF "no alarm can wake this device" <<<"${pm_src}"; then
	fail "pm still says no alarm can wake this device, which this kernel disproves twice"
else
	pass "and the sentence that argued for standby is gone with the belief behind it"
fi

# The teardown is no longer a preference, and the script has to say so.
assert_contains "pm calls the radio teardown measured, not policy" "${pm_src}" \
	"not a preference"
assert_contains "and names the failure it saw" "${pm_src}" \
	"_rtw_pwr_wakeup wait bInSuspend timeout"

heading "round 14h: pm says where the wake reason comes from"

assert_contains "pm says the old label was a guess" "${pm_src}" \
	"WHAT WOKE IT is read out of the kernel now instead of guessed"
assert_contains "and what the bench measured against it" "${pm_src}" \
	"wakes in a row were logged that way and not one of them was a button"
assert_contains "it names the file the kernel answers from" "${pm_src}" \
	"/sys/power/pm_wakeup_irq"
assert_contains "and the number that file read on the unplug" "${pm_src}" \
	"it read 148"
assert_contains "and that the PMIC's line is not an answer by itself" "${pm_src}" \
	"NOT AN ANSWER BY ITSELF"
assert_contains "and that no number means no answer" "${pm_src}" \
	"NO NUMBER MEANS NO ANSWER"
assert_contains "and why the two probability labels are gone" "${pm_src}" \
	"went with the guess"

# The two paths are pm's own defaults, honoured out of layout.conf if it ever
# grows them. That is also what makes the fixture runs above possible: a pm
# that hardcoded them would read the build host's own /proc/interrupts.
assert_contains "the wakeup-irq path is a default, not a constant" "${pm_src}" \
	'WAKEUP_IRQ_FILE="${POWER_WAKEUP_IRQ:-/sys/power/pm_wakeup_irq}"'
assert_contains "and so is the interrupts path" "${pm_src}" \
	'INTERRUPTS_FILE="${POWER_INTERRUPTS:-/proc/interrupts}"'
assert_contains "and pm says why neither is in layout.conf" "${pm_src}" \
	"NOT in layout.conf"

# The names it matches on, each of them one driver's own request_irq string.
for n in "bd71828_irq" "gpio_keys" "Cover" "bd71828-pwr-dcin-in" \
	"bd71828-pwr-dcin-out" "rtc alarm" "bd70528-rtc"; do
	assert_contains "pm knows the interrupt named ${n}" "${pm_src}" "\"${n}\""
done
assert_contains "and says these are request_irq strings, not device names" \
	"${pm_src}" "the names the DRIVERS pass to request_irq"

# The plan is unchanged by this round, and that is worth an assertion of its
# own: reading two files is not a step, because a step is something a run
# performs and the plan is the list of those.
assert_contains "reading the counters is not a step in the plan" "${pm_src}" \
	"No step line, because reading a file changes nothing"

heading "the plan and the run are the same code"

# Every step is printed by the helper that performs it, so a step cannot be
# added to one and not the other. If someone ever writes to sysfs without
# going through sysfs_write, this catches it.
stray="$(grep -nE '^[^#]*>"\$\{POWER_(STATE|STATE_EXTENDED|RTC_WAKEALARM)' <<<"${pm_src}" || true)"
if [ -z "${stray}" ]; then
	pass "nothing writes to /sys/power or the wakealarm outside sysfs_write"
else
	fail "a direct write bypasses sysfs_write, so the plan would not show it:"
	printf '          %s\n' "${stray}"
fi
assert_contains "sysfs_write is what does the writing" "${pm_src}" \
	"if printf '%s\\n' \"\$1\" >\"\$2\" 2>/dev/null; then"
assert_contains "and it announces itself first" "${pm_src}" 'step "write'

heading "power.conf is parsed, never sourced"

# It sits on a FAT partition anyone can write from any computer. Sourcing it
# would hand the shell to whoever last plugged the device in.
assert_contains "pm says so" "${pm_src}" "Parsed rather than sourced"
if grep -qE '^[[:space:]]*\.[[:space:]]+"\$\{POWER_CONF\}"' <<<"${pm_src}"; then
	fail "pm sources power.conf"
else
	pass "pm never sources power.conf"
fi

heading "S00 stages the example on the FAT partition"

s00="$(cat "${S00}")"
assert_contains "S00 knows the shipped example" "${s00}" \
	"POWER_TEMPLATE=/usr/share/libra2-linux/power.conf.example"
assert_contains "S00 writes it next to the log directory" "${s00}" \
	'dest="${DROPIN_DIR}/power.conf.example"'
assert_contains "S00 calls it from start()" "${s00}" "	install_power_template"
assert_contains "it only writes when the example has changed" "${s00}" \
	'cmp -s "${POWER_TEMPLATE}" "${dest}"'
if grep -qE 'DROPIN_DIR\}/power\.conf"' <<<"${s00}"; then
	fail "S00 writes power.conf itself, which would overwrite the user's settings"
else
	pass "S00 never writes power.conf itself, only the example"
fi

heading "the example says what it is for"

assert_file "the example ships in the overlay" "${TEMPLATE}"
template="$(cat "${TEMPLATE}")"
assert_contains "it names the file to create" "${template}" \
	"cp power.conf.example power.conf"
assert_contains "it says it is editable from any computer" "${template}" \
	"plug the device in over USB"
assert_contains "it says how to reload without a reboot" "${template}" \
	"/etc/init.d/S45libra2-power restart"
assert_contains "it points at pm status to check" "${template}" "pm status"
assert_contains "it explains the resume settle window" "${template}" \
	"resume_settle_ms"
assert_contains "and why that is not a comfort setting" "${template}" \
	"straight back down"
assert_contains "it calls wifi keep a measured failure, not an untried option" \
	"${template}" "MEASURED failure"
assert_contains "and names the wedge it produces" "${template}" \
	"_rtw_pwr_wakeup wait bInSuspend timeout"
assert_contains "it explains the NTX flag is off and why" "${template}" \
	"use_state_extended"
assert_contains "and that trying it on is safe" "${template}" \
	"retried without the flag"
assert_contains "the example opens with what ends a sleep" "${template}" \
	"what ends a sleep"
assert_contains "and lists all four, alarm included" "${template}" \
	"at an alarm the device set for itself"
# The row's own paragraph is the one a reader goes looking for when they wonder
# what their device did overnight, so it has to carry the answer.
assert_contains "the power-off row says the switch off happens while you are away" \
	"${template}" "THE POWER OFF HAPPENS WHILE YOU ARE AWAY"
assert_contains "and that a cable stops it" "${template}" \
	"It never fires while the device is plugged in"
assert_contains "and what the two rows mean together" "${template}" \
	"sleep after 15, power off after 30"
if grep -qF "POWER BUTTON AND NOTHING ELSE" <<<"${template}"; then
	fail "the example still tells a reader nothing but the button ends a sleep"
else
	pass "and the sentence measured on the stock kernel is gone from the example"
fi
assert_contains "it documents the log line shape" "${template}" \
	"timestamp, percent, status, current_now, voltage_now"

# Every setting has to appear in the example, or a knob exists that nobody
# reading the file could find.
for k in idle_minutes power_off_minutes suspend_on_power ssh_inhibits ssh_port \
	low_battery_warn_percent low_battery_off_percent \
	low_battery_off_max_voltage_uv battery_log_minutes \
	long_press_ms debounce_ms resume_settle_ms poll_seconds \
	wifi_on_suspend; do
	assert_contains "the example documents ${k}" "${template}" "#${k} ="
done

# And every line in it is commented out, so a copied file behaves like no file.
if grep -qE '^[^#[:space:]]' "${TEMPLATE}"; then
	fail "the example has a line that is not commented out"
else
	pass "every setting in the example is commented out"
fi

# ---------------------------------------------------------------------------
# The parts that are run rather than grepped
# ---------------------------------------------------------------------------

heading "pm and battery, run for real against a sysfs tree built here"

installed_conf=/etc/libra2-linux/layout.conf
if ! mkdir -p /etc/libra2-linux 2>/dev/null || [ -e "${installed_conf}" ]; then
	skip "cannot install a temporary /etc/libra2-linux/layout.conf here"
	finish
	exit
fi

fake="$(mktemp -d)"
mkdir -p "${fake}/mnt/libra2-linux/log" \
	"${fake}/power_supply/battery" "${fake}/power_supply/ac" \
	"${fake}/power_supply/usb" "${fake}/power" "${fake}/rtc1" \
	"${fake}/net" "${fake}/bin" "${fake}/proc"

# Round 14h: the two files the wake attribution reads.
#
# A LOCAL COPY OF /proc/interrupts, NOT the build host's own. The host has a
# real one and it is nothing like this device's, so a test that read it would
# be reading a different machine and would answer differently on every runner.
# The shape is the dev unit's, build 300, 2026-09-03: the PMIC's single line at
# 148, its children behind it with the chip name "bd71828_irq" in their own
# lines, the sleep cover on its own gpio4 line under its DTS label, and the
# SNVS RTC under rtc-snvs.c's own "rtc alarm".
cat >"${fake}/proc/interrupts" <<'IRQFIXTURE'
           CPU0
 16:      55044       GPC  29 Level     i.MX Timer Tick
 30:          9       GPC  55 Level     2020000.serial
147:          4  gpio-mxc  23 Edge      Cover
148:          2  gpio-mxc  19 Level     bd71828_irq
150:          0       GPC  20 Level     rtc alarm
177:          1  bd71828_irq  16 Edge      gpio_keys
181:          2  bd71828_irq  20 Edge      bd71828-pwr-dcin-in
182:          2  bd71828_irq  21 Edge      bd71828-pwr-dcin-out
185:          0  bd71828_irq  30 Edge      bd70528-rtc
IRQFIXTURE

# ROUND 14K: the clock every line pm writes into the log is stamped with.
#
# A LOCAL COPY OF /proc/timer_list, and only the three lines that matter. The
# real one is every timer on every CPU and its "now at" reading changes between
# two reads, so a test that used the host's own would be asserting a number it
# could not know. Fixed here, so the stamp in the log is an exact string.
#
# 281091000000 nanoseconds is 281.091 seconds, which is the reading in the
# launcher.log line the round's brief opens with.
cat >"${fake}/proc/timer_list" <<'TIMERFIXTURE'
Timer List Version: v0.9
HRTIMER_MAX_CLOCK_BASES: 8
now at 281091000000 nsecs
TIMERFIXTURE
MONO_STAMP="[   281.091]"
printf '4242.42 8000.00\n' >"${fake}/proc/uptime"

# Empty, which is what the kernel's own pm_wakeup_irq amounts to when it has no
# answer: it reads as -ENODATA rather than as 0. So the default state of this
# tree is "the kernel would not say", and every run below that does not write a
# number into it must report wake=unknown.
: >"${fake}/power/pm_wakeup_irq"

# rtc1 counts from boot, not from 1970. 6144 is the value the field test read
# off a device that had been up about that many seconds, and it is deliberately
# nothing like a wall-clock epoch: an alarm computed from date +%s would come
# out around 1.7 billion, and this test would say so.
RTC1_SINCE_EPOCH=6144
echo "${RTC1_SINCE_EPOCH}" >"${fake}/rtc1/since_epoch"
echo 87 >"${fake}/power_supply/battery/capacity"
echo Discharging >"${fake}/power_supply/battery/status"
echo -215000 >"${fake}/power_supply/battery/current_now"
echo 4121000 >"${fake}/power_supply/battery/voltage_now"
echo 0 >"${fake}/power_supply/ac/online"
echo 1 >"${fake}/power_supply/usb/online"
echo "freeze standby mem" >"${fake}/power/state"
echo 0 >"${fake}/power/state-extended"
: >"${fake}/rtc1/wakealarm"

sed -e "s#^LOG_MOUNTPOINT=.*#LOG_MOUNTPOINT=${fake}/mnt#" \
	-e "s#^POWER_SUPPLY_DIR=.*#POWER_SUPPLY_DIR=${fake}/power_supply#" \
	-e "s#^POWER_STATE=.*#POWER_STATE=${fake}/power/state#" \
	-e "s#^POWER_STATE_EXTENDED=.*#POWER_STATE_EXTENDED=${fake}/power/state-extended#" \
	-e "s#^POWER_RTC_WAKE_ALARM=.*#POWER_RTC_WAKE_ALARM=${fake}/rtc1/wakealarm#" \
	-e "s#^POWER_RTC_WAKE_SINCE_EPOCH=.*#POWER_RTC_WAKE_SINCE_EPOCH=${fake}/rtc1/since_epoch#" \
	-e "s#^POWER_NET_DIR=.*#POWER_NET_DIR=${fake}/net#" \
	-e "s#^POWER_FRONTLIGHT_DIR=.*#POWER_FRONTLIGHT_DIR=${fake}/backlight#" \
	"${REPO}/layout.conf" >"${installed_conf}"

# Round 14h. These two are NOT in layout.conf: pm carries the defaults itself
# and its header says why, so they are appended here rather than substituted.
# The appending is also the assertion that pm honours them, because pm reads
# them with ${POWER_...:-default} and a version that hardcoded the real paths
# would silently read this machine's own /proc/interrupts instead.
cat >>"${installed_conf}" <<EOF
POWER_WAKEUP_IRQ=${fake}/power/pm_wakeup_irq
POWER_INTERRUPTS=${fake}/proc/interrupts
EOF

# The two clock files are appended the same way and for the same reason (round
# 14k), and they are rewritten rather than substituted so that a section below
# can take the monotonic one away and prove the fallback is loud. Later
# assignments win when a shell sources a file, so the pair always ends up at
# the end of it.
clock_files() {
	grep -v -e '^POWER_MONOTONIC_CLOCK=' -e '^POWER_BOOT_CLOCK=' \
		"${installed_conf}" >"${installed_conf}.new"
	printf 'POWER_MONOTONIC_CLOCK=%s\nPOWER_BOOT_CLOCK=%s\n' "$1" "$2" \
		>>"${installed_conf}.new"
	mv "${installed_conf}.new" "${installed_conf}"
}
clock_files "${fake}/proc/timer_list" "${fake}/proc/uptime"

# ${fake}/backlight is deliberately NOT created yet. The plans below are the
# plan for a device with no frontlight, which is the stable thing to pin; the
# section at the end of this file makes the directory and exercises the parking
# for real.

cleanup() {
	rm -f "${installed_conf}" "${installed_conf}.new"
	rm -rf "${fake}" "${work:-/nonexistent-work}"
	rm -f /run/libra2-nosuspend "/run/${POWER_PM_LOCK_NAME}"
}
trap cleanup EXIT

# --- battery ---------------------------------------------------------------

out="$(busybox sh "${BATTERY}" 2>&1)"
assert_eq "battery prints one line" "1" "$(printf '%s\n' "${out}" | wc -l | tr -d ' ')"
assert_eq "and it is the reading, without a label of its own" \
	"87% Discharging, 4121 mV, -215 mA (ac 0, usb 1)" "${out}"

raw="$(busybox sh "${BATTERY}" -r 2>&1)"
for k in "capacity=87" "status=Discharging" "current_now=-215000" \
	"voltage_now=4121000" "ac_online=0" "usb_online=1"; do
	assert_contains "battery -r reports ${k}" "${raw}" "${k}"
done
if grep -qE '^(capacity|status|current_now|voltage_now)=' <<<"${raw}"; then
	pass "battery -r is raw sysfs values, unconverted"
else
	fail "battery -r does not look like raw values"
fi

# A driver that does not follow the power_supply ABI is said out loud rather
# than divided into nonsense.
echo 4121 >"${fake}/power_supply/battery/voltage_now"
out="$(busybox sh "${BATTERY}" 2>&1)"
assert_contains "a voltage too small to be microvolts is called out" "${out}" \
	"too small to be micro-V"
echo 4121000 >"${fake}/power_supply/battery/voltage_now"

mv "${fake}/power_supply/battery" "${fake}/power_supply/hidden"
out="$(busybox sh "${BATTERY}" 2>&1)"
status=$?
assert_ne "battery exits non-zero when there is no battery node" "0" "${status}"
assert_contains "and says which directory it wanted" "${out}" "power_supply/battery"
mv "${fake}/power_supply/hidden" "${fake}/power_supply/battery"

# --- the dry run, asserted verbatim ---------------------------------------

heading "pm suspend --dry-run: the deep sleep, with nothing up"

plan="$(busybox sh "${PM}" suspend --dry-run 2>&1)"
status=$?
assert_eq "a dry run exits 0" "0" "${status}"
# The paths are the temporary tree's, so they are folded back to the names
# layout.conf gives them. Nothing else is folded: the alarm value in the
# standby plan below is asserted as the exact number, because computing it
# correctly is the whole point.
normalise() {
	sed -e "s#${fake}/power/state-extended#STATE_EXTENDED#g" \
		-e "s#${fake}/power/state#STATE#g" \
		-e "s#${fake}/rtc1/wakealarm#RTC1_WAKEALARM#g"
}
# Round 14 added six steps to this plan and every one of them is here rather
# than summarised: the sleep card either side, the frontlight either side, and
# the repaint. Nothing on the build host is a launcher, a frontlight or a
# splash, so this is the plan for a device with none of those, which is exactly
# what makes it a stable thing to pin.
#
# ROUND 14K MOVED THE LAST THREE. The card and the repaint used to be the end
# of the plan, after the gadget rebind; they are now the first thing that
# happens on the way up and the links follow them.
#
# ROUND 14O MOVED TWO MORE, AND THE PLAN'S OWN HEADER WITH ONE OF THEM. The
# face is asked for before the radio, the USB link and the battery are read,
# so the two lines those readings feed now sit UNDER the first two steps
# rather than over them; and the frontlight comes back after the signal
# instead of before it, so "level to put back" is below the repaint. The
# banner stays at the top, because a person reading a plan has to be told it
# is a plan before the first step of it goes past.
expected_plan="pm: dry run. Nothing below is executed.
  1. no libra2-launcher2 is running, so the splash is the sleeping face
  2. skip the splash: libra2-splash is not installed
pm: deep suspend plan, state mem (wifi is down, usb0 is down, battery 87%):
pm: the power button, the sleep cover and the USB cable end this sleep, and no alarm is armed.
  3. no ${fake}/backlight on this kernel, so there is no frontlight to park
  4. no /usr/sbin/libra2-share-wifi on this device, so there is no Wi-Fi book share to stop
  5. no /usr/sbin/libra2-calibre on this device, so there is no calibre connection to stop
  6. no wifi to tear down (state down)
  7. run: sync
  8. write 'mem' to STATE   (execution stops here until wakeup)
  9. remove /run/libra2-sleep-card and /run/libra2-sleep-card-drawn
  10. nothing was drawn for this sleep, but there was a sleep, so the launcher is still owed the resume
  11. no libra2-launcher2 to repaint; whatever is on the glass stays there until one starts
  12. no /run/libra2-frontlight-before-sleep, so there is no level to put back
  13. run: /etc/init.d/S05libra2-usbgadget rebind
pm: dry run finished. 13 steps, none of them executed."
assert_eq "the deep plan is a bare mem write, with the card and the light around it" \
	"${expected_plan}" "$(printf '%s\n' "${plan}" | normalise)"

# The order is the argument, so it is asserted as an order rather than as a set.
# The card goes on the glass before the light goes out, because the card is
# meant to be readable while it is drawn; on the way up the request file is
# gone before the signal, because the launcher draws the card again when it
# finds one; the light comes back WITH the frame rather than in front of it
# (round 14o); and the repaint comes before every link, because it is the frame
# and nothing about the frame waits on a radio (round 14k).
card_line="$(printf '%s\n' "${plan}" | grep -n "sleeping face" | cut -d: -f1)"
park_line="$(printf '%s\n' "${plan}" | grep -n "frontlight to park" | cut -d: -f1)"
state_line="$(printf '%s\n' "${plan}" | grep -n "execution stops here" | cut -d: -f1)"
back_line="$(printf '%s\n' "${plan}" | grep -n "level to put back" | cut -d: -f1)"
clear_line="$(printf '%s\n' "${plan}" | grep -n "remove /run/libra2-sleep-card" | cut -d: -f1)"
paint_line="$(printf '%s\n' "${plan}" | grep -n "to repaint" | cut -d: -f1)"
rebind_line="$(printf '%s\n' "${plan}" | grep -n "usbgadget rebind" | cut -d: -f1)"
plan_line="$(printf '%s\n' "${plan}" | grep -n "suspend plan, state" | cut -d: -f1)"
if [ "${card_line}" -lt "${park_line}" ] &&
	[ "${park_line}" -lt "${state_line}" ] &&
	[ "${state_line}" -lt "${clear_line}" ] &&
	[ "${clear_line}" -lt "${paint_line}" ] &&
	[ "${paint_line}" -lt "${back_line}" ]; then
	pass "the order is card, light out, sleep, card cleared, repaint, light back"
else
	fail "the cycle is out of order: card ${card_line}, park ${park_line}, state ${state_line}, clear ${clear_line}, repaint ${paint_line}, back ${back_line}"
fi

# ROUND 14O, ON THE PLAN: the face is asked for before anything is read for the
# log. The plan header carries the radio, the USB link and the battery, so the
# line it is printed on is where those three readings happen, and it is under
# the request rather than over it.
if [ "${card_line}" -lt "${plan_line}" ]; then
	pass "and the launcher is asked for the face before the world is read for the log"
else
	fail "the readings still stand in front of the face: card ${card_line}, plan ${plan_line}"
fi

# ROUND 14K, and this is the assertion the round exists for: the frame goes out
# before the cable is put back, not five seconds after it.
if [ "${paint_line}" -lt "${rebind_line}" ]; then
	pass "and the repaint goes out before the gadget rebind, not after it"
else
	fail "the gadget rebind (line ${rebind_line}) still stands between the wake and the repaint (line ${paint_line})"
fi

# The whole point of the field test. Nothing may set the NTX flag by default.
assert_not_contains "the default path does not touch state-extended" \
	"${plan}" "STATE_EXTENDED"
assert_not_contains "and arms no alarm, because none was asked for" \
	"${plan}" "RTC1_WAKEALARM"

heading "pm suspend --wake-in 35 --dry-run: still mem, and the rtc1 epoch"

# ROUND 14i IS THIS PLAN. It used to write standby, on the round 2b finding
# that no alarm could end a mem suspend. Both RTCs were measured ending one on
# this kernel on 2026-09-03, so the alarm is armed and the state written is
# still mem: a scheduled wake costs nothing in depth any more.
mkdir -p "${fake}/net/wlan0" "${fake}/net/usb0"
printf '#!/bin/sh\nexit 0\n' >"${fake}/bin/libra2-splash"
chmod 0755 "${fake}/bin/libra2-splash"

plan="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend --wake-in 35 --dry-run 2>&1)"
expected_plan="pm: dry run. Nothing below is executed.
  1. no libra2-launcher2 is running, so the splash is the sleeping face
  2. run: libra2-splash
pm: deep suspend plan, state mem (wifi is up, usb0 is up, battery 87%):
pm: an alarm is armed for 35s from now, and the power button, the cover and the cable end this sleep as well.
  3. no ${fake}/backlight on this kernel, so there is no frontlight to park
  4. no /usr/sbin/libra2-share-wifi on this device, so there is no Wi-Fi book share to stop
  5. no /usr/sbin/libra2-calibre on this device, so there is no calibre connection to stop
  6. run: /etc/init.d/S40libra2-wifi stop
  7. write '0' to RTC1_WAKEALARM   (clear any alarm still armed)
  8. write '6179' to RTC1_WAKEALARM   (rtc1 since_epoch + 35s, NOT wall clock)
  9. run: sync
  10. write 'mem' to STATE   (execution stops here until wakeup)
  11. remove /run/libra2-sleep-card and /run/libra2-sleep-card-drawn
  12. the splash is on the glass and the launcher does not know it is there, so this signal is what takes it off
  13. no libra2-launcher2 to repaint; whatever is on the glass stays there until one starts
  14. no /run/libra2-frontlight-before-sleep, so there is no level to put back
  15. write '0' to RTC1_WAKEALARM   (disarm whatever is left)
  16. run: /etc/init.d/S40libra2-wifi start
  17. run: /etc/init.d/S30libra2-usbnet start
  18. run: /etc/init.d/S05libra2-usbgadget rebind
pm: dry run finished. 18 steps, none of them executed."
assert_eq "the scheduled-wake plan, radio teardown and alarm included" \
	"${expected_plan}" "$(printf '%s\n' "${plan}" | normalise)"

heading "pm suspend --wake-in 35 --standby --dry-run: the old behaviour, on request"

# --standby is what is left of the round 2b figure, and it is kept so that
# figure can be reproduced on purpose rather than arrived at by accident. The
# alarm half is identical; only the state written and the gadget rebind differ,
# because standby does not drop the device off the USB bus.
plan="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend --wake-in 35 --standby --dry-run 2>&1)"
expected_plan="pm: dry run. Nothing below is executed.
  1. no libra2-launcher2 is running, so the splash is the sleeping face
  2. run: libra2-splash
pm: standby suspend plan, state standby (wifi is up, usb0 is up, battery 87%):
pm: an alarm is armed for 35s from now, and the power button, the cover and the cable end this sleep as well.
pm: standby is the shallower sleep and nothing on this image asks for it; --standby is how the round 2b figure is reproduced.
  3. no ${fake}/backlight on this kernel, so there is no frontlight to park
  4. no /usr/sbin/libra2-share-wifi on this device, so there is no Wi-Fi book share to stop
  5. no /usr/sbin/libra2-calibre on this device, so there is no calibre connection to stop
  6. run: /etc/init.d/S40libra2-wifi stop
  7. write '0' to RTC1_WAKEALARM   (clear any alarm still armed)
  8. write '6179' to RTC1_WAKEALARM   (rtc1 since_epoch + 35s, NOT wall clock)
  9. run: sync
  10. write 'standby' to STATE   (execution stops here until wakeup)
  11. remove /run/libra2-sleep-card and /run/libra2-sleep-card-drawn
  12. the splash is on the glass and the launcher does not know it is there, so this signal is what takes it off
  13. no libra2-launcher2 to repaint; whatever is on the glass stays there until one starts
  14. no /run/libra2-frontlight-before-sleep, so there is no level to put back
  15. write '0' to RTC1_WAKEALARM   (disarm whatever is left)
  16. run: /etc/init.d/S40libra2-wifi start
  17. run: /etc/init.d/S30libra2-usbnet start
pm: dry run finished. 17 steps, none of them executed."
assert_eq "the standby plan, which is the same alarm at a different depth" \
	"${expected_plan}" "$(printf '%s\n' "${plan}" | normalise)"
assert_not_contains "and standby does not rebind the gadget, because it never lost the bus" \
	"${plan}" "usbgadget rebind"

# Said again on its own, because this is the single number the field test
# proved and the single thing most likely to be broken by a later edit:
# 6144 + 35 = 6179, computed from rtc1's own counter. From the wall clock it
# would be about 1.7 billion, and the device would sleep for fifty-six years.
# The same number at both depths, because the epoch is the RTC's and has
# nothing to do with which state is written.
assert_contains "the alarm is since_epoch + N, to the second" "${plan}" "'6179'"
assert_eq "which is exactly what the arithmetic says" \
	"$((RTC1_SINCE_EPOCH + 35))" "6179"
wall_alarm="$(($(date +%s) + 35))"
assert_not_contains "and is nothing like a wall-clock epoch" "${plan}" "${wall_alarm}"

# --standby on its own is a shallow sleep with no alarm at all, which is a
# thing somebody could ask for and which nothing here decides for them.
plan="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend --standby --dry-run 2>&1 | normalise)"
assert_contains "--standby alone still writes standby" "${plan}" "write 'standby' to STATE"
assert_not_contains "and arms nothing" "${plan}" "RTC1_WAKEALARM"

heading "pm suspend --dry-run with use_state_extended = yes"

# Off by default because setting it is what made this device refuse to suspend.
# On, it is KOReader's sequence, and it has to still be there to be tried.
printf 'use_state_extended = yes\n' >"${fake}/mnt/libra2-linux/power.conf"
plan="$(busybox sh "${PM}" suspend --dry-run 2>&1 | normalise)"
rm -f "${fake}/mnt/libra2-linux/power.conf"
assert_contains "it flags the kernel" "${plan}" \
	"write '1' to STATE_EXTENDED   (NTX: gSleep_Mode_Suspend on (use_state_extended))"
assert_contains "waits KOReader's two seconds" "${plan}" "wait 2s"
assert_contains "unflags it on the way out" "${plan}" \
	"write '0' to STATE_EXTENDED   (NTX: gSleep_Mode_Suspend off)"
assert_contains "and waits KOReader's tenth of a second" "${plan}" "wait 100000us"
assert_contains "the state written is still mem" "${plan}" "write 'mem' to STATE"

# And nothing was touched by any of that.
assert_eq "the dry runs did not write to state-extended" "0" \
	"$(cat "${fake}/power/state-extended")"
assert_eq "nor to state" "freeze standby mem" "$(cat "${fake}/power/state")"
assert_eq "nor armed the alarm" "" "$(cat "${fake}/rtc1/wakealarm")"
if [ -f "${fake}/mnt/libra2-linux/log/power.log" ]; then
	fail "a dry run wrote to the power log"
else
	pass "nor wrote anything to the power log"
fi

heading "pm suspend for real, both depths, against the same tree"

# The tree accepts the writes and hands control straight back, so this walks
# each whole sequence including the resume half. What it proves is that the
# right values reach the right files in the right order, which is the part a
# device cannot be asked about twenty times a day.
out="$(busybox sh "${PM}" suspend --wake-in 35 2>&1)"
status=$?
assert_eq "a real scheduled-wake run exits 0" "0" "${status}"
assert_eq "mem was written to state, not standby" "mem" "$(cat "${fake}/power/state")"
assert_eq "the alarm was disarmed on the way out" "0" \
	"$(cat "${fake}/rtc1/wakealarm")"
assert_eq "and state-extended was never touched" "0" \
	"$(cat "${fake}/power/state-extended")"
assert_contains "and it reported the wake" "${out}" "awake after"

echo "freeze standby mem" >"${fake}/power/state"
out="$(busybox sh "${PM}" suspend --wake-in 35 --standby 2>&1)"
status=$?
assert_eq "a real standby run exits 0" "0" "${status}"
assert_eq "standby was written to state when it was asked for" "standby" \
	"$(cat "${fake}/power/state")"
assert_eq "and its alarm was disarmed too" "0" "$(cat "${fake}/rtc1/wakealarm")"

echo "freeze standby mem" >"${fake}/power/state"
out="$(busybox sh "${PM}" suspend 2>&1)"
status=$?
assert_eq "a real deep run exits 0" "0" "${status}"
assert_eq "mem was written to state" "mem" "$(cat "${fake}/power/state")"
assert_eq "state-extended is still untouched" "0" \
	"$(cat "${fake}/power/state-extended")"
# ROUND 14H CHANGED THIS LINE, and it is the point of the round. It used to
# read wake=power-button, on a machine that had not suspended and has no power
# button, because pm assumed a deep sleep could only end at the button. It
# reports what the kernel says now, and here the kernel says nothing.
assert_contains "a wake nothing named is called unknown, not a button press" \
	"${out}" "wake=unknown irq=none"
assert_not_contains "and pm no longer claims a press it did not see" "${out}" \
	"wake=power-button"

log="$(cat "${fake}/mnt/libra2-linux/log/power.log" 2>/dev/null || true)"
assert_contains "the standby cycle is in the power log" "${log}" "depth=standby"
assert_contains "with the alarm it armed" "${log}" "wake_in=35"
assert_contains "the deep cycle too" "${log}" "depth=deep"
# Round 14i's whole point, in one log line: the depth and the alarm are no
# longer the same field.
assert_contains "and a deep cycle can carry an alarm now" "${log}" \
	"depth=deep state=mem wifi=up usb=up battery=87 wake_in=35"
assert_contains "and the resume, with how long it slept" "${log}" "resume depth="
assert_contains "and the interrupt number beside the wake word" "${log}" \
	"wake=unknown irq=none"
# The two "probably-" labels are gone with the guess that produced them. A
# scheduled wake is now called an alarm because the kernel named the RTC's
# interrupt, not because the arithmetic came out close to the number asked for.
assert_not_contains "no wake is reported as a probability any more" "${log}" \
	"probably-"

# power.log's grammar: field 2 of a battery reading is a number, and nothing
# else ever has one there. Round 14k put the stamp in field 2 of pm's own
# lines, which opens with a bracket and so cannot be read as a reading; that is
# the whole of what this rule asks.
bad=""
while IFS= read -r l; do
	[ -n "${l}" ] || continue
	f2="$(awk '{print $2}' <<<"${l}")"
	case "${f2}" in
	'' | *[!0-9-]*) ;;
	*) bad="${l}" ;;
	esac
done <<<"${log}"
if [ -z "${bad}" ]; then
	pass "no pm line can be mistaken for a battery reading"
else
	fail "this pm line has a number in field 2, like a battery reading: ${bad}"
fi

# And the rule this round had to keep: every field of a pm line is key=value
# with no space in the value, which is why the interrupt number is a field of
# its own rather than part of the wake word.
badfield=""
while IFS= read -r l; do
	case "${l}" in
	*"resume depth="*) ;;
	*) continue ;;
	esac
	# The date, then the stamp, then the word "resume". Everything after
	# those has to be key=value. The stamp is stripped by its closing
	# bracket rather than as a field, because it carries dmesg's own
	# padding and that padding is spaces.
	rest="${l#* }"
	rest="${rest#*] }"
	rest="${rest#* }"
	for f in ${rest}; do
		case "${f}" in
		*=*) ;;
		*) badfield="${l}" ;;
		esac
	done
done <<<"${log}"
if [ -z "${badfield}" ]; then
	pass "every field of a resume line is key=value, so nothing has a space in it"
else
	fail "a resume line has a field that is not key=value: ${badfield}"
fi

heading "round 14k: the log carries the clock the launcher stamps with"

# THE FAULT, from the bench on build 449, 2026-09-05. power.log is stamped with
# the wall clock to the second and launcher.log with CLOCK_MONOTONIC to the
# millisecond, so the one question the round was asked - how long from the
# button to the frame - could not be answered from the two files at all.
#
# ${fake}/proc/timer_list is the fixture pm has been reading since the tree was
# built above, and its "now at" line is what every stamp below comes from, so
# the number is exact rather than "something that looks like a clock".
badstamp=""
stamped=0
while IFS= read -r l; do
	[ -n "${l}" ] || continue
	case "${l}" in
	*" pm: "* | *" suspend depth="* | *" resume depth="*) ;;
	*) continue ;;
	esac
	stamped=$((stamped + 1))
	case "${l}" in
	????-??-??T??:??:??" ${MONO_STAMP} "*) ;;
	*) badstamp="${l}" ;;
	esac
done <<<"${log}"
if [ "${stamped}" -gt 0 ] && [ -z "${badstamp}" ]; then
	pass "all ${stamped} of pm's log lines carry the monotonic stamp, in front of what names the line"
else
	fail "a pm line is not stamped with ${MONO_STAMP}: ${badstamp:-none of them are}"
fi

# The shape, which is the crate's log::line() and dmesg's: a bracket, the
# seconds right aligned in six columns, a full stop, three digits of
# milliseconds, a bracket. Twelve characters, so two logs line up when they are
# read side by side.
assert_eq "the stamp is twelve characters wide, like every other log's" \
	"12" "${#MONO_STAMP}"
assert_eq "and it is the fixture's own reading, in seconds and milliseconds" \
	"[   281.091]" "${MONO_STAMP}"

# The resume line carries the instant the sleep ENDED as well as its own stamp,
# because it is written at the end of the way up and the number a wake is
# measured from is the moment the kernel handed control back.
assert_contains "the resume line carries the monotonic instant of the wake" \
	"${log}" "awake_at=281.091"

# The console is NOT stamped, and that is the other half of the decision: the
# plan is asserted verbatim above, a person watching a run has a clock on their
# own screen, and libra2-powerd's stdout is /dev/null anyway.
assert_not_contains "the printed plan carries no stamp" "${plan}" "[   281.091]"

out="$(busybox sh "${PM}" status 2>&1)"
assert_contains "pm status names the clock the log is stamped with" "${out}" \
	"clock:      [   281.091] monotonic, from ${fake}/proc/timer_list"
assert_contains "and says it is the launcher's" "${out}" \
	"the clock launcher.log is stamped with"

# THE FALLBACK IS LOUD. /proc/uptime is ktime_get_boottime: it counts the time
# the device spends asleep, so its readings and the launcher's drift apart by
# every second of every sleep since boot. It is used when there is nothing
# better, and it says so rather than handing over numbers nobody can subtract.
printf '4242.42 8000.00\n' >"${fake}/proc/uptime"
clock_files "${fake}/proc/no-such-timer-list" "${fake}/proc/uptime"
: >"${fake}/mnt/libra2-linux/log/power.log"
out="$(busybox sh "${PM}" status 2>&1)"
assert_contains "with no monotonic clock, status says which one it fell back to" \
	"${out}" "clock:      [  4242.420] from ${fake}/proc/uptime"
assert_contains "and that it counts time asleep" "${out}" \
	"which counts time asleep - NOT the launcher's clock"
echo "freeze standby mem" >"${fake}/power/state"
busybox sh "${PM}" suspend >/dev/null 2>&1
log="$(cat "${fake}/mnt/libra2-linux/log/power.log" 2>/dev/null || true)"
assert_contains "and a cycle says it in the log, once, before anything else" \
	"${log}" "is not readable here, so these stamps are"
assert_contains "naming the clock that cannot be subtracted from the launcher's" \
	"${log}" "cannot be subtracted from the launcher's"
assert_contains "and the lines are stamped from it" "${log}" "[  4242.420]"

# And with no clock at all, zeroes rather than a refusal: a log line is not
# worth taking a reader's book away for, and a run of [     0.000] says what
# happened as plainly as any error would. The crate's log.rs makes the same
# choice for the same reason.
clock_files "${fake}/proc/no-such-timer-list" "${fake}/proc/no-such-uptime"
: >"${fake}/mnt/libra2-linux/log/power.log"
echo "freeze standby mem" >"${fake}/power/state"
busybox sh "${PM}" suspend >/dev/null 2>&1
log="$(cat "${fake}/mnt/libra2-linux/log/power.log" 2>/dev/null || true)"
assert_contains "with no clock at all the stamp is zeroes" "${log}" "[     0.000]"
assert_contains "and the log says why, rather than looking like a fresh boot" \
	"${log}" "can be read, so every stamp below is"

# Everything below reads the fixture again.
clock_files "${fake}/proc/timer_list" "${fake}/proc/uptime"
: >"${fake}/mnt/libra2-linux/log/power.log"
echo "freeze standby mem" >"${fake}/power/state"

# The order, read off the script itself as well as off the plan: the signal is
# sent before the radio, the link and the gadget, and that is the round.
#
# ROUND 14O SPLIT THE WAY UP IN TWO. restore_panel is the frame and the light
# and it runs the instant the kernel hands control back; restore_links is the
# three things nobody is looking at. So the assertion is now that the frame's
# half is called first and that every link is in the second half.
panel_body="$(awk '/^restore_panel\(\) \{/,/^\}/' "${PM}")"
links_body="$(awk '/^restore_links\(\) \{/,/^\}/' "${PM}")"
suspend_body="$(awk '/^do_suspend\(\) \{/,/^\}/' "${PM}")"
paint_at="$(printf '%s\n' "${panel_body}" | grep -n "repaint_launcher" | head -n 1 | cut -d: -f1)"
wifi_at="$(printf '%s\n' "${links_body}" | grep -n 'WIFI_INIT}" start' | head -n 1 | cut -d: -f1)"
usbnet_at="$(printf '%s\n' "${links_body}" | grep -n 'USBNET_INIT}" start' | head -n 1 | cut -d: -f1)"
rebind_at="$(printf '%s\n' "${links_body}" | grep -n 'USBGADGET_INIT}" rebind' | head -n 1 | cut -d: -f1)"
if [ -n "${paint_at}" ] && [ -n "${wifi_at}" ] && [ -n "${usbnet_at}" ] &&
	[ -n "${rebind_at}" ]; then
	pass "the frame is restore_panel's and the radio, the link and the gadget are restore_links'"
else
	fail "the way up is not split as round 14o left it: repaint ${paint_at}, wifi ${wifi_at}, usbnet ${usbnet_at}, rebind ${rebind_at}"
fi
if printf '%s\n' "${links_body}" | grep -q "repaint_launcher"; then
	fail "restore_links can signal the launcher as well, so a cycle could send two"
else
	pass "and the links half cannot signal at all, so there is still one signal a cycle"
fi

panel_call="$(printf '%s\n' "${suspend_body}" | grep -n "restore_panel " | head -n 1 | cut -d: -f1)"
links_call="$(printf '%s\n' "${suspend_body}" | grep -n "restore_links " | head -n 1 | cut -d: -f1)"
attrib_call="$(printf '%s\n' "${suspend_body}" | grep -n "wake_reason=" | head -n 1 | cut -d: -f1)"
alarm_off="$(printf '%s\n' "${suspend_body}" | grep -n "disarm whatever is left" | head -n 1 | cut -d: -f1)"
battery_after="$(printf '%s\n' "${suspend_body}" | grep -n "cap_after=" | head -n 1 | cut -d: -f1)"
if [ -n "${panel_call}" ] && [ -n "${links_call}" ] && [ -n "${attrib_call}" ] &&
	[ -n "${alarm_off}" ] && [ -n "${battery_after}" ] &&
	[ "${panel_call}" -lt "${alarm_off}" ] &&
	[ "${panel_call}" -lt "${attrib_call}" ] &&
	[ "${panel_call}" -lt "${battery_after}" ] &&
	[ "${panel_call}" -lt "${links_call}" ]; then
	pass "and the frame goes out before the alarm disarm, the attribution, the battery and the links"
else
	fail "something still stands between the resume and the frame: panel ${panel_call}, alarm ${alarm_off}, attribution ${attrib_call}, battery ${battery_after}, links ${links_call}"
fi

# ROUND 14H'S OWN RULE, kept through that move: the after snapshot of
# /proc/interrupts is taken as close to the resume as it can be, so it is the
# one reading still in front of the frame. Everything else about the wake
# reads what it froze.
irqs_at="$(printf '%s\n' "${suspend_body}" | grep -n 'irqs_after=' | head -n 1 | cut -d: -f1)"
if [ -n "${irqs_at}" ] && [ "${irqs_at}" -lt "${panel_call}" ]; then
	pass "the interrupt snapshot is still taken before the frame, which is what the attribution needs"
else
	fail "the interrupt snapshot moved behind the frame: irqs ${irqs_at}, panel ${panel_call}"
fi

# And the card is cleared before the signal, because the launcher draws the
# card again when it finds the request file still there.
clear_at="$(printf '%s\n' "${panel_body}" | grep -n "clear_sleep_card" | head -n 1 | cut -d: -f1)"
if [ -n "${clear_at}" ] && [ "${clear_at}" -lt "${paint_at}" ]; then
	pass "and it clears the sleep card request before it signals"
else
	fail "the sleep card request is still there when the signal goes out: clear ${clear_at}, repaint ${paint_at}"
fi

# ROUND 14O: the light comes back WITH the frame rather than in front of it, so
# the page and the light arrive together the way they do on stock.
light_at="$(printf '%s\n' "${panel_body}" | grep -n "frontlight_up" | head -n 1 | cut -d: -f1)"
if [ -n "${light_at}" ] && [ "${paint_at}" -lt "${light_at}" ]; then
	pass "and the frontlight is put back immediately after the signal, not before it"
else
	fail "the frontlight still runs in front of the frame: repaint ${paint_at}, light ${light_at}"
fi

heading "round 14h: what woke it, read out of the kernel"

# THE FAULT. Every deep resume used to be logged wake=power-button, because
# deep sleep was believed to end at the button and nowhere else. On the bench,
# build 300, 2026-09-03, three consecutive wakes were logged that way and none
# of them was a press: the device woke when the USB cable was pulled out, woke
# again when it was pushed back in, and the power key's own interrupt counter
# never moved. /sys/power/pm_wakeup_irq read 148 for all of them, which is the
# PMIC's single line, and the child counters are what tell the three apart.
#
# What runs here is the whole cycle against the fake tree, with the two files
# pointed at fixtures. Nothing suspends; what is proved is that pm reads those
# two files and answers from them.
pm_wake_run() {
	printf '%s' "$1" >"${fake}/power/pm_wakeup_irq"
	echo "freeze standby mem" >"${fake}/power/state"
	PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1
}

out="$(pm_wake_run 147)"
assert_contains "the sleep cover is answered by the name on its own line" \
	"${out}" "wake=cover irq=147"

out="$(pm_wake_run 150)"
assert_contains "and the SNVS RTC is an alarm, under rtc-snvs.c's own name" \
	"${out}" "wake=alarm irq=150"

# The PMIC's line with no child counter moved. It is NOT a button press: the
# power key, the charger and the chip's RTC all arrive on 148, so the number
# alone says only "something on the PMIC".
out="$(pm_wake_run 148)"
assert_contains "the PMIC's line on its own is not an answer" "${out}" \
	"wake=unknown irq=148"
assert_not_contains "and is certainly not reported as the button" "${out}" \
	"wake=power-button"

# An interrupt this kernel does not have a line for.
out="$(pm_wake_run 999)"
assert_contains "a number with no line behind it is unknown" "${out}" \
	"wake=unknown irq=999"

# And the file the kernel refuses to answer from at all: pm_wakeup_irq reads as
# -ENODATA rather than as 0 when there is nothing to report.
rm -f "${fake}/power/pm_wakeup_irq"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_contains "no file, no number, no answer" "${out}" "wake=unknown irq=none"

# A run that did not sleep reports no interrupt at all, because whatever that
# file holds belongs to an older suspend. Asserted on the source rather than
# run, because the one thing this tree cannot stage is a write to the state
# file that fails: it is an ordinary file and the write always succeeds.
assert_contains "a refused suspend clears the interrupt number first" \
	"$(cat "${PM}")" '		wake_irq=""
		if [ "${cancelled}" -eq 1 ]; then
			wake_reason="power-button-before-sleep"
		else
			wake_reason="did-not-suspend"
		fi'

# 23 September 2026: a power press during the teardown calls the sleep off, as
# stock comes straight back on it. The counter is taken as the face goes up and
# compared with the one taken just before the write; asserted on the source
# for the same reason as above (this tree cannot move a counter mid-run).
assert_contains "the power key's counter is taken as the face goes up" \
	"$(cat "${PM}")" 'irqs_start="$(read_whole "${INTERRUPTS_FILE}")" || irqs_start=""'
assert_contains "a press during the teardown calls the sleep off" \
	"$(cat "${PM}")" 'wake_moved_any "${irqs_start}" "${irqs_before}" "${WAKE_NAME_POWER_KEY}"; then'

# Leave the tree as this section found it, with mem in the state file, which is
# what the sections below start from.
: >"${fake}/power/pm_wakeup_irq"
echo "freeze standby mem" >"${fake}/power/state"
PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend >/dev/null 2>&1

heading "round 14h: the attribution itself, against snapshots taken either side"

# The part a build host cannot stage. pm's attribution is fenced between two
# markers precisely so it can be lifted out and run against fixture
# /proc/interrupts snapshots, the way tests/56 lifts the conversion walks out
# of patch 0018. The fence is the contract: nothing inside it may read a file,
# a global it was not given, or anything defined outside the markers.
attrib="${fake}/attrib.sh"
sed -n '/# --- WAKE-ATTRIBUTION BEGIN ---/,/# --- WAKE-ATTRIBUTION END ---/p' \
	"${PM}" >"${attrib}"
if [ ! -s "${attrib}" ]; then
	fail "pm has no WAKE-ATTRIBUTION fence: the attribution cannot be tested"
else
	pass "the attribution block lifts out of pm between its markers"
fi

# It must be self-contained. Every function pm defines outside the fence would
# be missing here, and a call to one is a block that only works inside pm.
for outsider in read_first_line read_whole trim say step log_event sysfs_write; do
	if grep -qE "^[[:space:]]*${outsider}[[:space:]]" "${attrib}"; then
		fail "the fenced block calls ${outsider}, which is defined outside it"
	else
		pass "the fenced block does not call ${outsider}"
	fi
done
if grep -qE '(^|[^A-Za-z_])(cat|head|tail|grep|sed|awk)[[:space:]]' "${attrib}"; then
	fail "the fenced block runs an external command; it is supposed to be given its inputs"
else
	pass "the fenced block opens nothing and runs no external command"
fi

# The before snapshot, and one after snapshot per wake. Each is the fixture
# with exactly the counters that wake would have moved bumped by one, which is
# what the bench measured: on the unplug, 148 went 2 to 3 and
# bd71828-pwr-dcin-out went 2 to 3, while gpio_keys stayed at 1.
irq_before="$(cat "${fake}/proc/interrupts")"
bump() {
	sed "$@" "${fake}/proc/interrupts"
}
after_cable="$(bump -e 's/^148:          2/148:          3/' \
	-e 's/^182:          2/182:          3/')"
after_plug="$(bump -e 's/^148:          2/148:          3/' \
	-e 's/^181:          2/181:          3/')"
after_button="$(bump -e 's/^148:          2/148:          3/' \
	-e 's/^177:          1/177:          2/')"
after_both="$(bump -e 's/^148:          2/148:          3/' \
	-e 's/^177:          1/177:          2/' \
	-e 's/^182:          2/182:          3/')"
after_pmic_rtc="$(bump -e 's/^148:          2/148:          3/' \
	-e 's/^185:          0/185:          1/')"
after_none="$(bump -e 's/^148:          2/148:          3/')"
after_cover="$(bump -e 's/^147:          4/147:          5/')"
after_alarm="$(bump -e 's/^150:          0/150:          1/')"

# The runner sources the fenced block in a fresh busybox shell each time, so
# nothing carries over between cases.
wake_says() {
	printf '. "%s"\nwake_reason_of "$1" "$2" "$3"\n' "${attrib}" \
		>"${fake}/wake-run.sh"
	busybox sh "${fake}/wake-run.sh" "$1" "$2" "$3" 2>&1
}

assert_eq "the cable leaving, which is what started this round" "cable" \
	"$(wake_says "${irq_before}" "${after_cable}" 148)"
assert_eq "and the cable arriving, the other half of the report" "cable" \
	"$(wake_says "${irq_before}" "${after_plug}" 148)"
assert_eq "the power key, on the same line as both of them" "power-button" \
	"$(wake_says "${irq_before}" "${after_button}" 148)"
# THE ORDER IS THE RULE. From round 14h the charger's interrupts are masked
# across a suspend (mainline patch 0032), so they cannot be what woke the SoC;
# what they can still do is fire the moment the driver's resume unmasks them
# and the chip reports what it latched. A wake that moved both counters is a
# press with a cable event replayed behind it, and calling it a cable wake
# would be a new wrong answer in the place of the old one.
assert_eq "both counters moved means the press, not the cable" "power-button" \
	"$(wake_says "${irq_before}" "${after_both}" 148)"
assert_eq "the PMIC's own RTC is an alarm too" "alarm" \
	"$(wake_says "${irq_before}" "${after_pmic_rtc}" 148)"
assert_eq "the PMIC line with nothing under it moved is unknown" "unknown" \
	"$(wake_says "${irq_before}" "${after_none}" 148)"
assert_eq "the sleep cover, by the name on its own line" "cover" \
	"$(wake_says "${irq_before}" "${after_cover}" 147)"
assert_eq "the SNVS RTC, by the name on its own line" "alarm" \
	"$(wake_says "${irq_before}" "${after_alarm}" 150)"

# NO NUMBER MEANS NO ANSWER, and this is the assertion that keeps the round
# honest. The counters moved in every one of these, and without the kernel
# naming the interrupt none of them is called a wake.
assert_eq "no interrupt number, no answer" "unknown" \
	"$(wake_says "${irq_before}" "${after_cable}" "")"
assert_eq "not even when a counter plainly moved" "unknown" \
	"$(wake_says "${irq_before}" "${after_button}" "")"
assert_eq "a number that is not a number is not one either" "unknown" \
	"$(wake_says "${irq_before}" "${after_button}" "one-four-eight")"
assert_eq "and a number with no line behind it is unknown" "unknown" \
	"$(wake_says "${irq_before}" "${after_button}" 999)"

# The five words, and no sixth. A word this file does not know about would be
# a log nobody could grep.
for w in $(printf 'power-button\ncover\nalarm\ncable\nunknown\n'); do
	assert_contains "pm can say ${w}" "$(cat "${PM}")" "printf '${w}'"
done

heading "pm refuses a scheduled wake it could not honour"

# rtc1's counter is the only clock an alarm this file arms can be computed
# against. Without it, arming anything would be arming an alarm that never
# fires, and the device would sleep through the deadline it was asked to wake
# at. The check is on the ALARM and not on the depth from round 14i, because a
# deep sleep carries one now.
mv "${fake}/rtc1/since_epoch" "${fake}/rtc1/since_epoch.hidden"
echo "freeze standby mem" >"${fake}/power/state"
out="$(busybox sh "${PM}" suspend --wake-in 35 2>&1)"
status=$?
assert_ne "pm suspend --wake-in exits non-zero without rtc1, at any depth" "0" \
	"${status}"
assert_contains "and says which file is missing" "${out}" "since_epoch"
assert_contains "and that rtc1's own counter is what an alarm is computed from" \
	"${out}" "its own since_epoch is the only number an alarm can be computed from"
assert_eq "and it did not write anything to state" "freeze standby mem" \
	"$(cat "${fake}/power/state")"

# A deep sleep needs no alarm and no rtc1, so it still works.
echo "freeze standby mem" >"${fake}/power/state"
out="$(busybox sh "${PM}" suspend 2>&1)"
assert_eq "a deep suspend does not need rtc1 at all" "0" "$?"
assert_eq "and still writes mem" "mem" "$(cat "${fake}/power/state")"
mv "${fake}/rtc1/since_epoch.hidden" "${fake}/rtc1/since_epoch"

heading "pm refuses a state this kernel does not offer"

echo "freeze" >"${fake}/power/state"
out="$(busybox sh "${PM}" suspend 2>&1)"
status=$?
assert_ne "pm suspend exits non-zero when mem is not on offer" "0" "${status}"
assert_contains "and prints what the kernel does offer" "${out}" "does not offer 'mem'"
assert_eq "and wrote nothing" "freeze" "$(cat "${fake}/power/state")"
echo "freeze standby mem" >"${fake}/power/state"

# A dry run still shows the plan on a kernel that could not run it, because
# reading the plan is the point of a dry run.
out="$(busybox sh "${PM}" suspend --dry-run 2>&1)"
assert_eq "a dry run still exits 0" "0" "$?"
assert_contains "and still prints the plan" "${out}" "write 'mem'"

heading "pm status reads the armed alarm in both clocks' terms"

# ROUND 14i. The raw number is rtc1's, and on a clock that counts from boot it
# means nothing on its own: 6179 is not a time. What makes it readable is
# rtc1's own counter beside it, which turns the pair into a number of seconds,
# and the wall clock, which is what the person reading the line has on their
# wrist. Nothing is converted between the two, because the conversion is the
# trap this whole file is written around.
echo 6179 >"${fake}/rtc1/wakealarm"
out="$(busybox sh "${PM}" status 2>&1)"
assert_contains "pm status prints the raw rtc1 value" "${out}" "wakealarm:  6179"
assert_contains "with rtc1's own counter beside it" "${out}" \
	"on rtc1, which reads ${RTC1_SINCE_EPOCH}"
assert_contains "and the seconds between them" "${out}" \
	"so it fires in $((6179 - RTC1_SINCE_EPOCH))s"
assert_contains "and the wall clock, which is the other clock" "${out}" \
	"(wall clock now "
assert_contains "and it is dated, not just labelled" "${out}" \
	"(wall clock now $(date '+%Y-%m-%d')"

# An alarm behind the counter cannot fire, and saying so beats printing a
# negative number of seconds and leaving a reader to work out what it meant.
echo 1 >"${fake}/rtc1/wakealarm"
out="$(busybox sh "${PM}" status 2>&1)"
assert_contains "an alarm in the past says it will not fire" "${out}" \
	"in the past and will not fire"

# Empty is a disarmed alarm on this kernel, and 0 is what the disarming write
# leaves behind in a tree that keeps the value. Neither is an alarm.
: >"${fake}/rtc1/wakealarm"
out="$(busybox sh "${PM}" status 2>&1)"
assert_contains "an empty wakealarm is none" "${out}" "wakealarm:  none"
echo 0 >"${fake}/rtc1/wakealarm"
out="$(busybox sh "${PM}" status 2>&1)"
assert_contains "and so is a zero" "${out}" "wakealarm:  none"
: >"${fake}/rtc1/wakealarm"

heading "inhibit and uninhibit"

out="$(busybox sh "${PM}" inhibit 2>&1)"
assert_eq "pm inhibit exits 0" "0" "$?"
assert_file "and creates the hook file" /run/libra2-nosuspend
assert_contains "and says how to undo it" "${out}" "pm uninhibit"

out="$(busybox sh "${PM}" status 2>&1)"
assert_contains "pm status notices it" "${out}" "NOTHING will suspend"

busybox sh "${PM}" uninhibit >/dev/null 2>&1
if [ -e /run/libra2-nosuspend ]; then
	fail "pm uninhibit left the hook file behind"
else
	pass "pm uninhibit removes it"
fi
out="$(busybox sh "${PM}" uninhibit 2>&1)"
assert_eq "uninhibit twice is not an error" "0" "$?"
assert_contains "it just says so" "${out}" "was not there"

heading "argument handling"

out="$(busybox sh "${PM}" suspend --wake-in soon 2>&1)"
status=$?
assert_ne "--wake-in with a word is refused" "0" "${status}"
assert_contains "and says what it wanted" "${out}" "whole number of seconds"
assert_eq "and nothing was written to state" "freeze standby mem" \
	"$(cat "${fake}/power/state")"

out="$(busybox sh "${PM}" suspend --wake-in 0 2>&1)"
assert_ne "--wake-in 0 is refused" "0" "$?"

out="$(busybox sh "${PM}" 2>&1)"
assert_ne "pm with no verb exits non-zero" "0" "$?"
assert_contains "and prints the usage" "${out}" "usage: pm suspend"

out="$(busybox sh "${PM}" nonsense 2>&1)"
assert_ne "an unknown verb exits non-zero" "0" "$?"

out="$(busybox sh "${PM}" suspend --nonsense 2>&1)"
assert_ne "an unknown option exits non-zero" "0" "$?"
assert_contains "and names it" "${out}" "unknown option: --nonsense"

heading "the shell parser and the C parser read power.conf the same way"

pdtest=/tmp/libra2-powerd-test/test_core
if [ ! -x "${pdtest}" ]; then
	bash "${REPO}/tests/powerd/build.sh" "${REPO}" /tmp/libra2-powerd-test \
		>/dev/null 2>&1 || true
fi

if [ ! -x "${pdtest}" ]; then
	skip "the host build of the powerd core is missing; see tests/46-powerd-core.sh"
else
	conf="${fake}/mnt/libra2-linux/power.conf"

	# Every kind of line, valid and not: two parsers written in two
	# languages have to reject the same things and keep the same defaults,
	# or pm status would tell you something the daemon does not believe.
	cat >"${conf}" <<'CONF'
# power settings

idle_minutes = 25
suspend_on_power=true
  ssh_inhibits   =   0
wifi_on_suspend = keep
long_press_ms = 1200
low_battery_warn_percent = 999
poll_seconds = nope
nonsense_key = 4
no_equals_here
CONF
	printf 'debounce_ms = 700\r\n' >>"${conf}"

	pm_view="$(busybox sh "${PM}" status 2>/dev/null |
		sed -n 's/^  \([a-z_][a-z_]*=\)/\1/p')"
	c_view="$("${pdtest}" --dump-config "${conf}" 2>/dev/null)"

	assert_eq "the two parsers agree, line for line" "${c_view}" "${pm_view}"
	assert_contains "the valid settings were taken" "${pm_view}" "idle_minutes=25"
	assert_contains "booleans in any spelling" "${pm_view}" "suspend_on_power=yes"
	assert_contains "and the other spelling" "${pm_view}" "ssh_inhibits=no"
	assert_contains "a CRLF line still applies" "${pm_view}" "debounce_ms=700"
	assert_contains "an out-of-range value keeps its default" "${pm_view}" \
		"low_battery_warn_percent=5"
	assert_contains "and so does an unparseable one" "${pm_view}" "poll_seconds=5"

	errs="$(busybox sh "${PM}" status 2>&1 >/dev/null)"
	for complaint in "low_battery_warn_percent = 999 is outside" \
		"poll_seconds wants a whole number" \
		'no setting called "nonsense_key"' \
		"has no '=' and is not a comment"; do
		assert_contains "pm complains: ${complaint}" "${errs}" "${complaint}"
	done

	# The shipped example must parse to the built-in defaults exactly: every
	# line in it is commented out, so a copy of it changes nothing.
	rm -f "${conf}"
	defaults="$("${pdtest}" --dump-config /nonexistent 2>/dev/null)"
	from_example="$("${pdtest}" --dump-config "${TEMPLATE}" 2>/dev/null)"
	assert_eq "the shipped example parses to the built-in defaults" \
		"${defaults}" "${from_example}"

	# And the defaults the two implementations start from are the same.
	pm_defaults="$(busybox sh "${PM}" status 2>/dev/null |
		sed -n 's/^  \([a-z_][a-z_]*=\)/\1/p')"
	assert_eq "pm starts from the same defaults as the daemon" \
		"${defaults}" "${pm_defaults}"
fi

heading "round 85: the gauge restore, lifted out of S45 and run against a fake tree"

# The fence's contract is the CABLE-WAKES one: it needs GAUGE_STATE and
# POWER_SUPPLY_DIR and nothing else, calls no function defined outside it, and
# every path returns 0 with GAUGE_RESTORE_MESSAGE set for the caller to say.
grdir="$(mktemp -d)"
sed -n '/# --- GAUGE-RESTORE BEGIN ---/,/# --- GAUGE-RESTORE END ---/p' \
	"${S45}" >"${grdir}/gauge.sh"
if [ ! -s "${grdir}/gauge.sh" ]; then
	fail "S45 has no GAUGE-RESTORE fence: the restore cannot be tested"
else
	pass "the gauge restore lifts out of S45 between its markers"
fi
for outsider in say pid_alive find_inputs launch start stop apply_cable_wakes read_cable_wakes; do
	if grep -qE "^[[:space:]]*${outsider}[[:space:]]*$" "${grdir}/gauge.sh"; then
		fail "the fenced restore calls ${outsider}, which is defined outside it"
	else
		pass "the fenced restore does not call ${outsider}"
	fi
done
assert_contains "the fence says it parses rather than sources" "$(cat "${grdir}/gauge.sh")" \
	"PARSED AND NEVER SOURCED"
assert_contains "and checks the line with shell arithmetic" "$(cat "${grdir}/gauge.sh")" \
	'$((9999999 - $3))'

# A fake power supply class: the pack by type, with a writable charge_full.
mkdir -p "${grdir}/psy/bd71828_ac" "${grdir}/psy/bd71828_bat"
echo Mains >"${grdir}/psy/bd71828_ac/type"
echo Battery >"${grdir}/psy/bd71828_bat/type"
gr_run() {
	printf '. "%s"\nGAUGE_STATE="%s"\nPOWER_SUPPLY_DIR="%s"\nrestore_gauge_state\nprintf "%%s" "${GAUGE_RESTORE_MESSAGE}"\n' \
		"${grdir}/gauge.sh" "$1" "$2" >"${grdir}/run.sh"
	busybox sh "${grdir}/run.sh" 2>&1
}
gr_line() {
	printf '%s' "$1" >"${grdir}/gauge.state"
	echo 1500000 >"${grdir}/psy/bd71828_bat/charge_full"
	gr_run "${grdir}/gauge.state" "${grdir}/psy"
}

echo 1500000 >"${grdir}/psy/bd71828_bat/charge_full"
assert_eq "no file: the design figure sentence" \
	"gauge: gauge.state is absent, so the gauge starts from the design figure until it learns" \
	"$(gr_run "${grdir}/no-such-file" "${grdir}/psy")"
assert_eq "a good line restores" \
	"gauge: restored charge_full 1612000 uAh from gauge.state" \
	"$(gr_line 'libra2-gauge 1 1612000 2026-09-15T10:00:00 8387999
')"
assert_eq "and the kernel's charge_full reads it back" "1612000" \
	"$(cat "${grdir}/psy/bd71828_bat/charge_full")"
printf 'libra2-gauge 1 1612000 2026-09-15T10:00:00 8387999\r\n' >"${grdir}/gauge.state"
echo 1500000 >"${grdir}/psy/bd71828_bat/charge_full"
assert_eq "a CRLF line restores too, the file is edited elsewhere" \
	"gauge: restored charge_full 1612000 uAh from gauge.state" \
	"$(gr_run "${grdir}/gauge.state" "${grdir}/psy")"
for bad in 'libra2-gauge 1 16' \
	'libra2-gauge 1 1612000 2026-09-15T10:00:00 8387990' \
	'libra2-gauge 1 1612000 2026-09-15T10:00:00' \
	'libra2-gauge 1 700000 2026-09-15T10:00:00 9299999' \
	'libra2-gauge 1 1950001 2026-09-15T10:00:00 8049998' \
	'libra2-gauge 2 1612000 2026-09-15T10:00:00 8387999' \
	'something 1 1612000 2026-09-15T10:00:00 8387999' \
	''; do
	msg="$(gr_line "${bad}
")"
	case "${msg}" in
	"gauge: gauge.state is unreadable ("*"), ignored")
		pass "refused and said: ${bad:-an empty file}" ;;
	*) fail "not refused as unreadable: '${bad}' gave '${msg}'" ;;
	esac
	assert_eq "and charge_full is untouched for: ${bad:-an empty file}" "1500000" \
		"$(cat "${grdir}/psy/bd71828_bat/charge_full")"
done

# A write the kernel refuses (the chip already holds a learned figure). The
# tests may run as root, where a read-only file is still writable, so the fake
# node's charge_full is a directory, which no write can land in.
rm -f "${grdir}/psy/bd71828_bat/charge_full"
mkdir -p "${grdir}/psy/bd71828_bat/charge_full"
printf 'libra2-gauge 1 1612000 2026-09-15T10:00:00 8387999\n' >"${grdir}/gauge.state"
msg="$(gr_run "${grdir}/gauge.state" "${grdir}/psy")"
case "${msg}" in
"gauge: the chip already holds a learned figure ("*"), so gauge.state was not applied")
	pass "a refused write is reported as the chip holding its own figure" ;;
*) fail "a refused write gave '${msg}'" ;;
esac
rmdir "${grdir}/psy/bd71828_bat/charge_full"

# A kernel without patch 0045: no charge_full to restore into.
assert_eq "a kernel with no charge_full has nothing to restore" \
	"gauge: this kernel has no charge_full, nothing to restore" \
	"$(gr_run "${grdir}/gauge.state" "${grdir}/psy")"
rm -rf "${grdir}"

# The caller, and where it sits: after cable_wakes, before the daemon, so the
# kernel's figure is the card's by the first poll and by the first consumer.
gr_body="$(awk '/^apply_gauge_restore\(\) \{/{f=1} f{print} /^\}/{if(f)exit}' <<<"${s45}")"
if [ -z "${gr_body}" ]; then
	fail "could not find apply_gauge_restore() in S45libra2-power"
elif grep -qE '^[[:space:]]*return 1$' <<<"${gr_body}"; then
	fail "apply_gauge_restore() can return non-zero, and start() calls it"
else
	pass "apply_gauge_restore() always returns success"
fi
gr_line_no="$(grep -n "^	apply_gauge_restore$" <<<"${s45}" | head -1 | cut -d: -f1)"
if [ -n "${cw_line}" ] && [ -n "${gr_line_no}" ] && [ -n "${launch_line}" ] &&
	[ "${cw_line}" -lt "${gr_line_no}" ] && [ "${gr_line_no}" -lt "${launch_line}" ]; then
	pass "the restore sits between apply_cable_wakes and launch in start()"
else
	fail "apply_gauge_restore is at ${gr_line_no:-nowhere}, cable_wakes at ${cw_line:-nowhere}, launch at ${launch_line:-nowhere}"
fi
assert_contains "S45 joins the state file from layout.conf's key" "${s45}" \
	'GAUGE_STATE="${BASE_DIR}/${POWER_GAUGE_STATE_NAME}"'
assert_contains "and hands it to the daemon" "${s45}" '-G "${GAUGE_STATE}"'
assert_eq "layout.conf names the file" "gauge.state" "${POWER_GAUGE_STATE_NAME:-}"

heading "round 14h: cable_wakes in power.conf is not a mistake"

# The key belongs to S45libra2-power, and pm has to recognise it so a reader who
# sets a legitimate setting is not told there is no such setting.
conf14h="${fake}/mnt/libra2-linux/power.conf"
printf 'idle_minutes = 25\ncable_wakes = no\n' >"${conf14h}"
errs="$(busybox sh "${PM}" status 2>&1 >/dev/null)"
assert_not_contains "pm does not call cable_wakes an unknown setting" "${errs}" \
	"cable_wakes"
out="$(busybox sh "${PM}" status 2>/dev/null)"
assert_contains "and the settings around it are still read" "${out}" \
	"idle_minutes=25"
assert_not_contains "and it is not in pm's dump, which the daemon's is compared to" \
	"${out}" "cable_wakes"
assert_not_contains "so pm status does not report a rejected line" "${out}" \
	"line(s) rejected"
# And a genuinely unknown key is still a mistake, or the tolerance would be a
# hole rather than a list.
printf 'nonsense_key = 4\n' >"${conf14h}"
errs="$(busybox sh "${PM}" status 2>&1 >/dev/null)"
assert_contains "an unknown key is still reported" "${errs}" \
	'no setting called "nonsense_key"'
rm -f "${conf14h}"

heading "the DHCP server on the USB gadget link"

# Round 1 expected the host to be given 192.168.2.1 by hand, and on macOS that
# had to be redone every time the gadget re-enumerated, which is every resume.
# Leasing the host its address is what makes the device work on a computer
# nobody has prepared.
DHCPD_CONF_SRC="${OVERLAY}/etc/udhcpd.usb0.conf"
assert_file "the udhcpd config ships in the overlay" "${DHCPD_CONF_SRC}"
dhcpd="$(cat "${DHCPD_CONF_SRC}" 2>/dev/null || true)"

# It is a separate file from layout.conf, so the two are checked against each
# other rather than trusted to agree. Two files disagreeing about an address is
# how you get a device nobody can reach.
conf_field() {
	sed -n "s/^[[:space:]]*$1[[:space:]]\{1,\}\([^[:space:]]*\).*/\1/p" \
		<<<"${dhcpd}" | head -1
}
assert_eq "it serves the gadget interface named in layout.conf" \
	"${USB_NET_IFACE}" "$(conf_field interface)"
assert_eq "the pool starts at the host address" "${USB_NET_HOST}" "$(conf_field start)"
assert_eq "and ends at the host address" "${USB_NET_HOST}" "$(conf_field end)"
assert_eq "so there is exactly one address in it" "1" "$(conf_field max_leases)"
assert_eq "with the netmask layout.conf gives" "${USB_NET_MASK}" \
	"$(sed -n 's/^option subnet[[:space:]]\{1,\}//p' <<<"${dhcpd}" | head -1)"
assert_eq "the lease file is the one layout.conf names" "${USB_NET_DHCPD_LEASES}" \
	"$(conf_field lease_file)"

# A route or a DNS server offered here would be a lie that breaks the host's
# real internet connection. This is a two-machine link to nowhere.
for opt in router dns domain wins ntpsrv; do
	if grep -qE "^[[:space:]]*(option|opt)[[:space:]]+${opt}\b" <<<"${dhcpd}"; then
		fail "the config offers ${opt}, which would break the host's own networking"
	else
		pass "it offers no ${opt}"
	fi
done
assert_contains "and says why it offers nothing else" "${dhcpd}" \
	"not a route to anywhere"
assert_contains "and that the values are cross-checked" "${dhcpd}" "MUST MATCH layout.conf"

heading "S30 runs it, and puts it back after a resume"

s30="$(cat "${OVERLAY}/etc/init.d/S30libra2-usbnet")"
assert_contains "S30 starts the DHCP server" "${s30}" "start_dhcpd"
assert_contains "from the config layout.conf names" "${s30}" \
	'-S "${USB_NET_DHCPD_CONF}"'
# Round 14i-3: one server per link, and the bring-up owns it. The count and
# the signals are driven for real in tests/86b-usbnet-dhcpd.sh.
assert_contains "and every bring-up replaces the server it finds" "${s30}" \
	"THIS BRING-UP OWNS EXACTLY ONE udhcpd"
assert_not_contains "and never stops a udhcpd by name" "${s30}" "killall -q udhcpd"
assert_contains "S30 stop takes it down too" "${s30}" "stop_dhcpd"
assert_contains "a missing applet is survivable" "${s30}" \
	"the host will need a static"
assert_contains "and so is a missing config" "${s30}" \
	'if [ ! -f "${USB_NET_DHCPD_CONF}" ]; then'

# Nothing in the lifeline script may fail a boot, DHCP server included.
s30_start="$(awk '/^start\(\) \{/{f=1} f{print} /^\}/{if(f)exit}' <<<"${s30}")"
if grep -qE '^[[:space:]]*return 1$' <<<"${s30_start}"; then
	fail "S30 start() can return non-zero and stop the boot sequence"
else
	pass "S30 start() still always returns success"
fi

# ROUND 14i. The gadget re-enumerates on the DEVICE side across a deep sleep
# and the host does not notice, so it keeps the 169.254 address it gave itself
# and never asks for a lease again. Measured on the dev unit, 2026-09-03: only
# a physical replug fixed it, and restarting S30 could not, because usb0 never
# went away and from the host's point of view nothing had happened.
#
# The fix is a UDC unbind and rebind, which is a disconnect and a fresh connect
# on the wire. S30 gets the gentler call at both depths now, because the DHCP
# server has to be running when the host asks and stopping it first is the one
# thing that would break the fix. Round 14i-3: `start` does now replace the
# server it finds rather than leaving it, which is what stopped five of them
# stacking up, and the order is what makes that safe. It happens before the
# rebind, and the host cannot ask for a lease until the rebind has made it
# re-enumerate.
assert_contains "the resume re-asserts the address and puts the DHCP server back" \
	"${pm_src}" 'run_quiet "${USBNET_INIT}" start'
if grep -qF 'run_quiet "${USBNET_INIT}" restart' <<<"${pm_src}"; then
	fail "pm still restarts S30 on a deep resume, which stops the DHCP server the host is about to ask"
else
	pass "and no longer restarts it, which would take the interface down with it"
fi
assert_contains "a deep resume rebinds the gadget" "${pm_src}" \
	'run_quiet "${USBGADGET_INIT}" rebind'
assert_contains "through the script that owns it, not from pm" "${pm_src}" \
	'USBGADGET_INIT=/etc/init.d/S05libra2-usbgadget'
assert_contains "and pm says why it goes through that script" "${pm_src}" \
	"Two writers of one configfs attribute"
assert_contains "and what was measured" "${pm_src}" \
	"the Mac keeps the 169.254"
assert_contains "and that usb0 survives it, so udhcpd keeps running" "${pm_src}" \
	"the netdev belongs to the function instance"
assert_contains "the rebind is gated on the depth and on something having slept" \
	"${pm_src}" 'if [ "${DEPTH}" = "deep" ] && [ "$3" -eq 1 ]; then'
assert_contains "and pm says why the second half of that gate is there" "${pm_src}" \
	"ONLY WHEN SOMETHING ACTUALLY SLEPT"
assert_contains "and pm logs one line for it" "${pm_src}" \
	"the USB gadget was rebound"
# pm must not poke configfs itself. Two writers of one UDC attribute is how a
# gadget ends up unbound with nobody left who knows it was.
if grep -qE 'configfs|usb_gadget|/UDC' <<<"${pm_code}"; then
	fail "pm writes configfs directly instead of asking the gadget script"
else
	pass "and pm never touches configfs itself"
fi

heading "the gadget script owns the rebind"

gadget_init="$(cat "${REPO}/mainline/rootfs/etc/init.d/S05libra2-usbgadget")"
assert_contains "S05 has a rebind verb" "${gadget_init}" "rebind) rebind ;;"
assert_contains "and its usage says so" "${gadget_init}" \
	"{start|stop|restart|rebind}"
# A NEWLINE, NOT AN EMPTY WRITE. configfs calls the store from write(2), so
# truncating the file without writing calls nothing at all: "> UDC" looks like
# an unbind and is not one.
assert_contains "the unbind writes a newline" "${gadget_init}" \
	'printf '"'"'\n'"'"' >"${G}/UDC"'
assert_contains "and the script says why an empty write would not do" \
	"${gadget_init}" "A NEWLINE, NOT AN EMPTY WRITE"
assert_contains "the controller it was bound to is what goes back" "${gadget_init}" \
	'bound="$(cat "${G}/UDC" 2>/dev/null)"'
assert_contains "a gadget bound to nothing is not an error" "${gadget_init}" \
	"the gadget is bound to nothing"
assert_contains "and neither is a machine with no gadget at all" "${gadget_init}" \
	"there is no gadget here to rebind"
assert_contains "a failed rebind is loud, because it costs the link" \
	"${gadget_init}" "FAILED to bind the gadget back"

defconfig_bb="$(cat "${REPO}/br2-external/board/kobo/libra2/busybox.fragment")"
assert_contains "busybox is built with the udhcpd applet" "${defconfig_bb}" "CONFIG_UDHCPD=y"

if [ -f "${OUT}/rootfs-manifest.txt" ]; then
	assert_contains "and the config is in the image" \
		"$(cat "${OUT}/rootfs-manifest.txt")" " ./etc/udhcpd.usb0.conf"
else
	skip "out/rootfs-manifest.txt is missing; run ./mkrootfs.sh"
fi

heading "the sleep card: asked for, waited for, and acked"

# A REAL fake launcher, because pm really does find a pid and really does send
# it a signal.
#
# It is started through `exec -a`, and that is not decoration. pm matches on
# the BASENAME of argv[0], and a script run from its shebang does not have its
# own path there: binfmt_script puts the INTERPRETER in argv[0] and the script
# in argv[1], so /proc/PID/cmdline would start "/bin/sh" and the basename would
# be "sh". `exec -a` sets argv[0] to the name the real launcher runs under.
#
# Matching argv[0] rather than comm is the point (docs/apps.md 7): comm is
# capped at fifteen characters, so the real launcher appears there as
# "libra2-launcher", which is a different program's name.
cat >"${fake}/bin/launcher-body" <<EOF
#!/bin/sh
# The launcher's half of the sleep-card contract, as docs/power/sleep.md
# describes it: on SIGUSR1, if the request file is there, draw and then create
# the ack. The real launcher will draw a frame and wait for the panel where
# this one only touches a file.
trap '
	printf "usr1\n" >>"${fake}/log/launcher"
	if [ -e "/run/${POWER_SLEEP_CARD_NAME}" ]; then
        if [ -e "${fake}/log/slow-card" ]; then sleep 2; fi
		: >"/run/${POWER_SLEEP_CARD_ACK_NAME}"
	fi
' USR1
while :; do
	sleep 0.2
done
EOF
chmod 0755 "${fake}/bin/launcher-body"

mkdir -p "${fake}/log"
: >"${fake}/log/launcher"
(exec -a "/usr/bin/${POWER_LAUNCHER_PROCESS}" /bin/sh "${fake}/bin/launcher-body") &
fake_launcher=$!
# The fake launcher outlives this heading, so it is reaped by the trap that
# already cleans this file up rather than by hand at the end of a section that
# might exit early.
cleanup_launcher() {
	kill "${fake_launcher}" 2>/dev/null || true
	rm -f "/run/${POWER_SLEEP_CARD_NAME}" "/run/${POWER_SLEEP_CARD_ACK_NAME}" \
		"/run/${POWER_FRONTLIGHT_STATE_NAME}"
}
trap 'cleanup_launcher; cleanup' EXIT

# Give it a moment to install the trap; without this the first signal can land
# on a shell that has not reached the trap builtin yet.
sleep 1

# A splash stub that records being run, so "the splash was not drawn" is an
# assertion rather than an absence nobody checked.
cat >"${fake}/bin/libra2-splash" <<EOF
#!/bin/sh
printf 'splash\n' >>"${fake}/log/splash"
exit 0
EOF
chmod 0755 "${fake}/bin/libra2-splash"
: >"${fake}/log/splash"

echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_contains "pm asks the launcher for the card" "${out}" \
	"ask the launcher for the sleep card"
assert_contains "and says the launcher took it" "${out}" \
	"the launcher drew the sleep card"
assert_contains "so the splash is not the sleeping face" "${out}" \
	"the sleep card is on the glass, so the splash is not drawn"
if [ -s "${fake}/log/splash" ]; then
	fail "the splash was drawn as well as the card, so the panel got two faces"
else
	pass "and the splash really was not run"
fi

# Two signals per cycle: one to ask for the card, one to repaint on the way
# back. A cycle that sent only one would leave the card on the glass, which is
# the fault DEVIATIONS 237 described and this round closes.
#
# Polled rather than read once. The fake launcher spends most of its life
# inside `sleep`, and a POSIX shell runs a trap only between commands, so the
# second signal can be a fraction of a second behind pm's own exit. That is an
# artefact of the stand-in, not of the contract.
signals=0
i=0
while [ "${i}" -lt 20 ]; do
	signals="$(grep -c usr1 "${fake}/log/launcher" || true)"
	[ "${signals}" -ge 2 ] && break
	sleep 0.5
	i=$((i + 1))
done
assert_eq "the launcher was signalled twice: the card, then the repaint" \
	"2" "${signals}"

# ROUND 14K, ON A REAL RUN. pm says when it told the launcher, which is the
# line the measurement is taken from, and it says it AFTER the signal has gone
# out rather than before, so the stamp on it is when the signal left.
assert_contains "and pm says so, so the wake can be measured" "${out}" \
	"the launcher was told to repaint, and nothing else has run yet"
told_at="$(printf '%s\n' "${out}" | grep -n "the launcher was told to repaint" | cut -d: -f1)"
link_at="$(printf '%s\n' "${out}" | grep -n "the USB link was NOT put back" | cut -d: -f1)"
gadget_at="$(printf '%s\n' "${out}" | grep -n "was not re-enumerated" | cut -d: -f1)"
if [ -n "${told_at}" ] && [ -n "${link_at}" ] && [ -n "${gadget_at}" ] &&
	[ "${told_at}" -lt "${link_at}" ] && [ "${told_at}" -lt "${gadget_at}" ]; then
	pass "and it goes out before the link and the gadget are touched at all"
else
	fail "the links still come first on a real run: told ${told_at}, link ${link_at}, gadget ${gadget_at}"
fi

# The stamped line is in the log as well as on the console, because a sleep the
# daemon asked for has nowhere else to be: libra2-powerd's stdout is /dev/null.
assert_contains "the same line is in the log, stamped" \
	"$(cat "${fake}/mnt/libra2-linux/log/power.log" 2>/dev/null || true)" \
	"${MONO_STAMP} pm: the launcher was told to repaint"

# Neither file may survive the cycle. A request left behind would have the next
# launcher to start drawing a sleep card at a wide-awake device.
if [ -e "/run/${POWER_SLEEP_CARD_NAME}" ] || [ -e "/run/${POWER_SLEEP_CARD_ACK_NAME}" ]; then
	fail "the sleep card files outlived the cycle"
else
	pass "and both sleep-card files are gone afterwards"
fi

# Round 77: a real app handover took 1.84s. A valid, slower card must
# finish without racing a fallback splash against the same panel.
: >"${fake}/log/slow-card"
: >"${fake}/log/splash"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_contains "a two-second app handover is acknowledged" "${out}" "the launcher drew the sleep card"
if [ -s "${fake}/log/splash" ]; then
    fail "the delayed card raced the fallback splash"
else
    pass "a delayed valid card does not also draw the splash"
fi
rm -f "${fake}/log/slow-card"

heading "and when the launcher does not answer, the splash says so out loud"

# A missing launcher still needs a visible fallback and an accurate log.
kill "${fake_launcher}" 2>/dev/null || true
wait "${fake_launcher}" 2>/dev/null || true
: >"${fake}/log/splash"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_contains "pm says there is no launcher to ask" "${out}" \
	"no ${POWER_LAUNCHER_PROCESS} is running, so the splash is the sleeping face"
if [ -s "${fake}/log/splash" ]; then
	pass "so the splash was drawn instead"
else
	fail "nothing was drawn at all: the panel keeps half a page"
fi
assert_not_contains "and it does not claim a card it never got" "${out}" \
	"the launcher drew the sleep card"

heading "round 14l: a sleep that did not happen does not repaint over what is in front"

# THE FAULT, out of the working reader's power.log, 5 September 2026:
#
#   [  2583.996] pm: FAILED to write 'mem' to /sys/power/state
#   [  2584.137] pm: the kernel refused 'mem' (usually the EPDC or the touch
#                panel holding a wakelock)
#   [  2585.474] pm: the launcher was told to repaint, and nothing else has run
#
# Nothing slept. The launcher had been too busy handing the panel to a book to
# answer the card, so pm had drawn nothing through it, and the signal above is
# a bare "repaint your whole panel" - which the launcher answers by painting
# its own screen over the reader's page.
#
# The write is made to fail here the way the kernel fails it: the target is not
# writable when the write happens. preflight has already passed by then, so the
# fake launcher turns the state file into a directory from its own SIGUSR1
# handler, which pm sends it on the way IN to the sleep.
: >"${fake}/log/l14l"
rm -f "${fake}/log/ack-card"
cat >"${fake}/bin/launcher-14l" <<EOF
#!/bin/sh
trap '
	printf "usr1\n" >>"${fake}/log/l14l"
	rm -rf "${fake}/power/state"
	mkdir -p "${fake}/power/state"
	if [ -e "${fake}/log/ack-card" ] && [ -e "/run/${POWER_SLEEP_CARD_NAME}" ]; then
		: >"/run/${POWER_SLEEP_CARD_ACK_NAME}"
	fi
' USR1
while :; do
	sleep 0.2
done
EOF
chmod 0755 "${fake}/bin/launcher-14l"
(exec -a "/usr/bin/${POWER_LAUNCHER_PROCESS}" /bin/sh "${fake}/bin/launcher-14l") &
fake_launcher=$!
sleep 1

# signals_settled FILE COUNT - the fake launcher runs its trap between
# commands, so a signal can land a fraction of a second after pm has exited.
# Wait for the count to be reachable, then let it stand still.
signals_after() {
	i=0
	while [ "${i}" -lt 20 ]; do
		[ "$(grep -c usr1 "$1" || true)" -ge "$2" ] && break
		sleep 0.2
		i=$((i + 1))
	done
	sleep 1
	grep -c usr1 "$1" || true
}

restore_state_file() {
	rm -rf "${fake}/power/state"
	echo "freeze standby mem" >"${fake}/power/state"
}

# ---- nothing drawn, nothing slept: no signal at all ----------------------
#
# No libra2-splash on the PATH and a launcher that does not answer the card, so
# pm puts nothing on the glass; and the write fails, so nothing sleeps. The
# panel is exactly where the launcher left it, and there is no frame to take
# off. This is the case where the old code repainted Home over a parked book.
out="$(busybox sh "${PM}" suspend 2>&1)"
status=$?
assert_eq "a rejected suspend reports failure after restoring the panel" "1" "$status"
assert_contains "the write really did fail" "${out}" \
	"FAILED to write 'mem' to ${fake}/power/state"
assert_contains "and pm says the kernel refused it" "${out}" \
	"the kernel refused 'mem'"
assert_contains "nothing was drawn, so pm says so" "${out}" \
	"NOTHING was drawn before this sleep"
assert_contains "and the launcher is deliberately not signalled" "${out}" \
	"nothing slept and nothing was drawn, so the launcher is not signalled"
assert_contains "and it says what that repaint would have cost" "${out}" \
	"a repaint here would put its own screen over whatever is in front"
assert_eq "so the launcher was signalled once for the card and not again" "1" \
	"$(signals_after "${fake}/log/l14l" 2)"
assert_contains "and the reason is in the log as well as on the console" \
	"$(cat "${fake}/mnt/libra2-linux/log/power.log" 2>/dev/null || true)" \
	"the launcher is not signalled"
restore_state_file

# ---- the splash was drawn, so it has to come off -------------------------
#
# Same failure, but pm's own picture is on the glass and the launcher knows
# nothing about it. The signal goes, because the alternative is a splash that
# stays there until somebody taps.
: >"${fake}/log/l14l"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
status=$?
assert_eq "a rejected suspend with a splash reports failure after cleanup" "1" "$status"
assert_contains "the write failed again" "${out}" "FAILED to write 'mem'"
assert_contains "pm names the splash as the reason for the signal" "${out}" \
	"the splash is on the glass and the launcher does not know it is there"
assert_eq "and the launcher was signalled twice: the card, then the frame" "2" \
	"$(signals_after "${fake}/log/l14l" 2)"
restore_state_file

# ---- the card was drawn: the launcher's own resume route -----------------
#
# The one that matters for a sleep that came from a book. The launcher has the
# card up, so it knows this signal is a resume and puts the reader back where
# they were: the parked book, or the screen the sleep came from.
: >"${fake}/log/l14l"
: >"${fake}/log/ack-card"
out="$(busybox sh "${PM}" suspend 2>&1)"
status=$?
assert_eq "a rejected suspend reports failure after restoring the panel" "1" "$status"
assert_contains "the launcher took the card" "${out}" \
	"the launcher drew the sleep card"
assert_contains "the write failed with the card up" "${out}" \
	"FAILED to write 'mem'"
assert_contains "and the signal is named as the launcher's resume route" \
	"${out}" "so this signal is its resume route"
assert_contains "which is where a parked reader gets the panel back" "${out}" \
	"a reader parked for this sleep gets the panel back, or the screen the sleep came from does"
assert_eq "one frame, not two" "2" "$(signals_after "${fake}/log/l14l" 2)"
rm -f "${fake}/log/ack-card"
restore_state_file

kill "${fake_launcher}" 2>/dev/null || true
wait "${fake_launcher}" 2>/dev/null || true
rm -f "/run/${POWER_SLEEP_CARD_NAME}" "/run/${POWER_SLEEP_CARD_ACK_NAME}"

# And the rule itself, read off the script rather than off one run: the two
# things that decide are the face pm drew and whether anything slept.
restore_body="$(awk '/^restore_panel\(\) \{/,/^\}/' "${PM}")"
assert_contains "the panel half decides from the face and the sleep together" \
	"${restore_body}" 'if [ "${FACE}" = "none" ] && [ "$3" -eq 0 ]; then'
paint_count="$(grep -c '^[[:space:]]*repaint_launcher$' "${PM}" || true)"
assert_eq "and there is exactly one place in the whole file it can signal from" \
	"1" "${paint_count}"

heading "round 14o: the pid comes from pidof, and once a cycle"

# THE FAULT, MEASURED on the working reader with `time`, 5 September 2026: the
# /proc walk that found the launcher was 490 ms a call, `pidof
# libra2-launcher2` answers the same question in 10 ms, and pm asked twice a
# cycle - once for the sleep card and once for the frame. About a second of a
# press-to-face and a press-to-page was this one function.
#
# A FAKE pidof, on the PATH in front of the real one, so that "pm asked pidof"
# is a recorded call rather than an inference, and so that the answer can be a
# pid nothing else in this tree could have produced.
: >"${fake}/log/pidof"
rm -f "${fake}/log/pidof-answer"
cat >"${fake}/bin/pidof" <<EOF
#!/bin/sh
printf '%s\n' "\$*" >>"${fake}/log/pidof"
if [ -f "${fake}/log/pidof-answer" ]; then
	cat "${fake}/log/pidof-answer"
	exit 0
fi
exit 1
EOF
chmod 0755 "${fake}/bin/pidof"

# 424242 is not a running process and there is no launcher in this container's
# /proc at all, so a pm that reports it can only have got it from pidof: the
# walk has nothing to find and would have said so.
printf '424242\n' >"${fake}/log/pidof-answer"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" status 2>&1)"
assert_contains "pm reports the pid pidof gave it" "${out}" \
	"${POWER_LAUNCHER_PROCESS} is running, pid 424242"
assert_eq "and it asked pidof for the launcher by name, once" \
	"${POWER_LAUNCHER_PROCESS}" "$(cat "${fake}/log/pidof")"

# THE WALK IS STILL THERE, for a system with no pidof and for one whose pidof
# answers nothing. A real process wearing the launcher's argv[0], and a pidof
# that shrugs: the pid reported is the one the walk found in /proc.
rm -f "${fake}/log/pidof-answer"
: >"${fake}/log/pidof"
: >"${fake}/log/launcher"
(exec -a "/usr/bin/${POWER_LAUNCHER_PROCESS}" /bin/sh "${fake}/bin/launcher-body") &
fake_launcher=$!
sleep 1
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" status 2>&1)"
assert_eq "a pidof that answers nothing is still a pidof that was asked" \
	"${POWER_LAUNCHER_PROCESS}" "$(cat "${fake}/log/pidof")"
assert_contains "and the /proc walk answers behind it" "${out}" \
	"${POWER_LAUNCHER_PROCESS} is running, pid ${fake_launcher}"

# ONCE A CYCLE. pm asks on the way in and reuses the answer on the way out,
# looking again only if that process has gone. Two signals reach the launcher
# and pidof is run exactly once between them.
printf '%s\n' "${fake_launcher}" >"${fake}/log/pidof-answer"
: >"${fake}/log/pidof"
: >"${fake}/log/launcher"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_contains "the launcher took the card" "${out}" \
	"the launcher drew the sleep card"
assert_eq "and a whole cycle asked pidof once, not twice" "1" \
	"$(grep -c . "${fake}/log/pidof")"
assert_eq "with the launcher still signalled twice: the card, then the frame" \
	"2" "$(signals_after "${fake}/log/launcher" 2)"

heading "round 14o: the face is asked for before pm reads the world"

# The order of the side effects, not of the source. This launcher creates the
# Wi-Fi interface from inside its SIGUSR1 handler, before it acks the card, so
# the plan's own header - which is printed where pm reads the radio, the USB
# link and the battery - says "wifi is up" only if those readings happen AFTER
# the launcher was asked for the face. Before this round they happened first
# and the answer would be "down".
kill "${fake_launcher}" 2>/dev/null || true
wait "${fake_launcher}" 2>/dev/null || true
rm -rf "${fake}/net/wlan0"
: >"${fake}/log/l14o"
cat >"${fake}/bin/launcher-14o" <<EOF
#!/bin/sh
trap '
	printf "usr1\n" >>"${fake}/log/l14o"
	mkdir -p "${fake}/net/wlan0"
	if [ -e "/run/${POWER_SLEEP_CARD_NAME}" ]; then
		: >"/run/${POWER_SLEEP_CARD_ACK_NAME}"
	fi
' USR1
while :; do
	sleep 0.2
done
EOF
chmod 0755 "${fake}/bin/launcher-14o"
(exec -a "/usr/bin/${POWER_LAUNCHER_PROCESS}" /bin/sh "${fake}/bin/launcher-14o") &
fake_launcher=$!
sleep 1

printf '%s\n' "${fake_launcher}" >"${fake}/log/pidof-answer"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_contains "the launcher drew the card for this cycle" "${out}" \
	"the launcher drew the sleep card"
assert_contains "and the radio was read after that, not before it" "${out}" \
	"(wifi is up,"

# The same thing said as an order of lines, which is how the plan pins it.
ask_at="$(printf '%s\n' "${out}" | grep -n "ask the launcher for the sleep card" | cut -d: -f1)"
read_at="$(printf '%s\n' "${out}" | grep -n "suspend plan, state" | cut -d: -f1)"
if [ -n "${ask_at}" ] && [ -n "${read_at}" ] && [ "${ask_at}" -lt "${read_at}" ]; then
	pass "the request is written before the line the readings feed"
else
	fail "pm still reads the world in front of the face: ask ${ask_at}, plan ${read_at}"
fi

# And the log's own first line about the cycle is behind the face too, which is
# the price of this and is worth saying out loud: the suspend line carries the
# battery and the two link states, so it cannot be written until they are read.
assert_contains "the log still carries the cycle's own line" \
	"$(cat "${fake}/mnt/libra2-linux/log/power.log" 2>/dev/null || true)" \
	"suspend depth=deep state=mem wifi=up"

kill "${fake_launcher}" 2>/dev/null || true
wait "${fake_launcher}" 2>/dev/null || true
rm -f "/run/${POWER_SLEEP_CARD_NAME}" "/run/${POWER_SLEEP_CARD_ACK_NAME}"
# A pid nobody is running any more is not an answer, so the stub goes back to
# shrugging: the sections below run with no launcher, as they always have.
rm -f "${fake}/log/pidof-answer"

heading "the frontlight is parked at zero and put back exactly"

# Two channels, because this panel has two and restoring one number to both
# would change the reader's colour temperature on every wake.
mkdir -p "${fake}/backlight/0-0036" "${fake}/backlight/1-0036"
echo 2047 >"${fake}/backlight/0-0036/max_brightness"
echo 2047 >"${fake}/backlight/1-0036/max_brightness"
echo 812 >"${fake}/backlight/0-0036/brightness"
echo 200 >"${fake}/backlight/1-0036/brightness"

echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_contains "pm parks the levels" "${out}" "park the frontlight levels"
assert_contains "and puts them back" "${out}" "put the frontlight back"
assert_eq "the warm channel is exactly what it was" "812" \
	"$(cat "${fake}/backlight/0-0036/brightness")"
assert_eq "and the cool channel is its own number, not the warm one" "200" \
	"$(cat "${fake}/backlight/1-0036/brightness")"
if [ -e "/run/${POWER_FRONTLIGHT_STATE_NAME}" ]; then
	fail "the parked levels outlived the cycle, so the next sleep would park zeros"
else
	pass "and the state file is gone, so the next sleep parks real levels"
fi

# The interrupted cycle. A state file already holding the reader's real levels
# must not be overwritten with the zeros a half-finished cycle left on the
# hardware: that would lose the setting for good.
printf '0-0036 1500\n1-0036 700\n' >"/run/${POWER_FRONTLIGHT_STATE_NAME}"
echo 0 >"${fake}/backlight/0-0036/brightness"
echo 0 >"${fake}/backlight/1-0036/brightness"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_contains "an unfinished cycle's parked levels are kept" "${out}" \
	"an earlier cycle did not finish"
assert_eq "so the reader gets their real level back, not the zeros" "1500" \
	"$(cat "${fake}/backlight/0-0036/brightness")"
assert_eq "on both channels" "700" \
	"$(cat "${fake}/backlight/1-0036/brightness")"

heading "round 14o: the card goes, then the frame, then the light"

# The way up, on a device that has all three: a launcher to signal, a card on
# the glass and a frontlight to put back. The order is the round.
#
#   the request file, because a launcher that still finds one draws the card
#     again (docs/power/sleep.md 6);
#   the signal, which is the frame the reader is waiting for;
#   the light, WITH the frame rather than in front of it. Round 14k had it
#     first so the frame landed on a lit panel; stock brings the page and the
#     light back together, and a light that comes on over a sleeping face is a
#     device that looks awake before it is.
echo 812 >"${fake}/backlight/0-0036/brightness"
echo 200 >"${fake}/backlight/1-0036/brightness"
rm -f "/run/${POWER_FRONTLIGHT_STATE_NAME}"
: >"${fake}/log/launcher"
(exec -a "/usr/bin/${POWER_LAUNCHER_PROCESS}" /bin/sh "${fake}/bin/launcher-body") &
fake_launcher=$!
sleep 1
printf '%s\n' "${fake_launcher}" >"${fake}/log/pidof-answer"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"

clear_at="$(printf '%s\n' "${out}" | grep -n "remove /run/libra2-sleep-card" | cut -d: -f1)"
paint_at="$(printf '%s\n' "${out}" | grep -n "the launcher was told to repaint" | cut -d: -f1)"
light_at="$(printf '%s\n' "${out}" | grep -n "put the frontlight back from" | cut -d: -f1)"
if [ -n "${clear_at}" ] && [ -n "${paint_at}" ] && [ -n "${light_at}" ] &&
	[ "${clear_at}" -lt "${paint_at}" ] && [ "${paint_at}" -lt "${light_at}" ]; then
	pass "the wake clears the request, signals, and then puts the light back"
else
	fail "the way up is out of order: clear ${clear_at}, repaint ${paint_at}, light ${light_at}"
fi
assert_eq "and the levels still come back exactly" "812" \
	"$(cat "${fake}/backlight/0-0036/brightness")"
assert_eq "on both channels" "200" \
	"$(cat "${fake}/backlight/1-0036/brightness")"
# Neither file may survive, and the launcher's own handler is the check: it
# acks only when it finds the request file, so an ack here would mean the
# signal went out with the request still on disk.
if [ -e "/run/${POWER_SLEEP_CARD_ACK_NAME}" ] || [ -e "/run/${POWER_SLEEP_CARD_NAME}" ]; then
	fail "the launcher was signalled while the request file was still there"
else
	pass "and the request was gone before the signal, so nothing redrew the card"
fi

heading "round 14o: a frontlight already at the value is not written"

# BOTH CHANNELS ARE PARKED AT 0 ON THE WORKING READER, so the sleep's two
# writes and the wake's two writes are four conversations with the hardware
# about a number it already has, two of them on the way to the frame. A write
# that changes nothing is skipped, and pm says so rather than going quiet.
kill "${fake_launcher}" 2>/dev/null || true
wait "${fake_launcher}" 2>/dev/null || true
rm -f "${fake}/log/pidof-answer" "/run/${POWER_FRONTLIGHT_STATE_NAME}"
echo 0 >"${fake}/backlight/0-0036/brightness"
echo 0 >"${fake}/backlight/1-0036/brightness"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"

assert_eq "the sleep writes neither channel, and says so for both" "2" \
	"$(printf '%s\n' "${out}" | grep -c "so the sleep does not write it")"
assert_contains "naming the channel" "${out}" \
	"${fake}/backlight/0-0036/brightness is already 0"
assert_contains "and the other one" "${out}" \
	"${fake}/backlight/1-0036/brightness is already 0"
assert_not_contains "so no zero was written to a channel already at zero" \
	"${out}" "write '0' to ${fake}/backlight"
assert_eq "the wake writes neither channel either" "2" \
	"$(printf '%s\n' "${out}" | grep -c "so the wake does not write it")"
assert_contains "naming that channel too" "${out}" "0-0036 is already at 0"
assert_contains "and its pair" "${out}" "1-0036 is already at 0"
assert_eq "and the level is what it always was" "0" \
	"$(cat "${fake}/backlight/0-0036/brightness")"
assert_eq "on both channels" "0" \
	"$(cat "${fake}/backlight/1-0036/brightness")"
if [ -e "/run/${POWER_FRONTLIGHT_STATE_NAME}" ]; then
	fail "the parked levels outlived a cycle that wrote nothing"
else
	pass "and the state file is still cleared, so the next sleep parks afresh"
fi

# A level that is NOT the one on the hardware is still written, which is the
# other half of the same rule: this is a skip, not a refusal.
printf '0-0036 900\n1-0036 0\n' >"/run/${POWER_FRONTLIGHT_STATE_NAME}"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
assert_eq "the channel that differs is written" "900" \
	"$(cat "${fake}/backlight/0-0036/brightness")"
assert_contains "and the one that does not is skipped" "${out}" \
	"1-0036 is already at 0"
echo 0 >"${fake}/backlight/0-0036/brightness"
echo 0 >"${fake}/backlight/1-0036/brightness"

heading "round 14q: one pm at a time, and the lock says which"

# THE RACE, from the bench of 6 September 2026. A press inside a book is the
# launcher's sleep: the reader parks, the launcher runs pm, and the park
# releases the inhibitor hook, so the power key belongs to libra2-powerd again
# from that instant. A second press in the two seconds between the face and the
# write to /sys/power/state was a fresh short press to the daemon, which ran a
# second pm on top of the first: two suspend entries, two resumes, two restores
# and two gadget rebinds for one sleep.
#
# The lock is in /run rather than under ${fake}, because that is where pm joins
# it and the container has a /run of its own; the cleanup at the top of this
# file removes it.
PM_LOCK="/run/${POWER_PM_LOCK_NAME}"
logfile="${fake}/mnt/libra2-linux/log/power.log"
rm -f "${PM_LOCK}" "/run/${POWER_FRONTLIGHT_STATE_NAME}"
: >"${fake}/log/splash"

echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
status=$?
assert_eq "a normal run exits 0" "0" "${status}"
assert_eq "and it slept" "mem" "$(cat "${fake}/power/state")"
if [ -e "${PM_LOCK}" ]; then
	fail "a finished cycle left ${PM_LOCK} behind: $(cat "${PM_LOCK}")"
else
	pass "and the lock is gone the moment the cycle ends"
fi

# A SECOND PM, WITH THE LOCK HELD BY A LIVE PID. This test's own pid is the
# holder: it is a real process with a real /proc entry, which is exactly the
# question pm asks. Everything about the tree is recorded first, because the
# assertion is that NONE of it moved.
before_lines="$(wc -l <"${logfile}" | tr -d ' ')"
before_splash="$(wc -l <"${fake}/log/splash" | tr -d ' ')"
lock_line="$$ deep [   281.091]"
printf '%s\n' "${lock_line}" >"${PM_LOCK}"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
status=$?
assert_eq "a second pm exits 0, because the sleep it was asked for is on its way" \
	"0" "${status}"
assert_contains "and names the pid holding the lock" "${out}" \
	"a sleep is already on its way, pid $$"
assert_contains "and says it did nothing at all" "${out}" \
	"no face, no frontlight, no state write and no restore"
assert_eq "nothing was written to state" "freeze standby mem" \
	"$(cat "${fake}/power/state")"
assert_not_contains "no plan was printed" "${out}" "suspend plan"
assert_not_contains "no repaint was asked for" "${out}" "told to repaint"
assert_not_contains "and no face was asked for" "${out}" "sleep card"
assert_eq "the splash was not drawn either" "${before_splash}" \
	"$(wc -l <"${fake}/log/splash" | tr -d ' ')"
assert_eq "and the lock still belongs to the pm that holds it" "${lock_line}" \
	"$(cat "${PM_LOCK}")"

# ONE LINE IN THE LOG AND ONLY ONE, which is the whole of what a dropped sleep
# costs a reader of power.log.
after_lines="$(wc -l <"${logfile}" | tr -d ' ')"
assert_eq "the refusal is one line in the log and nothing else" "1" \
	"$((after_lines - before_lines))"
refusal="$(tail -n 1 "${logfile}")"
assert_contains "and it is stamped with the same clock as every other pm line" \
	"${refusal}" "${MONO_STAMP} pm: a sleep is already on its way, pid $$"
f2="$(awk '{print $2}' <<<"${refusal}")"
if [[ "${f2}" =~ ^-?[0-9]+$ ]]; then
	fail "the refusal has a number in field 2, like a battery reading: ${refusal}"
else
	pass "and it cannot be mistaken for a battery reading (field 2 is ${f2})"
fi

# A LOCK WHOSE PID IS DEAD IS TAKEN OVER. /run is a tmpfs and a lock cannot
# survive a reboot, but a pm killed mid-cycle leaves one, and a device that
# would not sleep again until somebody deleted a file by hand would be a worse
# fault than the one this closes.
dead="$(cat /proc/sys/kernel/pid_max 2>/dev/null || echo 4194304)"
if [ -d "/proc/${dead}" ]; then
	skip "pid ${dead} exists here, so there is no certainly-dead pid to test with"
else
	printf '%s standby [   100.000]\n' "${dead}" >"${PM_LOCK}"
	echo "freeze standby mem" >"${fake}/power/state"
	out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
	status=$?
	assert_eq "a stale lock does not stop a sleep" "0" "${status}"
	assert_contains "it is taken over, and said out loud" "${out}" \
		"was left behind by pid ${dead}, which is not running"
	assert_eq "and the sleep went ahead" "mem" "$(cat "${fake}/power/state")"
	if [ -e "${PM_LOCK}" ]; then
		fail "the taken-over lock was left behind again"
	else
		pass "and that cycle removed the lock it took over"
	fi
fi

# THE REFUSED ALARM, which is the one path that reaches the way up without a
# sleep. The lock is taken before preflight and released by the trap, so a
# cycle that refuses to sleep must not leave the device unable to sleep.
mv "${fake}/rtc1/since_epoch" "${fake}/rtc1/since_epoch.hidden"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend --wake-in 35 2>&1)"
status=$?
assert_ne "a scheduled wake with no clock to compute it from still refuses" "0" \
	"${status}"
if [ -e "${PM_LOCK}" ]; then
	fail "the refused scheduled wake left ${PM_LOCK} behind"
else
	pass "and the lock is released on that path too"
fi
mv "${fake}/rtc1/since_epoch.hidden" "${fake}/rtc1/since_epoch"

# And the state the kernel does not offer, which is refused in preflight,
# AFTER the lock has been taken.
echo "freeze" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
status=$?
assert_ne "a state this kernel does not offer is still refused" "0" "${status}"
if [ -e "${PM_LOCK}" ]; then
	fail "the refused preflight left ${PM_LOCK} behind"
else
	pass "and that path releases the lock as well"
fi
echo "freeze standby mem" >"${fake}/power/state"

# A DRY RUN TAKES NO LOCK, because it writes nothing, draws nothing and sleeps
# nothing: two of them racing is two plans printed.
printf 'nobody deep\n' >"${PM_LOCK}"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend --dry-run 2>&1)"
assert_eq "a dry run exits 0 with a lock file sitting there" "0" "$?"
assert_contains "and prints the plan anyway" "${out}" "write 'mem'"
assert_not_contains "without a word about the lock" "${out}" "already on its way"
assert_eq "and it did not touch the lock" "nobody deep" "$(cat "${PM_LOCK}")"
rm -f "${PM_LOCK}"

# A PM THAT IS KILLED MID-CYCLE STILL LETS GO, which is what the signal traps
# are for: a device that could not sleep again until somebody deleted a file by
# hand would be a worse fault than the race this closes.
#
# The cycle is held open by the sleep card: with a launcher to signal, pm waits
# up to POWER_SLEEP_CARD_WAIT_MS for an ack that this one will never write.
sleep 30 &
card_waiter=$!
printf '%s\n' "${card_waiter}" >"${fake}/log/pidof-answer"
rm -f "/run/${POWER_SLEEP_CARD_ACK_NAME}" "${PM_LOCK}"
echo "freeze standby mem" >"${fake}/power/state"
PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend >/dev/null 2>&1 &
pm_pid=$!
i=0
while [ "${i}" -lt 50 ] && [ ! -e "${PM_LOCK}" ]; do
	sleep 0.1
	i=$((i + 1))
done
if [ -e "${PM_LOCK}" ]; then
	pass "a running cycle holds the lock while it runs"
else
	fail "a running pm never took the lock"
fi
assert_eq "and the pid in it is the pm that took it" "${pm_pid}" \
	"$(awk '{print $1}' "${PM_LOCK}" 2>/dev/null)"
assert_eq "with the depth it is running" "deep" \
	"$(awk '{print $2}' "${PM_LOCK}" 2>/dev/null)"
stamp_in_lock="$(cut -d' ' -f3- "${PM_LOCK}" 2>/dev/null)"
assert_eq "and the monotonic instant it started at" "${MONO_STAMP}" \
	"${stamp_in_lock}"
kill -TERM "${pm_pid}" 2>/dev/null
wait "${pm_pid}" 2>/dev/null
if [ -e "${PM_LOCK}" ]; then
	fail "a pm killed mid-cycle left ${PM_LOCK} behind: $(cat "${PM_LOCK}")"
else
	pass "and a pm killed mid-cycle drops it on the way out"
fi
kill "${card_waiter}" 2>/dev/null || true
wait "${card_waiter}" 2>/dev/null || true
rm -f "${fake}/log/pidof-answer" "/run/${POWER_SLEEP_CARD_NAME}" \
	"/run/${POWER_SLEEP_CARD_ACK_NAME}" "/run/${POWER_FRONTLIGHT_STATE_NAME}"

# pm status, in the three states the lock has.
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" status 2>&1)"
assert_contains "pm status says the lock is free" "${out}" "sleep lock: free"
printf '%s\n' "${lock_line}" >"${PM_LOCK}"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" status 2>&1)"
assert_contains "and says who holds it when somebody does" "${out}" \
	"sleep lock: HELD by pid $$"
assert_contains "with the line the holder wrote" "${out}" "${lock_line}"
if [ ! -d "/proc/${dead}" ]; then
	printf '%s deep [   100.000]\n' "${dead}" >"${PM_LOCK}"
	out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" status 2>&1)"
	assert_contains "and calls a lock with no process behind it stale" "${out}" \
		"is stale"
	assert_contains "and says what happens to it next" "${out}" \
		"the next sleep takes it over"
fi
rm -f "${PM_LOCK}"

heading "round 14q: where the two seconds between the face and the sleep go"

# The stretch between the face and the write to /sys/power/state is both the
# window the race above lives in and the time the device stands awake wearing
# its sleeping face. Nothing in the log said which of the steps it was, so each
# one writes a line with its own duration now. NOTHING WAS REORDERED FOR IT:
# these assertions are about the sequence as it already runs.
: >"${logfile}"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend --wake-in 35 2>&1)"
assert_eq "the timed cycle still exits 0" "0" "$?"
teardown="$(grep "teardown step=" "${logfile}" || true)"

for s in world frontlight share calibre wifi alarm sync; do
	line="$(grep -m1 "teardown step=${s} " <<<"${teardown}" || true)"
	if [ -z "${line}" ]; then
		fail "no line for the ${s} step of the teardown"
		continue
	fi
	ms="$(sed -n 's/.*teardown step='"${s}"' ms=\([0-9][0-9]*\).*/\1/p' <<<"${line}")"
	if [ -n "${ms}" ]; then
		pass "the ${s} step is timed, and took ${ms} ms here"
	else
		fail "the ${s} step has no duration on it: ${line}"
	fi
done

all_line="$(grep -m1 "teardown step=all " <<<"${teardown}" || true)"
all_ms="$(sed -n 's/.*teardown step=all ms=\([0-9][0-9]*\).*/\1/p' <<<"${all_line}")"
if [ -n "${all_ms}" ]; then
	pass "and the whole stretch is one line of its own, ${all_ms} ms here"
else
	fail "there is no line for the whole stretch: ${all_line:-none}"
fi
assert_contains "which carries the face this cycle put on the glass" "${all_line}" \
	"face="

# The order they are written in is the order they run in, which is what makes
# the numbers add up to the stretch rather than to nothing.
order="$(sed -n 's/.*teardown step=\([a-z_]*\) .*/\1/p' <<<"${teardown}" | tr '\n' ' ')"
assert_eq "the steps are logged in the order the sequence performs them" \
	"world frontlight share calibre wifi alarm sync all " "${order}"

# Every one of them is stamped like every other pm line, because the point of
# the numbers is that they subtract against the launcher's own log.
badstamp=""
while IFS= read -r l; do
	[ -n "${l}" ] || continue
	case "${l}" in
	????-??-??T??:??:??" ${MONO_STAMP} teardown step="*) ;;
	*) badstamp="${l}" ;;
	esac
done <<<"${teardown}"
if [ -z "${badstamp}" ]; then
	pass "every teardown line is the date, then the stamp, then the words"
else
	fail "a teardown line is not stamped like the others: ${badstamp}"
fi

# And the grammar of the log holds: key=value after the words, and nothing
# with a number in field 2.
badfield=""
while IFS= read -r l; do
	[ -n "${l}" ] || continue
	rest="${l#* }"
	rest="${rest#*] }"
	rest="${rest#* }"
	for f in ${rest}; do
		case "${f}" in
		*=*) ;;
		*) badfield="${l}" ;;
		esac
	done
done <<<"${teardown}"
if [ -z "${badfield}" ]; then
	pass "and every field after the word teardown is key=value"
else
	fail "a teardown line has a field that is not key=value: ${badfield}"
fi

# The state-extended flag is off by default, so its step only exists when the
# flag is asked for. Both halves are the assertion.
assert_not_contains "no state-extended step when the flag is off" "${teardown}" \
	"step=state_extended"
printf 'use_state_extended = yes\n' >"${fake}/mnt/libra2-linux/power.conf"
: >"${logfile}"
echo "freeze standby mem" >"${fake}/power/state"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend 2>&1)"
rm -f "${fake}/mnt/libra2-linux/power.conf"
assert_contains "and one when it is asked for" "$(cat "${logfile}")" \
	"teardown step=state_extended ms="
echo 0 >"${fake}/power/state-extended"

# THE ARITHMETIC ITSELF, against readings this fixture cannot produce.
#
# /proc/timer_list here is a fixed file, on purpose: every stamp in this suite
# is an exact string because of it. The price is that every duration measured
# above comes out 0 ms, so the sums that matter - a step that crosses a second,
# a device up for fifty days, and milliseconds that look like octal - are run
# against the fenced block instead, the way the wake attribution is.
tear="${fake}/tear.sh"
sed -n '/# --- TEARDOWN-ARITHMETIC BEGIN ---/,/# --- TEARDOWN-ARITHMETIC END ---/p' \
	"${PM}" >"${tear}"
if [ ! -s "${tear}" ]; then
	fail "pm has no TEARDOWN-ARITHMETIC fence: the sums cannot be tested"
else
	pass "the teardown arithmetic lifts out of pm between its markers"
fi
for outsider in mono_now say log_event step read_first_line; do
	if grep -qE "^[[:space:]]*${outsider}[[:space:]]*$" "${tear}"; then
		fail "the fenced block calls ${outsider}, which is defined outside it"
	else
		pass "the fenced arithmetic does not call ${outsider}"
	fi
done
if grep -qE '(^|[^A-Za-z_])(cat|head|tail|grep|sed|awk|date)[[:space:]]' "${tear}"; then
	fail "the fenced arithmetic runs an external command"
else
	pass "and it forks for nothing, which is why it can run between steps"
fi

tear_says() {
	printf '. "%s"\ntear_diff "$1" "$2" "$3" "$4"\nprintf "%%s" "${TEAR_MS}"\n' \
		"${tear}" >"${fake}/tear-run.sh"
	busybox sh "${fake}/tear-run.sh" "$1" "$2" "$3" "$4" 2>&1
}

assert_eq "46 milliseconds inside one second" "46" \
	"$(tear_says 281 091 281 137)"
# The one that would have been octal. 091 and 008 are not valid octal, and a
# shell that took them as octal would print an error and answer nothing.
assert_eq "milliseconds with a leading zero are decimal, not octal" "1" \
	"$(tear_says 0 008 0 009)"
assert_eq "and a whole field of zeros is zero" "500" \
	"$(tear_says 10 000 10 500)"
# The carry, which is the reason the seconds are subtracted before the
# milliseconds are.
assert_eq "a step that crosses a second" "200" \
	"$(tear_says 281 900 282 100)"
assert_eq "and one that crosses several" "2500" \
	"$(tear_says 100 000 102 500)"
assert_eq "the two seconds the round is about" "2035" \
	"$(tear_says 151 107 153 142)"
# A device up for fifty days has more milliseconds of uptime than a 32-bit int
# holds, which is why neither reading is turned into one.
assert_eq "an uptime past the width of an int still measures a step" "1000" \
	"$(tear_says 4294967 000 4294968 000)"
assert_eq "and the difference is the step, not the uptime" "120" \
	"$(tear_says 4294967 880 4294968 000)"
# The boot clock counts time asleep, so its readings can go backwards against
# a monotonic one taken earlier in the same cycle. Zero is the smaller lie.
assert_eq "a reading that went backwards is zero, not a negative duration" "0" \
	"$(tear_says 300 000 299 000)"

# A dry run performs no step, so it times none: every number would be a zero
# that looked like a measurement.
: >"${logfile}"
out="$(PATH="${fake}/bin:${PATH}" busybox sh "${PM}" suspend --dry-run 2>&1)"
assert_not_contains "a dry run prints no teardown timings" "${out}" "teardown step="
if [ -s "${logfile}" ]; then
	fail "a dry run wrote to the power log: $(cat "${logfile}")"
else
	pass "and writes none to the log, because it performed no step"
fi

heading "the documentation says what was built"

assert_contains "README links the maintenance guide" "$(cat "${REPO}/README.md")" "docs/device-maintenance.md"
maintenance="$(cat "${REPO}/docs/device-maintenance.md")"
for term in libra2-linux/power.conf inhibit current_now 'pm suspend' 'battery -r' power.log 'power button' --standby since_epoch udhcpd; do
    assert_contains "maintenance guide documents ${term}" "${maintenance}" "${term}"
done

dev="$(cat "${REPO}/DEVIATIONS.md")"
assert_contains "DEVIATIONS covers round 2b" "${dev}" "Round 2b"
assert_contains "and the hook file blocking the button too" "${dev}" \
	"nosuspend"
assert_contains "and the unverified current and voltage units" "${dev}" \
	"power_supply"
assert_contains "DEVIATIONS records the KOReader divergence" "${dev}" \
	"state-extended"
assert_contains "and that the field test rewrote the sleep design" "${dev}" \
	"Addendum B"
assert_contains "and the rtc1 epoch" "${dev}" "since_epoch"
assert_contains "and the new DHCP server" "${dev}" "udhcpd"

# Round 14's investigation. The point of the document is that it says what was
# READ rather than what was assumed, so what is asserted here is the presence
# of the answers a builder would come looking for, not prose.
sleepdoc="$(cat "${REPO}/docs/power/sleep.md" 2>/dev/null || true)"
assert_ne "docs/power/sleep.md exists" "" "${sleepdoc}"
assert_contains "it answers whether CONFIG_SUSPEND is set" "${sleepdoc}" \
	"CONFIG_SUSPEND"
assert_contains "and what /sys/power/state will offer" "${sleepdoc}" \
	"freeze standby mem"
assert_contains "and what the EPDC does on resume, which is the visible one" \
	"${sleepdoc}" "mxc_epdc_pm_resume"
assert_contains "and where the hall sensor is" "${sleepdoc}" "gpio4 23"
assert_contains "and that the cover is already in the device tree" \
	"${sleepdoc}" "SW_LID"
assert_contains "and what stock measured" "${sleepdoc}" "power button"
assert_contains "and the lines round 14b should consider" "${sleepdoc}" \
	"CONFIG_PM_ADVANCED_DEBUG=y"
assert_contains "and what must not be added" "${sleepdoc}" \
	"CONFIG_PM_WAKELOCKS"
assert_contains "and what only the bench can answer" "${sleepdoc}" \
	"only the bench can answer"
assert_contains "and what the launcher still owes the sleep card" "${sleepdoc}" \
	"libra2-sleep-card-drawn"
assert_contains "and the clock across a power off" "${sleepdoc}" \
	"CONFIG_RTC_HCTOSYS_DEVICE"

# Round 14h: the cable, and what turning its wake off costs.
assert_contains "the doc records the interrupt the cable woke it on" \
	"${sleepdoc}" "pm_wakeup_irq"
assert_contains "and the counter that moved with it" "${sleepdoc}" \
	"bd71828-pwr-dcin-out"
assert_contains "and says plainly what the fix costs" "${sleepdoc}" \
	"charges without waking"
assert_contains "and when the cable is noticed instead" "${sleepdoc}" \
	"noticed the next time the device wakes"
assert_contains "and it carries the attribution table" "${sleepdoc}" \
	"wake=cable"

# And the ruling that arrived from the bench mid-round: stock does the same, so
# the default follows it and the switch is a setting rather than a fix.
assert_contains "the doc says stock wakes on the cable too" "${sleepdoc}" \
	"stock Libra 2 was tested on the same bench and wakes"
assert_contains "and names the setting that decides it" "${sleepdoc}" \
	"cable_wakes"
assert_contains "and says which program reads it" "${sleepdoc}" \
	"read by \`S45libra2-power\` and by nothing else"
assert_contains "and that reload does not pick it up" "${sleepdoc}" \
	"reload\` does not pick a"
assert_contains "and it records the follow-up this round did not take" \
	"${sleepdoc}" "A follow-up this round did not take"
assert_contains "which is a daemon change and says so" "${sleepdoc}" \
	"a version bump and a rootfs rebuild"

# docs/apps.md 7c is the launcher's contract for power.conf, so the third key
# has to be there too or a page would rewrite the file without knowing it.
appsdoc="$(cat "${REPO}/docs/apps.md" 2>/dev/null || true)"
assert_contains "apps.md 7c documents cable_wakes" "${appsdoc}" \
	"| \`cable_wakes\` |"
assert_contains "and says the daemon never reads it" "${appsdoc}" \
	"does not pick it up"
assert_contains "and that its dump does not carry it either" "${appsdoc}" \
	"does not print it either"

# The example is what a reader actually opens, so the key has to be in it, and
# commented out like every other line.
assert_contains "the example documents cable_wakes" "${template}" "#cable_wakes ="
assert_contains "and says the default is what stock does" "${template}" \
	"The default is yes because that is what a stock Libra 2 does"
assert_contains "and how to apply a change to it" "${template}" \
	"/etc/init.d/S45libra2-power restart"

# The probe, which is the instrument the round is judged with.
probe="$(cat "${REPO}/tools/sleep-probe.sh" 2>/dev/null || true)"
assert_ne "tools/sleep-probe.sh exists" "" "${probe}"
assert_contains "it records the idle current before" "${probe}" "current_now"
assert_contains "it checks whether the panel kept its image" "${probe}" \
	"md5sum"
assert_contains "and it says plainly that it cannot measure a suspended current" \
	"${probe}" "needs a meter on the battery leads"
if [ -x "${REPO}/tools/sleep-probe.sh" ]; then
	pass "and it is executable"
else
	fail "tools/sleep-probe.sh is not executable"
fi

# Round 85's sampler: the gauge is judged off the cable, where there is no
# ssh, so the instrument is a nohup loop on the device writing one line a
# second to the card. Its shape is pinned here: what it reads, how it reads
# it (cat 2>/dev/null, because half the fields read ENODATA at times) and
# what it never touches.
heading "the gauge sampler"
sampler="$(cat "${REPO}/tools/gauge-sampler.sh" 2>/dev/null || true)"
assert_ne "tools/gauge-sampler.sh exists" "" "${sampler}"
if [ -x "${REPO}/tools/gauge-sampler.sh" ]; then
	pass "and it is executable"
else
	fail "tools/gauge-sampler.sh is not executable"
fi
assert_contains "it is busybox sh" "$(head -1 "${REPO}/tools/gauge-sampler.sh" 2>/dev/null)" "#!/bin/sh"
assert_contains "it writes under the card's log/gauge" "${sampler}" \
	"out=/mnt/onboard/libra2-linux/log/gauge"
assert_contains "it is run under nohup" "${sampler}" "nohup sh /mnt/onboard/libra2-linux/tools/gauge-sampler.sh"
assert_contains "every field is read with cat 2>/dev/null" "${sampler}" \
	'cat "$battery/$1" 2>/dev/null'
for f in capacity capacity_level charge_now charge_full charge_counter \
	current_now voltage_now status time_to_empty_avg; do
	assert_contains "it reads ${f}" "${sampler}" "\$(field ${f})"
done
assert_contains "the columns are named in the record" "${sampler}" \
	"columns: stamp uptime capacity capacity_level charge_now charge_full charge_counter current_now voltage_now status time_to_empty_avg"
# The comment block says what it does not do, so the negatives are checked
# against the code alone.
sampler_code="$(grep -v '^[[:space:]]*#' "${REPO}/tools/gauge-sampler.sh" 2>/dev/null || true)"
assert_not_contains "it never writes to sysfs" "${sampler_code}" "> /sys"
assert_not_contains "and never reads debugfs" "${sampler_code}" "debug/regmap"
assert_not_contains "and never copies dmesg" "${sampler_code}" "dmesg"
assert_contains "it finds the pack by type, like the probe" "${sampler}" \
	'[ "$(cat "$d/type" 2>/dev/null)" = "Battery" ]'
assert_contains "--stop ends a running sampler" "${sampler}" "stopfile=/tmp/gauge-sampler.stop"
assert_contains "and a dry run writes nothing" "${sampler}" "--dry-run"

heading "round 85: tools/bench-powerd.sh puts the userspace half on the bench"

# The critic's item 2: powerd, S45 and layout.conf had no bench push, so
# criterion 5, the gate in criterion 3 and gauge.state were unprovable
# without a release image. The tool compiles powerd with the rootfs build's
# own musl toolchain on the Max (the device has no dynamic loader, so a
# Debian glibc binary would not even exec), backs the three files up on the
# card, pushes them, restarts the daemon and checks ps for -G. Its dry run
# never contacts the device, which is what lets it run here.
BENCH_POWERD="${REPO}/tools/bench-powerd.sh"
BUILD_POWERD="${REPO}/scripts/in-container/build-powerd-bench.sh"
bench_powerd="$(cat "${BENCH_POWERD}" 2>/dev/null || true)"
assert_ne "tools/bench-powerd.sh exists" "" "${bench_powerd}"
if [ -x "${BENCH_POWERD}" ]; then
	pass "and it is executable"
else
	fail "tools/bench-powerd.sh is not executable"
fi
assert_contains "it is plain sh like the other bench tools" \
	"$(head -1 "${BENCH_POWERD}" 2>/dev/null)" "#!/bin/sh"
assert_contains "it pushes the daemon where the .mk installs it" "${bench_powerd}" \
	"/usr/sbin/libra2-powerd|755"
assert_contains "S45 where the overlay puts it" "${bench_powerd}" \
	"/etc/init.d/S45libra2-power|755"
assert_contains "and layout.conf where post-build.sh puts it" "${bench_powerd}" \
	"/etc/libra2-linux/layout.conf|644"
assert_contains "the card's paths come from the layout.conf being pushed" "${bench_powerd}" \
	'. "$here/layout.conf"'
assert_contains "the backup goes to the card first" "${bench_powerd}" \
	'backup_root="${card}/backup-powerd"'
assert_contains "and a copy that does not read back stops the push" "${bench_powerd}" \
	"nothing written, stopping"
assert_contains "a layout.conf that drops a key refuses the push" "${bench_powerd}" \
	"--force-layout"
assert_contains "the daemon is checked for -G on its command line" "${bench_powerd}" \
	'*" -G $gauge_state"*)'
assert_contains "and S45's gauge line is looked for in the power log" "${bench_powerd}" \
	'*"libra2-power: gauge:"*)'
assert_contains "the reboot is opt-in" "${bench_powerd}" "--restart) restart=yes"
assert_contains "the binary is refused unless file calls it static ARM" "${bench_powerd}" \
	'*ARM*"statically linked"*)'

build_powerd="$(cat "${BUILD_POWERD}" 2>/dev/null || true)"
assert_ne "scripts/in-container/build-powerd-bench.sh exists" "" "${build_powerd}"
assert_contains "the build uses Buildroot's own toolchain output" "${build_powerd}" \
	"br=/build/buildroot"
assert_contains "and asks Buildroot for the package's flags rather than copying them" \
	"${build_powerd}" 'printvars'
assert_contains "with -static said twice, like the .mk" "${build_powerd}" \
	'CFLAGS="${cflags} -static"'
assert_contains "and LDFLAGS the same" "${build_powerd}" 'LDFLAGS="${ldflags} -static"'
assert_contains "the version carries the bench suffix so -V tells the builds apart" \
	"${build_powerd}" 'version="${pkgver}${suffix}"'
assert_contains "it is compiled outside the working copy" "${build_powerd}" \
	"work=/build/bench-powerd"
assert_contains "and the result is refused unless static ARM" "${build_powerd}" \
	'*ARM*"statically linked"*)'
assert_contains "the binary comes back to out/powerd" "${build_powerd}" "out=/out/powerd"

# The dry run, against a host nothing answers at: a tool that tried ssh
# would fail here, so a clean exit is the proof it never does.
fixture_dir="$(mktemp -d)"
printf 'not an elf\n' >"${fixture_dir}/text"
out="$(LIBRA2_HOST=root@invalid.invalid LIBRA2_KEY=/nonexistent \
	"${BENCH_POWERD}" --dry-run --no-build "${fixture_dir}/text" 2>&1)"
status=$?
assert_ne "a file that is not a static ARM executable is refused" 0 "${status}"
assert_contains "and told why" "${out}" "not a statically linked ARM executable"

arm_gcc=/build/buildroot/host/bin/arm-buildroot-linux-musleabihf-gcc
fixture=""
if [ -x "${arm_gcc}" ]; then
	printf 'int main(void) { return 0; }\n' >"${fixture_dir}/t.c"
	if "${arm_gcc}" -static -o "${fixture_dir}/arm" "${fixture_dir}/t.c" 2>/dev/null; then
		fixture="${fixture_dir}/arm"
	fi
fi
if [ -z "${fixture}" ] && [ -s "${OUT}/powerd/libra2-powerd" ]; then
	fixture="${OUT}/powerd/libra2-powerd"
fi
if [ -z "${fixture}" ]; then
	skip "no static ARM binary to rehearse the dry run with (no Buildroot toolchain in /build and no out/powerd/libra2-powerd)"
else
	out="$(LIBRA2_HOST=root@invalid.invalid LIBRA2_KEY=/nonexistent \
		"${BENCH_POWERD}" --dry-run --no-build --sampler "${fixture}" 2>&1)"
	status=$?
	assert_eq "the dry run succeeds with no device in reach, so it never touched one" 0 "${status}"
	assert_contains "it names the daemon's destination" "${out}" \
		"-> /usr/sbin/libra2-powerd (mode 755)"
	assert_contains "S45's" "${out}" "-> /etc/init.d/S45libra2-power (mode 755)"
	assert_contains "layout.conf's" "${out}" "-> /etc/libra2-linux/layout.conf (mode 644)"
	assert_contains "and the sampler's on the card with --sampler" "${out}" \
		"-> /mnt/onboard/libra2-linux/tools/gauge-sampler.sh (mode 755)"
	assert_contains "the backup directory on the card" "${out}" \
		"/mnt/onboard/libra2-linux/backup-powerd/"
	assert_contains "and the restore recipe" "${out}" "chmod 755 the two executables"
	assert_contains "the -G check names gauge.state from layout.conf" "${out}" \
		"-G /mnt/onboard/libra2-linux/gauge.state"
	assert_contains "and the log it reads is power.log from layout.conf" "${out}" \
		"/mnt/onboard/libra2-linux/log/power.log"
	assert_contains "without --restart the daemon is restarted through S45" "${out}" \
		"/etc/init.d/S45libra2-power restart (no reboot; --restart reboots)"
	assert_contains "and it says what it did not do" "${out}" \
		"dry run, nothing written and the device not contacted"
	out="$(LIBRA2_HOST=root@invalid.invalid LIBRA2_KEY=/nonexistent \
		"${BENCH_POWERD}" --dry-run --no-build --restart "${fixture}" 2>&1)"
	assert_contains "with --restart the device reboots and is waited for" "${out}" \
		"sync; reboot, and wait for the unit to answer again"
fi
rm -rf "${fixture_dir}"

heading "round 97: the stale-hook sweep reads the pid a marked hook starts with"

# The reader's hook is "<pid> transparent-idle" since round 97. S45's sweep
# must still find the pid in it, or a dead reader's hook would survive a
# service restart. Lifted out and run in busybox against a fake /proc.
shdir="$(mktemp -d)"
awk '/^clear_stale_inhibit\(\) \{/,/^\}/' "${S45}" >"${shdir}/sweep.sh"
if [ -s "${shdir}/sweep.sh" ]; then
	pass "the stale-hook sweep lifts out of S45"
else
	fail "S45 has no clear_stale_inhibit to test"
fi
mkdir -p "${shdir}/proc/4242"
cat >"${shdir}/run.sh" <<EOF
say() { printf '%s\n' "\$*"; }
. "${shdir}/sweep.sh"
INHIBIT_FILE="${shdir}/hook"
POWER_PROC_DIR="${shdir}/proc"
clear_stale_inhibit
if [ -e "${shdir}/hook" ]; then echo kept; else echo gone; fi
EOF
sh_run() { busybox sh "${shdir}/run.sh" 2>&1 | tail -1; }
printf '4243 transparent-idle\n' >"${shdir}/hook"
assert_eq "a dead reader's marked hook is swept" "gone" "$(sh_run)"
printf '4242 transparent-idle\n' >"${shdir}/hook"
assert_eq "a live reader's marked hook is kept" "kept" "$(sh_run)"
printf '4243\n' >"${shdir}/hook"
assert_eq "a dead holder's plain pid is swept, as before" "gone" "$(sh_run)"
: >"${shdir}/hook"
assert_eq "an empty hook is somebody's by convention and kept" "kept" "$(sh_run)"
printf 'transparent-idle\n' >"${shdir}/hook"
assert_eq "and so is a word with no pid in front of it" "kept" "$(sh_run)"
rm -rf "${shdir}"

finish

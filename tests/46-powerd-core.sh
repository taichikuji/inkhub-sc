#!/usr/bin/env bash
#
# Round 2b: the libra2-powerd decision core, on the build host.
#
# This is where most of the power management test value is. The daemon's
# interesting half - the event parser, the idle clock, the button debounce, the
# resume settle window, the inhibit rules, the battery latches and both config
# parsers - has no I/O in it, so all of it runs here against synthetic 16-byte
# input_event streams and a sysfs tree built in a temporary directory. No
# device, no battery, no power button.
#
# The C test prints one "ok NAME" or "not ok NAME" per assertion; this turns
# each into a line of the suite's own so a failure names itself.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WORK=/tmp/libra2-powerd-test

heading "what is tested here is what goes in the image"

# The whole argument of this file rests on the host build being the same source
# as the ARM one. If build.sh ever pointed somewhere else, every assertion
# below would be about a copy.
build_sh="$(cat "${REPO}/tests/powerd/build.sh")"
# Matching literal script text, so the single quotes are the point.
# shellcheck disable=SC2016
assert_contains "the host build compiles the package's own source" "${build_sh}" \
	'src="${repo}/br2-external/package/libra2-powerd/src"'
for f in powerd_core.c powerd_sysfs.c; do
	assert_contains "and specifically ${f}" "${build_sh}" "\${src}/${f}"
done

heading "the core compiles clean"

buildlog="$(mktemp)"
if bin="$(bash "${REPO}/tests/powerd/build.sh" "${REPO}" "${WORK}" 2>"${buildlog}")"; then
	pass "powerd_core.c and powerd_sysfs.c build with -Wall -Wextra -Werror"
	if [ -s "${buildlog}" ]; then
		fail "the build printed something, and -Werror means it should not have"
		sed 's/^/          /' "${buildlog}"
	else
		pass "and printed nothing at all"
	fi
else
	fail "the powerd core would not compile"
	sed 's/^/          /' "${buildlog}"
	rm -f "${buildlog}"
	finish
	exit
fi
rm -f "${buildlog}"

assert_ok "reader sleep deadline publication" "${WORK}/test_deadline"

heading "the unit tests"

out="$("${bin}" 2>&1)"
status=$?

not_ok=0
seen=0
while IFS= read -r line; do
	case "${line}" in
	"ok "*)
		pass "${line#ok }"
		seen=$((seen + 1))
		;;
	"not ok "*)
		fail "${line#not ok }"
		not_ok=$((not_ok + 1))
		seen=$((seen + 1))
		;;
	"#"*) printf '        %s\n' "${line}" ;;
	*) printf '          %s\n' "${line}" ;;
	esac
done <<<"${out}"

# A binary that dies halfway through would otherwise look like a short but
# clean run.
summary="$(grep -oE '^# [0-9]+ assertions' <<<"${out}" | head -1)"
claimed="$(sed -E 's/^# ([0-9]+) assertions/\1/' <<<"${summary:-# 0 assertions}")"
assert_eq "every assertion the binary claims to have run was reported" \
	"${claimed}" "${seen}"

if [ "${status}" -ne 0 ] && [ "${not_ok}" -eq 0 ]; then
	fail "the unit test binary exited ${status} without failing an assertion, so it died partway"
elif [ "${status}" -eq 0 ]; then
	pass "the unit test binary exited 0"
fi

heading "the daemon's own source says what it assumes"

core_h="$(cat "${REPO}/br2-external/package/libra2-powerd/src/powerd_core.h")"
core_c="$(cat "${REPO}/br2-external/package/libra2-powerd/src/powerd_core.c")"
daemon_c="$(cat "${REPO}/br2-external/package/libra2-powerd/src/powerd.c")"
sysfs_c="$(cat "${REPO}/br2-external/package/libra2-powerd/src/powerd_sysfs.c")"
sysfs_h="$(cat "${REPO}/br2-external/package/libra2-powerd/src/powerd_sysfs.h")"

# The 16-byte input_event is the one assumption here that hardware can
# contradict, so it is measured, stated, and never taken from a header: the
# host that runs these tests has a 24-byte one.
assert_contains "the wire size is a named constant" "${core_h}" \
	"#define PD_EVENT_WIRE_SIZE 16"
assert_contains "and it says it was measured" "${core_h}" "MEASURED"
# The header NAMES linux/input.h in the comment that explains why it does not
# include it, so this looks for the directive rather than the words.
if grep -qE '^[[:space:]]*#[[:space:]]*include[[:space:]]*<linux/input' \
	"${REPO}/br2-external/package/libra2-powerd/src/powerd_core.h" \
	"${REPO}/br2-external/package/libra2-powerd/src/powerd_core.c"; then
	fail "the core includes the kernel's input header, so the host tests would be testing a 24-byte struct"
else
	pass "the core never includes the kernel's input header"
fi
assert_contains "and it says why not" "${core_h}" "The host that runs the unit tests is 64-bit"
assert_contains "KEY_POWER is 116, as measured" "${core_h}" "#define PD_KEY_POWER 116"

# A read that lands mid-event is legal and the core carries the tail over, so a
# length that is not a multiple of the wire size proves nothing on its own. A
# tail still unfinished a whole poll interval later does, because the rest of a
# real event arrives in microseconds. That is what the daemon watches for.
assert_contains "an unfinished tail across two polls is reported" "${daemon_c}" \
	"stuck_polls == 2"
assert_contains "and the message explains what it means" "${daemon_c}" \
	"may not be the 16 bytes this build assumes"
assert_contains "an event type outside the kernel's range is reported too" \
	"${daemon_c}" "implausible_events"

# The core is pure. If any of these ever appear in it, the host tests stop
# proving what they claim to prove.
for forbidden in "open(" "fopen(" "read(" "clock_gettime" "fork(" "system("; do
	if grep -qF "${forbidden}" <<<"${core_c}"; then
		fail "powerd_core.c calls ${forbidden} - the core is supposed to have no I/O in it"
	else
		pass "powerd_core.c does not call ${forbidden}"
	fi
done

heading "the two idle timers, and where their numbers come from"

# The defaults live in two files on purpose - layout.conf so the system's own
# source of truth says what the device does with no power.conf, and
# pd_config_defaults so a daemon run by hand does the same thing - and the only
# thing that keeps two copies honest is a test that reads both.
# shellcheck source=/dev/null
. "${REPO}/layout.conf"

assert_eq "layout.conf says the device sleeps after ten minutes" "10" \
	"${POWER_SLEEP_AFTER_MINUTES}"
assert_eq "and powers off after sixty" "60" "${POWER_POWEROFF_AFTER_MINUTES}"
assert_contains "and the daemon's own default is the same number" "${core_c}" \
	"cfg->idle_minutes = ${POWER_SLEEP_AFTER_MINUTES};"
assert_contains "for the power-off timer too" "${core_c}" \
	"cfg->power_off_minutes = ${POWER_POWEROFF_AFTER_MINUTES};"

# Stock's own Energy saving page is not the source of either number and the
# tree says so rather than implying otherwise: it is named on the Settings root
# in the reference photographs and the page itself was never shot.
assert_contains "layout.conf says stock's page is not where the numbers came from" \
	"$(cat "${REPO}/layout.conf")" "the page itself was never photographed"

# The marker the daemon watches is libra2-usb's own file, joined from that
# helper's two keys. A rename there has to reach the daemon, and this is what
# fails if it does not.
assert_contains "the daemon's default marker is the one libra2-usb leaves" \
	"${sysfs_c}" "\"${USB_SHARE_RUN_DIR}/${USB_SHARE_SYSLOG_MARKER}\""
s45="$(cat "${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S45libra2-power")"
# Matching the script's literal text, so the single quotes are the point.
# shellcheck disable=SC2016
assert_contains "and the init script passes it from those same two keys" "${s45}" \
	'USB_SHARE_MARKER="${USB_SHARE_RUN_DIR}/${USB_SHARE_SYSLOG_MARKER}"'
# shellcheck disable=SC2016
assert_contains "with -U, which is how the daemon is told" "${s45}" \
	'-U "${USB_SHARE_MARKER}"'

heading "round 14q: the lock is read before anything else a sleep does"

# THE RULE: a sleep already on its way is not started a second time, and the
# question is asked BEFORE the line that announces this one and before the
# fork. A press that is dropped did not suspend anything, and "suspending,
# reason button" over the top of it would be a sentence the log has to take
# back.
check_at="$(grep -n "lock_holder = pd_pm_lock_holder" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
say_at="$(grep -n 'say("suspending, reason %s"' <<<"${daemon_c}" | head -1 | cut -d: -f1)"
exec_at="$(grep -n "rc = run_command(argv, opts->dry_run)" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
if [ -n "${check_at}" ] && [ -n "${say_at}" ] && [ "${check_at}" -lt "${say_at}" ]; then
	pass "the lock is read before the daemon says it is suspending"
else
	fail "the lock check is not in front of the announcement: check ${check_at:-none}, say ${say_at:-none}"
fi
if [ -n "${check_at}" ] && [ -n "${exec_at}" ] && [ "${check_at}" -lt "${exec_at}" ]; then
	pass "and before the fork, so a dropped press costs a read and nothing else"
else
	fail "the lock check is not in front of the exec: check ${check_at:-none}, exec ${exec_at:-none}"
fi

# ONE CHECK FOR ALL FOUR REASONS. do_suspend is the only thing that runs pm,
# and the check is at the top of it, so the press, the cover, the idle timer
# and the verb are covered by construction rather than by four copies of one
# rule that could come to disagree.
assert_eq "there is exactly one place that runs pm" "1" \
	"$(grep -c "rc = run_command(argv, opts->dry_run)" <<<"${daemon_c}")"
assert_eq "and exactly one lock check in front of it" "1" \
	"$(grep -c "= pd_pm_lock_holder(" <<<"${daemon_c}")"
assert_contains "the dropped line names the reason it dropped" "${daemon_c}" \
	"so this %s is dropped"

# THE DAEMON READS THAT FILE AND NEVER WRITES IT. It is pm's: taken with O_EXCL
# before the first thing a sleep does and removed on every path out of one, and
# two writers of one lock is how a lock ends up held by nobody.
writes="$(grep -nE "pm_lock" "${REPO}/br2-external/package/libra2-powerd/src"/*.c |
	grep -E "unlink|fopen|creat|O_CREAT|O_WRONLY|remove\(" || true)"
if [ -z "${writes}" ]; then
	pass "nothing in the daemon opens the lock for writing or removes it"
else
	fail "the daemon writes pm's lock: ${writes}"
fi

# One source of truth for where it lives: layout.conf joins the name to /run
# and the compiled-in default is only for a daemon run by hand, so a rename
# there has to reach this line.
assert_contains "the daemon's default lock path is layout.conf's own name" \
	"${sysfs_c}" "\"/run/${POWER_PM_LOCK_NAME}\""
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "and the init script passes it rather than trusting the default" \
	"${s45}" '-k "${PM_LOCK_FILE}"'

heading "round 14q part 2: the window opens on every resume the daemon can see"

# THE FAULT, from the bench of 6 September 2026. A book's sleep ended at
# 198.728; the release of the press that had ended it reached this daemon at
# 198.791, was read as a fresh short press, and a second "pm suspend" started
# at 198.815. Round 14l's clock-gap notice never fired.
#
# IT WAS THE THRESHOLD AND NOT THE ORDER. The notice has run in front of the
# events of its own pass since round 14l, which the bench build carried, so the
# only gate left between the reading and the window was PD_FOREIGN_SLEEP_MS.
# Half a second is a number a short sleep can duck under, and a suspend is a
# suspend: the gap is now acted on whenever it grew at all.
#
# The NAME survives in prose, because the header has to say what was taken away
# and why; what must not survive is a definition or a use of it, so the
# continuation lines of block comments are dropped before looking.
threshold="$(grep -rn "PD_FOREIGN_SLEEP_MS" \
	"${REPO}/br2-external/package/libra2-powerd/src" |
	grep -vE ':[[:space:]]*\*' || true)"
if [ -z "${threshold}" ]; then
	pass "there is no threshold left between a measured sleep and the window"
else
	fail "a foreign-sleep threshold is still in the source: ${threshold}"
fi

# The daemon bounds the sampling interval; the core rejects small rounding
# errors and never lowers its baseline when a sample is delayed.
boot_at="$(grep -n "boot = boot_ms();" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
mono_at="$(grep -n '\*mono_out = now_ms();' <<<"${daemon_c}" | head -1 | cut -d: -f1)"
if [ -n "${boot_at}" ] && [ -n "${mono_at}" ] && [ "${boot_at}" -lt "${mono_at}" ]; then
	pass "the boot clock is read before the monotonic one, so a slow read shrinks the gap"
else
	fail "read_clocks does not take the boot clock first: boot ${boot_at:-none}, monotonic ${mono_at:-none}"
fi
assert_eq "and there is one place that reads the pair" "1" \
	"$(grep -c "^static int read_clocks(" <<<"${daemon_c}")"
assert_contains "the core tolerates sampling noise" "${core_c}" "if (slept <= 10)"

# BOTH NOTICES RUN BEFORE THE EVENTS OF THE SAME PASS, which is what puts those
# events inside any window they opened.
clocks_at="$(grep -n "pd_core_notice_clocks(&core" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
lock_at="$(grep -n "pd_core_notice_pm_lock(&core" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
feed_at="$(grep -n "pd_core_feed(&core" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
if [ -n "${clocks_at}" ] && [ -n "${feed_at}" ] && [ "${clocks_at}" -lt "${feed_at}" ]; then
	pass "the clock gap is noticed before a byte of input is fed in"
else
	fail "the clock notice is not in front of the events: notice ${clocks_at:-none}, feed ${feed_at:-none}"
fi
if [ -n "${lock_at}" ] && [ -n "${feed_at}" ] && [ "${lock_at}" -lt "${feed_at}" ]; then
	pass "and so is the reading of pm's lock"
else
	fail "the lock notice is not in front of the events: notice ${lock_at:-none}, feed ${feed_at:-none}"
fi

# THE LOCK GOING AWAY IS A RESUME. The daemon reads that file every pass and
# hands the answer to the core, which owns the edge; the core still reads
# nothing, which is what lets the unit tests hand it every case.
assert_contains "the core has the rule over the lock" "${core_h}" \
	"int pd_core_notice_pm_lock(struct pd_core *c, int holder_pid, long long now_ms);"
assert_contains "and it opens the settle window by the same call a resume does" \
	"${core_c}" "pd_core_notice_resume(c, now_ms);"
assert_eq "the daemon reads the lock in exactly two places: before a sleep, and every pass" \
	"2" "$(grep -c "pd_pm_lock_holder(" <<<"${daemon_c}")"

# ITEM 7: THE PRESS LINE IS WRITTEN WHERE A SLEEP REALLY STARTS. It used to be
# written the instant the release was classified, and on the bench it stood in
# the log at 195.659 over a sleep the launcher ran. It is now below the lock
# check and above the fork, so a press that was dropped or stood down from does
# not claim one.
check_at="$(grep -n "lock_holder = pd_pm_lock_holder" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
exec_at="$(grep -n "rc = run_command(argv, opts->dry_run)" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
press_at="$(grep -n "a short press and a sleep starts here" <<<"${daemon_c}" | head -1 | cut -d: -f1)"
assert_eq "the sentence is written in exactly one place" "1" \
	"$(grep -c "a short press and a sleep starts here" <<<"${daemon_c}")"
if [ -n "${press_at}" ] && [ -n "${check_at}" ] && [ "${check_at}" -lt "${press_at}" ]; then
	pass "the lock is read before the daemon says a sleep starts here"
else
	fail "the press line is not below the lock check: check ${check_at:-none}, press ${press_at:-none}"
fi
if [ -n "${press_at}" ] && [ -n "${exec_at}" ] && [ "${press_at}" -lt "${exec_at}" ]; then
	pass "and it is still written before the fork, not after the sleep"
else
	fail "the press line is not above the exec: press ${press_at:-none}, exec ${exec_at:-none}"
fi
assert_contains "a press the daemon stood down from gets its own line" "${daemon_c}" \
	"this daemon stood down"
assert_contains "and that line names what is holding the key" "${daemon_c}" \
	"decision.inhibited_by"

heading "the timers are decided in the order they read"

# The power-off timer is tried FIRST. A device that has been away long enough
# to be switched off is not helped by being put to sleep a fourth time, and it
# is what makes a power_off_minutes below idle_minutes behave the way it reads.
poweroff_at="$(grep -n "c->cfg.power_off_minutes > 0" <<<"${core_c}" | head -1 | cut -d: -f1)"
sleep_at="$(grep -n "c->cfg.idle_minutes > 0 &&" <<<"${core_c}" | head -1 | cut -d: -f1)"
if [ -n "${poweroff_at}" ] && [ -n "${sleep_at}" ] && [ "${poweroff_at}" -lt "${sleep_at}" ]; then
	pass "pd_decide tries the power-off timer before the sleep timer"
else
	fail "the sleep timer is tried first, so a shorter power off would sleep instead"
fi

# One function decides what holds a timer off, so the two cannot come to
# disagree about the hook file, the card or an ssh session.
assert_contains "one function answers what is holding a timer off" "${core_c}" \
	"static const char *pd_timer_hold(const struct pd_core *c,"
# Round 97 made the hook's reason a named string, as the cable's is, because
# pd_core_transparent_hold asks whether a hold is the hook's by identity.
assert_contains "the hook file holds both" "${core_c}" \
	'return pd_hold_hook_file;'
assert_contains "and it is the one string for the hook, compared by identity" "${core_c}" \
	'static const char pd_hold_hook_file[] = "the nosuspend hook file";'
assert_contains "which the transparent idle's own question uses" "${core_c}" \
	'if (d->inhibited_by != pd_hold_hook_file)'
assert_contains "so does a computer holding the card" "${core_c}" \
	'return "the card being a drive on a computer";'
assert_contains "and an established ssh session" "${core_c}" \
	'return "an ssh session";'
# The one asymmetry, and the whole of it is this condition: the cable holds the
# power off always, and the sleep only when suspend_on_power says so.
assert_contains "external power holds the power off, and the sleep only if asked" \
	"${core_c}" "(for_power_off || !c->cfg.suspend_on_power)"
assert_contains "and the daemon ships sleeping on the cable, as stock does" \
	"${core_c}" "cfg->suspend_on_power = 1;"

heading "the clock the power-off timer reads counts the time asleep"

# CLOCK_MONOTONIC stops for the whole of a suspend, so an hour asleep advances
# it by nothing. The sleep has to be measured and handed in, and the core still
# reads no clock of its own.
assert_contains "the daemon measures the sleep on the boot clock" "${daemon_c}" \
	"clock_gettime(CLOCK_BOOTTIME, &ts)"
assert_contains "and hands the difference to the core" "${daemon_c}" \
	"pd_core_notice_slept(core, slept);"
assert_contains "which is the boot clock less the monotonic one" "${daemon_c}" \
	"slept = (after_boot - before_boot) - (after - before);"
assert_contains "a kernel with no boot clock is said out loud, not worked around" \
	"${daemon_c}" "This kernel has no boot clock"
assert_contains "the idle carried across a sleep has one name" "${core_h}" \
	"long long carried_idle_ms;"
if grep -qF "clock_gettime" <<<"${core_c}"; then
	fail "the core reads a clock now, so the timers are no longer testable without one"
else
	pass "and the core still reads no clock at all"
fi

heading "the activity notice, and the two other verbs"

assert_contains "SIGCONT is the activity notice" "${daemon_c}" \
	"static void on_activity_notice(int sig)"
assert_contains "and the reason it is not another USR is written down" "${daemon_c}" \
	"default disposition of both is to kill the process"
assert_contains "the three verbs are one table" "${daemon_c}" \
	"static const struct pd_verb pd_verbs[] = {"
for verb in '"sleep", SIGUSR1' '"activity", SIGCONT' '"reload", SIGHUP'; do
	assert_contains "and it carries ${verb}" "${daemon_c}" "${verb}"
done
assert_contains "what counts as activity is defined in one place" "${core_h}" \
	"WHAT COUNTS AS ACTIVITY, in one place"
assert_contains "a notice restarts both clocks" "${core_c}" \
	"static void pd_activity(struct pd_core *c, long long now_ms)"

heading "the new lines say what happened before they say how"

# DEVIATIONS 325's register, applied to every line this round added: a short
# plain sentence first, and the engineering after it in brackets on the same
# line.
while IFS= read -r line; do
	sentence="${line%%(*}"
	if [ "${sentence}" = "${line}" ]; then
		fail "a round 14d line has no bracket to put the engineering in: ${line}"
	elif [[ "${sentence}" =~ ^[A-Z] ]]; then
		pass "${sentence}"
	else
		fail "a round 14d line does not open with a sentence: ${line}"
	fi
done < <(grep -oE 'say\("(The device (was asleep|sleeps|never sleeps|neither|will wake itself|will not switch)|Nobody has used|It woke itself|No alarm was armed|The switch off happens|Something told the device|Neither timer runs|The card is a drive|This kernel has no boot clock|This device will switch off)[^"]*"' <<<"${daemon_c}" |
	sed 's/^say("//; s/"$//')

heading "round 14i: the alarm is armed at the power-off deadline"

# The behaviour itself is in the unit tests above, which walk the arithmetic
# and both rules. What is asserted here is the wiring and the reasons: the
# things a test that only ran the core would not catch drifting.

# ONE EXPRESSION FOR THE AWAY CLOCK. The deadline the alarm is armed at and the
# deadline the timer expires on are the same moment, and two copies of the
# arithmetic is a device that wakes a minute either side of the one it meant.
assert_contains "the away clock is computed in one function" "${core_c}" \
	"static long long pd_away_ms(const struct pd_core *c, long long now_ms)"
assert_contains "and the decision reads it from there" "${core_c}" \
	"away_ms = pd_away_ms(c, now_ms);"
assert_contains "and so does the alarm, off the same deadline" "${core_c}" \
	"left_ms = (long long)c->cfg.power_off_minutes * 60000LL -"
if [ "$(grep -c 'pd_away_ms(c, now_ms)' <<<"${core_c}")" = "2" ]; then
	pass "and those are its only two readers, so there is no third copy of the clock"
else
	fail "pd_away_ms has grown a reader, which is how the alarm and the timer come to disagree"
fi

# The seconds are the core's, so they are testable on a host with no RTC.
assert_contains "the daemon asks the core how long until the power off" "${core_h}" \
	"int pd_core_poweroff_in_seconds(const struct pd_core *c,"
assert_contains "rounded up, so an alarm never lands before its own deadline" \
	"${core_c}" "return (int)((left_ms + 999LL) / 1000LL);"
assert_contains "and the header says why up rather than down" "${core_h}" \
	"Rounded UP to the whole second"

# RULE ONE: nothing is armed on external power. It goes through pd_timer_hold
# rather than through a second reading of the supplies, so the alarm and the
# timer cannot come to disagree about what a cable means.
assert_contains "the alarm asks the same function that holds the timer" "${core_c}" \
	"if (pd_timer_hold(c, env, 1) != NULL)"
assert_contains "and answers unknown rather than zero, which is a different thing" \
	"${core_c}" "return PD_UNKNOWN;"
assert_contains "the header spells out the three answers" "${core_h}" \
	"there is no deadline to arm anything at"

# RULE TWO: an alarm wake with nothing to do goes straight back to sleep.
assert_contains "the re-suspend has a reason of its own" "${core_h}" \
	"PD_SUSPEND_ALARM"
assert_contains "which has a name for the log" "${core_c}" \
	'return "alarm";'
assert_contains "the flag is a one-shot, read and cleared in the same pass" \
	"${core_c}" "alarm_wake = c->alarm_wake_pending;"
assert_contains "so a stale flag cannot sleep a device somebody is holding" \
	"${core_c}" "c->alarm_wake_pending = 0;"
assert_contains "and anything a person does clears it as well" "${core_h}" \
	"int alarm_wake_pending;"
# It sits OUTSIDE the timer chain on purpose: the case it exists for is one
# where the power-off branch ran and was held, so they are not alternatives.
assert_contains "the re-suspend is not another branch of the timer chain" \
	"${core_c}" "if (alarm_wake && !out->poweroff && out->suspend == PD_SUSPEND_NONE) {"
assert_contains "and it takes the sleep hold, not the power-off one" "${core_c}" \
	"const char *sleep_hold = pd_timer_hold(c, env, 0);"

# The daemon's half: the seconds reach pm as --wake-in, and the depth does not
# change with them. A --wake-in that switched pm to standby is what this round
# took out.
assert_contains "the daemon passes the seconds to pm" "${daemon_c}" \
	'argv[argc++] = (char *)"--wake-in";'
assert_contains "and it is still a plain suspend, at the same depth" "${daemon_c}" \
	'argv[argc++] = (char *)"suspend";'
if grep -qF -- "--standby" <<<"${daemon_c}"; then
	fail "the daemon asks pm for standby, which is a different sleep and a different power figure"
else
	pass "the daemon never asks for standby"
fi

# "Did my alarm have time to fire" is arithmetic, and it is deliberately not
# the same question as "what woke the device", which pm reads out of the kernel
# (round 14h). The daemon has to say so where it does it.
assert_contains "the slack the sleep is compared against is a named constant" \
	"${daemon_c}" "#define PD_ALARM_SLACK_MS 3000"
assert_contains "and the daemon says this is not a claim about the wake" \
	"${daemon_c}" "deliberately NOT the same"
assert_contains "the core says the same thing above the function" "${core_h}" \
	"IT IS NOT A CLAIM ABOUT WHAT WOKE THE DEVICE"

# The counter rule from round 14g, applied to this round's counter: every
# counter in the core is printed by powerd.c's summary line.
assert_contains "the re-suspends are counted" "${core_h}" \
	"long long alarm_resuspends;"
assert_contains "and the closing line prints them" "${daemon_c}" \
	"alarm resuspend(s)"

# The power-off line now says which clock gave the daemon its pass.
assert_contains "the power-off line names the alarm when there was one" "${daemon_c}" \
	"It woke itself at the deadline to do this"
assert_contains "and says so plainly when there was not" "${daemon_c}" \
	"No alarm was armed for this sleep"
if grep -qF "nothing but the power key ends a deep sleep" <<<"${daemon_c}"; then
	fail "the daemon still says nothing but the power key ends a deep sleep, which this kernel disproves"
else
	pass "and the old sentence about the power key is gone with the belief behind it"
fi

# The startup line, so a reader can find out what their device will do
# overnight without waiting for it to happen.
assert_contains "the startup log says the switch off happens while you are away" \
	"${daemon_c}" "The switch off happens while you are away"

heading "round 14i-2: a power off held by the cable falls through to the sleep"

# The bug, from power.log on build 317: once the away clock passed
# power_off_minutes on the charger, every pass decided "power off, held off by
# external power" and never reached the sleep timer underneath it. The device
# stood awake on the cable and switched off the moment the cable came out, with
# "0 idle suspend(s)" in the closing line. Stock sleeps on its idle timer on a
# charger and never powers off there.
#
# The behaviour is in the unit tests above (test_sleep_on_a_cable). What is
# asserted here is the shape that makes it true, because the shape is what a
# later round would undo without noticing.

# The two timers are one block now, not two branches of an if/else chain: the
# power off has an answer and it is not always an answer that ends the pass.
assert_contains "the sleep timer is reached through a flag, not through an else" \
	"${core_c}" "int try_sleep_timer = 1;"
assert_contains "which the sleep timer is guarded by" "${core_c}" \
	"if (try_sleep_timer && c->cfg.idle_minutes > 0 &&"
if grep -qF "} else if (c->cfg.idle_minutes > 0 &&" <<<"${core_c}"; then
	fail "the sleep timer is an else of the power-off timer again, so a held power off ends the pass"
else
	pass "and the sleep timer is no longer an else of the power-off timer"
fi

# The cable is told apart from the other three by identity on the answer
# pd_timer_hold already gave, so there is still exactly one place that decides
# what a cable means.
assert_contains "the cable's reason is a named object, not a fourth literal" \
	"${core_c}" "static const char pd_hold_external_power[] = \"external power\";"
assert_contains "which is what pd_timer_hold hands back for a cable" "${core_c}" \
	"return pd_hold_external_power;"
assert_contains "and the fall-through is an identity test on that answer" \
	"${core_c}" "if (inhibit != pd_hold_external_power)"
assert_contains "which is the only thing that clears the flag short of a power off" \
	"${core_c}" "try_sleep_timer = 0;"
# One walk through the four conditions per decision, per timer. A second
# reading of the supplies is how the two come to disagree about a cable.
if [ "$(grep -c 'pd_timer_hold(c, env,' <<<"${core_c}")" = "4" ]; then
	pass "pd_timer_hold is asked four times in the file and no more, so nothing re-reads the supplies"
else
	fail "pd_timer_hold has grown a caller, which is a second opinion about what a cable means"
fi

# The other three hold BOTH timers and go on holding both. This is the
# assertion that fails if somebody generalises the fall-through.
assert_contains "the sleep timer still asks the hold for itself" "${core_c}" \
	"const char *idle_hold = pd_timer_hold(c, env, 0);"
assert_contains "and the code says why only the cable falls through" "${core_c}" \
	"The other three hold BOTH"

# The power off that DID fire ends the pass, so a decision cannot come out of
# pd_decide asking for a power off and a sleep at once.
assert_contains "a power off that fires stops the sleep timer being tried" \
	"${core_c}" "A POWER OFF HELD BY THE CABLE IS NOT THE END"

# The startup summary says it, so a reader who leaves the device charging
# overnight can read what it will do without waiting for it.
assert_contains "the startup log says the device keeps sleeping on a cable" \
	"${daemon_c}" "On a cable it keeps sleeping on the"
assert_contains "and names the rule it is the other half of" "${daemon_c}" \
	"a charger stops the power off and nothing else"

# power.conf.example promises the same thing in the reader's own words, which
# is what made this a bug rather than a design.
example="$(cat "${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/power.conf.example")"
assert_contains "and the example file says it beside power_off_minutes" \
	"${example}" "carries on sleeping on the timer above"

heading "round 14g: the mid push is activity, and the tail of one is dropped"

# The power key has three owners now and the split is the PMIC's, not a timer
# in userspace (DEVIATIONS 382, docs/power/sleep.md 13). A press shorter than
# the chip's mid threshold is a SHORTPUSH, arrives as KEY_POWER, and is this
# daemon's sleep. A press past it is a MIDPUSH, arrives as KEY_POWER2 because
# of mainline patch 0031, and is S46libra2-powerkey's power off.
#
# What is asserted here is the daemon's whole part in that: KEY_POWER2 counts
# as activity and does nothing else, and a KEY_POWER inside the window after
# one is dropped. The behaviour itself is in the unit tests above; these are
# the numbers and the reasons, which a test that only ran the core would not
# catch drifting.
assert_contains "the key the PMIC's mid push arrives on has a name" "${core_h}" \
	"#define PD_KEY_POWER2 356"
assert_contains "and the header says where it comes from" "${core_h}" \
	"mainline patch 0031"
assert_contains "the drop window is a named constant" "${core_h}" \
	"#define PD_MIDPUSH_TAIL_MS 3000"
assert_contains "and it says why three seconds rather than an arbitrary number" \
	"${core_h}" "Three seconds rather than one"
assert_contains "and that it is a guard rather than a mechanism" "${core_h}" \
	"nothing follows a mid push"

# The register evidence, in the header, because it is the reason any of this
# exists and it was read off the chip rather than argued.
for fact in "0xe2" "0xd5" "MIDPUSH 0x08" "0x20"; do
	assert_contains "the header carries ${fact}" "${core_h}" "${fact}"
done

# THE MID PUSH IS NOT A SLEEP, and the code has to say so where the decision
# is made rather than only in a comment.
assert_contains "the mid push is handled and returns" "${core_c}" \
	"if (ev->code == PD_KEY_POWER2) {"
assert_contains "the window is compared against LLONG_MIN first" "${core_c}" \
	"c->last_midpush_ms != LLONG_MIN &&"
assert_contains "and against the constant, not a literal" "${core_c}" \
	"now_ms - c->last_midpush_ms < PD_MIDPUSH_TAIL_MS"
# A core that started at 0 rather than LLONG_MIN would treat a press at
# monotonic time 0 as the tail of a mid push that never happened.
assert_contains "a core that has seen no mid push starts with the window shut" \
	"${core_c}" "c->last_midpush_ms = LLONG_MIN;"
# The drop is total: the press as well as the release, so a press recorded
# before a mid push cannot be closed by a release after one.
assert_contains "the drop clears the key state too" "${core_c}" "c->key_down = 0;"

# THE SHORT PUSH IS UNTOUCHED. The one thing this round was not allowed to
# break is the sleep, and the sleep is KEY_POWER on the release.
assert_contains "KEY_POWER still drives the button state machine" "${core_c}" \
	"if (ev->code != PD_KEY_POWER)"
assert_contains "and long_press_ms still throws the held release away" "${core_c}" \
	"the hardware poweroff gesture, not ours"

# NO COUNTER WAS ADDED, and that is deliberate rather than forgotten: every
# counter in this core is printed by powerd.c's summary line, powerd.c is not
# this round's file, and a counter nothing prints is state that cannot be read.
# Said here so the next round adds the counter and the line together.
if grep -qE "midpush(es)?_(seen|dropped|tails)" <<<"${core_c}"; then
	fail "the core counts mid pushes but powerd.c's summary line does not print them"
else
	pass "the core adds no counter powerd.c would not print"
fi

heading "every supply is found by what it is, not by what it is called"

# DEVIATIONS 296 and 301: the nodes were found by the names "battery", "ac" and
# "usb", which are the stock 4.1.15 kernel's, so on the mainline kernel - where
# the same hardware is bd71828_bat and bd71828_ac, and there is no USB node at
# all - every poll read nothing and reported unknown with nothing saying why. A
# hardcoded node name is a gauge that stops reporting silently after a kernel
# change, and these are the assertions that keep one out.
assert_contains "a node is matched on its whole type attribute" "${sysfs_c}" \
	'strcmp(buf, type) == 0'
assert_contains "the pack is looked for by type Battery" "${sysfs_c}" \
	'pd_find_supply(paths, "Battery"'
assert_contains "the cached supply scan includes battery, mains and USB types" "${sysfs_c}" \
    'static const char *types[] = { "Battery", "Mains", "USB" };'
assert_contains "the readings go through the node that was found" "${sysfs_c}" \
	'pd_supply_int(paths, node, "capacity")'
if grep -qF 'paths->battery, attr' <<<"${sysfs_c}"; then
	fail "the attributes are still read through the configured name"
else
	pass "and not through the configured name"
fi
assert_contains "the header says the name is only a fallback" "${sysfs_h}" \
	"used ONLY when no node under"
assert_contains "the stock kernel's node name is still there to fall back to" \
	"${sysfs_c}" 'p->battery = "battery"'
assert_contains "and the mainline kernel's node name is written down where it was measured" \
	"${sysfs_c}" "bd71828_bat"

# Nothing here turns a voltage into a percentage. The kernel has that table
# (mainline patch 0023) and so does the launcher, and a third copy of one
# table on one device is how the dead one gets read by mistake.
assert_contains "an absent capacity derives nothing from the voltage" "${sysfs_c}" \
	"NOTHING is derived"
if grep -qF 'env->battery_capacity =' <<<"${sysfs_c}" &&
	[ "$(grep -cF 'env->battery_capacity =' <<<"${sysfs_c}")" = "1" ]; then
	pass "and the percentage is assigned in exactly one place, from the file"
else
	fail "the percentage is assigned in more than one place, so one of them is a derivation"
fi

# Round 85: the kernel coulomb-counts now (mainline patch 0045) and the rule
# stands: the daemon copies its numbers and derives nothing. charge_full is
# read so it can be copied to the card, and read in exactly one place.
assert_contains "the comment says the kernel coulomb-counts and this daemon still derives nothing" \
	"${sysfs_c}" "this daemon still copies"
if [ "$(grep -cF 'env->battery_charge_full =' <<<"${sysfs_c}")" = "1" ]; then
	pass "charge_full is read in exactly one place"
else
	fail "charge_full is assigned $(grep -cF 'env->battery_charge_full =' <<<"${sysfs_c}") times"
fi
assert_contains "the voltage gate on the flat-battery power off is a config key" "${core_c}" \
	"PD_INT_KEY(low_battery_off_max_voltage_uv, 0, 5000000"
assert_contains "and the daemon saves the learned figure to the card" "${daemon_c}" \
	"saved"
assert_contains "but not while the card is a drive on a computer" "${daemon_c}" \
	"the card is shared"
assert_contains "and never writes the kernel's charge_full itself" "${daemon_c}" \
	"This daemon never writes the kernel's charge_full"

# And when there is no percentage, the daemon says so rather than sitting
# there reporting unknown for the life of the device.
assert_contains "a missing capacity file is said out loud" "${daemon_c}" \
	"has no capacity file"
assert_contains "and the line says what stops working because of it" "${daemon_c}" \
	"nothing will power off at low_battery_off_percent"
assert_contains "the node it settled on is named in the log" "${daemon_c}" \
	"the node whose type is %s"

heading "a cable nobody can see is unknown, not unplugged"

# DEVIATIONS 301 left the mains and USB nodes on their stock names. On mainline
# that made a charging device read as off the cable, so it idle-suspended while
# it charged. The fix is the one above, and the trap it brings with it is that
# an unknown reading is PD_UNKNOWN, which is -1, which is true in C.
assert_contains "an unreadable online is unknown rather than off" "${sysfs_c}" \
	"v == PD_UNKNOWN ? PD_UNKNOWN : (v != 0)"
assert_contains "there is one place that answers the on-cable question" "${core_h}" \
	"int pd_on_external_power(const struct pd_env *env);"
assert_contains "and it compares against 1 rather than testing for truth" "${core_c}" \
	"env->ac_online == 1 || env->usb_online == 1"
if grep -qF 'env->ac_online || env->usb_online' <<<"${core_c}"; then
	fail "the on-cable test is a plain truth test again, and PD_UNKNOWN is -1, so an absent USB node would hold suspend off for ever"
else
	pass "so a device with no USB node still idle suspends"
fi
assert_contains "the daemon says when a supply cannot be read at all" "${daemon_c}" \
	"state is UNKNOWN and not"
assert_contains "and the log line prints the reading in words" "${daemon_c}" \
	"static const char *online_word(int online)"

finish

#!/usr/bin/env bash
#
# Two rules about drawing on the panel, and the second one only exists because
# of a nasty property of FBInk.
#
# RULE ONE, from round 6c and TIGHTENED in 7c: NOTHING IN rc.d DRAWS THROUGH
# FBINK. Not at boot, not on the power key, not at all.
#
# 6c's finding was orientation. fbink writes in the framebuffer's NATIVE
# orientation, which on this panel is landscape 1680x1264. The launcher renders
# portrait and rotates in software, so anything fbink puts on the glass is a
# sideways frame. The owner read that flash as the old landscape home screen
# still being there, and as a device that had not finished booting.
# S99libra2-splash - three fbink lines at the end of rcS - was deleted, and
# S40libra2-wifi's one status line went with it. One exception was kept:
# S46libra2-powerkey's "powering off" on a deliberate long press.
#
# 7c takes that exception away, and adds a second and worse reason to. On this
# driver fbink's post-string MXCFB refresh ioctl now SUCCEEDS (patch 0012), and
# succeeding is the problem: it latches explicit-update mode, deferred-io goes
# passive, and the latch only releases when the LAST opener of /dev/fb0 closes
# it. The launcher is an opener for its whole life. So an fbink call made while
# the launcher runs leaves the panel driven by nobody - correct frames rendered
# into a buffer nothing pushes to the glass, which is the field bug the owner
# reported as "the screen is stuck and will not respond" (launcher panel.rs).
#
# What draws instead is /usr/bin/libra2-splash: a full-panel picture, turned by
# the same rotation rule fb.rs uses, and issuing no ioctl at all. Round 7c
# wires it at boot, before a suspend, and on every power-off path.
#
# RULE TWO, and round 7f is where it ran out of subjects: what still draws
# through fbink may use only flags someone has watched work on real hardware.
# There is nothing left that does. 7f removed the last three callers - the
# KOReader wrapper's exit banner (the one the owner photographed, lying on its
# side), the v1 shell launcher (deleted outright), and libra2-powerd's
# low-battery warning, which is a state file and a SIGUSR2 to the launcher now
# (docs/apps.md 7). The policy below is kept rather than deleted, for the same
# reason DRAW_ALLOWED is kept: it is where the next person who wants to draw
# through fbink has to come and write their reason.
#
# FBInk's command line parser accepts every short option unconditionally. The
# string handed to getopt_long is a single fixed literal, so an option belonging
# to a feature this MINIMAL build does not have still parses; it fails later,
# inside the handler, at run time. Nothing about the failure looks like a bad
# flag.
#
# That rules out deriving a trustworthy allowlist from the source: the case
# labels are not the thing the feature macros guard, and an early attempt at
# this test "proved" -F was unavailable when -F is a bitmap font selector that
# works fine here. So this is a POLICY lint, and it says so:
#
#   only flags that someone has watched draw on real hardware may be used, and
#   the verified invocation is  fbink -c -m -y <row> "text"
#
# The optstring check at the end is a necessary-but-not-sufficient cross-check
# against the binary that was actually built.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

OVERLAY="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay"
MAINLINE="${REPO}/mainline/rootfs"

# Verified drawing on a Libra 2. Anything outside this set needs a human to
# have seen it work before it goes in.
#
# -b joined the set late and this line was the last thing to hear about it.
# DEVIATIONS 5906-5913 records the miss in as many words - "the DEVIATIONS-182
# field fix had outrun its own test" - and states the finding it outran: "-b is
# field-proven AND required on this driver, section 31 / item 182". It is
# required because this driver has no refresh ioctl and -b is the auto-flush
# path. It drew on four splash lines and on every boot the device made while
# the splash existed.
VERIFIED_FLAGS="cmyb"

# There is no longer an init script allowed to call fbink. The exception that
# used to live here - S46libra2-powerkey's "powering off" - went in round 7c,
# and the halt draw it stood for is now S21libra2-splash's stop, reached by
# every power-off path through rcK.
#
# This is a deliberately empty setting rather than a deleted one: the loop
# below still has a shape that could take an exception, and the next person to
# want one should have to write their reason where this sentence is.
DRAW_ALLOWED=""

# fbink_calls FILE - the fbink command lines in FILE, comments stripped.
#
# Comments go first because several of these scripts explain this policy in
# prose, and an explanation must not read as an invocation. Command
# substitutions go too: "$(uname -s -r)" inside an argument is not a set of
# flags.
fbink_calls() {
	# shellcheck disable=SC2001,SC2016  # a regex sed handles it, and $( is a literal
	sed 's/#.*//' "$1" |
		sed 's/\$([^)]*)//g' |
		grep -oE '\bfbink [^|;&"]*' |
		sed 's/[[:space:]]*$//'
}

# check_flags WHO FLAGS - every character in FLAGS must be verified.
check_flags() {
	local who="$1" flags="$2" i=0 f
	while [ "${i}" -lt "${#flags}" ]; do
		f="${flags:${i}:1}"
		case "${VERIFIED_FLAGS}" in
		*"${f}"*) pass "${who}: -${f} is in the verified set" ;;
		*) fail "${who}: -${f} has not been verified on hardware. FBInk parses unsupported flags and fails at run time, so this cannot be caught any other way than by someone watching it draw." ;;
		esac
		i=$((i + 1))
	done
}

# The union of every flag this repository passes to fbink, for the optstring
# cross-check at the end. Fed flag characters, not command lines, because after
# round 7c the only caller left is the C daemon and its argv is hand-built.
used=""
collect() {
	local i=0 f
	while [ "${i}" -lt "${#1}" ]; do
		f="${1:${i}:1}"
		case "${used}" in
		*"${f}"*) ;;
		*) used="${used}${f}" ;;
		esac
		i=$((i + 1))
	done
}

heading "rule one: nothing in rc.d draws through fbink, at boot or ever"

# Both overlays, because the p1 image is the Buildroot rootfs with the mainline
# overlay laid over it and a boot draw from either lands on the same panel.
draw_checked=0
for d in "${OVERLAY}/etc/init.d" "${MAINLINE}/etc/init.d"; do
	[ -d "${d}" ] || continue
	for s in "${d}"/S*; do
		[ -f "${s}" ] || continue
		name="$(basename "${s}")"
		draw_checked=$((draw_checked + 1))
		calls="$(fbink_calls "${s}")"
		if [ -n "${DRAW_ALLOWED}" ] && [ "${name}" = "${DRAW_ALLOWED}" ]; then
			continue
		fi
		if [ -z "${calls}" ]; then
			pass "${name} draws nothing through fbink"
		else
			fail "${name} calls fbink: ${calls}"
		fi
	done
done
if [ "${draw_checked}" -gt 0 ]; then
	pass "checked ${draw_checked} init script(s) in the two overlays"
else
	fail "found no init scripts to check - the overlay paths are wrong"
fi

heading "the fbink splash is retired, and stays retired"

assert_refuses "S99libra2-splash is gone from the overlay" \
	test -e "${OVERLAY}/etc/init.d/S99libra2-splash"
assert_refuses "and nothing put it in the mainline overlay instead" \
	test -e "${MAINLINE}/etc/init.d/S99libra2-splash"

# The p1 image is built from out/rootfs.tar, which Buildroot bakes in a much
# longer build. A tar made before the retirement still carries the script, so
# the p1 builder has to remove it explicitly - otherwise the fix reads as
# shipped while the flashed image still draws the splash.
P1="${REPO}/scripts/in-container/build-p1-image.sh"
assert_file "the p1 builder exists" "${P1}"
p1="$(cat "${P1}" 2>/dev/null || true)"
# shellcheck disable=SC2016  # a literal to find in that script, not to expand
assert_contains "the p1 builder removes the splash from staging" "${p1}" \
	'rm -f "${staging}/etc/init.d/S99libra2-splash"'
assert_contains "and refreshes S40 from the tree rather than trusting the tar" \
	"${p1}" 'etc/init.d/S40libra2-wifi'
assert_contains "and refuses to build an image whose rc.d draws" "${p1}" \
	"calls fbink"

# The marker the splash touched and the row the WiFi line drew on are settings
# with nothing left to name. Asserted as settings, not as words: the prose in
# layout.conf explains the retirement and mentions both by name.
layout="$(cat "${REPO}/layout.conf" 2>/dev/null || true)"
assert_not_contains "layout.conf defines no splash marker" "${layout}" \
	"SPLASH_DONE_MARKER="
assert_not_contains "and no WiFi screen row" "${layout}" "WIFI_SPLASH_ROW="

heading "the power key draws nothing, and the halt draw is the splash"

PK="${MAINLINE}/etc/init.d/S46libra2-powerkey"
assert_file "the power-key watcher exists" "${PK}"
pk="$(cat "${PK}" 2>/dev/null || true)"
# It still has to DO the thing. Losing the draw must not quietly lose the
# power off with it.
#
# ROUND 14g changed the token this looks for, and the mechanism under it. S46
# used to wait for "libra2-input powerwait DEV 2000" to answer "power long",
# which on this device never happened: bd71828-pwrkey is an IRQ-only gpio-keys
# button whose press and release are reported in the same instant, thirty
# microseconds apart on the bench, so there was no hold for userspace to time.
# The PMIC measures it instead and mainline patch 0031 reports the chip's mid
# push as KEY_POWER2, which is what S46 waits for now. DEVIATIONS 382.
# Matching the script's literal text, so the single quotes are the point.
# shellcheck disable=SC2016
assert_contains "it still acts on the held power key the PMIC reports" "${pk}" \
	'= "key ${KEY_POWER2} press"'
assert_contains "and still powers off" "${pk}" "poweroff"
if [ -z "$(fbink_calls "${PK}")" ]; then
	pass "S46libra2-powerkey draws nothing itself"
else
	fail "S46libra2-powerkey calls fbink again: $(fbink_calls "${PK}")"
fi

# The one script that owns the picture, at both ends of the device's life.
SPLASH_INIT="${MAINLINE}/etc/init.d/S21libra2-splash"
assert_file "the splash init script exists" "${SPLASH_INIT}"
splash_init="$(cat "${SPLASH_INIT}" 2>/dev/null || true)"
if [ -z "$(fbink_calls "${SPLASH_INIT}")" ]; then
	pass "and it does not draw through fbink either"
else
	fail "S21libra2-splash calls fbink: $(fbink_calls "${SPLASH_INIT}")"
fi
assert_contains "it draws with libra2-splash" "${splash_init}" "libra2-splash"
assert_contains "at boot" "${splash_init}" 'draw "boot"'
assert_contains "and on the way down, which rcK reaches from every power-off path" \
	"${splash_init}" 'draw "shutdown"'

heading "pm draws the splash before the sleep state, and nothing after it"

PM="${OVERLAY}/usr/sbin/pm"
assert_file "the pm tool exists" "${PM}"
pm="$(cat "${PM}" 2>/dev/null || true)"

# Comments stripped first: pm explains this policy at length in prose, and an
# explanation must not read as an invocation.
# shellcheck disable=SC2001  # a regex sed handles and bash expansion does not
pm_code="$(sed 's/#.*//' <<<"${pm}")"

if [ -z "$(fbink_calls "${PM}")" ]; then
	pass "pm calls fbink nowhere"
else
	fail "pm calls fbink again: $(fbink_calls "${PM}")"
fi
assert_contains "it draws the splash" "${pm_code}" "libra2-splash"
assert_not_contains "and never clears the screen" "${pm_code}" 'fbink -c'

# ORDER, which is the whole point of the suspend wiring: the picture has to be
# on the glass BEFORE execution stops. A draw after the state write happens on
# the way back, when the device is already awake.
pm_draw_line="$(grep -n 'run_quiet libra2-splash' "${PM}" | head -1 | cut -d: -f1)"
# shellcheck disable=SC2016  # literal script text to find, not a expansion
pm_state_line="$(grep -n 'sysfs_write "${SLEEP_STATE}" "${POWER_STATE}"' "${PM}" | head -1 | cut -d: -f1)"
if [ -n "${pm_draw_line}" ] && [ -n "${pm_state_line}" ] &&
	[ "${pm_draw_line}" -lt "${pm_state_line}" ]; then
	pass "the splash draw (line ${pm_draw_line}) comes before the sleep-state write (line ${pm_state_line})"
else
	fail "pm must draw the splash before it writes ${pm_state_line:-the sleep state}; found draw at ${pm_draw_line:-nowhere}"
fi

heading "and the daemon does not draw either, in C or otherwise"

# Until round 7f the daemon drew the low-battery warning itself, in C, and its
# argv was held to the verified set here rather than by the shell scrapers
# above. The draw is gone: the warning is a percentage in a file under /run and
# a SIGUSR2 to the launcher, so the launcher can put it on the glass in
# portrait, in its own type, with the rest of the UI. The daemon's argv is
# checked for having no fbink flags in it at all.
POWERD_C="${REPO}/br2-external/package/libra2-powerd/src/powerd.c"
assert_file "the daemon source exists" "${POWERD_C}"
powerd_c="$(cat "${POWERD_C}" 2>/dev/null || true)"
argv_flags="$(grep -oE 'argv\[[0-9]\] = \(char \*\)"-[a-zA-Z]"' <<<"${powerd_c}" |
	grep -oE '"-[a-zA-Z]"' | tr -d '"-' | sort -u | tr -d '\n')"
if [ -z "${argv_flags}" ]; then
	pass "the daemon builds no fbink argv"
else
	fail "the daemon builds an fbink argv again: -${argv_flags}"
fi
check_flags "the daemon" "${argv_flags}"
collect "${argv_flags}"
assert_contains "and it says what replaced the draw" "${powerd_c}" \
	"state file plus a signal"
assert_contains "and where the contract for that lives" "${powerd_c}" \
	"docs/apps.md section 7"

heading "round 7f: the last three callers, one assertion each"

# 1. The KOReader wrapper. The banner it drew on every nonzero exit is the
# picture the owner photographed: "KOReader exited / code 88", sideways, on a
# grey field, after asking the device to power off. Comments stripped, because
# the wrapper now explains this policy at length in prose.
KO_WRAPPER="${REPO}/mainline/apps/koreader/koreader-launch.sh"
assert_file "the KOReader wrapper exists" "${KO_WRAPPER}"
if [ -z "$(fbink_calls "${KO_WRAPPER}")" ]; then
	pass "koreader-launch.sh draws nothing through fbink"
else
	fail "koreader-launch.sh calls fbink again: $(fbink_calls "${KO_WRAPPER}")"
fi

# 2. The v1 shell launcher, which drew through fbink from end to end. Deleted,
# not neutered: a fallback that renders sideways is not one.
assert_refuses "the v1 shell launcher is gone from the tree" \
	test -e "${REPO}/mainline/rootfs/usr/bin/libra2-launcher"

# 3. And the sweep the acceptance asks for: every executable in both overlays
# and every system app, not just the scripts named above. A caller that moved
# somewhere nobody thought to look is exactly how the last three survived
# rounds 6c and 7c.
swept=0
for d in "${OVERLAY}/usr/bin" "${OVERLAY}/usr/sbin" "${OVERLAY}/sbin" \
	"${MAINLINE}/usr/bin" "${MAINLINE}/usr/sbin" "${MAINLINE}/sbin" \
	"${REPO}"/mainline/apps/*; do
	[ -d "${d}" ] || continue
	for f in "${d}"/*; do
		[ -f "${f}" ] || continue
		swept=$((swept + 1))
		calls="$(fbink_calls "${f}")"
		if [ -n "${calls}" ]; then
			fail "${f#"${REPO}"/} calls fbink: ${calls}"
		fi
	done
done
if [ "${swept}" -gt 0 ]; then
	pass "swept ${swept} file(s) across both overlays and the apps: no fbink caller left"
else
	fail "found nothing to sweep - the paths above are wrong"
fi

heading "cross-check against the binary that was built"

# This section used to open by failing when nothing had been collected, on the
# grounds that a scraper finding nothing meant a broken scraper. After round 7f
# an empty set is the CORRECT answer and the sweep above is what proves the
# scrapers still work, so the meaning of empty is inverted here rather than the
# section being deleted: the verified-flag machinery has to keep working for
# the day somebody has a reason to draw again.
if [ -z "${used}" ]; then
	pass "no fbink flags are used anywhere in the tree, which is the point of 7f"
else
	pass "flags used across the whole tree: ${used}"
fi

bin="$(find /build/buildroot/build -maxdepth 3 -type f -name fbink -path '*Release*' 2>/dev/null | head -1)"
if [ -z "${bin}" ]; then
	skip "the built fbink is not in the build tree; run ./build.sh rootfs for this check"
	finish
	exit
fi

# The literal passed to getopt_long, recovered from the binary itself.
optstring="$(strings "${bin}" | grep -m1 -E '^y:x:Y:X:h' || true)"
if [ -z "${optstring}" ]; then
	skip "could not recover the optstring from ${bin}"
	finish
	exit
fi
pass "recovered the optstring from the built binary"

i=0
while [ "${i}" -lt "${#used}" ]; do
	f="${used:${i}:1}"
	case "${optstring}" in
	*"${f}"*) pass "-${f} is in the binary's optstring" ;;
	*) fail "-${f} is not even in the binary's optstring" ;;
	esac
	i=$((i + 1))
done
# With no caller left the loop above runs zero times, so the verified set is
# checked against the binary instead. That keeps the cross-check honest rather
# than vacuous, and it is the set a future caller would be held to.
i=0
while [ "${i}" -lt "${#VERIFIED_FLAGS}" ]; do
	f="${VERIFIED_FLAGS:${i}:1}"
	case "${optstring}" in
	*"${f}"*) pass "the verified flag -${f} is in the binary's optstring" ;;
	*) fail "the verified flag -${f} is not in the binary's optstring" ;;
	esac
	i=$((i + 1))
done

# The trap, stated so the next person meets it here rather than on a device
# that will not draw: parsing proves nothing about support.
case "${optstring}" in
*t:*) pass "-t parses too, which is exactly why parsing is not the test" ;;
*) fail "expected -t in the optstring; the optstring may have changed shape" ;;
esac

finish

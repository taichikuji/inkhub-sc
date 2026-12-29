#!/bin/sh
#
# latency-probe.sh - round 6a-1's measurement runner: the end-to-end UI
# latency baseline, on-device, no guessing.
#
# Runs ON THE DEVICE, over the foreground ssh session, on a mainline
# boot whose kernel carries the 0010 update_trace patch. It arms the
# kernel's epdc-trace, holds `libra2-input stamp` on the input nodes
# (both sides on CLOCK_MONOTONIC - the stamp mode issues EVIOCSCLOCKID,
# the trace logs ktime_get_ns; one clock, ns for ns), walks the
# operator through the three pre-registered scenarios, and captures
# dmesg + input logs per scenario. Post-processing into the baseline
# markdown table is tools/latency-report.py (python3, stdlib only) -
# run here if the device has python3 (it does not today), else on the
# bench against the brought-back capture directory.
#
# THE THREE SCENARIOS (pre-registered; the DEVIATIONS round 6a-1
# entries carry the definitions and the table format, so the field
# data drops straight in):
#
#   a  launcher-nav    From the launcher menu: FIVE selection moves
#                      (PgDn press or bottom-third tap), >= 3 s apart.
#                      Measures the fork-per-event + full-screen
#                      fbink -c redraw stack.
#   b  koreader-tap    In KOReader, book open: FIVE taps on the TOP
#                      MENU AREA - a horizontally AND vertically
#                      asymmetric target, the section 33 house rule -
#                      alternating menu open/close, >= 4 s apart.
#                      Measures KOReader's UI reaction under the
#                      zero-ioctl surface.
#   c  koreader-page   In KOReader, book open, menu CLOSED: FIVE
#                      forward page turns (right-zone tap or PgDn),
#                      >= 5 s apart. The reader's bread and butter.
#
# Per interaction the report decomposes: event -> damage (userspace
# draw + the 50 ms fbdev deferred-io flush, drm_fbdev_ttm.c:216) ->
# submit (queue + extwb build) -> drive-complete (panel drive), with
# waveform mode and rect size per update.
#
# THE A/B TOGGLE. S20libra2-display honours FORCE_WV_MODE from
# /etc/libra2-linux/display.conf, a file that does not exist by default.
#
# Round 6a-2 changed what "default" means. The GC16 pin is GONE: the
# driver now resolves an unpinned AUTO from the content itself, to DU
# where the region is pure level 0/15 (section 25 shows DU renders that
# EXACTLY) and to GC16 otherwise. So the default leg is no longer one
# fixed waveform - it is the content-derived choice, and the trace says
# which was picked per update:
#
#   epdc-trace: levels t=<ns> mask=0x8001 wv=1
#
# mask is the set of Y4 levels the region contained (bit N = level N);
# wv is the mode chosen. mask=0x8001 is bichrome -> DU.
#
# To bound the waveform term, pin it and compare against that default:
#
#   leg 1: no display.conf              -> content-derived (the default
#                                          this OS actually ships)
#   leg 2: echo 'FORCE_WV_MODE=2' > /etc/libra2-linux/display.conf
#          then reboot                  -> pin = 2 (GC16, 29 frames,
#                                          ~630 ms drive: the old default,
#                                          and the round 6a-1 baseline)
#   leg 3: FORCE_WV_MODE=1              -> pin = 1 (DU, 14 frames,
#                                          ~300 ms drive) on EVERYTHING,
#                                          including grayscale content
#   afterwards: rm /etc/libra2-linux/display.conf, reboot.
#
# Both pinnable modes are section-proven on this panel (GC16: the
# section 25 ramp; DU: the section 20 leg 3 and section 25 DU matrix),
# and pinning also switches the content-derived resolution off, so a leg
# measures exactly one waveform. NOTE: leg 3 pins DU over grayscale too -
# expect grayscale UI elements to render harshly there. That is the
# measurement, not a defect; the shipped default never does it, because
# it only picks DU where the content has no grays to lose.
#
# AUTO is still not a pinnable leg, and AUTOWV is still not trusted:
# in external mode the hardware classifier is never engaged at all
# (the driver resolves AUTO in software before submission), so section
# 19/20's finding is honoured by construction rather than by the pin.
#
# Capture discipline (the section 27 rule): this script runs in the
# foreground and holds the session; the stamp readers are its own
# child processes, terminated with kill and reaped with wait before a
# single result is read.
#
# Usage:
#   latency-probe.sh [--scenario a|b|c|all] [--window SECONDS] [--out DIR]
#
#   --scenario X   which scenario to run (default all)
#   --window N     capture window per scenario (default 30)
#   --out DIR      where captures land (default /tmp/latency-probe.<epoch>)
#
# POSIX sh, busybox-clean.
set -u

me="latency-probe.sh"
scenario=all
window=30
outdir=""
param=/sys/module/mxc_epdc_drm/parameters/update_trace

while [ $# -gt 0 ]; do
	case "$1" in
	--scenario)
		scenario="${2:?--scenario needs a value}"
		shift 2
		;;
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

case "${scenario}" in
a | b | c | all) ;;
*)
	echo "${me}: --scenario must be a, b, c or all" >&2
	exit 2
	;;
esac

[ -n "${outdir}" ] || outdir="/tmp/latency-probe.$(date +%s)"
mkdir -p "${outdir}" || exit 1

say() { printf '%s\n' "${me}: $*"; }

# --- step 0: the instrument must exist ----------------------------------
if [ ! -e "${param}" ]; then
	say "no ${param}"
	say "this kernel predates the 0010 update_trace patch - rebuild with ./mainline/build.sh and reflash the kernel slot"
	exit 1
fi
command -v libra2-input >/dev/null 2>&1 || {
	say "no libra2-input on PATH - this rootfs predates the round 6a-1 stamp mode"
	exit 1
}

# --- step 1: find the input nodes ---------------------------------------
touch_dev="$(libra2-input find touch 2>/dev/null)" || touch_dev=""
key_dev="$(libra2-input find pagekeys 2>/dev/null)" || key_dev=""
if [ -z "${touch_dev}" ] && [ -z "${key_dev}" ]; then
	say "no touch and no page-key node found - nothing to timestamp"
	exit 1
fi
say "touch: ${touch_dev:-none}  pagekeys: ${key_dev:-none}"

# --- step 2: arm the trace ----------------------------------------------
echo 1 >"${param}" || {
	say "cannot arm ${param}"
	exit 1
}
if dmesg | grep -q 'epdc-trace armed'; then
	say "trace armed: $(dmesg | grep 'epdc-trace armed' | tail -1)"
else
	say "trace armed (no announce line found in dmesg - unexpected but not fatal)"
fi
grep -H . "${param}" >"${outdir}/update_trace.state" 2>/dev/null || true

run_scenario() { # run_scenario NAME PROMPT...
	name="$1"
	shift
	say ""
	say "=== scenario ${name} ==="
	while [ $# -gt 0 ]; do
		say "  $1"
		shift
	done
	printf '%s: press ENTER when ready, then perform the interactions; the window is %ss...\n' "${me}" "${window}"
	# shellcheck disable=SC2034
	read -r _ready

	dmesg >"${outdir}/${name}.dmesg-before"

	pids=""
	if [ -n "${touch_dev}" ]; then
		libra2-input stamp "${touch_dev}" >"${outdir}/${name}.input-touch" &
		pids="${pids} $!"
	fi
	if [ -n "${key_dev}" ]; then
		libra2-input stamp "${key_dev}" >"${outdir}/${name}.input-keys" &
		pids="${pids} $!"
	fi

	say ">>> GO: ${window} seconds <<<"
	sleep "${window}"

	for p in ${pids}; do
		kill "${p}" 2>/dev/null
	done
	for p in ${pids}; do
		wait "${p}" 2>/dev/null
	done
	say "readers terminated and reaped"

	dmesg >"${outdir}/${name}.dmesg-after"
	grep 'epdc-trace:' "${outdir}/${name}.dmesg-after" \
		>"${outdir}/${name}.trace" || true
	say "scenario ${name}: $(wc -l <"${outdir}/${name}.trace" | tr -d ' ') trace lines, $(cat "${outdir}/${name}".input-* 2>/dev/null | wc -l | tr -d ' ') input lines"
}

case "${scenario}" in
a | all) run_scenario a \
	"launcher-nav: from the LAUNCHER MENU, five selection moves" \
	"(PgDn press or bottom-third tap), >= 3 s apart" ;;
esac
case "${scenario}" in
b | all) run_scenario b \
	"koreader-tap: in KOREADER with a book open, five taps on the" \
	"TOP MENU AREA (asymmetric target), alternating open/close, >= 4 s apart" ;;
esac
case "${scenario}" in
c | all) run_scenario c \
	"koreader-page: in KOREADER, menu closed, five forward page" \
	"turns (right-zone tap or PgDn), >= 5 s apart" ;;
esac

# --- step 3: disarm ------------------------------------------------------
echo 0 >"${param}" || say "could not disarm ${param} (harmless; clears on reboot)"
say "trace disarmed"

# --- step 4: the table ----------------------------------------------------
if command -v python3 >/dev/null 2>&1 && [ -r "$(dirname "$0")/latency-report.py" ]; then
	python3 "$(dirname "$0")/latency-report.py" "${outdir}" \
		>"${outdir}/baseline-table.md" &&
		say "baseline table: ${outdir}/baseline-table.md"
else
	say "no python3 here: bring back ${outdir} and run"
	say "  python3 tools/latency-report.py ${outdir} > baseline-table.md"
	say "on the bench"
fi
say "done; bring back the whole of ${outdir}"

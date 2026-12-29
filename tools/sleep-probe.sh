#!/bin/sh
#
# sleep-probe.sh - round 14's measuring stick: one suspend cycle, on the
# device, with the three numbers the round is actually judged on.
#
# tools/page-turn-probe.sh is the model, and the discipline is the same: the
# instrument is a script in the repository rather than a sequence somebody
# retypes, so a run before a change and a run after are comparable.
#
# WHAT IT MEASURES, and why each one is here:
#
#   1. IDLE CURRENT BEFORE. The battery's own current_now, sampled several
#      times over a few seconds while the device is awake and doing nothing.
#      This is the baseline the sleep is measured against, and it is the only
#      one of the three the device can report about itself: there is no
#      current_now while the CPU is suspended, because nothing is running to
#      read it. So this probe CANNOT give you a suspended current figure. That
#      number needs a meter on the battery leads, and this script says so
#      rather than printing something that looks like it.
#   2. RESUME LATENCY. Two clocks, because neither alone is honest.
#      /proc/uptime is read by the shell's own `read` builtin immediately
#      before and immediately after the write to /sys/power/state, which
#      brackets the whole cycle, and dmesg is captured either side so the
#      kernel's own "PM: suspend entry"/"PM: suspend exit" pair can be read
#      off it. The difference between the bracket and the requested sleep is
#      what the reader experiences as the device coming back.
#   3. WHETHER THE PANEL KEPT ITS IMAGE. An md5 of /dev/fb0 before the sleep
#      and again after the resume. E-ink holds its last frame with no power,
#      so a device that comes back showing what it went down showing is the
#      pass; a framebuffer that changed underneath means something cleared or
#      repainted it, which on this product is a visible failure whatever the
#      power figures say. The EPDC driver's resume is a bare `return 0`
#      (drivers/gpu/drm/mxc-epdc/mxc_epdc_drv.c) so it SHOULD pass, and this
#      is how that prediction gets tested.
#
# HOW THE SLEEP IS ENDED, and the choice behind it. Two legs:
#
#   --wake-in N   pm arms the rtc1 alarm and writes standby, which on the
#                 STOCK kernel was the only state an alarm could end. This is
#                 the unattended leg: it comes back by itself.
#   --deep        pm writes mem, which on the stock kernel woke on the power
#                 button and on nothing else. This leg needs a finger, and the
#                 probe says so and waits.
#
# Neither of those facts has been re-measured on the mainline kernel. That is
# the whole reason this script exists. If --wake-in returns without having
# slept, or --deep never comes back, that is the finding.
#
# WHAT IT LEAVES BEHIND: nothing outside its own output directory. It does not
# power the device off, it does not touch the frontlight itself (pm does that
# and puts it back), and it does not kill the launcher.
#
# THE LIFELINE. Run this over the USB cable and the ssh session you are
# running it FROM will be dropped by the resume: the gadget re-enumerates and
# no TCP session crosses that. Start it with nohup or under a detached shell,
# or run it from the device's own terminal, and read the output directory
# afterwards. The script says this again at the top of every run.
#
# Usage:
#   sleep-probe.sh [--wake-in SECONDS] [--deep] [--settle SECONDS]
#                  [--samples N] [--out DIR] [--label TEXT]
#
#   --wake-in N    sleep for N seconds on the rtc1 alarm (default 60)
#   --deep         write mem instead, and wait for the power button
#   --settle N     seconds of quiet before the baseline samples (default 10)
#   --samples N    current_now samples in the baseline (default 5, one a second)
#   --out DIR      capture directory (default /tmp/sleep-probe.<epoch>)
#   --label TEXT   a line recorded in the capture, for "before"/"after"
#
# POSIX sh, busybox-clean.
set -u

me="sleep-probe.sh"
wake_in=60
deep=0
settle=10
samples=5
outdir=""
label=""

while [ $# -gt 0 ]; do
	case "$1" in
	--wake-in)
		wake_in="${2:?--wake-in needs a value}"
		shift 2
		;;
	--deep)
		deep=1
		shift
		;;
	--settle)
		settle="${2:?--settle needs a value}"
		shift 2
		;;
	--samples)
		samples="${2:?--samples needs a value}"
		shift 2
		;;
	--out)
		outdir="${2:?--out needs a value}"
		shift 2
		;;
	--label)
		label="${2:?--label needs a value}"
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

v=""
for n in wake_in settle samples; do
	eval "v=\${${n}}"
	case "${v}" in '' | *[!0-9]*)
		echo "${me}: --${n} must be a whole number" >&2
		exit 2
		;;
	esac
done
[ "${samples}" -ge 1 ] || { echo "${me}: --samples must be at least 1" >&2; exit 2; }
[ "${deep}" -eq 1 ] || [ "${wake_in}" -ge 5 ] ||
	{ echo "${me}: --wake-in must be at least 5 seconds" >&2; exit 2; }

[ -n "${outdir}" ] || outdir="/tmp/sleep-probe.$(date +%s)"
mkdir -p "${outdir}" || exit 1

say() { printf '%s: %s\n' "${me}" "$*"; }

# layout.conf decides where everything is, exactly as pm does.
POWER_STATE=/sys/power/state
POWER_SUPPLY_DIR=/sys/class/power_supply
POWER_RTC_WAKE_DIR=/sys/class/rtc/rtc1
POWER_FRONTLIGHT_DIR=/sys/class/backlight
if [ -r /etc/libra2-linux/layout.conf ]; then
	# shellcheck source=/dev/null
	. /etc/libra2-linux/layout.conf
fi

# --- step 0: everything this needs must exist -------------------------------

command -v pm >/dev/null 2>&1 || { say "no pm on this device"; exit 1; }

if [ ! -e "${POWER_STATE}" ]; then
	say "there is no ${POWER_STATE} on this kernel, so it cannot suspend at all"
	say "that IS the finding: record it and stop"
	exit 1
fi
states="$(cat "${POWER_STATE}" 2>/dev/null)"
say "${POWER_STATE} offers: ${states}"

if [ "${deep}" -eq 1 ]; then
	want=mem
else
	want=standby
fi
case " ${states} " in
*" ${want} "*) ;;
*)
	say "this kernel does not offer '${want}', so that leg cannot be run"
	exit 1
	;;
esac

if [ "${deep}" -eq 0 ] && [ ! -r "${POWER_RTC_WAKE_DIR}/since_epoch" ]; then
	say "no ${POWER_RTC_WAKE_DIR}/since_epoch, so there is no clock to set the alarm against"
	say "EXPECTED on the mainline kernel, and it is not a fault in this script."
	say "layout.conf's rtc1 is the STOCK kernel's numbering. On 7.1.10 the SNVS"
	say "RTC is built in and the PMIC's is a module nothing loads, so the SNVS is"
	say "rtc0 and there is no rtc1 at all. See docs/power/sleep.md. Read"
	say "  cat /sys/class/rtc/rtc*/name"
	say "and run the deep leg with --deep, which needs no alarm."
	exit 1
fi

# The pack, found by type rather than by name, the same way libra2-powerd does
# it: the stock kernel called it "battery" and the mainline one calls it
# "bd71828_bat", and a hardcoded name is a gauge that stops reporting silently.
battery=""
for d in "${POWER_SUPPLY_DIR}"/*; do
	[ -r "${d}/type" ] || continue
	[ "$(cat "${d}/type" 2>/dev/null)" = "Battery" ] || continue
	battery="${d}"
	break
done
[ -n "${battery}" ] || say "no power supply of type Battery: there will be no current figures"

fb=/dev/fb0
have_fb=0
if [ -r "${fb}" ] && command -v md5sum >/dev/null 2>&1; then
	have_fb=1
else
	say "cannot read ${fb} with md5sum, so the panel check is skipped"
fi

# --- step 1: the environment, recorded before anything is touched -----------

{
	printf 'label:      %s\n' "${label:-(none)}"
	printf 'when:       %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ' 2>/dev/null)"
	printf 'leg:        %s\n' "$([ "${deep}" -eq 1 ] && echo "deep (mem), ended by the power button" || echo "standby, ended by the rtc1 alarm after ${wake_in}s")"
	printf 'settle:     %s s\n' "${settle}"
	printf 'samples:    %s\n' "${samples}"
	printf 'states:     %s\n' "${states}"
	printf 'battery:    %s\n' "${battery:-none}"
	printf 'uname:      %s\n' "$(uname -a)"
	printf 'version:    %s\n' "$(cat /etc/libra2-linux/version 2>/dev/null || echo unknown)"
	printf 'cmdline:    %s\n' "$(cat /proc/cmdline 2>/dev/null)"
	printf 'uptime:     %s\n' "$(cat /proc/uptime 2>/dev/null)"
	echo
	echo '--- rtc nodes, because the numbering is not assumed ---'
	for r in /sys/class/rtc/*; do
		[ -d "${r}" ] || continue
		printf '%s name=%s since_epoch=%s\n' "${r##*/}" \
			"$(cat "${r}/name" 2>/dev/null)" \
			"$(cat "${r}/since_epoch" 2>/dev/null)"
	done
	echo
	echo '--- wakeup-capable devices the kernel admits to ---'
	# One line per device with a power/wakeup attribute. On the stock 4.1.15
	# kernel the evdev nodes had none at all and wake capability was
	# driver-level and invisible (docs/plans/round-2b.md). If these lines
	# are here at all, that has changed and is worth knowing.
	for w in /sys/class/*/*/device/power/wakeup /sys/devices/platform/*/power/wakeup; do
		[ -r "${w}" ] || continue
		printf '%s = %s\n' "${w}" "$(cat "${w}" 2>/dev/null)"
	done
	echo
	echo '--- the sleep cover, if the input node advertises it ---'
	# SW_LID is bit 0 of the EV_SW capability mask, so a node that carries
	# the cover has a non-zero "sw" line. This is how the bench confirms the
	# key-cover node in the device tree actually reached userspace.
	for c in /sys/class/input/event*/device/capabilities/sw; do
		[ -r "${c}" ] || continue
		n="${c#/sys/class/input/}"
		printf '%s sw=%s name=%s\n' "${n%%/*}" "$(cat "${c}" 2>/dev/null)" \
			"$(cat "/sys/class/input/${n%%/*}/device/name" 2>/dev/null)"
	done
	echo
	echo '--- frontlight before ---'
	for d in "${POWER_FRONTLIGHT_DIR}"/*; do
		[ -r "${d}/brightness" ] || continue
		printf '%s brightness=%s max=%s\n' "${d##*/}" \
			"$(cat "${d}/brightness" 2>/dev/null)" \
			"$(cat "${d}/max_brightness" 2>/dev/null)"
	done
} >"${outdir}/environment.txt" 2>&1

dmesg >"${outdir}/dmesg-before.txt" 2>/dev/null || true
pm status >"${outdir}/pm-status-before.txt" 2>&1 || true

say "capture directory: ${outdir}"
say "IF YOU ARE ON THE USB CABLE, this ssh session will be dropped by the resume."
say "The gadget re-enumerates and no TCP session crosses that. Run this under"
say "nohup and read ${outdir} afterwards."

# --- step 2: the idle baseline ----------------------------------------------

say "letting the device settle for ${settle}s before the baseline"
sleep "${settle}"

{
	printf '# %s samples of current_now and voltage_now, one a second, awake and idle\n' "${samples}"
	printf '# uA and uV as the driver reports them; a negative current is a discharge\n'
	i=0
	while [ "${i}" -lt "${samples}" ]; do
		if [ -n "${battery}" ]; then
			printf '%s %s %s %s\n' \
				"$(cut -d' ' -f1 /proc/uptime 2>/dev/null)" \
				"$(cat "${battery}/current_now" 2>/dev/null || echo unknown)" \
				"$(cat "${battery}/voltage_now" 2>/dev/null || echo unknown)" \
				"$(cat "${battery}/capacity" 2>/dev/null || echo unknown)"
		else
			printf '# no battery node\n'
		fi
		i=$((i + 1))
		[ "${i}" -lt "${samples}" ] && sleep 1
	done
} >"${outdir}/idle-current.txt" 2>&1

say "idle baseline written to ${outdir}/idle-current.txt"
say "NOTE: there is no suspended current figure in this capture and there cannot be."
say "Nothing runs while the CPU is suspended, so nothing reads the gauge. The"
say "suspended draw needs a meter on the battery leads."

# --- step 3: the panel, before ----------------------------------------------

fb_before=""
if [ "${have_fb}" -eq 1 ]; then
	fb_before="$(md5sum <"${fb}" 2>/dev/null | cut -d' ' -f1)"
	printf '%s\n' "${fb_before}" >"${outdir}/fb-before.md5"
	say "framebuffer before: ${fb_before}"
fi

# --- step 4: the cycle ------------------------------------------------------

if [ "${deep}" -eq 1 ]; then
	say "writing the deep sleep now. NOTHING BUT THE POWER BUTTON is known to"
	say "end it. Press the power button when you are ready to bring it back."
	pm_args="suspend"
else
	say "writing the standby sleep now, with the rtc1 alarm armed for ${wake_in}s"
	pm_args="suspend --wake-in ${wake_in}"
fi

# The bracket. /proc/uptime read by the shell's own builtin, immediately either
# side of the call, so the only thing between the two reads is the cycle
# itself. Same instrument as page-turn-probe.sh, same reason: a read that costs
# a fork would put the fork inside the measurement.
read -r up_before _ </proc/uptime
# Deliberately unquoted: pm_args is a list of arguments, not one.
# shellcheck disable=SC2086
pm ${pm_args} >"${outdir}/pm-output.txt" 2>&1
pm_status=$?
read -r up_after _ </proc/uptime

dmesg >"${outdir}/dmesg-after.txt" 2>/dev/null || true

# --- step 5: the panel, after -----------------------------------------------

fb_after=""
panel_verdict="not checked"
if [ "${have_fb}" -eq 1 ]; then
	fb_after="$(md5sum <"${fb}" 2>/dev/null | cut -d' ' -f1)"
	printf '%s\n' "${fb_after}" >"${outdir}/fb-after.md5"
	if [ "${fb_after}" = "${fb_before}" ]; then
		panel_verdict="KEPT its image"
	else
		panel_verdict="CHANGED, which means something cleared or repainted it"
	fi
fi

# --- step 6: the report -----------------------------------------------------

# Whole seconds. The shell has no floating point and the numbers that matter
# here are seconds, not milliseconds: a resume anybody would call fast is
# one or two seconds, and the uptime file has two decimal places if a later
# round wants them from the raw capture.
bracket="$(awk -v a="${up_before}" -v b="${up_after}" 'BEGIN { printf "%.2f", b - a }' 2>/dev/null)"
[ -n "${bracket}" ] || bracket="unknown"

{
	printf 'label:            %s\n' "${label:-(none)}"
	printf 'leg:              %s\n' "$([ "${deep}" -eq 1 ] && echo "deep (mem)" || echo "standby, --wake-in ${wake_in}")"
	printf 'pm exit status:   %s\n' "${pm_status}"
	printf 'uptime before:    %s\n' "${up_before}"
	printf 'uptime after:     %s\n' "${up_after}"
	printf 'wall across pm:   %s s\n' "${bracket}"
	if [ "${deep}" -eq 0 ]; then
		printf 'asked for:        %s s\n' "${wake_in}"
		printf 'overhead:         %s s  (bracket minus the alarm: the teardown,\n' \
			"$(awk -v b="${bracket}" -v w="${wake_in}" 'BEGIN { printf "%.2f", b - w }' 2>/dev/null)"
		printf '                  the sleep card wait, and the resume itself)\n'
	fi
	printf 'panel:            %s\n' "${panel_verdict}"
	printf 'fb before:        %s\n' "${fb_before:-not checked}"
	printf 'fb after:         %s\n' "${fb_after:-not checked}"
	echo
	echo '--- the kernel own account of the cycle ---'
	# The lines the PM core writes either side of a suspend. If there are
	# none, the write never reached the suspend path, which is a different
	# failure from one that suspended and came back wrong.
	diff "${outdir}/dmesg-before.txt" "${outdir}/dmesg-after.txt" 2>/dev/null |
		sed -n 's/^> //p' | grep -iE 'PM:|suspend|resume|wakeup|epdc|fp9931' |
		head -n 60
	echo
	echo '--- frontlight after: it should read exactly what environment.txt did ---'
	for d in "${POWER_FRONTLIGHT_DIR}"/*; do
		[ -r "${d}/brightness" ] || continue
		printf '%s brightness=%s\n' "${d##*/}" "$(cat "${d}/brightness" 2>/dev/null)"
	done
} >"${outdir}/report.txt" 2>&1

pm status >"${outdir}/pm-status-after.txt" 2>&1 || true

say "----------------------------------------------------------------"
cat "${outdir}/report.txt"
say "----------------------------------------------------------------"
say "everything is in ${outdir}"

if [ "${pm_status}" -ne 0 ]; then
	say "pm exited ${pm_status}: read ${outdir}/pm-output.txt, the device did not sleep"
	exit 1
fi
exit 0

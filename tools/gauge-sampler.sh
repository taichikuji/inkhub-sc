#!/bin/sh
# gauge-sampler.sh - the battery node, one line a second, into a card log,
# on the device.
#
# Round 85's bench protocol (docs/plans/round-85-coulomb-gauge.md section 12)
# judges the coulomb-counter gauge off the cable, and every off-cable leg
# loses ssh: bench access is USB, so dcin reads 1 whenever a hand is on the
# device, and the gauge's ceiling, floor, rest and empty anchors, the honest
# climb and powerd's 5 and 2 all need the cable out. So the instrument is
# this file, started under nohup BEFORE the unplug, writing one line a second
# to /mnt/onboard/libra2-linux/log/gauge/<stamp>[-label].txt until its time
# is up, and read after the replug:
#
#   nohup sh /mnt/onboard/libra2-linux/tools/gauge-sampler.sh --seconds 900 --label c1-40-unplug </dev/null >/dev/null 2>&1 &
#
#   --seconds N   how long to run (default 600; 0 runs until --stop or a reboot)
#   --interval N  seconds between lines (default 1)
#   --label TEXT  what this leg is; goes into the file name
#   --stop        ask a running sampler to finish at its next line
#   --dry-run     print the header and one line to stdout, write nothing
#
# Every field is read with cat 2>/dev/null and an absent or refusing file is
# an empty field: charge_now, charge_full, charge_counter and
# time_to_empty_avg read ENODATA until the gauge's first tick,
# time_to_empty_avg reads ENODATA while charging or under 5 mA, and a kernel
# without patch 0045 has none of them, and the line still comes. A mem sleep
# simply stops the lines until the wake, so the stamp jump either side of a
# sleep is the sleep and the two readings around it are criterion 4's.
# Nothing here writes to sysfs, nothing reads debugfs (the kernel's
# charge_counter is the number), and dmesg is not copied: the syslog on the
# card keeps it. The record is the file; nothing is printed.
set -u

seconds=600
interval=1
label=""
stop=0
dry=0
while [ $# -gt 0 ]; do
	case "$1" in
	--seconds) seconds="$2"; shift 2 ;;
	--interval) interval="$2"; shift 2 ;;
	--label) label="$2"; shift 2 ;;
	--stop) stop=1; shift ;;
	--dry-run) dry=1; shift ;;
	*) echo "gauge-sampler: unknown argument $1" >&2; exit 2 ;;
	esac
done

out=/mnt/onboard/libra2-linux/log/gauge
stopfile=/tmp/gauge-sampler.stop
if [ "$stop" -eq 1 ]; then
	: > "$stopfile"
	exit 0
fi
rm -f "$stopfile"

battery=""
for d in /sys/class/power_supply/*; do
	[ "$(cat "$d/type" 2>/dev/null)" = "Battery" ] && { battery="$d"; break; }
done
[ -n "$battery" ] || { echo "gauge-sampler: no battery node" >&2; exit 1; }

# One field: the file's first line, or nothing.
field() {
	cat "$battery/$1" 2>/dev/null
}
line() {
	printf '%s %s %s %s %s %s %s %s %s %s %s\n' \
		"$(date -u +%FT%TZ)" "$(cut -d. -f1 /proc/uptime)" \
		"$(field capacity)" "$(field capacity_level)" \
		"$(field charge_now)" "$(field charge_full)" "$(field charge_counter)" \
		"$(field current_now)" "$(field voltage_now)" "$(field status)" \
		"$(field time_to_empty_avg)"
}
header() {
	echo "gauge-sampler label=${label:-none} seconds=$seconds interval=$interval battery=$battery"
	echo "kernel $(uname -r), boot $(cut -d. -f1 /proc/uptime)s up, $(date -u +%FT%TZ)"
	echo "columns: stamp uptime capacity capacity_level charge_now charge_full charge_counter current_now voltage_now status time_to_empty_avg"
}

if [ "$dry" -eq 1 ]; then
	header
	line
	exit 0
fi

mkdir -p "$out" || exit 1
rec="$out/$(date +%Y%m%d-%H%M%S)${label:+-$label}.txt"
{
	header
	echo "pid $$"
} > "$rec"
n=0
while :; do
	line >> "$rec"
	n=$((n + 1))
	if [ -e "$stopfile" ]; then
		echo "stopped after $n lines at $(date -u +%FT%TZ)" >> "$rec"
		rm -f "$stopfile"
		break
	fi
	if [ "$seconds" -gt 0 ] && [ $((n * interval)) -ge "$seconds" ]; then
		echo "done after $n lines at $(date -u +%FT%TZ)" >> "$rec"
		break
	fi
	sleep "$interval"
done

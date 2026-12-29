#!/bin/sh
# A steady load for the gauge's discharge, on the device, under nohup:
# both frontlight channels at their maximum and a Wi-Fi scan every minute,
# which takes the awake draw from about 120 mA to roughly 250 mA so a
# discharge from full to the 2 percent power off fits in a working day.
#
#   nohup sh /mnt/onboard/libra2-linux/tools/gauge-load.sh [--minutes N] </dev/null >/dev/null 2>&1 &
#   sh /mnt/onboard/libra2-linux/tools/gauge-load.sh --stop
#
# The launcher owns the frontlight and may put its own levels back on an
# event; the loop rewrites the maximum every minute for that reason. --stop
# ends the loop and puts both channels at zero. Nothing here writes a PMIC
# register or a gauge file; the sampler (tools/gauge-sampler.sh) is the
# instrument and runs separately.
minutes=0; stop=0
while [ $# -gt 0 ]; do
	case "$1" in
	--minutes) minutes=$2; shift 2 ;;
	--stop) stop=1; shift ;;
	*) echo "usage: $0 [--minutes N] [--stop]" >&2; exit 2 ;;
	esac
done
pidfile=/run/libra2-gauge-load.pid
if [ "$stop" -eq 1 ]; then
	[ -f "$pidfile" ] && kill "$(cat "$pidfile")" 2>/dev/null
	rm -f "$pidfile"
	for b in /sys/class/backlight/*; do echo 0 > "$b/brightness" 2>/dev/null; done
	echo "gauge-load: stopped, frontlight off"
	exit 0
fi
echo $$ > "$pidfile"
n=0
while :; do
	for b in /sys/class/backlight/*; do
		cat "$b/max_brightness" > "$b/brightness" 2>/dev/null
	done
	/usr/sbin/libra2-wifi scan >/dev/null 2>&1
	n=$((n + 1))
	[ "$minutes" -gt 0 ] && [ "$n" -ge "$minutes" ] && break
	sleep 60
done
rm -f "$pidfile"

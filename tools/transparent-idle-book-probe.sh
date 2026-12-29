#!/bin/sh
# transparent-idle-book-probe.sh - round 97's hands-on proof, on the device.
#
# Justin, 23 September 2026: transparent sleep in books, with a turn of the
# device and the buttons waking it, and the same in every app that does not
# need a constant refresh. On the cable none of it can happen (a cable holds
# the idle off), so the proof is an unplugged window, and this is the
# recorder for it.
#
# IT HOLDS NOTHING. Not the nosuspend hook and not the idle work lock: the
# whole point is that the device sleeps behind the page while this waits.
# It is frozen with everything else while the device sleeps and carries on
# when it wakes, so its own polling costs a few wakes of nothing.
#
# Run it DETACHED over ssh, because the resume drops the session:
#   nohup sh /tmp/transparent-idle-book-probe.sh --minutes 20 >/dev/null 2>&1 &
# then pull the cable. It records from the unplug until the cable goes back
# in or the minutes run out, whichever is first, and writes one file:
#   /mnt/onboard/libra2-linux/log/transparent-idle/<stamp>.txt
# whose last line starts "summary".
#
#   --minutes N   the longest window to record (default 20)
#   --no-wait     do not wait for the unplug (for a dry look on the cable)
set -u

minutes=20
wait=1
while [ $# -gt 0 ]; do
	case "$1" in
	--minutes) minutes="$2"; shift 2 ;;
	--no-wait) wait=0; shift ;;
	*) echo "transparent-idle-book-probe: unknown argument $1" >&2; exit 2 ;;
	esac
done
case "$minutes" in '' | *[!0-9]*) echo "--minutes wants a whole number" >&2; exit 2 ;; esac

trap '' HUP
dir=/mnt/onboard/libra2-linux/log/transparent-idle
mkdir -p "$dir" || exit 1
out="$dir/$(date -u +%Y%m%dT%H%M%SZ).txt"
log=/mnt/onboard/libra2-linux/log/power.log
accel=/sys/bus/i2c/devices/0-001e
say() { printf '%s %s\n' "$(cut -d' ' -f1 /proc/uptime)" "$*" >>"$out"; }

bat=""
for d in /sys/class/power_supply/*; do
	[ "$(cat "$d/type" 2>/dev/null)" = "Battery" ] && { bat="$d"; break; }
done
[ -n "$bat" ] || { echo "no battery node" >"$out"; exit 1; }

say "armed: $(uname -r), minutes $minutes"
say "hook: $(cat /run/libra2-nosuspend 2>/dev/null || echo none)"
say "accel wake: $(cat "$accel/power/wakeup" 2>/dev/null || echo 'no switch (kernel without 0061?)')"
say "accel irq: $(grep kx022a /proc/interrupts 2>/dev/null | tr -s ' ')"
say "gpio-keys wake: $(cat /sys/devices/platform/gpio-keys/power/wakeup 2>/dev/null || echo '?')"
say "tier: $(cat /sys/power/state-extended 2>/dev/null || echo '?')"

if [ "$wait" -eq 1 ]; then
	say "waiting for the cable to be pulled ($(cat "$bat/status" 2>/dev/null))"
	while [ "$(cat "$bat/status" 2>/dev/null)" != "Discharging" ]; do sleep 5; done
fi
say "unplugged: battery $(cat "$bat/voltage_now" 2>/dev/null) uV, $(cat "$bat/capacity" 2>/dev/null)%"

# Where the logs stood at the unplug, so only the window is read afterwards.
# The kernel's timestamps stop while the device sleeps, so its log is cut at
# a line this probe writes into it rather than at a time.
log_from=$(( $(wc -l <"$log" 2>/dev/null || echo 0) + 1 ))
mark="transparent-idle-probe: unplugged $$"
echo "$mark" >/dev/kmsg 2>/dev/null || say "could not mark the kernel log"
# /proc/uptime counts the time asleep, so the window is wall time.
start="$(cut -d' ' -f1 /proc/uptime)"
end_at=$(( ${start%.*} + minutes * 60 ))
since_mark() { dmesg 2>/dev/null | awk -v m="$mark" 'found { print } index($0, m) { found = 1 }'; }

while :; do
	now="$(cut -d' ' -f1 /proc/uptime)"
	[ "${now%.*}" -ge "$end_at" ] && { say "the window is over"; break; }
	[ "$(cat "$bat/status" 2>/dev/null)" = "Discharging" ] || { say "the cable is back"; break; }
	sleep 5
done
say "ended: battery $(cat "$bat/voltage_now" 2>/dev/null) uV, $(cat "$bat/capacity" 2>/dev/null)%"

say "--- libra2-powerd, transparent idle, from the unplug"
tail -n +"$log_from" "$log" 2>/dev/null |
	grep -E 'transparent idle|stood down|holding off' >>"$out"
say "--- kernel, from the unplug: the gauge, the sensor, anything that nobody cared about"
since_mark |
	grep -E 'gauge: resumed after|kx022a|0-001e|nobody cared|Disabling IRQ|PM: suspend' >>"$out"

sleeps="$(tail -n +"$log_from" "$log" 2>/dev/null | grep -c 'transparent idle: asleep for')"
asleep_ms="$(tail -n +"$log_from" "$log" 2>/dev/null |
	sed -n 's/.*transparent idle: asleep for \([0-9]*\) ms.*/\1/p' |
	awk '{ s += $1 } END { print s + 0 }')"
turns="$(tail -n +"$log_from" "$log" 2>/dev/null | grep -c 'woken by a turn of the device')"
moved="$(since_mark |
	sed -n 's/.*counter moved \(-\{0,1\}[0-9]*\) uAh.*/\1/p' |
	awk '{ s += $1 } END { print s + 0 }')"
nobody="$(dmesg 2>/dev/null | grep -c 'nobody cared')"
say "summary: $sleeps transparent sleep(s), $asleep_ms ms asleep, $turns woken by a turn, gauge counter moved $moved uAh over the resumes, nobody-cared lines since boot: $nobody"

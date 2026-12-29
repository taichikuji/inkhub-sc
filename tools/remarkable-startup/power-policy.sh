#!/bin/sh
# Shared idle policy. The InkHub session owns display and power actions.
set -eu
mode=${1:---observe}
[ "$#" -le 1 ] || exit 2
case "$mode" in --observe|--active) ;; *) exit 2 ;; esac
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
export INKHUB_REMARKABLE_ROOT="$root"
model="$(tr -d '\000' </proc/device-tree/model)"
case "$model" in
'reMarkable 1.0'|'reMarkable 2.0'|'reMarkable Tatsu') ;;
*) exit 2 ;;
esac
# The installer must create this private configuration explicitly.
[ -f "$root/preferences/power.conf" ] || exit 2
# Private run files survive a reboot. Let this daemon publish a fresh warning.
if [ "$mode" = --active ]; then rm -f "$root/run/libra2-low-battery"; fi
set -- "$root/bin/libra2-powerd" \
    -K -l '' -G '' -c "$root/preferences/power.conf" \
    -p "$root/run/powerd.pid" \
    -k "$root/run/power-sleep.lock" \
    -I "$root/run/power-inhibit" \
    -U "$root/run/usb-share-active" \
    -m "$root/bin/remarkable-power-request" \
    -O "$root/startup/power-off.sh" \
    -w "$root/run/libra2-low-battery" -L ''
# EVERY INPUT NODE FEEDS THE IDLE CLOCK, and on the reMarkable 2 that is a
# decision rather than a leftover. Round 2's deliverable 3 left it to the
# round that turns the timers on; round 7 is that round and this is the
# answer.
#
# The nodes here, read on the unit on 17 September 2026: event0 is
# 30370000.snvs:snvs-powerkey and offers KEY_POWER alone, event1 is the
# Wacom I2C Digitizer and event2 is pt_mt, the Parade touch controller.
# All three are a person: a finger, a pen and the one button. A reader
# annotating a page with the pen and never touching the glass is using the
# device, and an idle clock fed by the touchscreen alone would put the
# tablet to sleep under their hand. So all of them, and the loop stays as
# it is.
#
# THE BUTTON IS ACTIVITY AND NOTHING ELSE, which is what -K above says:
# the foreground session owns the power key. The session reads the same
# node through Watch::WithPower and runs its own sleep, so without -K a
# short press would be two sleeps, one from each owner.
#
# NOTHING IS GRABBED. These are opened read-only and no EVIOCGRAB is taken
# anywhere, so the session and the reader go on seeing every event.
for input in /dev/input/event*; do
    [ -e "$input" ] && set -- "$@" -i "$input"
done
# Observation remains the default; active runs must be requested explicitly.
if [ "$mode" = --observe ]; then set -- "$@" -n; fi
exec "$@"

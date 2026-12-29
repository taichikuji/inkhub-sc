#!/bin/sh
# Bench-only remaining watchdog reproducer: battery power, rejected retained
# sleep, then the real saved-switch off/on path. Requires local USB recovery.
# Not an energy measurement. The normal guarded pm is never replaced.
set -eu
[ "$#" = 1 ] || exit 2
capture=$1
case "$capture" in /root/*) ;; *) exit 2;; esac
[ ! -e "$capture" ]
[ -e /run/libra2-nosuspend ]
[ ! -d /sys/class/bluetooth/hci0 ] || { echo 'Bluetooth must be off for isolation'; exit 2; }
found=0
for supply in /sys/class/power_supply/*/online; do
 [ -r "$supply" ] || continue
 found=1
 [ "$(cat "$supply")" = 0 ] || { echo 'unplug external power first'; exit 2; }
done
[ "$found" = 1 ]
for light in /sys/class/backlight/*/brightness; do [ "$(cat "$light")" = 0 ]; done
[ "$(cat /sys/class/net/wlan0/operstate)" = up ]
[ "$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)" = schedutil ]
record=/root/round76-kmsg-record
scratch=$(mktemp -d /run/radio-reset.XXXXXX)
cp /mnt/onboard/libra2-linux/power.conf "$scratch/power.conf"
printf '\nwifi_on_suspend = keep\n' >>"$scratch/power.conf"
sed "s|^POWER_CONF=.*|POWER_CONF=$scratch/power.conf|" /usr/sbin/pm >"$scratch/pm"
"$record" /dev/kmsg "$capture" &
recorder_pid=$!
cleanup() {
 /usr/sbin/libra2-wifi on || true
 touch /run/libra2-nosuspend
 kill "$recorder_pid" 2>/dev/null || true
 wait "$recorder_pid" || true
 rm -rf "$scratch"
}
trap cleanup EXIT
trap 'exit 143' HUP INT TERM
sleep 1
mark() { "$record" --mark "$capture" "$*"; }
mark "start boot=$(cat /proc/sys/kernel/random/boot_id)"
# A nonexistent module directory suppresses only the new userspace guard in
# this temporary copy. The 20-second RTC alarm also bounds an unexpected sleep.
set +e
POWER_MODULE_DIR="$scratch/no-modules" sh "$scratch/pm" suspend --wake-in 20
result=$?
set -e
mark "retained-suspend-return=$result"
[ "$result" = 1 ] || { echo 'did not reproduce expected rejection; stopping'; exit 1; }
/usr/sbin/libra2-wifi on
mark before-saved-switch-off
/usr/sbin/libra2-wifi off
mark after-saved-switch-off
n=0
while [ "$n" -lt 65 ]; do
 for field in current_now voltage_now temp capacity; do
  mark "sample=$n before-$field"
  value=$(cat "/sys/class/power_supply/bd71828_bat/$field")
  mark "sample=$n after-$field value=$value"
 done
 n=$((n + 1))
 sleep 1
done
mark "complete boot=$(cat /proc/sys/kernel/random/boot_id)"

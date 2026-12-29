#!/bin/sh
# Functional diagnosis, NOT an energy comparison: synchronous checkpoints
# deliberately add storage I/O. Requires the owner's local recovery availability.
# Usage: wifi-off-cable.sh /root/NEW_CAPTURE_DIRECTORY
set -eu
recorder=/root/round76-kmsg-record
init=/etc/init.d/S40libra2-wifi
[ "$#" = 1 ] || { echo 'provide a new /root/capture directory' >&2; exit 2; }
capture=$1
case "$capture" in /root/*) ;; *) exit 2;; esac
[ ! -e "$capture" ] || { echo 'capture already exists' >&2; exit 2; }
[ -x "$recorder" ]
[ -e /run/libra2-nosuspend ]
# USB must actually be unplugged; do not confuse a USB-powered test with this.
found=0
for supply in /sys/class/power_supply/*/online; do
 [ -r "$supply" ] || continue
 found=1
 [ "$(cat "$supply")" = 0 ] || { echo 'unplug external power first' >&2; exit 2; }
done
[ "$found" = 1 ]
for light in /sys/class/backlight/*/brightness; do
 [ "$(cat "$light")" = 0 ] || { echo 'frontlights must be off' >&2; exit 2; }
done
[ "$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)" = schedutil ]
[ "$(cat /sys/class/net/wlan0/operstate)" = up ]
"$recorder" /dev/kmsg "$capture" &
recorder_pid=$!
radio_touched=0
mark() { "$recorder" --mark "$capture" "$(date -u +%FT%TZ) $*"; }
restore() {
 # Restoration must still run if recording filled up or failed.
 if [ "$radio_touched" = 1 ]; then
  mark restore-radio-start || true
  if "$init" start; then mark restore-radio-returned || true; else
   mark restore-radio-failed || true
  fi
 fi
 touch /run/libra2-nosuspend
 kill "$recorder_pid" 2>/dev/null || true
 wait "$recorder_pid" || true
}
trap restore EXIT
trap 'exit 143' HUP INT TERM
tries=0
while [ ! -f "$capture/kernel.1.log" ]; do
 kill -0 "$recorder_pid"
 tries=$((tries + 1))
 [ "$tries" -le 5 ] || exit 1
 sleep 1
done
mark "start boot=$(cat /proc/sys/kernel/random/boot_id) kernel=$(uname -r)"
radio_touched=1
mark before-radio-stop
# Keep the persisted switch on, so a watchdog reboot can reconnect by itself.
"$init" stop
mark after-radio-stop
n=0
while [ "$n" -lt 65 ]; do
 kill -0 "$recorder_pid"
 for field in current_now voltage_now temp capacity; do
  mark "sample=$n before-$field"
  value=$(cat "/sys/class/power_supply/bd71828_bat/$field")
  mark "sample=$n after-$field value=$value"
 done
 n=$((n + 1))
 sleep 1
done
mark "samples-complete boot=$(cat /proc/sys/kernel/random/boot_id)"

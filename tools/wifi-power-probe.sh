#!/bin/sh
# Awake-only off-cable Wi-Fi comparison. Never infer sleep current from this.
# Start at idle Home via nohup; radio-off temporarily removes SSH access.
set -eu
# A radio-off watchdog reset is under investigation on the bench kernel.
# Do not start another energy comparison until recovery is available locally.
[ "${ALLOW_RADIO_OFF:-0}" = 1 ] || { echo 'Radio-off reset unresolved; set ALLOW_RADIO_OFF=1 only with local recovery available.' >&2; exit 2; }
printf 'boot_id=%s started=%s\n' "$(cat /proc/sys/kernel/random/boot_id)" "$(date -u +%FT%TZ)" >&2
samples=${SAMPLES:-45}
settle=${SETTLE:-15}
for value in "$samples" "$settle"; do
 case "$value" in ''|*[!0-9]*) echo 'invalid sample timings' >&2; exit 2;; esac
done
[ "$samples" -gt 0 ] || exit 2
battery=/sys/class/power_supply/bd71828_bat
wifi=/usr/sbin/libra2-wifi
check_conditions() {
 found=0
 for supply in /sys/class/power_supply/*/online; do
  [ -r "$supply" ] || continue
  found=1
  read -r value < "$supply"
  [ "$value" = 0 ] || { echo 'external power present' >&2; return 1; }
 done
 [ "$found" = 1 ] || { echo 'external power status missing' >&2; return 1; }
 found=0
 for light in /sys/class/backlight/*/brightness; do
  [ -r "$light" ] || continue
  found=1
  read -r value < "$light"
  [ "$value" = 0 ] || { echo 'frontlight is not off' >&2; return 1; }
 done
 [ "$found" = 1 ] || return 1
 read -r selected < /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor
 [ "$selected" = schedutil ] || { echo 'schedutil required' >&2; return 1; }
}
check_conditions
[ -e /run/libra2-nosuspend ] || { echo 'development sleep hold required' >&2; exit 1; }
[ -d /sys/class/net/wlan0 ] || { echo 'start with Wi-Fi on' >&2; exit 1; }
read -r state < /sys/class/net/wlan0/operstate
[ "$state" = up ] || { echo 'start with Wi-Fi associated' >&2; exit 1; }
restore() { "$wifi" on >&2; }
trap restore EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP
sample() {
 check_conditions
 read -r uptime _ignored < /proc/uptime
 read -r current < "$battery/current_now"
 read -r voltage < "$battery/voltage_now"
 read -r temperature < "$battery/temp"
 read -r capacity < "$battery/capacity"
 printf '%s,%s,%s,%s,%s,%s\n' "$1" "$uptime" "$current" "$voltage" "$temperature" "$capacity"
}
window() {
 sleep "$settle"
 n=0
 while [ "$n" -lt "$samples" ]; do
  sample "$1"
  sleep 1
  n=$((n + 1))
 done
}
printf 'phase,uptime_s,current_uA,voltage_uV,temperature_raw,capacity_raw\n'
window wifi_on_before
echo radio-off-start >&2
sync
"$wifi" off >&2
echo radio-off-returned >&2
sync
window wifi_off
# Sample the complete bring-up concurrently, including association and DHCP.
# End the reconnect phase only once the helper returns, then settle again.
"$wifi" on >&2 &
reconnect_pid=$!
while kill -0 "$reconnect_pid" 2>/dev/null; do
 sample reconnect
 sleep 1
done
wait "$reconnect_pid"
window wifi_on_after

echo comparison-complete >&2
sync

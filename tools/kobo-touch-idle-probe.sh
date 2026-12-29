#!/bin/sh
# Operator-only first-tap proof, not an automatic idle policy.
# Keeps the current page, with a bounded RTC fallback and the pm lock.
set -eu
case "${1:-}" in --plan|--arm) ;; *) exit 2 ;; esac
duration=${2:-60}
case "$duration" in 60|1200) ;; *) echo 'Duration must be 60 or 1200 seconds.' >&2; exit 2 ;; esac
mode=${3:-touch}
case "$mode" in touch|explicit) ;; *) echo 'Mode must be touch or explicit.' >&2; exit 2 ;; esac
base=/mnt/onboard/libra2-linux
wake=/sys/bus/i2c/devices/1-0010/power/wakeup
alarm=/sys/class/rtc/rtc1/wakealarm
ac=/sys/class/power_supply/bd71828_ac/online
console=/sys/module/printk/parameters/console_suspend
preflight() {
test "$(tr -d '\000' </proc/device-tree/model)" = 'Kobo Libra 2'
test "$(cat "$wake")" = disabled
test -z "$(cat "$alarm")"
grep -Eq '^idle_minutes[[:space:]]*=[[:space:]]*never$' "$base/power.conf"
grep -Eq '^power_off_minutes[[:space:]]*=[[:space:]]*never$' "$base/power.conf"
test "$(cat "$base/wifi/switch")" = off
test "$(cat "$base/bluetooth/switch")" = off
test ! -d /sys/class/net/wlan0
test ! -d /sys/class/bluetooth/hci0
for light in 0-0036 1-0036; do
    test "$(cat /sys/class/backlight/$light/brightness)" = 0
done
}
preflight
test "$1" != --plan || { echo "Ready: one $mode sleep, $duration-second alarm fallback."; exit 0; }
work=$(mktemp -d "$base/log/touch-idle.XXXXXX")
echo "$work"
cat /proc/sys/kernel/random/boot_id > "$work/boot-id"
printf '%s\n' "$mode" > "$work/mode"
locked=0
alarm_owned=0
touch_owned=0
console_owned=0
phase=initializing
status() {
    phase=$1
    printf '%s %s\n' "$(date +%s)" "$phase" >> "$work/status"
    printf '%s: %s\n' "$mode" "$phase"
}
wait_for_unplug() {
    status waiting-for-usb-removal
    while :; do
        case "$(cat "$ac")" in
            0) return 0 ;;
            1) sleep 5 ;;
            *) echo 'Cannot determine USB power state; refusing sleep.' >&2; return 1 ;;
        esac
    done
}
cat /sys/module/anatop/parameters/sll_snvs_isolation > "$work/snvs-isolation"
cleanup() {
    rc=$?
    trap - EXIT HUP INT TERM
    set +e
    if [ "$locked" = 1 ]; then
        if [ "$touch_owned" = 1 ]; then
            printf 'disabled\n' > "$wake" || rc=1
        fi
        if [ "$alarm_owned" = 1 ]; then
            printf '0\n' > "$alarm" || rc=1
        fi
        if [ "$console_owned" = 1 ]; then
            printf '%s\n' "$old_console" > "$console" || rc=1
        fi
        rm -f /run/libra2-pm.lock
    fi
    dmesg > "$work/kernel-log"
    printf '%s\n' "$rc" > "$work/exit-status"
    if [ "$rc" != 0 ]; then
        printf 'Failed during %s (exit %s)\n' "$phase" "$rc" | tee "$work/error" >&2
    fi
    exit "$rc"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
wait_for_unplug
status validating-after-unplug
preflight
# Do not race a real sleep, nor clear a lock owned by another process.
(set -C; printf '%s transparent-probe\n' "$$" > /run/libra2-pm.lock)
locked=1
preflight
test "$(cat "$ac")" = 0
test ! -e /run/libra2-sleep-card
test -z "$(cat "$alarm")"
old_console=$(cat "$console")
printf '%s\n' "$old_console" > "$work/console-before"
# Require the panel rail to have settled after the last live-screen update.
status waiting-for-panel-autosuspend
tries=0
while [ "$(cat /sys/bus/i2c/drivers/fp9931/1-0018/power/runtime_status)" != suspended ] ||
      [ "$(cat /sys/bus/i2c/drivers/fp9931/1-0018/power/runtime_usage)" != 0 ]; do
    test "$tries" -lt 15
    sleep 1
    tries=$((tries + 1))
done
status preparing-suspend
console_owned=1
printf 'Y\n' > "$console"
test "$(cat "$console")" = Y
cat "$console" > "$work/console-during"
if [ "$mode" = touch ]; then
    touch_owned=1
    printf 'enabled\n' > "$wake"
fi
alarm_owned=1
printf '0\n' > "$alarm"
printf '%s\n' "$(($(cat /sys/class/rtc/rtc1/since_epoch) + duration))" > "$alarm"
sync
resume_count=$(dmesg | grep -c 'gauge: resumed after' || true)
date +%s > "$work/start"
test "$(cat "$ac")" = 0
status entering-suspend
# The kernel rejects the transition if a wake event races this handshake.
count=$(cat /sys/power/wakeup_count)
printf '%s\n' "$count" > /sys/power/wakeup_count
printf 'mem\n' > /sys/power/state
date +%s > "$work/end"
status collecting-resume-counter
cat /sys/power/pm_wakeup_irq > "$work/wake-irq"
# Wait for the asynchronous gauge tick, not cached charge_now.
tries=0
while :; do
    dmesg > "$work/kernel-log"
    now_count=$(grep -c 'gauge: resumed after' "$work/kernel-log" || true)
    [ "$now_count" -gt "$resume_count" ] && break
    test "$tries" -lt 15
    sleep 1
    tries=$((tries + 1))
done
grep 'gauge: resumed after' "$work/kernel-log" | tail -1 > "$work/counter-report"
status completed

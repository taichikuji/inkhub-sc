#!/bin/sh
# Bench-only comparison. Never enables itself from a boot service.
set -eu
case "${1:-}" in --plan|--arm) ;; *) exit 2 ;; esac
base=/mnt/onboard/libra2-linux
switch=/sys/module/anatop/parameters/sll_snvs_isolation
console=/sys/module/printk/parameters/console_suspend
ac=/sys/class/power_supply/bd71828_ac/online
test "$(tr -d '\000' </proc/device-tree/model)" = 'Kobo Libra 2'
test -w "$switch"
test "$(cat "$switch")" = N
test "$(cat "$base/wifi/switch")" = off
test "$(cat "$base/bluetooth/switch")" = off
test ! -d /sys/class/net/wlan0
test ! -d /sys/class/bluetooth/hci0
test "$(cat /sys/class/power_supply/bd71828_bat/capacity)" -ge 40
for light in 0-0036 1-0036; do
    test "$(cat /sys/class/backlight/$light/brightness)" = 0
done
test "$1" != --plan || { echo 'Ready: isolation off/on, two 20-minute sleeps. Reconnect after 45 minutes.'; exit 0; }
work=$(mktemp -d "$base/log/snvs-sleep-ab.XXXXXX")
echo "$work"
old_console=$(cat "$console")
cat /proc/sys/kernel/random/boot_id > "$work/boot-id"
watchdog=
cleanup() {
    rc=$?
    trap - EXIT HUP INT TERM
    set +e
    test -z "$watchdog" || kill "$watchdog" 2>/dev/null
    printf 'N\n' > "$switch" || rc=1
    printf '%s\n' "$old_console" > "$console" || rc=1
    dmesg > "$work/kernel-log"
    printf '%s\n' "$rc" > "$work/exit-status"
    exit "$rc"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
parent=$$
(sleep 3900; kill -TERM "$parent" 2>/dev/null) &
watchdog=$!
waited=0
while [ "$(cat "$ac")" = 1 ]; do
    test "$waited" -lt 600
    sleep 5
    waited=$((waited + 5))
done
printf 'Y\n' > "$console"
snapshot() {
    date +%s
    for field in charge_now current_now voltage_now capacity; do
        printf '%s=' "$field"
        cat "/sys/class/power_supply/bd71828_bat/$field"
    done
}
for phase in N Y; do
    test "$(cat "$ac")" = 0
    printf '%s\n' "$phase" > "$switch"
    date +%s > "$work/$phase-start"
    snapshot > "$work/$phase-before"
    resume_count=$(dmesg | grep -c 'gauge: resumed after' || true)
    /usr/sbin/pm suspend --wake-in 1200 > "$work/$phase.log" 2>&1
    date +%s > "$work/$phase-end"
    test "$(cat "$ac")" = 0
    elapsed=$(($(cat "$work/$phase-end") - $(cat "$work/$phase-start")))
    test "$elapsed" -ge 1190
    # Sysfs charge_now is cached until the asynchronous resume gauge tick.
    # Require a fresh counter report, not an unchanged cached reading.
    tries=0
    while :; do
        dmesg > "$work/$phase-kernel"
        now_count=$(grep -c 'gauge: resumed after' "$work/$phase-kernel" || true)
        [ "$now_count" -gt "$resume_count" ] && break
        test "$tries" -lt 15
        sleep 1
        tries=$((tries + 1))
    done
    grep 'gauge: resumed after' "$work/$phase-kernel" | tail -1 > "$work/$phase-counter-report"
    snapshot > "$work/$phase-after"
    test "$(cat "$ac")" = 0
    sleep 5
    dmesg > "$work/$phase-kernel"
done
echo 'Complete. Isolation switch and console policy restored.'

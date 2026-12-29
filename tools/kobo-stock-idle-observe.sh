#!/bin/sh
# Passive stock comparator: no wake alarm, radio changes or forced suspend.
set -eu
case "$(cat /mnt/onboard/.kobo/version)" in N418323232477,*) ;; *) exit 2 ;; esac
lock=/tmp/stock-idle-observe-running
mkdir "$lock"
work=$(mktemp -d /mnt/onboard/.stock-power/idle.XXXXXX)
finish() {
    rc=$?
    trap - EXIT HUP INT TERM
    set +e
    dmesg > "$work/kernel-final"
    printf '%s\n' "$rc" > "$work/exit-status"
    rmdir "$lock"
    exit "$rc"
}
trap finish EXIT
trap 'exit 1' HUP INT TERM
printf '%s\n' "$work" > /tmp/stock-idle-observe-current
cat /proc/sys/kernel/random/boot_id > "$work/boot-id"
uname -a > "$work/kernel-version"
dmesg > "$work/kernel-before"
printf 'epoch,uptime,charge_uAh,current_uA,usb,ac,wifi,light,sleep_mode\n' > "$work/samples.csv"
read_value() { if [ -r "$1" ]; then cat "$1"; else printf 'unknown'; fi; }
start=$(date +%s)
while :; do
    epoch=$(date +%s)
    read -r uptime unused < /proc/uptime
    b=/sys/class/power_supply/battery
    wifi=absent
    test ! -d /sys/class/net/wlan0 || wifi=present
    printf '%s,%s,%s,%s,%s,%s,%s,%s,%s\n' "$epoch" "$uptime" \
        "$(read_value "$b/charge_now")" "$(read_value "$b/current_now")" \
        "$(read_value /sys/class/power_supply/usb/online)" \
        "$(read_value /sys/class/power_supply/ac/online)" "$wifi" \
        "$(read_value /sys/class/backlight/mxc_msp430.0/brightness)" \
        "$(read_value /sys/power/state-extended)" >> "$work/samples.csv"
    # Keep a wall-time bracket around the newest raw gauge log. A repeated
    # counter line is stale, not a new measurement. Retain the full log too.
    printf 'snapshot %s\n' "$epoch" >> "$work/counters"
    dmesg | grep 'bd_work_callback.*cc=' | tail -1 >> "$work/counters"
    cat /sys/kernel/debug/suspend_stats > "$work/suspend-stats-latest"
    [ "$((epoch - start))" -lt 1800 ] || break
    # Ordinary sleep does not wake a suspended system. This can stretch past
    # thirty minutes until natural stock wake or the operator's next tap.
    sleep 30
done

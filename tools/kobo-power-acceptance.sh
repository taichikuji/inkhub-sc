#!/bin/sh
# Bench acceptance for UART idle pins. About 46 minutes off USB.
# Includes two alarm-backed 20-minute deep sleeps; preserves preferences.
set -eu
case "${1:-}" in --plan|--arm) ;; *) exit 2 ;; esac
base=/mnt/onboard/libra2-linux
bat=/sys/class/power_supply/bd71828_bat
ac=/sys/class/power_supply/bd71828_ac/online
console=/sys/module/printk/parameters/console_suspend
test "$(tr -d '\000' </proc/device-tree/model)" = 'Kobo Libra 2'
test "$(cat "$base/wifi/switch")" = off
test "$(cat "$base/bluetooth/switch")" = off
test ! -d /sys/class/bluetooth/hci0
test ! -d /sys/class/net/wlan0
grep -q uart2-idlegrp /sys/kernel/debug/pinctrl/20e0000.pinctrl/pinmux-pins
grep -Eq '^idle_minutes[[:space:]]*=[[:space:]]*never$' "$base/power.conf"
grep -Eq '^power_off_minutes[[:space:]]*=[[:space:]]*never$' "$base/power.conf"
test "$(cat "$bat/capacity")" -ge 40
for light in 0-0036 1-0036; do
    test "$(cat /sys/class/backlight/$light/brightness)" = 0
done
test "$1" != --plan || { echo 'Ready: awake Bluetooth off/on/off, then 20-minute sleep with console active and 20 minutes with console suspended. Reconnect after 50 minutes.'; exit 0; }
work=$(mktemp -d "$base/log/power-acceptance.XXXXXX")
scratch=$(mktemp -d /run/power-acceptance.XXXXXX)
echo "$work"
cat /proc/sys/kernel/random/boot_id > "$work/boot-id"
cat /proc/version > "$work/kernel"
original_console=$(cat "$console")
paused=
bt_changed=0
watchdog=
restore_ui() {
    for pid in $paused; do kill -CONT "$pid" 2>/dev/null || true; done
    paused=
}
cleanup() {
    rc=$?
    trap - EXIT HUP INT TERM
    set +e
    test -z "$watchdog" || kill "$watchdog" 2>/dev/null
    if [ "$bt_changed" = 1 ]; then /usr/sbin/libra2-bt power off || rc=1; fi
    printf '%s\n' "$original_console" > "$console" || rc=1
    restore_ui
    cp "$scratch/samples.csv" "$work/samples.csv" 2>/dev/null
    dmesg > "$work/kernel-log"
    printf '%s\n' "$rc" > "$work/exit-status"
    exit "$rc"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
parent=$$
(sleep 4200; kill -TERM "$parent" 2>/dev/null) &
watchdog=$!
waited=0
while [ "$(cat "$ac")" = 1 ]; do
    test "$waited" -lt 600
    sleep 5
    waited=$((waited + 5))
done
echo 'phase,uptime,current_uA,counter_uAh,frequency_kHz' > "$scratch/samples.csv"
for executable in libra2-launcher2 libra2-radiod; do
    for pid in $(pidof "$executable"); do
        kill -STOP "$pid"
        paused="$paused $pid"
    done
done
for phase in off_before on off_after; do
    test "$(cat "$ac")" = 0
    if [ "$phase" = on ]; then
        bt_changed=1
        /usr/sbin/libra2-bt power on
    elif [ "$phase" = off_after ]; then
        /usr/sbin/libra2-bt power off
        bt_changed=0
    fi
    sleep 15
    n=0
    while [ "$n" -lt 15 ]; do
        test "$(cat "$ac")" = 0
        test ! -d /sys/class/net/wlan0
        for light in 0-0036 1-0036; do
            test "$(cat /sys/class/backlight/$light/brightness)" = 0
        done
        if [ "$phase" = on ]; then
            test -d /sys/class/bluetooth/hci0
        else
            test ! -d /sys/class/bluetooth/hci0
        fi
        read -r uptime _unused < /proc/uptime
        printf '%s,%s,%s,%s,%s\n' "$phase" "$uptime" \
            "$(cat "$bat/current_now")" "$(cat "$bat/charge_counter")" \
            "$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq)" >> "$scratch/samples.csv"
        n=$((n + 1))
        sleep 5
    done
done
restore_ui
cp "$scratch/samples.csv" "$work/samples.csv"
for setting in N Y; do
    test "$(cat "$ac")" = 0
    test ! -d /sys/class/bluetooth/hci0
    printf '%s\n' "$setting" > "$console"
    date +%s > "$work/sleep-$setting-start"
    /usr/sbin/pm suspend --wake-in 1200 > "$work/sleep-$setting.log" 2>&1
    date +%s > "$work/sleep-$setting-end"
    test "$(cat "$ac")" = 0
    sleep 5
    dmesg > "$work/sleep-$setting-kernel"
    grep -q uart2-idlegrp /sys/kernel/debug/pinctrl/20e0000.pinctrl/pinmux-pins
    cat /sys/kernel/debug/suspend_stats > "$work/sleep-$setting-stats"
    # An early wake must not masquerade as the requested sleep interval.
    elapsed=$(($(cat "$work/sleep-$setting-end") - $(cat "$work/sleep-$setting-start")))
    test "$elapsed" -ge 1190
done
echo 'Completed both sleep windows; settings restored on exit.'

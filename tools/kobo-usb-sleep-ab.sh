#!/bin/sh
# Two 20-minute sleeps, gadget disconnected then restored. Not controller unbind.
set -eu
case "${1:-}" in --plan|--arm) ;; *) exit 2 ;; esac
base=/mnt/onboard/libra2-linux
ac=/sys/class/power_supply/bd71828_ac/online
udc=/sys/kernel/config/usb_gadget/libra2/UDC
console=/sys/module/printk/parameters/console_suspend
test "$(tr -d '\000' </proc/device-tree/model)" = 'Kobo Libra 2'
test "$(cat "$udc")" = ci_hdrc.0
test "$(cat "$base/wifi/switch")" = off
test "$(cat "$base/bluetooth/switch")" = off
test ! -d /sys/class/bluetooth/hci0
test ! -d /sys/class/net/wlan0
test "$(cat /sys/class/power_supply/bd71828_bat/capacity)" -ge 40
test "$1" != --plan || { echo 'Ready: USB gadget disconnected/restored, two 20-minute alarm-backed sleeps. Reconnect after 45 minutes.'; exit 0; }
work=$(mktemp -d "$base/log/usb-sleep-ab.XXXXXX")
echo "$work"
cat /proc/sys/kernel/random/boot_id > "$work/boot-id"
old_console=$(cat "$console")
changed=0
watchdog=
cleanup() {
    rc=$?
    trap - EXIT HUP INT TERM
    set +e
    test -z "$watchdog" || kill "$watchdog" 2>/dev/null
    if [ "$changed" = 1 ] && [ -z "$(cat "$udc")" ]; then
        printf 'ci_hdrc.0\n' > "$udc" || rc=1
    fi
    test "$(cat "$udc")" = ci_hdrc.0 || rc=1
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
for phase in disconnected restored; do
    test "$(cat "$ac")" = 0
    if [ "$phase" = disconnected ]; then
        changed=1
        printf '\n' > "$udc"
        test -z "$(cat "$udc")"
    else
        printf 'ci_hdrc.0\n' > "$udc"
        test "$(cat "$udc")" = ci_hdrc.0
    fi
    date +%s > "$work/$phase-start"
    /usr/sbin/pm suspend --wake-in 1200 > "$work/$phase.log" 2>&1
    date +%s > "$work/$phase-end"
    test "$(cat "$ac")" = 0
    sleep 5
    dmesg > "$work/$phase-kernel"
    elapsed=$(($(cat "$work/$phase-end") - $(cat "$work/$phase-start")))
    test "$elapsed" -ge 1190
    cat /sys/kernel/debug/suspend_stats > "$work/$phase-stats"
done
echo 'Complete. USB gadget and console policy restored.'

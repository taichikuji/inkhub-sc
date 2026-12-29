#!/bin/sh
# Isolate supply gating from Bluetooth activity. Bench only, USB removed.
# No preference, GPIO, PMIC or gauge writes. Restore runtime policy on exit.
set -eu
case "${1:-}" in --plan|--arm) ;; *) exit 2 ;; esac
test "$(tr -d '\000' </proc/device-tree/model)" = 'Kobo Libra 2'
base=/mnt/onboard/libra2-linux
control=/sys/bus/mmc/devices/mmc1:0001/power/control
ac=/sys/class/power_supply/bd71828_ac/online
bat=/sys/class/power_supply/bd71828_bat
check_off() {
    test "$(cat "$base/wifi/switch")" = off
    test "$(cat "$base/bluetooth/switch")" = off
    test ! -d /sys/class/bluetooth/hci0
    test ! -d /sys/class/net/wlan0
    test "$(cat /sys/class/backlight/0-0036/brightness)" = 0
    test "$(cat /sys/class/backlight/1-0036/brightness)" = 0
}
check_off
test "$(cat "$control")" = auto
grep -Eq '^idle_minutes[[:space:]]*=[[:space:]]*never$' "$base/power.conf"
grep -Eq '^power_off_minutes[[:space:]]*=[[:space:]]*never$' "$base/power.conf"
test ! -f /run/libra2-bt-power-previous
test "$1" != --plan || { echo 'Ready: three 90-second windows, supply auto/on/auto, radios and lights off.'; exit 0; }
work=$(mktemp -d "$base/log/radio-supply-ab.XXXXXX")
scratch=$(mktemp -d /run/radio-supply-ab.XXXXXX)
echo "$work"
cat /proc/sys/kernel/random/boot_id > "$work/boot-id"
paused=
changed=0
watchdog=
cleanup() {
    code=$?
    trap - EXIT HUP INT TERM
    set +e
    test -z "$watchdog" || kill "$watchdog" 2>/dev/null
    if [ "$changed" = 1 ]; then
        printf 'auto\n' > "$control" || code=1
        test "$(cat "$control")" = auto || code=1
    fi
    for pid in $paused; do kill -CONT "$pid" 2>/dev/null; done
    cp "$scratch/samples.csv" "$work/samples.csv" 2>/dev/null
    printf '%s\n' "$code" > "$work/exit-status"
    exit "$code"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
parent=$$
(sleep 900; kill -TERM "$parent" 2>/dev/null) &
watchdog=$!
echo 'Waiting up to ten minutes for USB removal.'
waited=0
while [ "$(cat "$ac")" = 1 ]; do
    test "$waited" -lt 600
    sleep 5
    waited=$((waited + 5))
done
check_off
for executable in libra2-launcher2 libra2-radiod; do
    for pid in $(pidof "$executable"); do
        kill -STOP "$pid"
        paused="$paused $pid"
    done
done
echo 'phase,uptime,current_uA,counter_uAh,supply_runtime' > "$scratch/samples.csv"
for phase in auto_before on auto_after; do
    policy=auto
    test "$phase" != on || policy=on
    changed=1
    printf '%s\n' "$policy" > "$control"
    test "$(cat "$control")" = "$policy"
    sleep 15
    n=0
    while [ "$n" -lt 15 ]; do
        test "$(cat "$ac")" = 0
        check_off
        read -r uptime _unused < /proc/uptime
        printf '%s,%s,%s,%s,%s\n' "$phase" "$uptime" \
            "$(cat "$bat/current_now")" "$(cat "$bat/charge_counter")" \
            "$(cat "${control%/*}/runtime_status")" >> "$scratch/samples.csv"
        n=$((n + 1))
        sleep 5
    done
done
echo 'Complete: supply policy restored to auto; UI and radio policy resumed.'

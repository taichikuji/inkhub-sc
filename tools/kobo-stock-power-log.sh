#!/bin/sh
# Stock-only observer. Ordinary sleep timers do not request RTC wakeups.
set -eu
case "$(cat /mnt/onboard/.kobo/version)" in N418323232477,*) ;; *) exit 2 ;; esac
test ! -e /tmp/stock-power-running
mkdir /tmp/stock-power-running
work=$(mktemp -d /tmp/stock-power.XXXXXX)
mkdir -p /mnt/onboard/.stock-power
dest=$(mktemp -d /mnt/onboard/.stock-power/run.XXXXXX)
printf '%s\n' "$work" > /tmp/stock-power-current
finish() {
    trap - EXIT
    cp "$work"/* "$dest/"
    rmdir /tmp/stock-power-running
}
trap finish EXIT
trap 'exit 0' TERM INT HUP
cat /mnt/onboard/.kobo/version > "$work/version"
uname -a > "$work/kernel"
cat /proc/sys/kernel/random/boot_id > "$work/boot-id"
printf 'epoch,uptime,phase,usb,ac,current_uA,average_uA,charge_uAh,capacity,voltage_uV,wifi,bluetooth,brightness\n' > "$work/samples.csv"
read_value() { if [ -r "$1" ]; then cat "$1"; else printf 'NA'; fi; }
# Two hours awake time. Suspended time stretches the wall duration.
n=0
while [ "$n" -lt 240 ] && [ ! -e /tmp/stock-power-stop ]; do
    epoch=$(date +%s)
    read -r uptime _ignored < /proc/uptime
    phase=$(read_value /tmp/stock-power-phase)
    usb=$(read_value /sys/class/power_supply/usb/online)
    ac=$(read_value /sys/class/power_supply/ac/online)
    b=/sys/class/power_supply/battery
    current=$(read_value "$b/current_now")
    average=$(read_value "$b/current_avg")
    charge=$(read_value "$b/charge_now")
    capacity=$(read_value "$b/capacity")
    voltage=$(read_value "$b/voltage_now")
    wifi=absent; test ! -d /sys/class/net/wlan0 || wifi=present
    bluetooth=absent; test ! -d /sys/class/bluetooth/hci0 || bluetooth=present
    brightness=$(read_value /sys/class/backlight/mxc_msp430.0/brightness)
    printf '%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s\n' "$epoch" "$uptime" "$phase" "$usb" "$ac" "$current" "$average" "$charge" "$capacity" "$voltage" "$wifi" "$bluetooth" "$brightness" >> "$work/samples.csv"
    n=$((n + 1))
    sleep 30
done

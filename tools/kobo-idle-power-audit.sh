#!/bin/sh
# Bounded bench A/B/A: existing lights, lights off, existing lights again.
# No gauge, radio, governor, preferences or suspend-policy writes. Run detached
# with stdout in /tmp (not on the card); copy the finished record afterwards.
# Waits up to ten minutes for USB removal. Not a sleep-current measurement.
set -eu
battery=/sys/class/power_supply/bd71828_bat
ac=/sys/class/power_supply/bd71828_ac/online
cool=/sys/class/backlight/0-0036/brightness
warm=/sys/class/backlight/1-0036/brightness
test "$(tr -d '\000' </proc/device-tree/model)" = 'Kobo Libra 2'
read -r original_cool < "$cool"
read -r original_warm < "$warm"
changed=0
restore() {
    if [ "$changed" = 1 ]; then
        printf '%s\n' "$original_cool" > "$cool"
        printf '%s\n' "$original_warm" > "$warm"
    fi
}
trap restore EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP
off_cable() { read -r online < "$ac"; [ "$online" = 0 ]; }
waiting=0
while ! off_cable; do
    [ "$waiting" -lt 600 ] || { echo 'USB removal timed out' >&2; exit 1; }
    sleep 5
    waiting=$((waiting + 5))
done
printf 'phase,uptime_s,current_uA,voltage_uV,charge_counter_uAh,cool,warm,frequency_kHz\n'
for phase in lights_before lights_off lights_restored; do
    if [ "$phase" = lights_off ]; then
        changed=1
        printf '0\n' > "$cool"
        printf '0\n' > "$warm"
    elif [ "$phase" = lights_restored ]; then
        restore
    fi
    sleep 15
    sample=0
    while [ "$sample" -lt 12 ]; do
        off_cable || { echo 'USB reconnected: comparison stopped' >&2; exit 1; }
        read -r uptime rest < /proc/uptime
        read -r current < "$battery/current_now"
        read -r voltage < "$battery/voltage_now"
        read -r counter < "$battery/charge_counter"
        read -r c < "$cool"
        read -r w < "$warm"
        read -r frequency < /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq
        if [ "$phase" = lights_off ]; then
            [ "$c" = 0 ] && [ "$w" = 0 ] || exit 1
        else
            [ "$c" = "$original_cool" ] && [ "$w" = "$original_warm" ] || exit 1
        fi
        printf '%s,%s,%s,%s,%s,%s,%s,%s\n' "$phase" "$uptime" "$current" \
            "$voltage" "$counter" "$c" "$w" "$frequency"
        sample=$((sample + 1))
        sleep 5
    done
done
echo 'Completed awake light comparison; original lights restored' >&2

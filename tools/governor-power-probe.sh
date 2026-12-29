#!/bin/sh
# Run on Kobo at idle Home, over Wi-Fi with USB power disconnected.
# Samples are awake current readings, never a claim about suspended current.
set -eu
samples=${SAMPLES:-60}
settle=${SETTLE:-15}
interval=${INTERVAL:-1}
for number in "$samples" "$settle" "$interval"; do
    case "$number" in ''|*[!0-9]*) echo 'sample timings must be whole seconds' >&2; exit 2;; esac
done
[ "$samples" -gt 0 ] && [ "$interval" -gt 0 ] || exit 2
root=${POWER_ROOT:-/sys/class/power_supply}
policy=${POLICY_ROOT:-/sys/devices/system/cpu/cpufreq/policy0}
battery=
for node in "$root"/*; do
    supply_type=
    [ ! -r "$node/type" ] || read -r supply_type < "$node/type"
    [ "$supply_type" != Battery ] || battery=$node
done
[ -r "$battery/current_now" ] || { echo 'no battery current gauge' >&2; exit 1; }
check_off_cable() {
    found=0
    for node in "$root"/*; do
        supply_type=
        [ ! -r "$node/type" ] || read -r supply_type < "$node/type"
        case "$supply_type" in Mains|USB|USB_C|USB_PD)
            found=1
            online=
            [ ! -r "$node/online" ] || read -r online < "$node/online"
            [ "$online" = 0 ] || {
                echo 'external power is present or unknown: refusing a battery comparison' >&2; return 1;
            };;
        esac
    done
    [ "$found" = 1 ] || { echo 'no external-power status' >&2; return 1; }
}
check_off_cable
read -r available < "$policy/scaling_available_governors"
available=" $available "
for governor in performance schedutil; do
    case "$available" in *" $governor "*) :;; *) echo "$governor unavailable" >&2; exit 1;; esac
done
read -r original < "$policy/scaling_governor"
restore() { printf '%s\n' "$original" > "$policy/scaling_governor"; }
trap restore EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP
printf 'leg,governor,sample,uptime_s,current_uA,voltage_uV,frequency_kHz,temperature_raw,capacity_raw\n'
leg=0
for governor in performance schedutil performance schedutil performance; do
    leg=$((leg + 1))
    check_off_cable
    printf '%s\n' "$governor" > "$policy/scaling_governor"
    read -r selected < "$policy/scaling_governor"
    [ "$selected" = "$governor" ] || exit 1
    sleep "$settle"
    sample=0
    while [ "$sample" -lt "$samples" ]; do
        check_off_cable
        sample=$((sample + 1))
        read -r uptime _ignored < /proc/uptime
        # Shell builtins avoid launching many readers each second and
        # perturbing the governor we are trying to measure.
        read -r current < "$battery/current_now"
        case "${current#-}" in ''|*[!0-9]*) echo 'invalid current reading' >&2; exit 1;; esac
        read -r voltage < "$battery/voltage_now"
        read -r frequency < "$policy/scaling_cur_freq"
        temperature='' capacity=''
        [ ! -r "$battery/temp" ] || read -r temperature < "$battery/temp"
        [ ! -r "$battery/capacity" ] || read -r capacity < "$battery/capacity"
        printf '%s,%s,%s,%s,%s,%s,%s,%s,%s\n' "$leg" "$governor" "$sample" "$uptime" "$current" \
            "$voltage" "$frequency" "$temperature" "$capacity"
        sleep "$interval"
    done
done

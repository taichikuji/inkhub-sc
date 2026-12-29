#!/bin/sh
# Run on either reMarkable. Read-only samples; no power actions or
# controller writes.
#
# BOTH TABLETS SINCE ROUND 7, which is when powerd started running on the
# reMarkable 2 as well and this became the thing to reach for when a
# measured sleep does not happen: it prints type, online, status,
# capacity, current_now and voltage_now for every power_supply node, which
# on this board is max77818_battery and max77818-charger. The two ci_hdrc
# reads at the foot are the reMarkable 1's fallback path and mean nothing
# here; they print unknown and cost nothing.
set -eu
model="$(tr -d '\000' </proc/device-tree/model)"
case "$model" in
'reMarkable 1.0'|'reMarkable 2.0') ;;
*) exit 2 ;;
esac
count=${1:-1}
case "$count" in ''|*[!0-9]*) exit 2;; esac
test "$count" -ge 1 && test "$count" -le 600 || exit 2
read_value() {
    value=$(cat "$1" 2>/dev/null) || value=unknown
    printf '%s=%s\n' "$1" "$value"
}
while test "$count" -gt 0; do
    printf 'sample=%s\n' "$(date +%s)"
    for node in /sys/class/power_supply/*; do
        for attr in type online status capacity current_now voltage_now; do
            test ! -f "$node/$attr" || read_value "$node/$attr"
        done
    done
    read_value /sys/class/udc/ci_hdrc.0/state
    read_value /sys/bus/platform/devices/ci_hdrc.0/power/runtime_status
    # The kernel refuses this read while the USB controller is in low power.
    # Keep that result unknown; do not wake the controller to obtain a value.
    read_value /sys/kernel/debug/ci_hdrc.0/registers
    count=$((count - 1))
    test "$count" -eq 0 || sleep 1
done

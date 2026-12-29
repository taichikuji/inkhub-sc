#!/bin/sh
# Stock leaves kernel autosleep armed. InkHub must paint and park the panel
# before its own sleep policy suspends, rather than freeze under a live UI.
set -eu
node=${INKHUB_AUTOSLEEP_NODE:-/sys/power/autosleep}
state=${INKHUB_STARTUP_STATE:-/run/inkhub-startup}
model=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
test "$(tr -d '\000' < "$model")" = 'reMarkable Tatsu'
record="$state/autosleep-previous"
timer=remarkable-enable-slumber.timer
timer_record="$state/autosleep-timer-previous"
valid() { case "$1" in off|mem|freeze|standby) return 0 ;; *) return 1 ;; esac; }
valid_timer() { case "$1" in active|inactive) return 0 ;; *) return 1 ;; esac; }
case "${1:-}" in
    take)
        previous=$(cat "$node")
        valid "$previous"
        mkdir -p "$state"
        # An idempotent take must not replace the original value with off.
        if [ -e "$record" ]; then
            valid "$(cat "$record")"
        else
            printf '%s\n' "$previous" > "$record"
        fi
        # Firmware arms autosleep again 30 seconds after boot. Stop both the
        # trigger and any already queued/running writer before writing off.
        # Runtime only: no stock unit or persistent enable link is changed.
        if [ -e "$timer_record" ]; then
            valid_timer "$(cat "$timer_record")"
        else
            timer_state=$(systemctl show "$timer" --property=ActiveState --value)
            valid_timer "$timer_state"
            printf '%s\n' "$timer_state" > "$timer_record"
        fi
        systemctl stop "$timer" remarkable-enable-slumber.service
        printf 'off\n' > "$node"
        test "$(cat "$node")" = off
        echo 'InkHub: kernel autosleep off; the shared sleep policy owns suspend'
        ;;
    restore)
        if [ -e "$record" ]; then
            previous=$(cat "$record")
            valid "$previous"
            printf '%s\n' "$previous" > "$node"
            test "$(cat "$node")" = "$previous"
            rm "$record"
            echo "InkHub: restored kernel autosleep to $previous for reMarkable"
        fi
        if [ -e "$timer_record" ]; then
            timer_state=$(cat "$timer_record")
            valid_timer "$timer_state"
            if [ "$timer_state" = active ]; then systemctl start "$timer"; fi
            rm "$timer_record"
        fi
        ;;
    *) exit 2 ;;
esac

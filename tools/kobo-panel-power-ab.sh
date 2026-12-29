#!/bin/sh
# Operator-only paired current measurement after the panel runtime-power fix.
# Does not change user settings or enable the automatic idle policy.
set -eu
case "${1:-}" in --plan|--arm) ;; *) exit 2 ;; esac
probe="$(dirname "$0")/kobo-touch-idle-probe.sh"
sh "$probe" --plan 1200 explicit
sh "$probe" --plan 1200 touch
# A clock/battery repaint may have just finished. Allow the normal four-second
# panel autosuspend to settle, but refuse sustained active work.
tries=0
while [ "$(cat /sys/bus/i2c/drivers/fp9931/1-0018/power/runtime_status)" != suspended ] ||
      [ "$(cat /sys/bus/i2c/drivers/fp9931/1-0018/power/runtime_usage)" != 0 ]; do
    test "$tries" -lt 15 || { echo 'Panel did not settle; test not started.' >&2; exit 1; }
    sleep 1
    tries=$((tries + 1))
done
test "$1" != --plan || { echo 'Ready: unplug for 45 minutes. Explicit sleep first, then touch-responsive sleep.'; exit 0; }
for mode in explicit touch; do
    printf 'Starting mode: %s\n' "$mode"
    sh "$probe" --arm 1200 "$mode"
done
echo 'Both phases finished. Reconnect USB to collect the two counter reports.'

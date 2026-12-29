#!/bin/sh
# The parent releases only this app's PID-owned power hold, including on crash.
app="${LIBRA2_APP_DIR:-$(pwd)}"
cd "$app" || exit 1
./libra2-localsend &
child=$!
hook="${LIBRA2_POWER_INHIBIT_FILE:-${LIBRA2_RUN_DIR:-/run}/libra2-nosuspend}"
cleanup() {
    if [ "$(cat "$hook" 2>/dev/null)" = "$child" ]; then rm -f "$hook"; fi
}
trap 'kill -TERM "$child" 2>/dev/null; wait "$child"; cleanup; exit 143' TERM INT
# Residency signals target this wrapper; relay them without ending its wait.
trap 'kill -USR1 "$child" 2>/dev/null' USR1
trap 'kill -USR2 "$child" 2>/dev/null' USR2
while :; do
    wait "$child"
    result=$?
    kill -0 "$child" 2>/dev/null || break
done
cleanup
exit "$result"

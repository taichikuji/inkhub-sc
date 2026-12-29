#!/bin/sh
# Keep a parent to release only this player's PID-owned hold after a crash.
app="${LIBRA2_APP_DIR:-$(pwd)}"
export LIBRA2_LISTEN_TOOLS="${app}/audio"
mkdir -p "${LIBRA2_DATA_DIR:-/mnt/onboard/libra2-linux/data/listen}" /mnt/onboard/audiobooks
cd "$app" || exit 1
./libra2-listen &
child=$!
hook="${LIBRA2_POWER_INHIBIT_FILE:-${LIBRA2_RUN_DIR:-/run}/libra2-nosuspend}"
cleanup() {
    light="${LIBRA2_RUN_DIR:-/run}/libra2-listen-light"
    if [ "$(head -n 1 "$light" 2>/dev/null)" = "$child" ]; then
        tail -n +2 "$light" | while read -r path level; do
            case "$path" in /sys/class/backlight/*/brightness)
                case "$level" in ''|*[!0-9]*) continue ;; esac
                printf '%s' "$level" > "$path"
            ;; esac
        done
        rm -f "$light"
    fi
    if [ "$(cat "$hook" 2>/dev/null)" = "$child" ]; then rm -f "$hook"; fi
}
trap 'kill -TERM "$child" 2>/dev/null; wait "$child"; cleanup; exit 143' TERM INT
# Forward the resident panel handshake to the player. A trapped signal
# interrupts wait without ending the child; wait again until it actually exits.
trap 'kill -USR1 "$child" 2>/dev/null' USR1
trap 'kill -USR2 "$child" 2>/dev/null' USR2
while :; do
    wait "$child"
    result=$?
    kill -0 "$child" 2>/dev/null || break
done
cleanup
exit "$result"

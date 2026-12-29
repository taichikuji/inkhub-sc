#!/bin/sh
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
# A reboot during installation rolls back before the UI takes the display.
# The active supervisor owns recovery during a deliberate trial startup.
if [ -f "$root/packages/pending.json" ]; then
    state=$(systemctl show inkhub-package-apply.service --property=ActiveState 2>/dev/null || true)
    case "$state" in
        ActiveState=active|ActiveState=activating) ;; # supervisor owns the trial
        *) "$root/startup/package-worker" recover ;;
    esac
fi
export INKHUB_REMARKABLE_ROOT="$root"
export INKHUB_VENDOR_BRIDGE="${INKHUB_VENDOR_BRIDGE:-$root/bin/remarkable-vendor-bridge}"
# Existing Paper Pure installations retain their helper name.
if [ -n "${INKHUB_PAPER_PURE_BRIDGE:-}" ]; then
    export INKHUB_VENDOR_BRIDGE="$INKHUB_PAPER_PURE_BRIDGE"
fi
export LIBRA2_BUILD_EPOCH="$(cat "$root/build-epoch")"
export LIBRA2_NOTES_DIR="$root/notes"
export LIBRA2_PREFS_DIR="$root/preferences"
export LIBRA2_SYNC_DIR="$root/preferences/sync"
export LIBRA2_SYNC="$root/bin/remarkable-sync"
export LIBRA2_NAME_FILE="$root/device-name"
export LIBRA2_DATA_DIR="$root/data"
export LIBRA2_READER_STATE_DIR="$root/cache"
export LIBRA2_STATE_DIR="$root/cache"
export LIBRA2_RUN_DIR="$root/run"
export LIBRA2_READER_DATA="$root/engine-data"
export LIBRA2_READER_FONTS="$root/fonts"
export LIBRA2_READER_CARD_FONTS="$root/user-fonts"
export LIBRA2_READER_DICT="$root/dictionary"
export LIBRA2_READER_DICTS="$root/user-dictionaries"
# Reuse the shared orientation classifier and file contract. This child stays
# in inkhub.service's control group and is stopped before stock resumes.
if [ "$(tr -d '\000' </proc/device-tree/model)" = 'reMarkable Tatsu' ] &&
   [ -x "$root/bin/libra2-orientd" ]; then
    export LIBRA2_ORIENTATION_FILE=/run/inkhub-startup/orientation
    printf '%s\n' portrait-right >"$LIBRA2_ORIENTATION_FILE"
    "$root/bin/libra2-orientd" -o "$LIBRA2_ORIENTATION_FILE" -L '' -U '' &
fi
exec "$root/bin/remarkable-session"

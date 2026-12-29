#!/usr/bin/env bash
# Run the development session. It stays in InkHub until explicitly stopped.
# This creates a transient service, not a boot service.
set -euo pipefail
host="${REMARKABLE_HOST:-root@10.11.99.1}"
options=(-o ConnectTimeout=5 -o ServerAliveInterval=5 -o ServerAliveCountMax=2)
if [[ -n "${REMARKABLE_SSH_SOCKET:-}" ]]; then
    options+=(-S "$REMARKABLE_SSH_SOCKET" -o BatchMode=yes)
fi
ssh "${options[@]}" "$host" 'sh -s' <<'REMOTE'
set -eu
test "$(tr -d '\000' </proc/device-tree/model)" = 'reMarkable 1.0'
root=/home/root/inkhub-dev
test -x "$root/bin/remarkable-session"
test -x "$root/bin/libra2-reader"
test -f "$root/build-epoch"
mkdir -p "$root/books" "$root/data" "$root/cache" "$root/run" "$root/fonts" "$root/user-fonts" "$root/user-dictionaries" "$root/preferences"
mkdir -p "$root/app-manifests/reader"
cat > "$root/app-manifests/reader/app.conf" <<'MANIFEST'
name=Reader
exec=libra2-reader
opens=epub
system=yes
MANIFEST
ln -sfn ../../bin/libra2-reader "$root/app-manifests/reader/libra2-reader"
if systemctl is-active --quiet inkhub.service; then
    echo "The persistent InkHub service is running; do not start a second display owner" >&2
    exit 1
fi
if systemctl is-active --quiet inkhub-preview; then
    echo 'A preview is already running' >&2
    exit 1
fi
systemctl reset-failed inkhub-preview 2>/dev/null || true
# Slint's automatic font discovery loads stock libfontconfig into the static
# GNU runtime and faults. Only this service's mount namespace hides it.
# Stock's libraries are neither replaced nor renamed. Embedded fonts work.
systemd-run --unit=inkhub-preview \
    --property=TimeoutStopSec=5 \
    --property='InaccessiblePaths=-/usr/lib/libfontconfig.so.1 -/lib/libfontconfig.so.1' \
    --setenv=INKHUB_REMARKABLE_ROOT="$root" \
    --setenv=LIBRA2_BUILD_EPOCH="$(cat "$root/build-epoch")" \
    --setenv=LIBRA2_NOTES_DIR="$root/notes" \
    --setenv=LIBRA2_PREFS_DIR="$root/preferences" \
    --setenv=LIBRA2_DATA_DIR="$root/data" \
    --setenv=LIBRA2_READER_STATE_DIR="$root/cache" \
    --setenv=LIBRA2_STATE_DIR="$root/cache" \
    --setenv=LIBRA2_RUN_DIR="$root/run" \
    --setenv=LIBRA2_READER_DATA="$root/engine-data" \
    --setenv=LIBRA2_READER_FONTS="$root/fonts" \
    --setenv=LIBRA2_READER_CARD_FONTS="$root/user-fonts" \
    --setenv=LIBRA2_READER_DICT="$root/dictionary" \
    --setenv=LIBRA2_READER_DICTS="$root/user-dictionaries" \
    /bin/sh -c 'systemctl stop xochitl && exec /home/root/inkhub-dev/bin/remarkable-session'
REMOTE

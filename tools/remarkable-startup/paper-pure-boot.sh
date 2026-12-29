#!/bin/sh
# Board adapter for encrypted-home startup. All UI and lifecycle stay shared.
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
model_file=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
os_file=${INKHUB_OS_FILE:-/etc/os-release}
state=${INKHUB_STARTUP_STATE:-/run/inkhub-startup}
test "$(tr -d '\000' < "$model_file")" = 'reMarkable Tatsu'
grep -qx 'IMG_VERSION="3.28.0.172"' "$os_file"
[ ! -e "$root/preferences/disabled" ] || exit 0
# Exactly one boot of stock. This is the shared Restart option's own marker.
if [ -e "$root/preferences/next-boot" ]; then
    [ "$(cat "$root/preferences/next-boot")" = stock ] || exit 1
    rm "$root/preferences/next-boot"
    sync
    echo 'InkHub: one boot into reMarkable; InkHub remains the default'
    exit 0
fi
for binary in remarkable-session paper-pure-bridge libra2-reader; do
    [ -x "$root/bin/$binary" ] || exit 1
done
# Refuse before stopping stock if an OTA replaced the inspected driver.
plugin=${INKHUB_PANEL_PLUGIN:-/usr/lib/plugins/scenegraph/libqsgepaper.so}
printf '%s  %s\n' 00994ef287cc69fdedfdf9ae8fb05bb99e8e3c1b2d06d9b3eff804afe80f5588 "$plugin" | sha256sum -c -
systemctl is-active --quiet xochitl.service || exit 1
# Do not let repeated failed boots hide stock. The shared session clears
# boot-count on its first input, exactly as on the other keyless board.
#
# AND A START THAT LIVED IS NOT A FAILURE (23 September 2026). The count used
# to grow on every run and only a touch cleared it, so four boots nobody
# touched left this tablet on stock for good: it has no key and no chooser,
# and only ssh brought InkHub back. Now each start stamps its time in
# preferences/boot-last, and the session's own mark, preferences/session-up
# (the epoch second it wrote once it had run for two minutes,
# remarkable/boot_count.rs), says whether that start lived. A previous start
# that lived clears the count. And the count ages out: a previous start older
# than the window, or a clock that stepped back past it, judges nothing, so a
# tablet the guard put on stock tries InkHub again at the first boot after two
# hours. Three starts in a row whose sessions never lived still keep stock,
# which is what the guard is for; select.sh does the same for the
# reMarkable 2 with its INKHUB_BOOT_WINDOW_* pair.
limit=${INKHUB_BOOT_LIMIT:-3}
window_seconds=${INKHUB_BOOT_WINDOW_SECONDS:-7200}
now=$(date +%s)
count=0
if [ -e "$root/preferences/boot-count" ]; then
    count=$(cat "$root/preferences/boot-count")
    # Present and unparseable is spent, as it always was here.
    case "$count" in *[!0-9]*|'') count=$limit ;; esac
fi
last=
if [ -s "$root/preferences/boot-last" ]; then
    last=$(cat "$root/preferences/boot-last")
    case "$last" in *[!0-9]*|'') last= ;; esac
fi
mark=
if [ -s "$root/preferences/session-up" ]; then
    mark=$(cat "$root/preferences/session-up")
    case "$mark" in *[!0-9]*|'') mark= ;; esac
fi
if [ -n "$last" ] && [ -n "$mark" ] && [ "$mark" -ge "$last" ]; then
    count=0
elif [ -n "$last" ] && { [ "$now" -lt "$last" ] || [ "$((now - last))" -gt "$window_seconds" ]; }; then
    count=0
fi
if [ "$count" -ge "$limit" ]; then
    echo 'InkHub: startup guard keeps reMarkable'
    exit 0
fi
mkdir -p "$root/preferences" "$state"
printf '%s\n' "$((count + 1))" > "$root/preferences/boot-count"
printf '%s\n' "$now" > "$root/preferences/boot-last"
sync
systemctl stop xochitl.service
touch "$state/inkhub"
if ! systemctl start inkhub.service; then
    rm -f "$state/inkhub"
    systemctl start xochitl.service
    exit 1
fi

#!/bin/sh
# Remove only the exact four boot entries installed by the fresh installer.
# Keep the private tree, books, notes and preferences available for recovery.
set -eu
root=/home/root/inkhub-dev
system=/usr/lib/systemd/system
test "$(tr -d '\000' </proc/device-tree/model)" = 'reMarkable Tatsu'
for unit in inkhub.service inkhub-power.service inkhub-paper-pure-boot.service; do
    cmp "$root/startup/$unit" "$system/$unit"
done
link="$system/multi-user.target.wants/inkhub-paper-pure-boot.service"
test "$(readlink "$link")" = ../inkhub-paper-pure-boot.service
if [ -f "$root/startup/stock-updates.sh" ]; then
    /bin/sh "$root/startup/stock-updates.sh" uninstall
fi
touch "$root/preferences/disabled"
sync
systemctl stop inkhub-power.service inkhub.service
systemctl start xochitl.service
systemctl is-active --quiet xochitl.service
grep -Eq '^[^ ]+ / [^ ]+ ro[, ]' /proc/mounts
mount -o remount,rw /
trap 'sync; mount -o remount,ro /' EXIT
trap 'exit 1' HUP INT TERM
rm "$link" "$system/inkhub.service" "$system/inkhub-power.service" \
    "$system/inkhub-paper-pure-boot.service"
sync
mount -o remount,ro /
trap - EXIT HUP INT TERM
systemctl daemon-reload
echo 'InkHub boot entries removed. Private books, notes and settings were kept.'

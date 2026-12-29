#!/bin/sh
# Reversible next-boot policy. Never stop an updater that may be writing firmware.
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
# /etc is a volatile overlay on current stock firmware. Both the drop-ins and
# their marker must live on the persistent root, available before /home mounts.
system=${INKHUB_SYSTEM_DIR:-/usr/lib/systemd/system}
marker=${INKHUB_STOCK_UPDATE_MARKER:-/usr/lib/inkhub-stock-updates-blocked}
model_file=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
mounts=${INKHUB_MOUNTS_FILE:-/proc/mounts}
lock=${INKHUB_STOCK_UPDATE_LOCK:-/run/inkhub-stock-updates.lock}
case "$(tr -d '\000' <"$model_file")" in
    'reMarkable 1.0'|'reMarkable 2.0'|'reMarkable Tatsu') ;;
    *) echo 'Unsupported device' >&2; exit 1 ;;
esac
action=${1:-status}
case "$action" in
    status) if [ -f "$marker" ]; then echo blocked; else echo allowed; fi; exit 0 ;;
    block|allow|uninstall) ;;
    *) echo 'Expected status, block, allow or uninstall' >&2; exit 2 ;;
esac
mkdir "$lock" || { echo 'Another preference change is running' >&2; exit 1; }
remounted=no
finish() {
    sync
    if [ "$remounted" = yes ]; then mount -o remount,ro /; fi
    rmdir "$lock"
}
trap finish EXIT
trap 'exit 1' HUP INT TERM
content() { printf '# Owned by InkHub: stock update preference\n[Unit]\nConditionPathExists=!%s\n' "$marker"; }
units='update-engine.service swupdate.service swupdate.socket'
# Validate every target before the first mutation. Never replace foreign policy.
for unit in $units; do
    path="$system/$unit.d/90-inkhub-stock-updates.conf"
    if [ -L "$path" ] || { [ -e "$path" ] && [ "$(cat "$path")" != "$(content)" ]; }; then
        echo "Refusing changed stock-update policy: $path" >&2; exit 1
    fi
done
if [ -L "$marker" ] || { [ -e "$marker" ] && [ "$(cat "$marker")" != 'InkHub stock updates blocked' ]; }; then
    echo 'Refusing foreign stock-update marker' >&2; exit 1
fi
if grep -Eq '^[^ ]+ / [^ ]+ ro[, ]' "$mounts"; then
    mount -o remount,rw /
    remounted=yes
fi
if [ "$action" = block ]; then
    for unit in $units; do
        dir="$system/$unit.d"
        mkdir -p "$dir"
        content >"$dir/90-inkhub-stock-updates.conf.new"
        mv "$dir/90-inkhub-stock-updates.conf.new" "$dir/90-inkhub-stock-updates.conf"
    done
    printf '%s\n' 'InkHub stock updates blocked' >"$marker.new"
    mv "$marker.new" "$marker"
else
    rm -f "$marker"
    if [ "$action" = uninstall ]; then
        for unit in $units; do
            rm -f "$system/$unit.d/90-inkhub-stock-updates.conf"
            rmdir "$system/$unit.d" 2>/dev/null || true
        done
    fi
fi
mkdir -p "$root/preferences"
if [ "$action" = block ]; then value=blocked; else value=allowed; fi
printf '%s\n' "$value" >"$root/preferences/stock-updates.new"
mv "$root/preferences/stock-updates.new" "$root/preferences/stock-updates"
systemctl daemon-reload
echo 'Saved. Restart to apply. InkHub updates are unaffected.'

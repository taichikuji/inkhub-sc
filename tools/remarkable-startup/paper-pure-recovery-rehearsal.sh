#!/bin/sh
# Bench-only round trip through the real uninstaller. Preserve all user data.
set -eu
root=/home/root/inkhub-dev
system=/usr/lib/systemd/system
units='inkhub.service inkhub-power.service inkhub-paper-pure-boot.service'
link="$system/multi-user.target.wants/inkhub-paper-pure-boot.service"
test "$(tr -d '\000' </proc/device-tree/model)" = 'reMarkable Tatsu'
test ! -e "$root/preferences/disabled"
systemctl is-active --quiet inkhub.service
previous_autosleep=$(cat /run/inkhub-startup/autosleep-previous)
case "$previous_autosleep" in off|mem|freeze|standby) ;; *) exit 1 ;; esac
test "$(readlink "$link")" = ../inkhub-paper-pure-boot.service
for unit in $units; do cmp "$root/startup/$unit" "$system/$unit"; done
backup=$(mktemp -d "$root/install-record/rehearsal-XXXXXX")
for unit in $units; do cp "$system/$unit" "$backup/$unit"; done
restore() {
    mount -o remount,rw / || return 1
    for unit in $units; do cp "$backup/$unit" "$system/$unit" || return 1; done
    if [ ! -e "$link" ] && [ ! -L "$link" ]; then
        ln -s ../inkhub-paper-pure-boot.service "$link" || return 1
    fi
    sync
    mount -o remount,ro / || return 1
    systemctl daemon-reload
}
finish() {
    restore || { sync; mount -o remount,ro / || true; return 1; }
}
trap finish EXIT
trap 'exit 1' HUP INT TERM
/bin/sh "$root/startup/paper-pure-uninstall.sh"
for unit in $units; do test ! -e "$system/$unit"; done
test ! -L "$link"
systemctl is-active --quiet xochitl.service
test "$(cat /sys/power/autosleep)" = "$previous_autosleep"
echo 'Uninstall verified: stock active; all four InkHub boot entries absent.'
# Bench pacing only: stopping the stock Qt process during its early startup
# produced SIGSEGV on this firmware. Its OnFailure reboots into emergency.
# Do not turn this into an added delay on normal InkHub boot.
sleep 10
systemctl is-active --quiet xochitl.service
restore
for unit in $units; do cmp "$backup/$unit" "$system/$unit"; done
test "$(readlink "$link")" = ../inkhub-paper-pure-boot.service
# This marker was created by the uninstaller in this invocation only.
rm "$root/preferences/disabled"
sync
trap - EXIT HUP INT TERM
/bin/sh "$root/startup/paper-pure-boot.sh"
systemctl is-active --quiet inkhub.service
test "$(cat /sys/power/autosleep)" = off
echo "Reinstalled original boot entries; InkHub active. Backups: $backup"

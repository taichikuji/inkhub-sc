#!/bin/sh
# Experimental shared-session trial. No persistent boot or service changes.
# Stage bin/{remarkable-session,paper-pure-bridge}, startup/session.sh and
# build-epoch in an isolated root before invoking this script there.
set -eu
test "$(tr -d '\000' < /proc/device-tree/model)" = 'reMarkable Tatsu'
test "$(uname -m)" = aarch64
root=/home/root/inkhub-paper-pure-trial
duration=${INKHUB_TRIAL_SECONDS:-60}
case "$duration" in ''|*[!0-9]*) exit 2 ;; esac
[ "$duration" -ge 60 ] && [ "$duration" -le 900 ] || exit 2
recovery=$((duration + 45))
for binary in remarkable-session paper-pure-bridge; do
    test -x "$root/bin/$binary"
    /lib/ld-linux-aarch64.so.1 --list "$root/bin/$binary"
done
test -r "$root/startup/session.sh"
test -r "$root/build-epoch"
systemctl is-active --quiet xochitl.service
test ! -S /run/inkhub-startup/display.sock
for directory in books notes preferences/sync data cache run sleep; do
    mkdir -p "$root/$directory"
done
unit="inkhub-paper-pure-trial-$$"
systemd-run --unit="$unit-recover" --on-active="${recovery}s" --timer-property=AccuracySec=1s \
    /bin/systemctl start xochitl.service
status=0
systemd-run --wait --unit="$unit" \
    --property="RuntimeMaxSec=${duration}s" --property=TimeoutStartSec=15s \
    --property=TimeoutStopSec=35s --property=KillMode=control-group \
    --property='ExecStartPre=/bin/systemctl stop xochitl.service' \
    --property='ExecStopPost=/bin/systemctl start xochitl.service' \
    --setenv="INKHUB_REMARKABLE_ROOT=$root" \
    --setenv="INKHUB_PAPER_PURE_BRIDGE=$root/bin/paper-pure-bridge" \
    /bin/sh "$root/startup/session.sh" || status=$?
journalctl -u "$unit" --no-pager
if systemctl is-active --quiet xochitl.service; then
    systemctl stop "$unit-recover.timer"
else
    echo 'paper-pure-trial: stock not yet active; recovery timer retained' >&2
    exit 1
fi
exit "$status"

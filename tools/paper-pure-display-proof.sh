#!/bin/sh
# Run on the tablet after copying the proof binary beside this script.
# The transient service owns stop/run/restore even if the SSH client leaves.
set -eu
cd "$(dirname "$0")"
test "$(tr -d '\000' < /proc/device-tree/model)" = 'reMarkable Tatsu'
test "$(uname -m)" = aarch64
test -x ./display-proof
systemctl is-active --quiet xochitl.service
# Resolve dynamic dependencies before taking stock off the screen.
/lib/ld-linux-aarch64.so.1 --list ./display-proof
unit="inkhub-paper-pure-proof-$$"
# A second, independent recovery job backs up ExecStopPost. It is transient.
systemd-run --unit="$unit-recover" --on-active=40s --timer-property=AccuracySec=1s \
    /bin/systemctl start xochitl.service
status=0
systemd-run --wait --unit="$unit" \
    --property=RuntimeMaxSec=25s --property=TimeoutStartSec=15s \
    --property=TimeoutStopSec=5s --property=KillMode=control-group \
    --property='ExecStartPre=/bin/systemctl stop xochitl.service' \
    --property='ExecStopPost=/bin/systemctl start xochitl.service' \
    "$(pwd)/display-proof" || status=$?
journalctl -u "$unit" --no-pager
if systemctl is-active --quiet xochitl.service; then
    systemctl stop "$unit-recover.timer"
else
    echo 'paper-pure-proof: stock not yet active; recovery timer retained' >&2
    exit 1
fi
exit "$status"

#!/bin/sh
# Run only after the session and bridge have stopped. Never restart InkHub.
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
trial=${INKHUB_PACKAGE_TRIAL:-/run/inkhub-package-trial}
startup=${INKHUB_STARTUP_STATE:-/run/inkhub-startup}
state=$(systemctl is-system-running 2>/dev/null || true)
[ "$state" != stopping ] || exit 0
# A marker alone must not suppress recovery after a killed updater.
if [ -f "$trial" ]; then
    applying=$(systemctl show inkhub-package-apply.service --property=ActiveState 2>/dev/null || true)
    case "$applying" in ActiveState=active|ActiveState=activating) exit 0 ;; esac
fi
/bin/sh "$root/startup/paper-pure-autosleep.sh" restore
rm -f "$startup/inkhub"
systemctl --no-block start xochitl.service

#!/bin/sh
# Last-resort Paper Pure recovery, also run if the update supervisor is killed.
# Normal completion already handled its transaction in package-apply.sh.
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
model=$(tr -d '\000' < "${INKHUB_MODEL_FILE:-/proc/device-tree/model}")
[ "$model" = 'reMarkable Tatsu' ] || exit 0
exec 9>"$root/packages/apply.lock"
flock -n 9 || exit 1
trial=${INKHUB_PACKAGE_TRIAL:-/run/inkhub-package-trial}
if systemctl is-active --quiet inkhub.service; then
    rm -f "$trial"
    exit 0
fi
if [ -f "$trial" ]; then
    if "$root/startup/package-worker" recover; then
        printf 'Installation interrupted. Previous files restored.\n' > "$root/packages/result"
        # Session startup can recover too; its marker is still present and
        # stock has not been started by the suppressed ExecStopPost.
        systemctl start inkhub.service || true
    fi
fi
rm -f "$trial"
if ! systemctl is-active --quiet inkhub.service; then
    /bin/sh "$root/startup/paper-pure-recover.sh"
fi

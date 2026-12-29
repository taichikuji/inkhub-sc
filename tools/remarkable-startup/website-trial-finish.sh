#!/bin/sh
# ExecStopPost backstop, including SIGKILL of the trial process.
set -eu
root=${INKHUB_TRIAL_ROOT:-/home/root/inkhub-dev}
run=${INKHUB_TRIAL_RUN:-/run}
model=$(tr -d '\000' < "${INKHUB_MODEL_FILE:-/proc/device-tree/model}")
case "$model" in 'reMarkable 1.0'|'reMarkable 2.0'|'reMarkable Tatsu') ;; *) exit 2 ;; esac
[ "$#" -eq 1 ] || exit 2
case "$1" in ''|*[!0-9a-f]*) exit 2 ;; esac
trial="$root/run/website-$1"
[ -d "$trial" ] && [ ! -L "$trial" ] || exit 2
exec 9>"$root/packages/apply.lock"
flock -n 9 || exit 1
[ -e "$trial/owned" ] || exit 0
if [ -e "$root/packages/pending.json" ]; then
    systemctl stop inkhub.service || true
    if "$root/startup/package-worker" recover && systemctl start inkhub.service; then
        printf 'restored\n' > "$trial/status"
        rm -f "$trial/owned"
    else
        printf 'recovery-required\n' > "$trial/status"
    fi
else
    # A kill between commit and the success stamp needs explicit inspection,
    # not an invented claim that an installed version was rolled back.
    printf 'recovery-required\n' > "$trial/status"
fi
systemctl start inkhub.service || true
rm -f "$run/inkhub-package-trial" "$run/systemd/system/inkhub-stock-recovery.service.d/package-trial.conf"
systemctl daemon-reload || true
if ! systemctl is-active --quiet inkhub.service; then
    if [ "$model" = 'reMarkable Tatsu' ]; then
        /bin/sh "$root/startup/paper-pure-recover.sh" || true
    else
        systemctl start inkhub-stock-recovery.service || true
    fi
fi
systemctl start inkhub-power.service || true

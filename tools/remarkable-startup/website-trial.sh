#!/bin/sh
# Bounded runtime trial. Run as inkhub-package-apply.service, never inside the UI.
# The package worker owns all file verification, backups and transaction writes.
set -eu
root=${INKHUB_TRIAL_ROOT:-/home/root/inkhub-dev}
run=${INKHUB_TRIAL_RUN:-/run}
worker="$root/startup/package-worker"
model=$(tr -d '\000' < "${INKHUB_MODEL_FILE:-/proc/device-tree/model}")
case "$model" in 'reMarkable 1.0'|'reMarkable 2.0'|'reMarkable Tatsu') ;; *) exit 2 ;; esac
[ "$#" -eq 2 ] || exit 2
case "$1" in runtime-inkhub-[0-9]*) ;; *) exit 2 ;; esac
case "$1" in *[!a-z0-9-]*) exit 2 ;; esac
case "$2" in ''|*[!0-9a-f]*) exit 2 ;; esac
trial="$root/run/website-$2"
[ -d "$trial" ] && [ ! -L "$trial" ] || exit 2
exec 9>"$root/packages/apply.lock"
flock -n 9 || exit 1
# Do not take ownership of somebody else's unfinished transaction.
[ ! -e "$root/packages/pending.json" ] || exit 1
touch "$trial/owned"
state=failed
publish() {
    printf '%s\n' "$1" > "$trial/status.tmp"
    mv "$trial/status.tmp" "$trial/status"
}
cleanup() {
    trap - EXIT HUP INT TERM
    if [ -e "$root/packages/pending.json" ]; then
        systemctl stop inkhub.service || true
        if "$worker" recover && systemctl start inkhub.service; then
            [ "$state" = installed ] || state=restored
        else
            state=recovery-required
        fi
    fi
    if [ "$state" != recovery-required ]; then
        systemctl start inkhub.service || true
        rm -f "$trial/owned"
    fi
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
    case "$state" in
        installed) message='Update installed.' ;;
        restored) message='Previous InkHub version restored after the website trial.' ;;
        recovery-required) message='Installation needs recovery. Connect USB for help.' ;;
        *) message='The website trial did not complete. Check the installer on your computer.' ;;
    esac
    printf '%s\n' "$message" > "$root/packages/result.tmp"
    mv "$root/packages/result.tmp" "$root/packages/result"
    publish "$state"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
publish starting
systemctl stop inkhub-power.service
touch "$run/inkhub-package-trial"
if [ "$model" != 'reMarkable Tatsu' ]; then
    mkdir -p "$run/systemd/system/inkhub-stock-recovery.service.d"
    printf '[Unit]\nConditionPathExists=!/run/inkhub-package-trial\n' > "$run/systemd/system/inkhub-stock-recovery.service.d/package-trial.conf"
    systemctl daemon-reload
fi
systemctl stop inkhub.service
rm -f "$root/run/package-ready"
"$worker" activate "$1"
systemctl start inkhub.service
count=0
while [ ! -s "$root/run/package-ready" ] || ! systemctl is-active --quiet inkhub.service; do
    count=$((count + 1))
    [ "$count" -lt 45 ] || exit 1
    sleep 1
done
publish trying
# Ten minutes measured by iterations, independent of device wall-clock changes.
count=0
while [ "$count" -lt 600 ]; do
    systemctl is-active --quiet inkhub.service || exit 1
    decision=$(cat "$trial/decision" 2>/dev/null || true)
    case "$decision" in
        install)
            "$worker" commit
            state=installed
            exit 0
            ;;
        restore) state=restored; exit 0 ;;
        '') ;;
        *) exit 1 ;;
    esac
    count=$((count + 1))
    sleep 1
done
state=restored

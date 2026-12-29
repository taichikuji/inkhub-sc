#!/bin/sh
# Runs outside the UI service so a failed runtime can restore its predecessor.
set -eu
root=/home/root/inkhub-dev
worker="$root/startup/package-worker"
model=$(tr -d '\000' < "${INKHUB_MODEL_FILE:-/proc/device-tree/model}")
case "$model" in 'reMarkable 1.0'|'reMarkable 2.0'|'reMarkable Tatsu') ;; *) exit 2 ;; esac
[ "$#" -eq 2 ] || exit 2
case "$1" in runtime-inkhub-[0-9]*|app-*) ;; *) exit 2 ;; esac
case "$1" in *[!a-z0-9-]*) exit 2 ;; esac
case "$2" in ''|*[!0-9-]*) exit 2 ;; esac
result="$root/run/package-result-$2"
status=failed
reported=0
# Keep the rollback worker outside the replaceable runtime payload.
exec 9>"$root/packages/apply.lock"
flock -n 9 || exit 1
cleanup() {
    if [ "$status" != success ] && [ "$reported" = 0 ]; then printf 'Installation did not complete.\n' > "$root/packages/result"; fi
    if [ "$status" != success ] && [ -f "$root/packages/pending.json" ]; then
        case "$1" in runtime-*) systemctl stop inkhub.service || true ;; esac
        if "$worker" recover; then
            printf 'Installation did not complete. Previous files restored.\n' > "$root/packages/result"
            case "$1" in runtime-*) systemctl start inkhub.service || true ;; esac
        else
            printf 'Installation needs recovery. Connect USB for help.\n' > "$root/packages/result"
        fi
    fi
    printf '%s\n' "$status" > "$result.tmp"
    mv "$result.tmp" "$result"
    rm -f /run/inkhub-package-trial /run/systemd/system/inkhub-stock-recovery.service.d/package-trial.conf
    systemctl daemon-reload || true
    # The Pure adapter suppressed ExecStopPost only while we owned the trial.
    # A failed rollback/start must now return to stock, not strand the screen.
    if [ "$model" = 'reMarkable Tatsu' ] && ! systemctl is-active --quiet inkhub.service; then
        /bin/sh "$root/startup/paper-pure-recover.sh" || true
    fi
    systemctl start inkhub-power.service || true
}
package_id=$1
trap 'cleanup "$package_id"' EXIT
trap 'exit 1' HUP INT TERM
systemctl stop inkhub-power.service
case "$1" in
    app-*)
        "$worker" activate "$1"
        "$worker" commit
        status=success
        printf 'App installed.\n' > "$root/packages/result"
        ;;
    runtime-*)
        touch /run/inkhub-package-trial
        if [ "$model" != 'reMarkable Tatsu' ]; then
        mkdir -p /run/systemd/system/inkhub-stock-recovery.service.d
        printf '[Unit]\nConditionPathExists=!/run/inkhub-package-trial\n' > /run/systemd/system/inkhub-stock-recovery.service.d/package-trial.conf
        systemctl daemon-reload
        systemctl show inkhub-stock-recovery.service --property=DropInPaths | grep -F /run/systemd/system/inkhub-stock-recovery.service.d/package-trial.conf >/dev/null
        fi
        systemctl stop inkhub.service
        rm -f "$root/run/package-ready"
        if "$worker" activate "$1"; then
            systemctl start inkhub.service || true
            count=0
            while [ "$count" -lt 30 ]; do
                if [ -s "$root/run/package-ready" ] && systemctl is-active --quiet inkhub.service; then
                    sleep 2
                    if systemctl is-active --quiet inkhub.service; then
                        "$worker" commit
                        status=success
                        printf 'Update installed.\n' > "$root/packages/result"
                        exit 0
                    fi
                fi
                count=$((count + 1))
                sleep 1
            done
        fi
        systemctl stop inkhub.service || true
        "$worker" recover
        printf 'The update did not start. Your previous version was restored.\n' > "$root/packages/result"
        reported=1
        systemctl start inkhub.service
        exit 1
        ;;
esac

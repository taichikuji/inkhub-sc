#!/bin/sh
# Shared acceptance trial. Runtime-only units disappear on reboot, leaving stock.
# Permanent startup is written only after the browser's Install decision.
set -eu
root=/home/root/inkhub-dev
job=${1:?job directory required}
case "$job" in /home/root/inkhub-install-*) ;; *) exit 2 ;; esac
nonce=${job##*/inkhub-install-}
case "$nonce" in ''|*[!0-9a-f]*) exit 2 ;; esac
[ ${#nonce} -eq 32 ] || exit 2
status() { printf '%s\n' "$1" > "$job/status.new"; mv "$job/status.new" "$job/status"; }
if [ "${2:-}" = finish ]; then
    # Also called by systemd after SIGKILL or a supervisor timeout.
    [ "$(cat "$job/status" 2>/dev/null)" != installed ] || exit 0
    if [ ! -f "$job/owns-trial" ]; then status failed; exit 0; fi
    systemctl stop inkhub-power.service inkhub.service || true
    if [ -f "$root/preferences/startup" ]; then
        printf 'stock\n' > "$root/preferences/startup"
    fi
    rm -f /run/inkhub-startup/inkhub
    for unit in inkhub.service inkhub-power.service; do
        # These exact transient files were created by this job.
        if [ -f "$job/$unit" ] && cmp -s "$job/$unit" "/run/systemd/system/$unit"; then
            rm "/run/systemd/system/$unit"
        fi
    done
    systemctl daemon-reload
    if systemctl start xochitl.service && systemctl is-active --quiet xochitl.service; then
        # Preserve any books or notes made during the trial, never delete them.
        if [ ! -e /etc/systemd/system/inkhub.service ] && [ ! -e /usr/lib/systemd/system/inkhub.service ] && [ -d "$root" ]; then
            mv "$root" "/home/root/inkhub-trial-$nonce"
        fi
        status restored
    else status recovery-required; exit 1; fi
    sync
    exit 0
fi
model=$(tr -d '\000' </proc/device-tree/model)
case "$model" in 'reMarkable 1.0'|'reMarkable 2.0'|'reMarkable Tatsu') ;; *) exit 1 ;; esac
systemctl is-active --quiet xochitl.service
for base in /etc/systemd/system /usr/lib/systemd/system /run/systemd/system; do
    for unit in inkhub.service inkhub-power.service inkhub-select.service inkhub-stock-recovery.service inkhub-paper-pure-boot.service; do
        if [ -e "$base/$unit" ] || [ -L "$base/$unit" ]; then exit 1; fi
    done
done
(cd "$root" && sha256sum -c FILES.sha256) > "$job/verified-files.txt"
touch "$job/owns-trial"
status starting
if [ "$model" = 'reMarkable 1.0' ]; then
cat > "$job/inkhub.service" <<'UNIT'
[Unit]
Description=InkHub temporary stock-device trial
After=dbus.socket
[Service]
ExecStartPre=/home/root/inkhub-dev/bin/remarkable-display-init
ExecStart=/bin/sh /home/root/inkhub-dev/startup/session.sh
InaccessiblePaths=-/usr/lib/libfontconfig.so.1 -/lib/libfontconfig.so.1
TimeoutStopSec=5
Restart=no
UNIT
elif [ "$model" = 'reMarkable 2.0' ]; then
    # Retain the board's vendor-library namespace and panel stop backstop,
    # but no permanent selector or recovery unit exists in a fresh trial.
    sed '/^Requires=inkhub-select.service$/d; /^OnFailure=/d; s/^After=inkhub-select.service dbus.socket$/After=dbus.socket/' \
        "$root/startup/inkhub.service.rm2" > "$job/inkhub.service"
else
    cp "$root/startup/inkhub.service" "$job/inkhub.service"
fi
cp "$root/startup/inkhub-power.service" "$job/inkhub-power.service"
cp "$job/inkhub.service" "$job/inkhub-power.service" /run/systemd/system/
systemctl daemon-reload
mkdir -p /run/inkhub-startup
touch /run/inkhub-startup/inkhub
systemctl stop xochitl.service
systemctl start inkhub.service inkhub-power.service
sleep 3
systemctl is-active --quiet inkhub.service
status trying
remaining=600
while [ "$remaining" -gt 0 ]; do
    systemctl is-active --quiet inkhub.service || exit 1
    if [ -f "$job/decision" ]; then
        case "$(cat "$job/decision")" in
        restore) exit 0 ;;
        install)
            if [ "$model" = 'reMarkable Tatsu' ]; then
                # This board's guarded installer runs with stock active and
                # remounts its OS only for its exact three service files.
                systemctl stop inkhub-power.service inkhub.service
                systemctl start xochitl.service
                systemctl is-active --quiet xochitl.service
                rm /run/systemd/system/inkhub.service /run/systemd/system/inkhub-power.service
                systemctl daemon-reload
                /bin/sh "$root/startup/paper-pure-install.sh" > "$job/install.log" 2>&1
                systemctl start inkhub-paper-pure-boot.service
                systemctl is-active --quiet inkhub.service
                status installed
                sync
                exit 0
            fi
            # Existing installer is shared with manual installation. It starts
            # with stock selected, so an interrupted commit boots stock.
            /bin/sh "$root/startup/install.sh" > "$job/install.log" 2>&1
            cp "$root/startup/inkhub-power.service" /etc/systemd/system/inkhub-power.service
            chmod 644 /etc/systemd/system/inkhub-power.service
            systemctl enable inkhub-power.service
            printf 'inkhub\n' > "$root/preferences/startup.new"
            mv "$root/preferences/startup.new" "$root/preferences/startup"
            sync
            # Runtime definitions no longer shadow the permanent units.
            rm /run/systemd/system/inkhub.service /run/systemd/system/inkhub-power.service
            systemctl daemon-reload
            status installed
            sync
            exit 0 ;;
        *) exit 1 ;;
        esac
    fi
    sleep 1
    remaining=$((remaining - 1))
done

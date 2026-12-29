#!/bin/sh
# Fresh guarded developer install. Only three new units and one enable link
# touch the read-only OS; programs and all user data stay on encrypted /home.
set -eu
root=/home/root/inkhub-dev
system=/usr/lib/systemd/system
test "$(tr -d '\000' </proc/device-tree/model)" = 'reMarkable Tatsu'
test "$(uname -m)" = aarch64
grep -qx 'IMG_VERSION="3.28.0.172"' /etc/os-release
systemctl is-active --quiet xochitl.service
test ! -S /run/inkhub-startup/display.sock
test -d "$root/startup"
(cd "$root" && sha256sum -c FILES.sha256)
units='inkhub.service inkhub-power.service inkhub-paper-pure-boot.service'
for unit in $units; do
    test ! -e "$system/$unit" && test ! -L "$system/$unit"
    test ! -e "/etc/systemd/system/$unit" && test ! -L "/etc/systemd/system/$unit"
    test -s "$root/startup/$unit"
done
link="$system/multi-user.target.wants/inkhub-paper-pure-boot.service"
test ! -e "$link" && test ! -L "$link"
for binary in remarkable-session paper-pure-bridge libra2-reader libra2-powerd remarkable-power-request; do
    test -x "$root/bin/$binary"
done
for binary in remarkable-session paper-pure-bridge libra2-reader; do
    /lib/ld-linux-aarch64.so.1 --list "$root/bin/$binary" >/dev/null
done
printf '%s  %s\n' 00994ef287cc69fdedfdf9ae8fb05bb99e8e3c1b2d06d9b3eff804afe80f5588 \
    /usr/lib/plugins/scenegraph/libqsgepaper.so | sha256sum -c -
SYSTEMD_UNIT_PATH=/run/systemd/generator:/etc/systemd/system:/usr/lib/systemd/system \
systemd-analyze verify "$root/startup/inkhub.service" "$root/startup/inkhub-power.service" \
    "$root/startup/inkhub-paper-pure-boot.service"
# Save the unchanged stock definition for the install record.
mkdir -p "$root/install-record"
systemctl cat xochitl.service > "$root/install-record/xochitl.service.txt"
cat /proc/mounts > "$root/install-record/mounts-before.txt"
grep -Eq '^[^ ]+ / [^ ]+ ro[, ]' /proc/mounts
complete=no
finish() {
    if [ "$complete" != yes ]; then
        # All four exact targets were proved absent above; no foreign file
        # can be removed by rollback of this fresh installation.
        rm -f "$link" "$system/inkhub.service" "$system/inkhub-power.service" \
            "$system/inkhub-paper-pure-boot.service"
    fi
    sync
    mount -o remount,ro /
}
mount -o remount,rw /
trap finish EXIT
trap 'exit 1' HUP INT TERM
for unit in $units; do
    cp "$root/startup/$unit" "$system/$unit"
    chmod 644 "$system/$unit"
done
ln -s ../inkhub-paper-pure-boot.service "$link"
sync
complete=yes
finish
trap - EXIT HUP INT TERM
systemctl daemon-reload
echo 'InkHub startup installed. Stock is still running; next boot selects InkHub.'
echo 'Recovery: create /home/root/inkhub-dev/preferences/disabled, then reboot.'

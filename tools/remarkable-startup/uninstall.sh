#!/bin/sh
# Restore unmodified stock startup. Does not interrupt the active interface.
#
# The interface is the caller's business: tools/remarkable2-deploy.sh
# --uninstall refuses while inkhub.service is active and otherwise puts
# the panel, the clock and xochitl back first. What this script owns is
# the definitions and the startup preference.
set -eu
say() { printf 'uninstall: %s\n' "$*" >&2; }
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
system=${INKHUB_SYSTEM_DIR:-/etc/systemd/system}
state=${INKHUB_STARTUP_STATE:-/run/inkhub-startup}
model_file=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
model="$(tr -d '\000' <"$model_file")"
case "$model" in
'reMarkable 1.0'|'reMarkable 2.0') ;;
*) say "REFUSED: this is $model, not a reMarkable this port installs on"; exit 1 ;;
esac
# Refuse to remove definitions changed outside this installer. Each board
# has its own inkhub.service, its own selector and its own recovery unit,
# so the comparison is against the source this board was installed from.
if [ "$model" = 'reMarkable 1.0' ]; then
    select_source=inkhub-select.service
    unit_source=inkhub.service
    recovery_source=inkhub-stock-recovery.service
else
    select_source=inkhub-select.service.rm2
    unit_source=inkhub.service.rm2
    recovery_source=inkhub-stock-recovery.service.rm2
fi
# A BARE cmp UNDER set -eu SAYS `differ: char N` AND STOPS, which is a
# poor answer from way back four. A payload restaged after the install,
# which is what every fix pass does, is enough to make these differ. So
# each comparison names the file, says what it means, and points at way
# back one, which needs none of this.
same() {
    if [ ! -e "$2" ]; then
        say "$2 is not there; nothing of it to remove"
        return 0
    fi
    if cmp -s "$1" "$2"; then return 0; fi
    say "REFUSED: $2 is not the file this payload would install ($1)."
    say "A restaged payload or a hand edit is enough to do that, and removing a definition"
    say "this installer did not write is not this script's to do."
    say "The panel and the startup preference do not need this: tools/remarkable2-deploy.sh --select stock"
    say "is way back one. Compare the two files above and remove them by hand if you mean to."
    exit 1
}
same "$root/startup/$select_source" "$system/inkhub-select.service"
same "$root/startup/$unit_source" "$system/inkhub.service"
same "$root/startup/$recovery_source" "$system/inkhub-stock-recovery.service"
same "$root/startup/xochitl.conf" "$system/xochitl.service.d/90-inkhub.conf"
if [ -f "$root/startup/stock-updates.sh" ]; then
    /bin/sh "$root/startup/stock-updates.sh" uninstall
fi
if [ -e "$system/inkhub-power.service" ]; then
    same "$root/startup/inkhub-power.service" "$system/inkhub-power.service"
    systemctl disable --now inkhub-power.service
    rm -f "$system/inkhub-power.service"
fi
systemctl disable inkhub.service
# rm -f, each path named: a part-finished install (one unit copied, the
# drop-in not) must not end this script half way through with nothing
# said.
for path in "$system/inkhub-select.service" "$system/inkhub.service" \
            "$system/inkhub-stock-recovery.service" "$system/xochitl.service.d/90-inkhub.conf"; do
    if [ -e "$path" ]; then rm -f "$path"; else say "$path was already gone"; fi
done
# The directory the installer made. Left alone if anything else put a
# drop-in in it.
rmdir "$system/xochitl.service.d" 2>/dev/null || say "$system/xochitl.service.d is not empty; left where it is"
rm -f "$state/inkhub" "$state/governor-previous"
# The startup preference and both guards go too, so a later install has a
# tree it recognises rather than one it has to refuse. The window and the
# session mark are the second guard, added in round 2: an uninstall leaves
# nothing of either behind.
rm -f "$root/preferences/startup" "$root/preferences/boot-count" \
      "$root/preferences/boot-window" "$root/preferences/session-up"
systemctl daemon-reload
sync
printf 'Stock startup restored, the startup preference removed. No interface was stopped.\n'

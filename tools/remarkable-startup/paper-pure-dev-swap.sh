#!/bin/sh
# Swap staged development binaries into a Paper Pure without handing it to stock.
#
# WHY THIS EXISTS. Stopping inkhub.service runs paper-pure-recover.sh, which
# starts xochitl and removes /run/inkhub-startup/inkhub, so the next start is
# skipped. A read-only look at the tablet's journals on 23 September 2026 found
# all 22 switches to stock on record came from ssh stops during development,
# while installs run as inkhub-package-apply.service with
# /run/inkhub-package-trial present never showed stock: the recover script
# skips recovery for exactly that pair. This script is that pair, for a
# developer's staged binaries.
#
# THE CALLER, from the Mac:
#   1. upload into /home/root/inkhub-dev/run/stage-<id>/ with a SHA256SUMS file
#      beside the binaries, and check the sums on the tablet before anything
#      else. Never stream files through the command that stops the UI.
#      macOS tar adds ._ resource files: send with COPYFILE_DISABLE=1 (this
#      script refuses a stage that carries any).
#   2. ssh root@10.11.99.1 sh /home/root/inkhub-dev/startup/paper-pure-dev-swap.sh <id>
#
# WHAT IT DOES. The outer run checks the stage, takes a timed kernel wake lock
# (stock's autosleep would otherwise sleep the tablet mid-swap), and runs the
# swap inside a transient systemd unit, so a dropped USB link cannot leave it
# half done. The unit (the "apply" role below) takes the package lock, marks
# the trial, backs up every binary it replaces into install-record/, stops
# InkHub, moves the staged files in, syncs, starts InkHub and waits for it to
# stay up; if it does not, it puts the backup back and starts InkHub again.
# When the tablet is on stock instead, it starts InkHub the way a boot does.
# It never uses "systemctl restart inkhub.service". The unit's ExecStopPost
# drops the trial marker and recovers stock if InkHub is not running, so the
# owner always ends with a working screen.
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
model_file=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
power=${INKHUB_WAKE_LOCK_DIR:-/sys/power}
startup=${INKHUB_STARTUP_STATE:-/run/inkhub-startup}
trial=${INKHUB_PACKAGE_TRIAL:-/run/inkhub-package-trial}
settle=${INKHUB_DEV_SWAP_SETTLE:-10}
self=${INKHUB_DEV_SWAP_SELF:-$root/startup/paper-pure-dev-swap.sh}
lock_name=inkhub-deploy
# Fifteen minutes is a ceiling: the lock is let go at the end of the swap.
lock_line="$lock_name 900000000000"

say() { printf 'paper-pure-dev-swap: %s\n' "$*"; }
refuse() { say "REFUSED: $*" >&2; exit 2; }

[ "$(tr -d '\000' < "$model_file")" = 'reMarkable Tatsu' ] ||
    refuse 'this is not a Paper Pure'

check_id() {
    case "$1" in ''|*[!a-z0-9-]*) refuse "the stage id must be letters, digits and dashes, not '$1'" ;; esac
}

check_stage() {
    stage=$1
    [ -d "$stage" ] || refuse "no stage at $stage"
    [ -f "$stage/SHA256SUMS" ] || refuse "$stage has no SHA256SUMS"
    found=0
    for path in "$stage"/.* "$stage"/*; do
        name=${path##*/}
        case "$name" in .|..|SHA256SUMS) continue ;; esac
        [ -e "$path" ] || continue
        case "$name" in
        ._*) refuse "$stage carries macOS resource files ($name): send with COPYFILE_DISABLE=1" ;;
        .*|*[!A-Za-z0-9._-]*) refuse "$stage carries a name this script will not install: $name" ;;
        esac
        [ -f "$path" ] || refuse "$path is not a plain file"
        found=$((found + 1))
    done
    [ "$found" -gt 0 ] || refuse "$stage is empty"
    (cd "$stage" && sha256sum -c SHA256SUMS >/dev/null) ||
        refuse "the files in $stage do not match its SHA256SUMS"
}

release_lock() { printf '%s\n' "$lock_name" > "$power/wake_unlock" 2>/dev/null || true; }

inkhub_up() {
    # Up for the settle period, checked every second, not just once.
    left=$settle
    while [ "$left" -gt 0 ]; do
        systemctl is-active --quiet inkhub.service || return 1
        sleep 1
        left=$((left - 1))
    done
    systemctl is-active --quiet inkhub.service
}

apply() {
    id=$1
    check_id "$id"
    stage="$root/run/stage-$id"
    check_stage "$stage"
    backup="$root/install-record/dev-swap-$id"
    mkdir -p "$root/packages"
    exec 9>"$root/packages/apply.lock"
    flock -n 9 || { say 'another install holds packages/apply.lock'; exit 1; }
    trap 'rm -f "$trial"; release_lock' EXIT
    trap 'exit 1' HUP INT TERM
    touch "$trial"

    if systemctl is-active --quiet xochitl.service; then
        # ON STOCK: InkHub is not running, so there is nothing to back up
        # against a running session. Swap, then start InkHub the way a boot does.
        on_stock=yes
    else
        on_stock=no
    fi

    mkdir -p "$backup"
    for path in "$stage"/*; do
        name=${path##*/}
        [ "$name" = SHA256SUMS ] && continue
        if [ -e "$root/bin/$name" ]; then cp -p "$root/bin/$name" "$backup/$name"; fi
    done
    sync

    if [ "$on_stock" = no ]; then
        # The trial marker and this unit's name make paper-pure-recover.sh
        # stand aside, so the stop leaves the run marker in place.
        systemctl stop inkhub.service
    fi
    for path in "$stage"/*; do
        name=${path##*/}
        [ "$name" = SHA256SUMS ] && continue
        chmod 755 "$path"
        mv "$path" "$root/bin/$name"
    done
    sync
    if [ "$on_stock" = yes ]; then
        mkdir -p "$startup"
        touch "$startup/inkhub"
        systemctl stop xochitl.service
    fi
    systemctl start inkhub.service || true
    if inkhub_up; then
        systemctl start inkhub-power.service || true
        rm -f "$stage/SHA256SUMS"
        rmdir "$stage" 2>/dev/null || true
        say "InkHub is up on the new binaries; the old ones are in $backup"
        exit 0
    fi

    say 'InkHub did not stay up on the new binaries; putting the old ones back'
    systemctl stop inkhub.service || true
    for path in "$backup"/*; do
        [ -e "$path" ] || continue
        cp -p "$path" "$root/bin/${path##*/}"
    done
    sync
    systemctl start inkhub.service || true
    if inkhub_up; then
        systemctl start inkhub-power.service || true
        say 'InkHub is back up on the previous binaries'
    else
        say 'InkHub did not come back either; this unit hands the tablet to stock as it stops'
    fi
    exit 1
}

case "${1:-}" in
apply)
    [ "$#" -eq 2 ] || refuse 'usage: paper-pure-dev-swap.sh apply <id>'
    apply "$2"
    ;;
''|-*)
    refuse 'usage: paper-pure-dev-swap.sh <id>'
    ;;
*)
    [ "$#" -eq 1 ] || refuse 'usage: paper-pure-dev-swap.sh <id>'
    check_id "$1"
    check_stage "$root/run/stage-$1"
    printf '%s\n' "$lock_line" > "$power/wake_lock" ||
        refuse "could not take the wake lock in $power"
    systemd-run --wait --collect --unit=inkhub-package-apply \
        --property=ExecStopPost="/bin/sh -c 'rm -f $trial; systemctl is-active --quiet inkhub.service || /bin/sh $root/startup/paper-pure-recover.sh'" \
        /bin/sh "$self" apply "$1" || { release_lock; exit 1; }
    ;;
esac

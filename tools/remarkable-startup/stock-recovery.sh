#!/bin/sh
# Put the tablet back on stock after an InkHub session has failed.
#
# The reMarkable 1 needs two lines for this (drop the run mark, start
# xochitl) because its panel belongs to the kernel and a dead session
# leaves nothing held. The reMarkable 2 does not: the session owns
# /dev/fb0, the panel rails follow its FBIOBLANK, and it left the cores
# at performance for the generator. So, in order:
#
#   1. drop the run mark, so the next boot chooses stock;
#   2. stop inkhub.service, so nothing of ours holds fb0;
#   3. prove nothing holds /dev/fb0, and refuse here if something does;
#   4. run the neutral helper: slot 16 zeroed, panned, FB_BLANK_POWERDOWN,
#      and the governor put back;
#   5. prove it again, ask whether xochitl may be started at all (the
#      start limit), and start it.
#
# THE HOLDER WALK COMES BEFORE THE HELPER, not after it. The helper mmaps
# slot 16, rewrites it and pans; run against a live TCON that is still
# publishing slots, that is two writers on one LCDIF ring, which is the
# one thing this whole design forbids (its own header says so). The stop
# above can fail, and on a manual start of this unit there may never have
# been one, so the walk is what decides, not the stop.
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
startup=${INKHUB_STARTUP_DIR:-$root/startup}
state=${INKHUB_STARTUP_STATE:-/run/inkhub-startup}
model_file=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
proc_dir=${INKHUB_PROC_DIR:-/proc}
# How long a start refusal waits before the one retry. The accounting
# window is 600 s (xochitl-starts.sh), so everything counted now has
# decayed by then; the margin is for the clock the counter reads.
window=${INKHUB_START_WINDOW:-600}
retry_mark=${INKHUB_RETRY_MARK:-$state/recovery-retry}
# What the board's governor was before a session took it. The tablet
# boots ondemand (CPU_FREQ_DEFAULT_GOV_ONDEMAND, read on the unit on
# 16 September 2026) and the setting is volatile, so this is the value
# to put back.
governor=${INKHUB_BOARD_GOVERNOR:-ondemand}
say() { printf 'stock-recovery: %s\n' "$*" >&2; }

# Who has /dev/fb0 open, one `pid name` per line. Empty is the only
# answer that lets this script touch the panel or start stock. One walk,
# in fb-holders.sh, shared with the deploy script's --select stock body.
# Unlike that one, this script refuses on ANY holder, xochitl included:
# it runs from inkhub.service's OnFailure, where a live holder means the
# recovery arrived on top of something, and its retry can fire after the
# operator has started stock by hand.
fb_holders() {
    INKHUB_PROC_DIR="$proc_dir" sh "$startup/fb-holders.sh" || true
}
name_them() { printf '%s\n' "$1" | sed 's/^/stock-recovery:   /' >&2; }

rm -f "$state/inkhub"
say "run mark dropped: the next boot chooses stock"

# THE WALK EITHER RAN OR IT DID NOT, and "it did not run" is a different
# answer from "nothing holds /dev/fb0". Without this the missing file
# would read as an empty holder list and the helper would run blind: a
# --rollback to a payload from before the walk existed is enough to do
# that.
if [ ! -r "$startup/fb-holders.sh" ]; then
    say "REFUSED: $startup/fb-holders.sh is not there to walk /proc with"
    say "nothing has been done to the panel; the next boot still chooses stock"
    exit 1
fi

if systemctl is-active --quiet inkhub.service 2>/dev/null; then
    say "stopping inkhub.service so nothing of ours holds /dev/fb0"
    systemctl stop inkhub.service || say "inkhub.service would not stop; the holder walk below decides"
fi

held=$(fb_holders)
if [ -n "$held" ]; then
    say "REFUSED before the neutral helper: /dev/fb0 is still held by:"
    name_them "$held"
    say "the helper rewrites slot 16 and pans; against a live TCON that is two writers on one LCDIF"
    exit 1
fi

model=$(tr -d '\000' <"$model_file" 2>/dev/null || true)
if [ "$model" = 'reMarkable 2.0' ]; then
    if [ -x "$root/bin/remarkable2-fb-neutral" ]; then
        say "neutral frame and rails down, governor back to $governor"
        "$root/bin/remarkable2-fb-neutral" --governor "$governor" || \
            say "the neutral helper failed (exit $?); the panel may still be held"
    else
        say "no $root/bin/remarkable2-fb-neutral: the panel is left as the session left it"
    fi
fi

held=$(fb_holders)
if [ -n "$held" ]; then
    say "NOT starting xochitl: /dev/fb0 is still held by:"
    name_them "$held"
    exit 1
fi

if [ -r "$startup/xochitl-starts.sh" ]; then
    if ! sh "$startup/xochitl-starts.sh"; then
        wait_for=$((window + 10))
        say "NOT starting xochitl: the start limit says wait. Nothing is on the glass until it clears."
        say "xochitl.service has been started too often in the last $window s; starting it again now \
would spend the burst that a crash restart needs, and its OnFailure reboots this tablet."
        if [ -e "$retry_mark" ]; then
            say "the one retry was already scheduled this boot ($retry_mark); not scheduling another"
            exit 1
        fi
        mkdir -p "$(dirname "$retry_mark")"
        printf 'waiting %s s from %s\n' "$wait_for" "$(date -u '+%Y-%m-%dT%H:%M:%SZ' 2>/dev/null || echo unknown)" \
            > "$retry_mark"
        # --collect, so a retry that refuses again does not leave a failed
        # transient unit holding the name for the rest of the boot.
        if systemd-run --collect --on-active="$wait_for" --unit=inkhub-stock-recovery-retry \
                /bin/sh "$startup/stock-recovery.sh" >/dev/null 2>&1; then
            say "one retry scheduled in $wait_for s (inkhub-stock-recovery-retry.timer), after the window clears"
        else
            say "systemd-run would not schedule the retry; start xochitl by hand once the window clears"
        fi
        exit 1
    fi
fi

rm -f "$retry_mark"
say "starting xochitl.service"
systemctl --no-block start xochitl.service

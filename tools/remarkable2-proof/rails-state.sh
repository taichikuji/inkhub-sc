#!/bin/sh
# rails-state.sh: the reMarkable 2 panel rails as one sorted key=value list.
#
#   sh rails-state.sh [--root DIR]        the list (LC_ALL=C sorted)
#   sh rails-state.sh [--root DIR] --info  the extras, not part of the list
#
# Runs on the tablet (busybox ash or bash), read-only; the same file runs
# under qemu against the fake tree in build-in-container.sh (--root). It is
# the ONE definition of "the rails" for the proof: run-stage.sh on the
# device and remarkable2-display-proof.sh on the Air both compare its
# output against rails.expected with diff, so the order in which
# /sys/class/regulator lists the regulators cannot matter (the first runner
# matched a positional string and could never match on this unit).
#
# The list carries:
#   NAME=STATE for SDOE, GDOE, EPD_VCOM and vcom, for every regulator the
#              sy7636a provides (its device link names sy7636a), and for
#              every regulator one of those supplies (a *-SUPPLY link
#              under it: EPD_VCOM's vin-supply is vcom);
#   sy7636a.power_good=ON|OFF, sy7636a.state=<fault decode>,
#   sy7636a.vcom=<mV> from /sys/bus/i2c/devices/3-0062.
# --info prints temp0 (0 means the sy7636a is asleep; it varies, so it is
# not compared), the lcdif runtime status and whoever holds /dev/fb0.
root=""
info=no
while [ $# -gt 0 ]; do
    case "$1" in
    --root) root=$2; shift 2 ;;
    --info) info=yes; shift ;;
    *) echo "rails-state: unexpected argument $1" >&2; exit 2 ;;
    esac
done
reg=$root/sys/class/regulator
sy=$root/sys/bus/i2c/devices/3-0062
rd() { if [ -r "$1" ]; then tr -d '\n' < "$1"; else printf '(unreadable)'; fi; }

if [ "$info" = yes ]; then
    hw=""
    for h in "$root"/sys/class/hwmon/hwmon*; do
        [ "$(rd "$h/name")" = sy7636a_temperature ] && hw=$h
    done
    printf 'temp0=%s (%s)\n' "$(rd "$hw/temp0")" "${hw:-no sy7636a_temperature hwmon}"
    printf 'lcdif=%s\n' "$(rd "$root/sys/devices/soc0/soc/30400000.aips-bus/30730000.lcdif/power/runtime_status")"
    holders=""
    for p in "$root"/proc/[0-9]*; do
        ls -l "$p/fd" 2>/dev/null | grep -q '/dev/fb0' && holders="$holders ${p##*/}:$(rd "$p/comm")"
    done
    printf 'fb0_holders=%s\n' "${holders:- none}"
    exit 0
fi

[ -d "$reg" ] || { echo "rails-state: no $reg" >&2; exit 3; }
sel=""
for r in "$reg"/regulator.*; do
    [ -d "$r" ] || continue
    n=$(rd "$r/name")
    d=$(readlink "$r/device" 2>/dev/null || true)
    case "$n" in SDOE|GDOE|EPD_VCOM|vcom) sel="$sel
$r" ;; esac
    case "$d" in *sy7636a*)
        sel="$sel
$r"
        for l in "$r"/*-SUPPLY; do
            [ -L "$l" ] || continue
            # the link resolves under /sys/devices; name it as this
            # directory does so sort -u folds it with a by-name hit
            sel="$sel
$reg/$(basename "$(readlink "$l")")"
        done ;;
    esac
done
[ -n "$sel" ] || { echo "rails-state: none of SDOE, GDOE, EPD_VCOM, vcom under $reg" >&2; exit 3; }
{
    printf '%s\n' "$sel" | LC_ALL=C sort -u | while read -r r; do
        [ -n "$r" ] || continue
        printf '%s=%s\n' "$(rd "$r/name")" "$(rd "$r/state")"
    done
    printf 'sy7636a.power_good=%s\n' "$(rd "$sy/power_good")"
    printf 'sy7636a.state=%s\n' "$(rd "$sy/state")"
    printf 'sy7636a.vcom=%s\n' "$(rd "$sy/vcom")"
} | LC_ALL=C sort

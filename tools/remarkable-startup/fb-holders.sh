#!/bin/sh
# Who has /dev/fb0 open: one line per holder, `pid name`.
#
#   sh fb-holders.sh          prints the holders, exits 0 when there are none
#
# THE ONE QUESTION EVERY PANEL PATH ON THE reMarkable 2 ASKS FIRST. This
# board has no EPDC: /dev/fb0 is the LCDIF's drive buffer and whoever
# holds it is feeding the panel a frame every 11.8 ms. Two writers on
# that ring is the one thing the whole design forbids, so the neutral
# helper (which mmaps slot 16, rewrites it and pans), and starting stock
# on top of a session, and the recovery unit, all ask this before they
# touch anything. `systemctl stop inkhub.service` is not the same
# question: the bench starts sessions by hand over ssh, where there is no
# unit to stop and the panel is held all the same.
#
# THE NAME IS PART OF THE ANSWER, not decoration. A holder called
# xochitl means the tablet is already on stock and there is nothing to
# put back; a holder called remarkable-session means our own session has
# it, and stopping the unit is the thing to try; anything else is a
# refusal that has to name what it refused on.
# `tools/remarkable2-deploy.sh --select stock` is the caller that tells
# those three apart. The name is argv[0]'s basename, because
# /proc/N/comm truncates at fifteen characters and "remarkable-session"
# is eighteen; comm is the fallback when there is no cmdline.
#
# The adapter asks the same question in Rust for its own open (fb_holders
# in inkhub-platform-linux/src/swtcon.rs); this is the shell side, for
# the scripts.
#
# INKHUB_PROC_DIR moves /proc, so the walk can be run against a fake tree.
set -eu
proc_dir=${INKHUB_PROC_DIR:-/proc}
found=''
for p in "$proc_dir"/[0-9]*; do
    [ -d "$p" ] || continue
    # shellcheck disable=SC2010  # /proc/N/fd entries are numbers; the link target is what is wanted
    if ls -l "$p/fd" 2>/dev/null | grep -q '/dev/fb0'; then
        name=$(tr '\000' '\n' <"$p/cmdline" 2>/dev/null | head -n 1)
        [ -n "$name" ] || name=$(cat "$p/comm" 2>/dev/null || true)
        [ -n "$name" ] || name=unknown
        found="$found${p##*/} ${name##*/}
"
    fi
done
printf '%s' "$found"
[ -z "$found" ]

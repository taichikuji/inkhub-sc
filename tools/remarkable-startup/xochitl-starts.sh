#!/bin/sh
# How many times xochitl.service has been started in the last 600 s, and
# whether one more may be.
#
#   sh xochitl-starts.sh [--count]
#
# Exit 0 when a start is allowed, 1 when it is not, 3 when the numbers
# could not be read. --count prints the total alone, for a caller that
# wants to say it in its own words.
#
# WHY THERE IS A LIMIT AT ALL. xochitl.service carries
# StartLimitIntervalSec=600 with StartLimitBurst=4 and Restart=on-failure,
# and its OnFailure is remarkable-fail.service, which REBOOTS the tablet
# (and after an OTA can flip the rootfs slot). So the fifth start inside
# ten minutes does not fail quietly: it takes the device down. Every path
# that starts xochitl (the recovery unit, the installer, the display
# proof supervisor) has to answer the same question first.
#
# THE ARITHMETIC, which is the display proof supervisors
# (tools/remarkable2-proof/run-stage.sh, and the third revision note in
# docs/ports/remarkable-2.md): every start of the unit in the last 600 s
# of this boot, whoever made it, counted by uptime rather than wall clock
# (NTP moves the wall clock and never the uptime):
#
#   - every "Started ..." record for the unit in this boot journal
#     (MESSAGE_ID 39f53479d3a045ac8e11786248231fbf) inside the window;
#   - plus NRestarts when the units last start is inside the window (a
#     crash restart the journal should also carry; counting it twice errs
#     towards refusing);
#   - plus one for the boot start the journal does not show when the
#     uptime is under 600 s AND the unit has actually been active this
#     boot. ActiveEnterTimestampMonotonic of 0 proves it has not, which
#     is every InkHub boot: xochitl never ran, so there is no boot start
#     to compensate for and adding one halves the budget on exactly the
#     boots where the recovery path needs it.
#
# Refuse at two or more: with at most one already in the window ours
# makes two, and two crash restarts still fit under the burst of four.
set -eu

uptime_file=${INKHUB_UPTIME_FILE:-/proc/uptime}
unit=${INKHUB_XOCHITL_UNIT:-xochitl.service}
window=${INKHUB_START_WINDOW:-600}
count_only=no
[ "${1:-}" = "--count" ] && count_only=yes

up=$(cut -d. -f1 "$uptime_file" 2>/dev/null || true)
case "$up" in ''|*[!0-9]*) echo "xochitl-starts: cannot read $uptime_file" >&2; exit 3 ;; esac

since=$(systemctl show -p ActiveEnterTimestampMonotonic --value "$unit" 2>/dev/null || true)
case "$since" in ''|*[!0-9]*) since=0 ;; esac
unit_age=$((up - since / 1000000))
[ "$unit_age" -ge 0 ] || unit_age=$up

restarts=$(systemctl show -p NRestarts --value "$unit" 2>/dev/null || true)
case "$restarts" in ''|*[!0-9]*) restarts=0 ;; esac

journal=0
for t in $(journalctl -b -u "$unit" -o short-monotonic \
        MESSAGE_ID=39f53479d3a045ac8e11786248231fbf --no-pager 2>/dev/null \
        | sed -n 's/^\[ *\([0-9]*\)\.[0-9]*\] .*Started .*/\1/p'); do
    [ $((up - t)) -lt "$window" ] && journal=$((journal + 1))
done

total=$journal
boot_missing=0
if [ "$up" -lt "$window" ] && [ "$journal" -eq 0 ] && [ "$since" -gt 0 ]; then
    boot_missing=1
    total=$((total + 1))
fi
counted_restarts=0
if [ "$unit_age" -lt "$window" ] && [ "$restarts" -gt 0 ]; then
    counted_restarts=$restarts
    total=$((total + restarts))
fi

if [ "$count_only" = yes ]; then
    printf '%s\n' "$total"
    [ "$total" -lt 2 ]
    exit $?
fi

printf 'xochitl-starts: %s start(s) of %s in the last %s s (journal %s, NRestarts counted %s, boot start missing from the journal %s); the unit last started %s s ago\n' \
    "$total" "$unit" "$window" "$journal" "$counted_restarts" "$boot_missing" "$unit_age"
if [ "$total" -lt 2 ]; then
    exit 0
fi
printf 'xochitl-starts: refusing: ours would make %s, and StartLimitBurst=4 per %s s with OnFailure=remarkable-fail (which reboots) leaves too little for a crash restart; wait\n' \
    "$((total + 1))" "$window"
exit 1

#!/bin/sh
# Run on the Kobo, or pipe over SSH. Read-only; output may be saved by caller.
# Usage: sh memory-snapshot.sh [state-label]
# Match executable paths: a reader exec'ing itself may have the name "exe".
set -eu
printf 'state: %s\n' "${1:-unspecified}"
date -u '+utc: %Y-%m-%dT%H:%M:%SZ'
cat /proc/meminfo
for entry in /proc/[0-9]*/exe; do
    target=$(readlink "$entry" 2>/dev/null) || continue
    case "$target" in
        /usr/bin/libra2-launcher2* | /apps/reader/libra2-reader* | /apps-user/*/*)
            proc=${entry%/exe}
            printf '\nprocess: %s %s\n' "${proc##*/}" "$target"
            # A process can exit between readlink and these reads.
            cat "$proc/status" "$proc/smaps_rollup" 2>/dev/null || true
            ;;
    esac
done

#!/bin/sh
# Start this before connecting the powered-off reader. No fastboot writes.
set -eu
case "${1:-}" in system|personal|touch|try) ;; *) exit 2 ;; esac
image=$1.img
test -s "$image"
echo 'Kobo off, USB disconnected. Hold TOP page, connect USB. No power button.'
limit=$(fastboot getvar max-download-size 2>&1) || { echo "$limit" >&2; exit 1; }
printf '%s\n' "$limit" | grep -Eq '(^|[[:space:]])max-download-size:[[:space:]]*0x19000000[[:space:]]*$' ||
    { echo 'Unexpected fastboot limit' >&2; exit 1; }
devices=$(fastboot devices)
serial=$(printf '%s\n' "$devices" | awk 'NF { n++; s=$1 } END { if (n!=1) exit 1; print s }') ||
    { echo 'Expected exactly one fastboot device' >&2; exit 1; }
echo 'Release the page button.'
exec fastboot -s "$serial" boot "$image"

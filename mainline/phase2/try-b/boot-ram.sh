#!/bin/sh
# Start this before connecting the powered-off reader. No fastboot writes.
set -eu
if [ -f integrated.cpio.xz ]; then [ "${1:-}" = ui ] || exit 2; fi
if [ -f radio.cpio.gz ]; then [ "${1:-}" = radio ] || exit 2; fi
if [ -f air.cpio.gz ]; then [ "${1:-}" = air ] || exit 2; fi
if [ -f power.cpio.gz ]; then [ "${1:-}" = power ] || exit 2; fi
if [ -f handoff.cpio.gz ]; then [ "${1:-}" = handoff ] || exit 2; fi
case "${1:-}" in system|personal|touch|panel|ui|radio|air|handoff|power|try) ;; *) exit 2 ;; esac
image=$1.img
test -s "$image"
PATH="$PATH:$HOME/Documents/projects/inkhub-testing/platform-tools"
command -v fastboot >/dev/null || { echo 'fastboot not found' >&2; exit 1; }
echo 'Kobo Libra 2 E70K10B - DO NOT press the power button to enter fastboot.'
echo '1. Power off the Kobo completely.'
echo '2. Disconnect the USB cable from the Kobo.'
echo '3. Press and hold the upper page-turn button.'
echo '4. Connect USB while holding the button.'
limit=$(fastboot getvar max-download-size 2>&1) || { echo "$limit" >&2; exit 1; }
echo '5. Fastboot detected. Release the upper page-turn button.'
printf '%s\n' "$limit" | grep -Eq '(^|[[:space:]])max-download-size:[[:space:]]*0x19000000[[:space:]]*$' ||
    { echo 'Unexpected fastboot limit' >&2; exit 1; }
devices=$(fastboot devices)
serial=$(printf '%s\n' "$devices" | awk 'NF { n++; s=$1 } END { if (n!=1) exit 1; print s }') ||
    { echo 'Expected exactly one fastboot device' >&2; exit 1; }

exec fastboot -s "$serial" boot "$image"

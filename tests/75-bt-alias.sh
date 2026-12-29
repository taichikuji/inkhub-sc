#!/usr/bin/env bash
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export ALIAS_TEST_FILE="$work/name"
export LIBRA2_BT_LAYOUT="$repo/layout.conf"
export LIBRA2_BT_CTL="$work/ctl"
cat > "$work/ctl" <<'STUB'
#!/bin/sh
case "$1" in
 system-alias)
   [ "$#" -eq 2 ] || exit 2
   case "${ALIAS_TEST_MODE:-ok}" in
     fail) exit 1;;
     delayed) printf '%s' "$2" > "$ALIAS_TEST_FILE.pending";;
     reject) echo 'Failed to set alias'; exit 0;;
     *) printf '%s' "$2" > "$ALIAS_TEST_FILE";;
   esac;;
 show)
   old=$(cat "$ALIAS_TEST_FILE")
   if [ -f "$ALIAS_TEST_FILE.pending" ]; then mv "$ALIAS_TEST_FILE.pending" "$ALIAS_TEST_FILE"; fi
   printf 'Controller AA:BB:CC:DD:EE:FF\n\tAlias: %s\n\tPowered: yes\n' "$old";;
 *) exit 2;;
esac
STUB
chmod +x "$work/ctl"
bt="$repo/mainline/rootfs/usr/sbin/libra2-bt"
printf InkHub > "$ALIAS_TEST_FILE"
# Keep the shell syntax literal to test injection rejection.
# shellcheck disable=SC2016
name='Justin InkHub; $(touch should-not-exist)'
[ "$(sh "$bt" alias "$name")" = $'alias\t'"$name" ]
[ "$(cat "$ALIAS_TEST_FILE")" = "$name" ]
[ "$(ALIAS_TEST_MODE=delayed sh "$bt" alias "$name delayed")" = $'alias\t'"$name delayed" ]
name="$name delayed"
if ALIAS_TEST_MODE=reject sh "$bt" alias Rejected >/dev/null 2>&1; then exit 1; fi
if ALIAS_TEST_MODE=fail sh "$bt" alias Failed >/dev/null 2>&1; then exit 1; fi
for bad in '' $'line\nbreak' $'tab\tname' "$(printf '%065d' 0)"; do
 if sh "$bt" alias "$bad" >/dev/null 2>&1; then exit 1; fi
done
[ "$(cat "$ALIAS_TEST_FILE")" = "$name" ]
printf 'Bluetooth alias: argument boundaries, readback, refusal and validation passed\n'

#!/usr/bin/env bash
set -eu
repo="${REPO:-$(cd "$(dirname "$0")/.." && pwd)}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export LIBRA2_LIGHT_ROOT="$tmp/backlight" LIBRA2_LIGHT_STATE="$tmp/card/frontlight.state" LIBRA2_LIGHT_PARKED="$tmp/parked"
mkdir -p "$tmp/card" "$LIBRA2_LIGHT_ROOT/0-0036" "$LIBRA2_LIGHT_ROOT/1-0036"
helper="$repo/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-light-state"
for channel in 0-0036 1-0036; do
    printf '2047\n' > "$LIBRA2_LIGHT_ROOT/$channel/max_brightness"
    printf '0\n' > "$LIBRA2_LIGHT_ROOT/$channel/brightness"
done
sh "$helper" save
cp "$LIBRA2_LIGHT_STATE" "$tmp/off"
printf '123\n' > "$LIBRA2_LIGHT_ROOT/0-0036/brightness"
printf '456\n' > "$LIBRA2_LIGHT_ROOT/1-0036/brightness"
sh "$helper" restore
[ "$(cat "$LIBRA2_LIGHT_ROOT/0-0036/brightness")" = 0 ]
[ "$(cat "$LIBRA2_LIGHT_ROOT/1-0036/brightness")" = 0 ]
# Parked active settings survive shutdown from sleep even though hardware is dark.
printf '0-0036 123\n1-0036 456\n' > "$LIBRA2_LIGHT_PARKED"
sh "$helper" save
sh "$helper" restore
[ "$(cat "$LIBRA2_LIGHT_ROOT/0-0036/brightness")" = 123 ]
[ "$(cat "$LIBRA2_LIGHT_ROOT/1-0036/brightness")" = 456 ]
# No replacement of an unchanged record: inode remains the same.
inode=$(stat -c %i "$LIBRA2_LIGHT_STATE")
sh "$helper" save
[ "$(stat -c %i "$LIBRA2_LIGHT_STATE")" = "$inode" ]
# Partial, duplicate, unknown and injection-like records are never applied.
# Keep malformed input literal for validation checks.
# shellcheck disable=SC2016
for bad in '0-0036 600' '0-0036 1\n0-0036 2\n1-0036 3' '0-0036 1\n1-0036 3\nother 9' '0-0036 $(touch nope)\n1-0036 2'; do
    printf '%b\n' "$bad" > "$LIBRA2_LIGHT_STATE"
    sh "$helper" restore
    [ "$(cat "$LIBRA2_LIGHT_ROOT/0-0036/brightness")" = 0 ]
    [ "$(cat "$LIBRA2_LIGHT_ROOT/1-0036/brightness")" = 0 ]
done
printf '0-0036 5000\n1-0036 4500\n' > "$LIBRA2_LIGHT_STATE"
sh "$helper" restore
[ "$(cat "$LIBRA2_LIGHT_ROOT/0-0036/brightness")" = 2047 ]
[ "$(cat "$LIBRA2_LIGHT_ROOT/1-0036/brightness")" = 2047 ]
# Invalid parked data must not overwrite the last good persistent record.
cp "$LIBRA2_LIGHT_STATE" "$tmp/good"
printf 'corrupt\n' > "$LIBRA2_LIGHT_PARKED"
if sh "$helper" save; then exit 1; fi
cmp "$tmp/good" "$LIBRA2_LIGHT_STATE"
rm "$LIBRA2_LIGHT_STATE"
if sh "$helper" restore; then exit 1; fi
# Actual channel pair is used for normal, awake shutdown.
rm "$LIBRA2_LIGHT_PARKED"
printf '45\n' > "$LIBRA2_LIGHT_ROOT/0-0036/brightness"
printf '67\n' > "$LIBRA2_LIGHT_ROOT/1-0036/brightness"
sh "$helper" save
grep -qx '0-0036 45' "$LIBRA2_LIGHT_STATE"
grep -qx '1-0036 67' "$LIBRA2_LIGHT_STATE"
echo 'Saved frontlight: off, warm/cool, parked sleep, unchanged writes, corruption and range checks passed'

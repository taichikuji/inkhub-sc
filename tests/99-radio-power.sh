#!/usr/bin/env bash
set -uo pipefail
. "$(dirname "$0")/lib.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
helper="${REPO}/mainline/rootfs/usr/sbin/libra2-radio-power"
export LIBRA2_RADIO_POWER_CONTROL="$work/control"
export LIBRA2_RADIO_POWER_SAVED="$work/saved"
export LIBRA2_RADIO_POWER_LOCK="$work/lock"
export LIBRA2_RADIO_POWER_HCI="$work/hci0"
export LIBRA2_RADIO_POWER_STARTING="$work/starting"
echo auto > "$work/control"
echo active > "$work/runtime_status"
if sh "$helper" acquire && [ "$(cat "$work/control")" = on ] && [ "$(cat "$work/saved")" = auto ]; then
 pass "Bluetooth acquires shared power and remembers automatic policy"; else fail acquire; fi
if sh "$helper" acquire && [ "$(cat "$work/saved")" = auto ]; then
 pass "repeated acquisition preserves the original policy"; else fail repeated; fi
mkdir "$work/hci0"
if sh "$helper" release >/dev/null 2>&1; then fail "release must refuse a live controller"; else pass "live Bluetooth prevents power release"; fi
if [ "$(cat "$work/control")" = on ]; then pass "refusal retains supply"; else fail retained; fi
rmdir "$work/hci0"
if sh "$helper" release && [ "$(cat "$work/control")" = auto ] && [ ! -f "$work/saved" ]; then
 pass "last Bluetooth stop restores automatic power"; else fail release; fi
if sh "$helper" protect && [ ! -f "$work/saved" ]; then pass "Wi-Fi stop alone creates no hold"; else fail unneeded; fi
echo $$ > "$work/starting"
if sh "$helper" protect && [ "$(cat "$work/control")" = on ]; then pass "in-flight Bluetooth startup is protected"; else fail startup; fi
rm "$work/starting"
sh "$helper" release
echo 99999999 > "$work/starting"
if sh "$helper" protect && [ ! -f "$work/saved" ]; then pass "dead startup marker does not leak power"; else fail stale; fi
rm "$work/starting"
echo on > "$work/control"
if sh "$helper" acquire && sh "$helper" release && [ "$(cat "$work/control")" = on ]; then
 pass "pre-existing administrator power policy survives"; else fail preserved; fi
echo auto > "$work/control"
echo suspended > "$work/runtime_status"
if sh "$helper" acquire >/dev/null 2>&1; then fail "failed runtime resume must be refused"; else pass "failed runtime resume is reported"; fi
sh "$helper" release
rm "$work/control"
if sh "$helper" acquire >/dev/null 2>&1; then fail "missing supply must be refused"; else pass "missing power control is reported"; fi
stop_body="$(sed -n '/^stop() {/,/^}/p' "${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S40libra2-wifi")"
LIBRA2_WIFI_POWER_HELPER=/bin/false sh -c "$stop_body
say() { :; }
run_mdns() { exit 77; }
stop
" >/dev/null 2>&1
rc=$?
if [ "$rc" = 1 ]; then pass "Wi-Fi teardown refuses before stopping anything when the shared hold fails"; else fail "unsafe teardown: $rc"; fi
LIBRA2_WIFI_POWER_HELPER=/bin/true sh -c "$stop_body
say() { :; }
run_mdns() { exit 77; }
stop
" >/dev/null 2>&1
rc=$?
if [ "$rc" = 77 ]; then pass "Wi-Fi teardown proceeds after shared power is protected"; else fail "protected teardown: $rc"; fi
finish

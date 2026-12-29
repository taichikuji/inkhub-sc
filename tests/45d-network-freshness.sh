#!/usr/bin/env bash
# Lease-hook regressions need no rootfs image, radio or real network calls.
# Literal-source assertions intentionally retain shell variables as text.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=/dev/null
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"
OVERLAY="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay"

heading "round 9d: one hook for network-up, and the order inside it"

HOOK="${OVERLAY}/usr/share/udhcpc/default.script.d/50libra2-network-up"

assert_file "the hook is in the overlay" "${HOOK}"
if [ -x "${HOOK}" ]; then
	pass "and is executable, which is what busybox's script requires of it"
else
	fail "the hook is not executable (mode $(stat -c%a "${HOOK}"))"
fi
# busybox's own udhcpc script runs everything in "$0.d" with the action as $1,
# so the directory name is the contract. A hook one directory to the side is a
# hook that never runs, silently.
assert_contains "it sits in the directory busybox's default.script reads" \
	"${HOOK}" "default.script.d"

for v in NTP_SERVERS NTP_ONESHOT_TIMEOUT_SECONDS NETWORK_UP_LOG_NAME; do
	if [ -n "${!v:-}" ]; then
		pass "layout.conf defines ${v}=${!v}"
	else
		fail "layout.conf does not define ${v}"
	fi
done

hook="$(cat "${HOOK}")"
# Round 28c: the third job in this file, and the only one that is not
# backgrounded. tests/45b-mdns.sh is the rest of it.
assert_contains "the responder is started from here, on the lease's own event" \
	"${hook}" "run_mdns start"
assert_contains "and stopped when the address goes" "${hook}" "run_mdns stop"
assert_contains "the servers come from layout.conf" "${hook}" 'for p in ${NTP_SERVERS}'
assert_contains "the one shot is bounded" "${hook}" "NTP_ONESHOT_TIMEOUT_SECONDS"
assert_contains "ntpd is asked for one shot, not a daemon" "${hook}" '"${NTPD}" -n -q'
assert_contains "the work is backgrounded, so udhcpc is not held up" "${hook}" \
	'9>"${LOCK}" &'
assert_contains "and only one of them runs at a time" "${hook}" "flock -n 9"

# The order is the whole point of putting both in one file: at 1970 every
# certificate is not yet valid, so a fetch before the clock is set fails on a
# network that is perfectly fine (DEVIATIONS 302).
clock_at="$(grep -n "set_the_clock$" <<<"${hook}" | tail -1 | cut -d: -f1)"
fetch_at="$(grep -n "fetch_the_weather$" <<<"${hook}" | tail -1 | cut -d: -f1)"
if [ -n "${clock_at}" ] && [ -n "${fetch_at}" ] && [ "${clock_at}" -lt "${fetch_at}" ]; then
	pass "the clock is set before the weather is fetched"
else
	fail "the hook does not set the clock before it fetches (${clock_at:-none}, ${fetch_at:-none})"
fi

assert_contains "busybox is built with ntpd" "$(cat "${REPO}/br2-external/board/kobo/libra2/busybox.fragment")" \
	"CONFIG_NTPD=y"
# A reader is not a time server. The client half only.
assert_not_contains "and not the server half" \
	"$(cat "${REPO}/br2-external/board/kobo/libra2/busybox.fragment")" \
	"CONFIG_FEATURE_NTPD_SERVER=y"

heading "the hook, run for real against a stubbed ntpd and fetcher"

nwork="$(mktemp -d)"
mkdir -p "${nwork}/bin" "${nwork}/run" "${nwork}/log" "${nwork}/weather"
cat >"${nwork}/bin/ntpd" <<'STUBNTP'
#!/bin/sh
printf 'ntpd %s\n' "$*" >>"${NETUP_CALLS}"
exit "${NETUP_TEST_NTP_STATUS:-0}"
STUBNTP
cat >"${nwork}/bin/weather" <<'STUBWX'
#!/bin/sh
printf 'weather %s\n' "$*" >>"${NETUP_CALLS}"
printf '{}' > "$LIBRA2_NETUP_WEATHER_STATE/weather.json"
date +%s > "$LIBRA2_NETUP_WEATHER_STATE/weather.stamp"
exit 0
STUBWX
# Round 28c. The name on the network is the third job in this file and the
# first of the three, because avahi-daemon publishes an ADDRESS and this is
# where the address arrives.
cat >"${nwork}/bin/mdns" <<'STUBMDNS'
#!/bin/sh
printf 'mdns %s\n' "$*" >>"${NETUP_CALLS}"
exit 0
STUBMDNS
cat >"${nwork}/bin/date" <<'STUBDATE'
#!/bin/sh
if [ "$1" = '+%Y' ] && [ -n "${NETUP_TEST_YEAR:-}" ]; then
 printf '%s\n' "$NETUP_TEST_YEAR"
else
 exec /bin/date "$@"
fi
STUBDATE
chmod 0755 "${nwork}/bin/date"
chmod 0755 "${nwork}/bin/ntpd" "${nwork}/bin/weather" "${nwork}/bin/mdns"
export NETUP_CALLS="${nwork}/calls"
: >"${NETUP_CALLS}"

# Every path this script reads is overridable for the same reason the weather
# fetcher's are: it is what lets the whole thing run here, with no radio, no
# lease and no clock to move.
run_hook() {
	PATH="${nwork}/bin:$PATH" \
		LIBRA2_NETUP_NTP_STAMP="${nwork}/ntp.stamp" \
		LIBRA2_NETUP_WEATHER_STATE="${nwork}/weather" \
		LIBRA2_NETUP_LAYOUT="${REPO}/layout.conf" \
		LIBRA2_NETUP_NTPD="${nwork}/bin/ntpd" \
		LIBRA2_NETUP_WEATHER="${nwork}/bin/weather" \
		LIBRA2_NETUP_MDNS="${nwork}/bin/mdns" \
		LIBRA2_NETUP_RUN="${nwork}/run" \
		LIBRA2_NETUP_LOG_DIR="${nwork}/log" \
		interface="${2:-wlan0}" ip=192.168.1.44 \
		busybox sh "${HOOK}" "$1" >/dev/null 2>&1
}

# The hook returns at once and does its work behind itself, so the test waits
# for the work rather than for the script.
wait_for_calls() {
	i=0
	while [ "${i}" -lt 30 ]; do
		[ "$(grep -c . "${NETUP_CALLS}")" -ge "$1" ] && return 0
		sleep 1
		i=$((i + 1))
	done
	return 1
}

run_hook bound
if wait_for_calls 3; then
	pass "a new lease runs all three jobs"
else
	fail "a new lease did not run all three jobs: $(cat "${NETUP_CALLS}")"
fi
calls="$(cat "${NETUP_CALLS}")"
# ROUND 28c. The name is first and it is the only one of the three that is not
# backgrounded: it is a few seconds of bounded waits rather than minutes of
# network time, and it must not overtake the lease it belongs to.
assert_eq "the name on the network first, before anything is backgrounded" \
	"mdns" "$(head -n 1 <<<"${calls}" | cut -d' ' -f1)"
assert_contains "and it is a start, because there is an address now" "${calls}" \
	"mdns start"
assert_eq "ntpd second, the weather third, every time" \
	"ntpd" "$(sed -n 2p <<<"${calls}" | cut -d' ' -f1)"
assert_eq "and the fetcher after it" \
	"weather" "$(sed -n 3p <<<"${calls}" | cut -d' ' -f1)"
assert_contains "ntpd is given the servers from layout.conf" "${calls}" \
	"-p $(printf '%s\n' "${NTP_SERVERS}" | cut -d' ' -f1)"
assert_contains "and it is the one shot form" "${calls}" "ntpd -n -q"
assert_contains "the fetcher is asked to fetch" "${calls}" "weather fetch"
assert_file "and it wrote its own log" "${nwork}/log/${NETWORK_UP_LOG_NAME}"

# A renewal is the same network still there. The clock in this container is
# already set, so there is nothing for it to do and it must not fetch either:
# the half-hourly crontab is the weather's cadence.
: >"${NETUP_CALLS}"
run_hook renew
sleep 1
assert_eq "a renewal with a good clock sets no clock and fetches nothing" "0" \
	"$(grep -c '^ntpd\|^weather' "${NETUP_CALLS}")"
# But the address is still there, so the name still is: a start with the daemon
# already up asks it one question, and a responder that died in the night comes
# back within a lease rather than staying dead until the radio is cycled.
assert_eq "and it still asks for the name" "mdns start" \
	"$(cat "${NETUP_CALLS}")"

# Round 76: reconnects obey independent success timestamps, including bad
# data and clock corrections. Each fixture runs the real background hook.
check_netup_counts() {
	: > "$NETUP_CALLS"
	run_hook bound
	sleep 1
	assert_eq "$1: ntpd calls" "$2" "$(grep -c '^ntpd' "$NETUP_CALLS")"
	assert_eq "$1: weather calls" "$3" "$(grep -c '^weather' "$NETUP_CALLS")"
}
check_netup_counts "fresh reconnect" 0 0
printf '%s\n' "$(( $(date +%s) - 86401 ))" > "$nwork/ntp.stamp"
check_netup_counts "stale time, fresh weather" 1 0
printf '%s\n' "$(( $(date +%s) - 7201 ))" > "$nwork/weather/weather.stamp"
check_netup_counts "fresh time, stale weather" 0 1
printf '%s\n' "$(( $(date +%s) + 600 ))" > "$nwork/ntp.stamp"
printf '%s\n' "$(( $(date +%s) + 600 ))" > "$nwork/weather/weather.stamp"
check_netup_counts "future timestamps" 1 1
printf 'bad\n' > "$nwork/ntp.stamp"
printf '9999999999999999999999999\n' > "$nwork/weather/weather.stamp"
check_netup_counts "malformed timestamps" 1 1
rm "$nwork/weather/weather.json"
check_netup_counts "missing forecast body" 0 1
rm "$nwork/ntp.stamp"
export NETUP_TEST_NTP_STATUS=1
check_netup_counts "failed time sync" 1 0
assert_eq "failed time sync does not create a success stamp" no "$(test -e "$nwork/ntp.stamp" && echo yes || echo no)"
unset NETUP_TEST_NTP_STATUS
check_netup_counts "retry after failed time sync" 1 0
export NETUP_TEST_YEAR=1970
check_netup_counts "unset clock overrides fresh timestamps" 1 1
unset NETUP_TEST_YEAR

# THE OTHER HALF OF ROUND 28c. An address that has gone takes the name with it,
# because a responder publishing an address this device no longer has sends
# whoever asked somewhere nothing is answering.
: >"${NETUP_CALLS}"
run_hook deconfig
sleep 1
assert_eq "a deconfig takes the name down, and does nothing else" "mdns stop" \
	"$(cat "${NETUP_CALLS}")"

# Everything else udhcpc can say is not a network coming up or going down.
for action in leasefail nak; do
	: >"${NETUP_CALLS}"
	run_hook "${action}"
	sleep 1
	assert_eq "${action} does nothing" "0" "$(grep -c . "${NETUP_CALLS}")"
done

# And the name belongs to the radio's lease. The USB gadget link is up whenever
# the cable is plugged in, including to charge, and the responder answers on
# the Wi-Fi interface alone.
: >"${NETUP_CALLS}"
run_hook bound usb0
sleep 1
assert_eq "a lease on another interface does not touch the name" "0" \
	"$(grep -c '^mdns' "${NETUP_CALLS}")"
rm -rf "${nwork}"


finish

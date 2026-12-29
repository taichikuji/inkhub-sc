#!/usr/bin/env bash
#
# One DHCP server on the USB link, however many times the link is brought up.
#
# ROUND 14i-3. Measured on the dev unit after five sleep and resume cycles:
# five udhcpd processes, all serving usb0, one per resume. pm calls
# S30libra2-usbnet start on every deep resume, before it rebinds the gadget,
# and every one of those calls started another server on top of the last.
#
# The guard that was supposed to stop that asked whether the pidfile named a
# live process, and busybox is built without FEATURE_PIDFILE, so udhcpd reads
# the pidfile line in its config, keeps the path and then writes nothing. The
# guard asked about a file that was never going to exist and answered "nothing
# is running" every time.
#
# So this file runs the REAL script, three times over, with a udhcpd of its own
# on PATH that records every start and every signal it is sent, and then counts
# what is left. Three starts, two stops, one server. The two stop records are
# also what proves the stop is a TERM and not a kill: the fake only writes one
# from its own signal handler, and a process killed with -9 cannot write
# anything at all.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

s30="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S30libra2-usbnet"

work=/build/test-usbnet-dhcpd
rm -rf "${work}"
mkdir -p "${work}/bin" "${work}/run" "${work}/leases"

record="${work}/udhcpd.record"
: >"${record}"

# still_running PID - true when PID is a process that has not gone.
#
# The same question the script asks, asked the same way: a signalled process
# that nobody has reaped yet still has a /proc directory and is not running.
still_running() {
	[ -d "/proc/$1" ] || return 1
	local state
	state="$(awk '$1 == "State:" { print $2; exit }' "/proc/$1/status" 2>/dev/null || true)"
	[ "${state}" != "Z" ]
}

started_pids() {
	awk '$1 == "start" { print $2 }' "${record}"
}

count_records() {
	awk -v k="$1" '$1 == k { n++ } END { print n + 0 }' "${record}"
}

running_count() {
	local n=0 p
	for p in $(started_pids); do
		if still_running "${p}"; then
			n=$((n + 1))
		fi
	done
	printf '%s\n' "${n}"
}

cleanup() {
	local p
	for p in $(started_pids); do
		kill -9 "${p}" 2>/dev/null
	done
	rm -rf "${work}"
	return 0
}
trap cleanup EXIT

# --- the fixture ------------------------------------------------------------

# A stand-in for busybox udhcpd. It records that it was started and with what,
# then waits to be signalled and records that too. The sleep is in slices
# because a shell runs a trap handler only when the command in front of it
# returns, and a server that took a second to notice a TERM would make the
# script's wait look like a hang rather than a stop.
cat >"${work}/bin/udhcpd" <<'EOF'
#!/bin/sh
printf 'start %s %s\n' "$$" "$*" >>"${DHCPD_RECORD}"
trap 'printf "stop %s\n" "$$" >>"${DHCPD_RECORD}"; exit 0' TERM INT
while :; do
	sleep 0.2
done
EOF

# The link itself is not what is under test here, and this container has no
# gadget to bring up. ifconfig records what it was asked for and agrees.
cat >"${work}/bin/ifconfig" <<'EOF'
#!/bin/sh
printf 'ifconfig %s\n' "$*" >>"${DHCPD_RECORD}"
exit 0
EOF

cat >"${work}/bin/logger" <<'EOF'
#!/bin/sh
exit 0
EOF

chmod 0755 "${work}/bin/udhcpd" "${work}/bin/ifconfig" "${work}/bin/logger"

conf="${work}/udhcpd.conf"
cp "${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/udhcpd.usb0.conf" "${conf}"

# The real layout, with the three paths this test owns pointed at itself. The
# interface is one this machine really has, because start() reaches the DHCP
# server only when the interface is up, and a container has no usb0.
layout="${work}/layout.conf"
sed -e "s|^USB_NET_IFACE=.*|USB_NET_IFACE=lo|" \
	-e "s|^USB_NET_DHCPD_CONF=.*|USB_NET_DHCPD_CONF=${conf}|" \
	-e "s|^USB_NET_DHCPD_LEASES=.*|USB_NET_DHCPD_LEASES=${work}/leases/udhcpd.usb0.leases|" \
	"${REPO}/layout.conf" >"${layout}"

pidfile="${work}/run/udhcpd.usb0.pid"

export DHCPD_RECORD="${record}"
export PATH="${work}/bin:${PATH}"

# usbnet VERB - the shipped script, run for real.
usbnet() {
	LIBRA2_USBNET_LAYOUT="${layout}" \
		LIBRA2_USBNET_RUN_DIR="${work}/run" \
		sh "${s30}" "$1" >"${work}/out" 2>&1
}

if [ ! -e /sys/class/net/lo ]; then
	skip "this machine has no lo in /sys/class/net, so start() cannot be reached"
	finish
	exit
fi

# ---------------------------------------------------------------------------
heading "the first bring-up has nothing to replace"
# ---------------------------------------------------------------------------

usbnet start
status=$?
assert_eq "start succeeds with no server running" "0" "${status}"
assert_eq "and starts exactly one" "1" "$(count_records start)"
assert_eq "and stops nothing, because there was nothing to stop" \
	"0" "$(count_records stop)"
assert_contains "it is the config layout.conf names" \
	"$(cat "${record}")" "${conf}"
assert_contains "and it runs in the foreground, which is what gives us its pid" \
	"$(cat "${record}")" "-f"
assert_contains "with the log still going to syslog" "$(cat "${record}")" "-S"

first="$(awk '$1 == "start" { print $2; exit }' "${record}")"
assert_file "the script wrote the pidfile udhcpd never writes for itself" "${pidfile}"
assert_eq "and it names the server it started" "${first}" "$(cat "${pidfile}")"
if still_running "${first}"; then
	pass "which is running"
else
	fail "the server the script started is not running"
fi

# ---------------------------------------------------------------------------
heading "and every one after it replaces the server it finds"
# ---------------------------------------------------------------------------

usbnet start
assert_eq "the second bring-up succeeds" "0" "$?"
usbnet start
assert_eq "the third one too" "0" "$?"

assert_eq "three bring-ups started three servers" "3" "$(count_records start)"
assert_eq "and stopped the two they replaced" "2" "$(count_records stop)"
assert_eq "so exactly one is left running" "1" "$(running_count)"

last="$(awk '$1 == "start" { p = $2 } END { print p }' "${record}")"
assert_eq "and it is the one the pidfile names" "${last}" "$(cat "${pidfile}")"
stopped="$(awk '$1 == "stop" { print $2 }' "${record}" | tr '\n' ' ')"
assert_contains "the first server was stopped by its pid" "${stopped}" "${first}"
assert_not_contains "and the one still serving the link was not" "${stopped}" "${last}"

# The leak this round ends: before it, all three were still running.
assert_ne "three servers on one interface is what this test exists to refuse" \
	"$(count_records start)" "$(running_count)"

# ---------------------------------------------------------------------------
heading "a pidfile left behind by a server that has gone is not an error"
# ---------------------------------------------------------------------------

usbnet stop
assert_eq "stop takes the last one down" "0" "$?"
assert_eq "so three were stopped in all" "3" "$(count_records stop)"
assert_eq "and nothing is left running" "0" "$(running_count)"
if [ -f "${pidfile}" ]; then
	fail "the pidfile outlived the server it named"
else
	pass "and the pidfile went with it"
fi

# A pid no process can have. This is the state a reboot leaves behind on a
# rootfs where /run is not a tmpfs, and the state a killed server leaves behind
# anywhere. pid_max is never handed out, so it can never be a live process.
stale="$(cat /proc/sys/kernel/pid_max 2>/dev/null || echo 4194304)"
printf '%s\n' "${stale}" >"${pidfile}"
before="$(count_records stop)"
usbnet start
assert_eq "a bring-up with a stale pidfile still succeeds" "0" "$?"
assert_eq "and stops nothing, because there is nothing there to stop" \
	"${before}" "$(count_records stop)"
assert_eq "and one server is serving the link" "1" "$(running_count)"

# ---------------------------------------------------------------------------
heading "and it never goes looking for a udhcpd by name"
# ---------------------------------------------------------------------------

# A udhcpd serving some other interface is not this script's to stop, and the
# killall that used to be in stop_dhcpd would have taken it with it. It also
# hid the leak: on the way down it looked like it worked.
src="$(cat "${s30}")"
assert_not_contains "no killall of udhcpd is left in the script" "${src}" \
	"killall -q udhcpd"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "the stop is by the pid in the pidfile" "${src}" \
	'kill "${dhcpd_old}"'
assert_contains "and it waits for the server to go before starting another" \
	"${src}" "pid_running \"\${dhcpd_old}\" || break"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "a process that has gone but not been reaped is not running" \
	"${src}" '[ "${pid_state}" != "Z" ]'
assert_contains "and the script says why the pidfile has to be its own" \
	"${src}" "CONFIG_FEATURE_PIDFILE is not set"

finish

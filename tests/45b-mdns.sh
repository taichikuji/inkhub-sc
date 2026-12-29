#!/usr/bin/env bash
#
# Round 28b, names on the local network: the package, the responder's two
# hooks on the Wi-Fi link, the bus shared with BlueZ, the resolver, and the
# ".local" path in front of curl.
#
# THE HELPERS ARE RUN, not read. libra2-mdns is driven against a stub
# avahi-daemon that records its whole argument vector and answers -c out of a
# marker file, so the assertions about WHAT is published and WHEN are made
# from what the daemon was actually asked to do. libra2-resolve is driven
# against a stub that answers, one that refuses and one that never comes back,
# which is the whole of what a lookup can do.
#
# And the ".local" parser is run out of BOTH files that carry it - the weather
# fetcher and the updater - by lifting the function text out of each and
# feeding it the same table of URLs. Two copies of a parser are two things to
# get wrong, and this is where a drift between them shows.
#
# Several assertions match literal script text, so single quotes are the point
# and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

OVERLAY="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay"
MAINLINE="${REPO}/mainline/rootfs"
MDNS="${OVERLAY}/usr/sbin/libra2-mdns"
RESOLVE="${OVERLAY}/usr/sbin/libra2-resolve"
WEATHER="${OVERLAY}/usr/sbin/libra2-weather"
S40="${OVERLAY}/etc/init.d/S40libra2-wifi"
S47="${MAINLINE}/etc/init.d/S47libra2-bluetooth"
SHARE="${MAINLINE}/usr/sbin/libra2-share-wifi"
UPDATE="${MAINLINE}/usr/sbin/libra2-update"
PKG="${REPO}/br2-external/package/avahi_static"
LAYOUT="${REPO}/layout.conf"
NAME_FILE="${OVERLAY}/usr/share/libra2-linux/os-name"

# shellcheck source=/dev/null
. "${LAYOUT}"

work="$(mktemp -d)"
trap 'pkill -f "${work}" >/dev/null 2>&1; rm -rf "${work}"' EXIT
mkdir -p "${work}/bin" "${work}/run" "${work}/log" "${work}/dbus"

TAB="$(printf '\t')"

# ---------------------------------------------------------------------------
heading "the two helpers exist, run and are executable"

for f in "${MDNS}" "${RESOLVE}"; do
	assert_file "$(basename "${f}") exists" "${f}"
	if [ -x "${f}" ]; then
		pass "$(basename "${f}") is executable"
	else
		fail "$(basename "${f}") is not executable (mode $(stat -c%a "${f}" 2>/dev/null))"
	fi
	assert_ok "$(basename "${f}") parses as POSIX sh" sh -n "${f}"
done

# ---------------------------------------------------------------------------
heading "layout.conf carries the round's keys"

for key in MDNS_DAEMON MDNS_RESOLVE_TOOL MDNS_HELPER MDNS_NAME_FILE \
	MDNS_RUN_SUBDIR MDNS_CONF_NAME MDNS_SERVICES_DIR \
	MDNS_SERVICES_STATE_DIR MDNS_START_TRIES \
	MDNS_RESOLVE_TIMEOUT_SECONDS SHARE_WIFI_SERVICE_NAME; do
	if grep -q "^${key}=" "${LAYOUT}"; then
		pass "layout.conf sets ${key}"
	else
		fail "layout.conf has no ${key}"
	fi
done

assert_eq "the resolver is the symlinked spelling, which is what implies -n" \
	"/usr/bin/avahi-resolve-host-name" "${MDNS_RESOLVE_TOOL}"
assert_eq "the helper is where S40 looks for it" \
	"/usr/sbin/libra2-mdns" "${MDNS_HELPER}"
assert_eq "the name comes from the one file the product is named in" \
	"/usr/share/libra2-linux/os-name" "${MDNS_NAME_FILE}"
assert_eq "the services directory is avahi's own compiled-in path" \
	"/etc/avahi/services" "${MDNS_SERVICES_DIR}"
assert_eq "and it is pointed into tmpfs, so nothing published survives a reboot" \
	"/tmp/avahi-services" "${MDNS_SERVICES_STATE_DIR}"
# Three seconds is a bound, not a budget. An answer from the same subnet
# arrives in milliseconds and a reader is waiting behind it.
if [ "${MDNS_RESOLVE_TIMEOUT_SECONDS}" -le 5 ]; then
	pass "a lookup is bounded at ${MDNS_RESOLVE_TIMEOUT_SECONDS}s"
else
	fail "a lookup waits ${MDNS_RESOLVE_TIMEOUT_SECONDS}s, which is a reader watching a blank cell"
fi

# ---------------------------------------------------------------------------
heading "the Buildroot package: the guard dropped, the option set frozen"

assert_file "the package has a Config.in" "${PKG}/Config.in"
assert_file "and a .mk" "${PKG}/avahi_static.mk"
assert_file "and a hash file" "${PKG}/avahi_static.hash"
assert_file "and Buildroot's own CVE-2021-36217 patch" \
	"${PKG}/0001-Fix-NULL-pointer-crashes-from-175.patch"
assert_file "and the one patch this tree adds" \
	"${PKG}/0002-configure-skip-the-shared-pthread-check-on-a-static-build.patch"

ext_config="$(cat "${REPO}/br2-external/Config.in")"
assert_contains "br2-external sources the package" "${ext_config}" \
	"package/avahi_static/Config.in"

pkg_config="$(cat "${PKG}/Config.in")"
# THE WHOLE REASON THE PACKAGE EXISTS. Buildroot's own avahi is invisible to a
# BR2_STATIC_LIBS build, and a copy that kept the guard would be invisible too.
# The directive, not the word: the help text names the guard it dropped.
assert_not_contains "the static guard is gone, which is why this copy exists" \
	"${pkg_config}" "$(printf '\n\tdepends on !BR2_STATIC_LIBS\n')"
for sel in BR2_PACKAGE_LIBDAEMON BR2_PACKAGE_EXPAT BR2_PACKAGE_DBUS; do
	assert_contains "it selects ${sel}" "${pkg_config}" "select ${sel}"
done

pkg_mk="$(cat "${PKG}/avahi_static.mk")"
assert_contains "it is avahi 0.8" "${pkg_mk}" "AVAHI_STATIC_VERSION = 0.8"
# Every one of these is a thing this image must not carry, and the .mk says
# why beside each. Held here so that a later "just turn it on" has to argue.
for off in --disable-autoipd --disable-compat-libdns_sd --disable-compat-howl \
	--disable-python --disable-mono --disable-glib --disable-gtk \
	--disable-libevent --disable-gdbm; do
	assert_contains "the build passes ${off}" "${pkg_mk}" "${off}"
done
assert_contains "the daemon parses its service files with expat" "${pkg_mk}" \
	"--with-xml=expat"
assert_contains "and its bus policy goes where dbus-daemon reads it" "${pkg_mk}" \
	"--with-dbus-sys=/usr/share/dbus-1/system.d"
assert_contains "the dnsconfd is removed: this device's resolver is udhcpc's" \
	"${pkg_mk}" "rm -f \$(TARGET_DIR)/usr/sbin/avahi-dnsconfd"
assert_contains "and so are avahi's own default ssh service files" "${pkg_mk}" \
	"rm -f \$(TARGET_DIR)/etc/avahi/services/ssh.service"
assert_contains "and the init script that would start it at every boot" \
	"${pkg_mk}" "rm -rf \$(TARGET_DIR)/etc/init.d/avahi-*"
assert_contains "the services directory is a symlink into tmpfs" "${pkg_mk}" \
	"ln -sf /tmp/avahi-services"
assert_contains "and a dynamically linked binary fails the build" "${pkg_mk}" \
	"is dynamically linked, and this"

# The hash is Buildroot's own, so the same tarball bytes are demanded here.
pkg_hash="$(cat "${PKG}/avahi_static.hash")"
assert_contains "the tarball is pinned by SHA-256" "${pkg_hash}" \
	"060309d7a333d38d951bc27598c677af1796934dbd98e1024e7ad8de798fedda  avahi-0.8.tar.gz"

defconfig="$(cat "${REPO}/br2-external/configs/kobo_libra2_defconfig")"
assert_contains "the defconfig selects the static package" "${defconfig}" \
	"BR2_PACKAGE_AVAHI_STATIC=y"
assert_not_contains "and not Buildroot's own, which it cannot" "${defconfig}" \
	"BR2_PACKAGE_AVAHI=y"

# ---------------------------------------------------------------------------
heading "the product's name is in one file, and none of these is it"

# tests/36-splash.sh holds this line for the image as a whole. This is the
# round's own share of it: the name reaches the network by being READ at run
# time, so it must not be written into any of the files this round touches.
product="$(tr -d '\r\n' <"${NAME_FILE}")"
for f in "${MDNS}" "${RESOLVE}" "${S40}" "${SHARE}" "${LAYOUT}" \
	"${PKG}/avahi_static.mk" "${PKG}/Config.in"; do
	body="$(sed '/^[[:space:]]*#/d' "${f}")"
	if grep -qF -- "${product}" <<<"${body}"; then
		fail "$(basename "${f}") names the product: a rename would go stale"
	else
		pass "$(basename "${f}") does not name the product"
	fi
done
assert_contains "libra2-mdns reads the name out of the os-name file instead" \
	"$(cat "${MDNS}")" "MDNS_NAME_FILE"

# ---------------------------------------------------------------------------
heading "S40libra2-wifi: up with the address, down before the interface"

s40="$(cat "${S40}")"
assert_contains "S40 knows the helper" "${s40}" \
	'MDNS_HELPER="${LIBRA2_WIFI_MDNS_HELPER:-${MDNS_HELPER}}"'
assert_contains "and runs it through a wrapper that cannot fail the boot" \
	"${s40}" "run_mdns() {"
assert_contains "which always returns 0" "${s40}" \
	"$(printf '\tsay "libra2-mdns ${action}: ${mdns_out}"')"

# ROUND 28c: AND NOTHING IN THIS FILE STARTS IT ANY MORE.
#
# Round 28b started it from log_address_when_up, which is the function that
# WAITS for an address, and on the bench the lease landed after that wait had
# given up: "no address on wlan0 after 25s; udhcpc is still trying", then
# 192.168.4.25, then a session with an address and no name. A wait is a guess
# about how long a DHCP server takes, so the start moved to the lease's own
# event and this script keeps the log line.
# shellcheck disable=SC2001  # a regex sed handles and bash expansion does not
s40_code="$(sed 's/#.*//' <<<"${s40}")"
assert_not_contains "S40 starts no responder, at any point in the file" \
	"${s40_code}" "run_mdns start"
addr_fn="$(awk '/^log_address_when_up\(\) \{/,/^\}/' "${S40}")"
assert_contains "the address still goes to the log" "${addr_fn}" \
	'say "${WIFI_IFACE} is ${ip}"'
assert_contains "and a wait that ran out says the name follows the lease" \
	"${addr_fn}" "the name on the network follows the lease"
assert_contains "the stop is still S40's, because it holds a socket on this interface" \
	"${s40_code}" "run_mdns stop"

# And it goes down FIRST, while the interface it is publishing is still there.
# Counted from inside stop(): start_dhcp opens with a stop_dhcp of its own, so
# the first match in the whole file is the wrong one.
stop_fn_at="$(grep -n '^stop() {$' "${S40}" | head -n 1 | cut -d: -f1)"
stop_line="$(awk -v s="${stop_fn_at}" 'NR > s && /run_mdns stop/ { print NR; exit }' "${S40}")"
dhcp_line="$(awk -v s="${stop_fn_at}" 'NR > s && /^\tstop_dhcp$/ { print NR; exit }' "${S40}")"
down_line="$(awk -v s="${stop_fn_at}" 'NR > s && /ifconfig "\$\{WIFI_IFACE\}" down/ { print NR; exit }' "${S40}")"
if [ -n "${stop_line}" ] && [ -n "${dhcp_line}" ] && [ "${stop_line}" -lt "${dhcp_line}" ]; then
	pass "the responder is stopped before the DHCP client (line ${stop_line} before ${dhcp_line})"
else
	fail "the responder must go first: mdns at '${stop_line}', dhcp at '${dhcp_line}'"
fi
if [ -n "${stop_line}" ] && [ -n "${down_line}" ] && [ "${stop_line}" -lt "${down_line}" ]; then
	pass "and before the interface is taken down (line ${stop_line} before ${down_line})"
else
	fail "the responder must go before the interface: mdns at '${stop_line}', down at '${down_line}'"
fi

# Nothing in /etc/init.d starts the responder on its own: it belongs to the
# link, and a device with the radio off has no name to publish.
# The CODE, with the comments taken off: S47libra2-bluetooth names the helper
# in its header, because the bus rule is a thing two files agree about, and
# naming it there is not running it.
starters=""
for f in "${MAINLINE}"/etc/init.d/S* "${OVERLAY}"/etc/init.d/S*; do
	[ -f "${f}" ] || continue
	code="$(sed 's/#.*//' "${f}")"
	case "${code}" in
	*libra2-mdns*) starters="${starters} $(basename "${f}")" ;;
	esac
done
assert_eq "only the Wi-Fi script runs the helper" " S40libra2-wifi" "${starters}"

# ---------------------------------------------------------------------------
heading "round 28c: the start is the DHCP client's own event"

HOOK="${OVERLAY}/usr/share/udhcpc/default.script.d/50libra2-network-up"
hook_body="$(cat "${HOOK}")"

assert_file "the hook busybox's default.script runs is in the overlay" "${HOOK}"
if [ -x "${HOOK}" ]; then
	pass "and is executable, which is what that script requires of it"
else
	fail "the hook is not executable (mode $(stat -c%a "${HOOK}" 2>/dev/null))"
fi
assert_contains "it knows the helper, from layout.conf" "${hook_body}" \
	'MDNS="${LIBRA2_NETUP_MDNS:-${MDNS_HELPER}}"'
# THE USB CABLE AGAIN. The gadget link is up whenever the device is plugged in
# to charge, and a lease on anything but the radio says nothing about a name
# that is published on the radio alone.
assert_contains "and that the name belongs to the Wi-Fi link" "${hook_body}" \
	'MDNS_IFACE="${LIBRA2_NETUP_MDNS_IFACE:-${WIFI_IFACE}}"'
assert_contains "a lease on another interface is not this name's business" \
	"$(awk '/^run_mdns\(\) \{/,/^\}/' "${HOOK}")" \
	'[ "${interface:-}" != "${MDNS_IFACE}" ]'

# The name work is in the script's own thread, in front of the lock, because a
# start that ran behind a deconfig would leave this device publishing an
# address that has gone.
mdns_at="$(grep -n 'run_mdns start' "${HOOK}" | head -n 1 | cut -d: -f1)"
lock_at="$(grep -n '9>"${LOCK}" &' "${HOOK}" | head -n 1 | cut -d: -f1)"
if [ -n "${mdns_at}" ] && [ -n "${lock_at}" ] && [ "${mdns_at}" -lt "${lock_at}" ]; then
	pass "the name is asked for before the backgrounded work (line ${mdns_at} before ${lock_at})"
else
	fail "the name must come first: mdns at '${mdns_at:-none}', the lock at '${lock_at:-none}'"
fi

# And now the file itself, run, with a helper that records what it was asked.
cat >"${work}/bin/mdns-stub" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$1" >>"${work}/hook.calls"
printf 'bench-product.local\n'
exit 0
STUB
chmod 0755 "${work}/bin/mdns-stub"

# run_hook ACTION [INTERFACE] - the hook, with the clock and the weather taken
# away: neither is this round's and both are proved in tests/45-wifi.sh.
run_hook() {
	: >"${work}/hook.calls"
	env \
		LIBRA2_NETUP_LAYOUT="${LAYOUT}" \
		LIBRA2_NETUP_NTPD="${work}/bin/no-such-ntpd" \
		LIBRA2_NETUP_WEATHER="${work}/bin/no-such-weather" \
		LIBRA2_NETUP_RUN="${work}/run" \
		LIBRA2_NETUP_LOG_DIR="${work}/log" \
		LIBRA2_NETUP_MDNS="${work}/bin/mdns-stub" \
		interface="${2:-${WIFI_IFACE}}" ip=192.168.4.25 \
		sh "${HOOK}" "$1" >/dev/null 2>&1
}

# THE WHOLE ROUND, IN FOUR LINES. The helper is called in the hook's own
# thread, so what it was asked is there the moment the hook returns: a start
# that was backgrounded would read empty here.
run_hook bound
assert_eq "a lease starts the responder, however late it arrives" "start" \
	"$(cat "${work}/hook.calls")"

run_hook renew
assert_eq "a renewal starts one too, so a daemon that died comes back" "start" \
	"$(cat "${work}/hook.calls")"

run_hook deconfig
assert_eq "an address that has gone takes the name with it" "stop" \
	"$(cat "${work}/hook.calls")"

for action in leasefail nak; do
	run_hook "${action}"
	assert_eq "${action} is not a lease, so nothing happens" "" \
		"$(cat "${work}/hook.calls")"
done

run_hook bound usb0
assert_eq "and a lease on the USB link touches nothing" "" \
	"$(cat "${work}/hook.calls")"

: >"${work}/log/${NETWORK_UP_LOG_NAME}"
run_hook bound
assert_contains "the helper's own sentence goes in the network log" \
	"$(cat "${work}/log/${NETWORK_UP_LOG_NAME}")" "libra2-mdns start: bench-product.local"

# ---------------------------------------------------------------------------
heading "the bus: two users, and neither owns it"

s47="$(cat "${S47}")"
assert_contains "S47 knows the responder is there" "${s47}" \
	'MDNS_DAEMON="${LIBRA2_BT_MDNS_DAEMON:-${MDNS_DAEMON}}"'
bt_stop_dbus="$(awk '/^stop_dbus\(\) \{/,/^\}/' "${S47}")"
assert_contains "and asks it before taking the bus away" "${bt_stop_dbus}" \
	'"${MDNS_DAEMON}" -c'
assert_contains "and says so rather than doing it quietly" "${bt_stop_dbus}" \
	"leaving the system bus up"
# The order matters: the question has to come before the kill, not after it.
guard_line="$(grep -n '"${MDNS_DAEMON}" -c' "${S47}" | head -n 1 | cut -d: -f1)"
kill_line="$(grep -n 'killall -q dbus-daemon' "${S47}" | head -n 1 | cut -d: -f1)"
if [ -n "${guard_line}" ] && [ -n "${kill_line}" ] && [ "${guard_line}" -lt "${kill_line}" ]; then
	pass "the question comes before the kill (line ${guard_line} before ${kill_line})"
else
	fail "the guard must precede the kill: guard at '${guard_line}', kill at '${kill_line}'"
fi
s47_code="$(sed 's/#.*//' "${S47}")"
assert_not_contains "S47 never starts or stops the responder itself" \
	"${s47_code}" "libra2-mdns"

mdns_body="$(cat "${MDNS}")"
mdns_stop_dbus="$(awk '/^stop_dbus_if_alone\(\) \{/,/^\}/' "${MDNS}")"
assert_contains "and libra2-mdns asks the same question the other way" \
	"${mdns_stop_dbus}" 'pid_alive "${BLUETOOTHD_PIDFILE}"'
assert_contains "and leaves the bus up when bluetoothd is on it" \
	"${mdns_stop_dbus}" "leaving the system bus up: bluetoothd is still on it"
assert_contains "libra2-mdns never touches the Bluetooth daemon itself" \
	"${mdns_body}" "only ever reads it"

# ROUND 14K: A START COUNTS AS BEING ON THE BUS.
#
# The pidfile above is written at the END of S47's start, and that start binds
# the radio, waits for hci0 and then waits for an address: tens of seconds in
# which "is bluetoothd running" answers no and the honest answer is "not yet".
# A stop in that window used to take the bus away underneath it.
assert_contains "and it asks whether a Bluetooth start is in flight as well" \
	"${mdns_stop_dbus}" 'pid_alive "${BT_STARTING_FILE}"'
assert_contains "and says which of the two held the bus up" \
	"${mdns_stop_dbus}" "a Bluetooth start is still running"
# Before the kill, like the other guard, and before the daemon question too:
# the marker is the wider of the two windows.
starting_at="$(printf '%s\n' "${mdns_stop_dbus}" | grep -n 'BT_STARTING_FILE' | head -n 1 | cut -d: -f1)"
daemon_at="$(printf '%s\n' "${mdns_stop_dbus}" | grep -n 'BLUETOOTHD_PIDFILE' | head -n 1 | cut -d: -f1)"
mdns_kill_at="$(printf '%s\n' "${mdns_stop_dbus}" | grep -n 'killall -q dbus-daemon' | head -n 1 | cut -d: -f1)"
if [ -n "${starting_at}" ] && [ -n "${daemon_at}" ] && [ -n "${mdns_kill_at}" ] &&
	[ "${starting_at}" -lt "${daemon_at}" ] && [ "${daemon_at}" -lt "${mdns_kill_at}" ]; then
	pass "both questions come before the kill (start ${starting_at}, daemon ${daemon_at}, kill ${mdns_kill_at})"
else
	fail "the guards must precede the kill: start '${starting_at}', daemon '${daemon_at}', kill '${mdns_kill_at}'"
fi

# The other side of it, read off S47: the marker is this script's own pid, it
# is written once the switch says on, and it is cleared however the start ends.
assert_contains "S47 names the same file" "${s47}" \
	'BT_STARTING_FILE="${RUN_DIR}/libra2-bt-starting"'
assert_contains "and writes its own pid into it" "${s47}" \
	'printf '"'"'%s\n'"'"' "$$" >"${BT_STARTING_FILE}"'
assert_contains "and clears it on every way out of a start, kills included" \
	"${s47}" "trap 'starting_end' EXIT"
# The pid is the whole reason a leftover marker is safe, so the two files have
# to agree about that: one writes a pid, the other checks the pid is alive.
assert_contains "libra2-mdns holds the bus only while that pid is alive" \
	"${mdns_body}" "so a start that was killed where it"

# ---------------------------------------------------------------------------
heading "the stubs"

# avahi-daemon. It records its whole argument vector, and answers -c out of a
# marker file, which is what makes "is it running" a thing this test controls.
cat >"${work}/bin/avahi-daemon" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$*" >>"${work}/avahi.argv"
case "\$1" in
-c) [ -f "${work}/avahi.up" ] ;;
-k) rm -f "${work}/avahi.up" ;;
-r) printf 'reload\n' >>"${work}/avahi.reload" ;;
-D) : >"${work}/avahi.up" ;;
*) : ;;
esac
STUB
chmod 0755 "${work}/bin/avahi-daemon"

# dbus-daemon. --system leaves the socket the real one leaves, so start_dbus's
# check is asked the same question it asks on the device.
cat >"${work}/bin/dbus-daemon" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$*" >>"${work}/dbus.argv"
if [ "\$1" = "--system" ]; then
	mkdir -p "${work}/dbus"
	python3 -c 'import socket,sys
s = socket.socket(socket.AF_UNIX)
s.bind(sys.argv[1])' "${work}/dbus/system_bus_socket" 2>/dev/null || true
fi
exit 0
STUB
chmod 0755 "${work}/bin/dbus-daemon"

printf 'Bench Product\n' >"${work}/os-name"

mdns() {
	env \
		LIBRA2_MDNS_LAYOUT="${LAYOUT}" \
		LIBRA2_MDNS_DAEMON="${work}/bin/avahi-daemon" \
		LIBRA2_MDNS_NAME_FILE="${STUB_NAME_FILE:-${work}/os-name}" \
		LIBRA2_MDNS_SERVICES_STATE_DIR="${work}/services" \
		LIBRA2_MDNS_RUN_DIR="${work}/run" \
		LIBRA2_MDNS_DBUS_DAEMON="${work}/bin/dbus-daemon" \
		LIBRA2_MDNS_DBUS_UUIDGEN="${work}/bin/no-uuidgen" \
		LIBRA2_MDNS_DBUS_RUN_DIR="${work}/dbus" \
		LIBRA2_MDNS_DBUS_PIDFILE="${work}/run/messagebus.pid" \
		LIBRA2_MDNS_DBUS_STATE_DIR="${work}/dbus-state" \
		LIBRA2_MDNS_BLUETOOTHD_PIDFILE="${work}/run/bluetoothd.pid" \
		LIBRA2_MDNS_BT_STARTING_FILE="${work}/run/libra2-bt-starting" \
		LIBRA2_MDNS_LOG_DIR="${work}/log" \
		sh "${MDNS}" "$@"
}

# ---------------------------------------------------------------------------
heading "libra2-mdns start: the name, the interface and the bus"

: >"${work}/avahi.argv"
rm -f "${work}/avahi.up"
out="$(mdns start 2>"${work}/err")"
if [ -n "${out}" ]; then
	pass "start printed something"
else
	fail "start printed nothing: $(cat "${work}/err")"
fi
assert_eq "and it is the name this device now answers to" \
	"bench-product.local" "${out}"

argv="$(cat "${work}/avahi.argv")"
assert_contains "the daemon was daemonized" "${argv}" "-D"
assert_contains "with its log on syslog rather than a file of its own" "${argv}" "-s"
assert_contains "and given the configuration written for this start" "${argv}" \
	"-f ${work}/run/${MDNS_RUN_SUBDIR}/${MDNS_CONF_NAME}"

conf="$(cat "${work}/run/${MDNS_RUN_SUBDIR}/${MDNS_CONF_NAME}")"
assert_contains "the published name is the os-name file, lower cased" "${conf}" \
	"host-name=bench-product"
assert_contains "the domain is local" "${conf}" "domain-name=local"
assert_contains "IPv4 is on" "${conf}" "use-ipv4=yes"
assert_contains "IPv6 is off: this device has never had one" "${conf}" "use-ipv6=no"
# THE ONE THAT IS ABOUT THE USB CABLE. The gadget link is up whenever the
# device is plugged in to charge, and this must never announce down it.
assert_contains "it answers on the Wi-Fi interface and no other" "${conf}" \
	"allow-interfaces=${WIFI_IFACE}"
assert_contains "unicast DNS-SD is off, so no resolver is read" "${conf}" \
	"enable-wide-area=no"
assert_contains "no workstation record" "${conf}" "publish-workstation=no"
assert_contains "and no HINFO, which is this machine's CPU told to the network" \
	"${conf}" "publish-hinfo=no"

if [ -d "${work}/services" ]; then
	pass "the services directory exists before the daemon does"
else
	fail "the services directory was not created, so avahi could not watch it"
fi

dbus_argv="$(cat "${work}/dbus.argv" 2>/dev/null || true)"
assert_contains "the system bus was started, because nothing else had" \
	"${dbus_argv}" "--system"

out="$(mdns status)"
assert_contains "status says the daemon is running" "${out}" "daemon${TAB}running"
assert_contains "and what it is called" "${out}" "name${TAB}bench-product"
assert_contains "and the whole name a browser would be given" "${out}" \
	"host${TAB}bench-product.local"

# A second start is not a second daemon.
before="$(wc -l <"${work}/avahi.argv")"
out="$(mdns start)"
assert_eq "a second start answers with the same name" "bench-product.local" "${out}"
after="$(wc -l <"${work}/avahi.argv")"
if [ "$((after - before))" -le 1 ]; then
	pass "and asked the daemon nothing but whether it was running"
else
	fail "a second start ran the daemon again ($((after - before)) calls)"
fi

# ---------------------------------------------------------------------------
heading "libra2-mdns stop: the bus goes only when the room is empty"

# Bluetooth is on the bus, so the bus stays.
sleep 60 &
bt_pid=$!
printf '%s\n' "${bt_pid}" >"${work}/run/bluetoothd.pid"
: >"${work}/log/wifi.log"
out="$(mdns stop)"
assert_contains "stop says so" "${out}" "no longer announcing"
if [ -f "${work}/avahi.up" ]; then
	fail "the daemon was not stopped"
else
	pass "the daemon was stopped"
fi
if [ -f "${work}/run/${MDNS_RUN_SUBDIR}/${MDNS_CONF_NAME}" ]; then
	fail "stop left the configuration behind"
else
	pass "and its configuration went with it"
fi
assert_contains "the bus was left up for bluetoothd" "$(cat "${work}/log/wifi.log")" \
	"leaving the system bus up: bluetoothd is still on it"
kill "${bt_pid}" 2>/dev/null || true
wait "${bt_pid}" 2>/dev/null || true

# ROUND 14K: A BLUETOOTH START IN FLIGHT HOLDS THE BUS TOO, and there is no
# bluetoothd yet to answer for it. This is S47 inside its wait for hci0: the
# marker is there, it holds a live pid, and the pidfile does not exist.
rm -f "${work}/run/bluetoothd.pid"
sleep 60 &
starting_pid=$!
printf '%s\n' "${starting_pid}" >"${work}/run/libra2-bt-starting"
: >"${work}/log/wifi.log"
mdns start >/dev/null 2>&1
out="$(mdns stop)"
assert_contains "the bus is left up for a Bluetooth start that has not got there yet" \
	"$(cat "${work}/log/wifi.log")" "a Bluetooth start is still running (pid ${starting_pid})"
assert_not_contains "so it was not stopped" "$(cat "${work}/log/wifi.log")" \
	"stopped the system bus"
kill "${starting_pid}" 2>/dev/null || true
wait "${starting_pid}" 2>/dev/null || true

# And a marker left behind by a start that was killed holds nothing up: the
# file is still there, the process it names is not.
: >"${work}/log/wifi.log"
mdns start >/dev/null 2>&1
out="$(mdns stop)"
assert_contains "a marker naming a process that has gone does not hold the bus" \
	"$(cat "${work}/log/wifi.log")" "stopped the system bus: nothing else was on it"
rm -f "${work}/run/libra2-bt-starting"

# And now nothing else is on it.
rm -f "${work}/run/bluetoothd.pid"
: >"${work}/log/wifi.log"
mdns start >/dev/null 2>&1
out="$(mdns stop)"
assert_contains "with Bluetooth off the bus goes too" \
	"$(cat "${work}/log/wifi.log")" "stopped the system bus: nothing else was on it"

out="$(mdns status)"
assert_contains "and status agrees the daemon is stopped" "${out}" "daemon${TAB}stopped"

# ---------------------------------------------------------------------------
heading "round 28c: the bus directories are 0755, because avahi is not root"

# MEASURED ON THE BENCH, 5 September 2026. With the address present and the
# daemon started by hand, avahi-daemon still died:
#
#     Found user 'avahi' ... dropped root privileges ...
#     dbus_bus_get_private(): Failed to connect to socket
#     /run/dbus/system_bus_socket: Permission denied
#
# mkdir takes its mode from the umask, and the umask these init scripts inherit
# left /run/dbus at 0700. That was invisible for as long as root's bluetoothd
# was the only thing on the bus. avahi finds its own user and drops privileges
# before it connects, so 0700 is a device with Bluetooth and no name on the
# network. "chmod 755 /run/dbus" on the device brought it up at once.
mdns_start_dbus="$(awk '/^start_dbus\(\) \{/,/^\}/' "${MDNS}")"
assert_contains "libra2-mdns sets the mode rather than trusting the umask" \
	"${mdns_start_dbus}" 'chmod 0755 "${DBUS_RUN_DIR}" "${DBUS_STATE_DIR}"'
bt_start_dbus="$(awk '/^start_dbus\(\) \{/,/^\}/' "${S47}")"
assert_contains "and so does S47, which is the other way this bus gets started" \
	"${bt_start_dbus}" 'chmod 0755 "${DBUS_RUN_DIR}" "${DBUS_STATE_DIR}"'

# And it is done, not just written down. Both directories are put back to the
# mode the bench found them in first, so a chmod that never ran would show.
rm -f "${work}/avahi.up"
mkdir -p "${work}/dbus" "${work}/dbus-state"
chmod 0700 "${work}/dbus" "${work}/dbus-state"
mdns start >/dev/null 2>&1
assert_eq "a start leaves the socket directory 0755" "755" \
	"$(stat -c%a "${work}/dbus" 2>/dev/null)"
assert_eq "and the state directory, which is where the machine id is read from" \
	"755" "$(stat -c%a "${work}/dbus-state" 2>/dev/null)"
mdns stop >/dev/null 2>&1

# ---------------------------------------------------------------------------
heading "round 28c: a start that failed says what the daemon said"

# The old sentence ended "the system log says why", and on this device that was
# a signpost to nothing: everything that stops avahi starting happens before it
# has a syslog connection to say it down, and the one line that mattered was on
# stderr and was being thrown away.
cat >"${work}/bin/avahi-daemon" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$*" >>"${work}/avahi.argv"
case "\$1" in
-c) exit 1 ;;
-D)
	echo "Found user 'avahi' (UID 86) and group 'avahi' (GID 86)." >&2
	echo "dbus_bus_get_private(): Failed to connect to socket /run/dbus/system_bus_socket: Permission denied" >&2
	exit 255
	;;
esac
exit 0
STUB
chmod 0755 "${work}/bin/avahi-daemon"

: >"${work}/log/wifi.log"
if mdns start >"${work}/out" 2>"${work}/err"; then
	fail "a start whose daemon died should refuse"
else
	pass "a start whose daemon died refuses"
fi
err="$(cat "${work}/err")"
assert_contains "and the refusal carries the daemon's own last line" "${err}" \
	"Permission denied"
# The LAST line and not the first: avahi's start is a list of things that went
# right followed by the one that did not.
assert_not_contains "not the line above it, which is a daemon getting on with it" \
	"${err}" "UID 86"
assert_not_contains "and not a pointer at a log this device cannot read" \
	"${err}" "the system log says why"
assert_contains "the Wi-Fi log gets the same reason" "$(cat "${work}/log/wifi.log")" \
	"avahi-daemon would not start: dbus_bus_get_private()"

# The stub that answers, put back for everything below.
cat >"${work}/bin/avahi-daemon" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$*" >>"${work}/avahi.argv"
case "\$1" in
-c) [ -f "${work}/avahi.up" ] ;;
-k) rm -f "${work}/avahi.up" ;;
-r) printf 'reload\n' >>"${work}/avahi.reload" ;;
-D) : >"${work}/avahi.up" ;;
*) : ;;
esac
STUB
chmod 0755 "${work}/bin/avahi-daemon"

# ---------------------------------------------------------------------------
heading "libra2-mdns refuses, in a sentence, when it cannot do what it was asked"

STUB_NAME_FILE="${work}/no-such-name-file"
if mdns start >"${work}/out" 2>"${work}/err"; then
	fail "a start with no name file should refuse"
else
	pass "a start with no name file refuses"
fi
assert_contains "and says which file that is" "$(cat "${work}/err")" \
	"the one place the product is named"
STUB_NAME_FILE=""

out="$(env LIBRA2_MDNS_LAYOUT="${LAYOUT}" \
	LIBRA2_MDNS_DAEMON="${work}/no-such-daemon" \
	LIBRA2_MDNS_NAME_FILE="${work}/os-name" \
	LIBRA2_MDNS_RUN_DIR="${work}/run" \
	LIBRA2_MDNS_LOG_DIR="${work}/log" \
	sh "${MDNS}" status)"
assert_contains "an image with no responder says absent, not stopped" "${out}" \
	"daemon${TAB}absent"

# ---------------------------------------------------------------------------
heading "libra2-resolve: one address, or one sentence"

# The on-demand start is bounded by the number the helper's own start keeps, so
# there is one number for that wait rather than two to keep in step.
assert_contains "the resolver's start wait is the helper's own bound" \
	"$(cat "${RESOLVE}")" \
	'START_TRIES="${LIBRA2_RESOLVE_START_TRIES:-${MDNS_START_TRIES}}"'

# The responder, from the resolver's side: a marker file decides whether
# "avahi-daemon -c" says yes, and a helper stub records that it was asked and
# creates the marker when the scenario says the start would have worked.
cat >"${work}/bin/r-daemon" <<STUB
#!/usr/bin/env bash
case "\$1" in
-c) [ -f "${work}/responder.up" ] ;;
*) : ;;
esac
STUB
cat >"${work}/bin/r-helper" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$1" >>"${work}/resolver.helper"
if [ -f "${work}/helper-works" ]; then
	: >"${work}/responder.up"
	exit 0
fi
echo "this device could not announce itself on the network." >&2
exit 1
STUB
# ifconfig, in the shape busybox prints it, because that is what the address is
# read out of. STUB_IFCONFIG_IP is the whole of the radio here.
cat >"${work}/bin/ifconfig" <<'STUB'
#!/usr/bin/env bash
printf '%s     Link encap:Ethernet  HWaddr 00:11:22:33:44:55\n' "$1"
if [ -n "${STUB_IFCONFIG_IP:-}" ]; then
	printf '          inet addr:%s  Bcast:192.168.4.255  Mask:255.255.255.0\n' \
		"${STUB_IFCONFIG_IP}"
fi
exit 0
STUB
chmod 0755 "${work}/bin/r-daemon" "${work}/bin/r-helper" "${work}/bin/ifconfig"
rm -f "${work}/responder.up" "${work}/helper-works" "${work}/resolver.helper"

resolve() {
	env \
		PATH="${work}/bin:${PATH}" \
		LIBRA2_RESOLVE_LAYOUT="${LAYOUT}" \
		LIBRA2_RESOLVE_TOOL="${work}/bin/resolver" \
		LIBRA2_RESOLVE_TIMEOUT="${STUB_RESOLVE_TIMEOUT:-3}" \
		LIBRA2_RESOLVE_DAEMON="${work}/bin/r-daemon" \
		LIBRA2_RESOLVE_HELPER="${work}/bin/r-helper" \
		LIBRA2_RESOLVE_START_TRIES=2 \
		STUB_IFCONFIG_IP="${STUB_IFCONFIG_IP:-}" \
		sh "${RESOLVE}" "$@"
}

cat >"${work}/bin/resolver" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$*" >"${work}/resolver.argv"
printf 'max.local\t192.0.2.7\n'
STUB
chmod 0755 "${work}/bin/resolver"

out="$(resolve max.local 2>"${work}/err")"
assert_eq "a name that answers gives one address and nothing else" \
	"192.0.2.7" "${out}"
argv="$(cat "${work}/resolver.argv")"
assert_contains "the lookup asks for IPv4" "${argv}" "-4"
assert_contains "and for the name it was given" "${argv}" "max.local"

cat >"${work}/bin/resolver" <<'STUB'
#!/usr/bin/env bash
echo "Failed to create client object: Daemon not running" >&2
exit 1
STUB
chmod 0755 "${work}/bin/resolver"
if resolve max.local >"${work}/out" 2>"${work}/err"; then
	fail "a lookup with no responder running should refuse"
else
	pass "a lookup with no responder running refuses"
fi
err="$(cat "${work}/err")"
assert_eq "and it is one line" "1" "$(printf '%s\n' "${err}" | grep -c .)"
assert_contains "which names the name" "${err}" "max.local could not be found"

# ROUND 28c, AND THIS IS THE SENTENCE THE BENCH GOT. "max.local could not be
# found on this network (libra2-resolve: ... Failed to create client object:
# Daemon not running)" was on a reader's screen under a catalogue that would
# not open. "client object" is a libavahi internal and the daemon is this
# device's own business, so the reason names this device's state instead.
assert_contains "with no address, the reason is the interface, not a dbus internal" \
	"${err}" "this device has no address on ${WIFI_IFACE}"
assert_contains "and says what to do about it" "${err}" "Turn Wi-Fi on"
assert_not_contains "the tool's dbus words never reach a reader" "${err}" \
	"client object"
assert_not_contains "nor its name for the daemon" "${err}" "Daemon not running"
assert_eq "and with no address nothing was asked to start" "" \
	"$(cat "${work}/resolver.helper" 2>/dev/null || true)"

# WITH an address and no responder, the helper is asked for one. This is the
# whole of the on-demand start: a lookup is the one moment somebody is waiting
# for the daemon, and starting it costs about a fifth of a second.
STUB_IFCONFIG_IP="192.168.4.25"
: >"${work}/resolver.helper"
if resolve max.local >"${work}/out" 2>"${work}/err"; then
	fail "a lookup whose responder would not start should refuse"
else
	pass "a lookup whose responder would not start refuses"
fi
assert_eq "the helper was asked to start one" "start" \
	"$(cat "${work}/resolver.helper")"
err="$(cat "${work}/err")"
assert_contains "and the reason names the address the link does have" "${err}" \
	"${WIFI_IFACE} is 192.168.4.25"
assert_contains "and that the name service would not start" "${err}" \
	"would not start"

# And when the start works, the lookup goes ahead and answers. Nothing else in
# this file proves the address comes back through a daemon that was not there
# when the question was asked.
cat >"${work}/bin/resolver" <<STUB
#!/usr/bin/env bash
if [ -f "${work}/responder.up" ]; then
	printf 'max.local\t192.0.2.9\n'
	exit 0
fi
echo "Failed to create client object: Daemon not running" >&2
exit 1
STUB
chmod 0755 "${work}/bin/resolver"
: >"${work}/helper-works"
: >"${work}/resolver.helper"
rm -f "${work}/responder.up"
out="$(resolve max.local 2>"${work}/err")"
assert_eq "a responder started on demand answers the question" "192.0.2.9" "${out}"
assert_eq "and it was started once" "start" "$(cat "${work}/resolver.helper")"

# A daemon that is already running is not started again, and its own reasons
# are carried through untouched: "Timeout reached" is a different problem from
# anything above and the reader is owed the difference.
: >"${work}/resolver.helper"
cat >"${work}/bin/resolver" <<'STUB'
#!/usr/bin/env bash
echo "Timeout reached" >&2
exit 1
STUB
chmod 0755 "${work}/bin/resolver"
if resolve max.local >"${work}/out" 2>"${work}/err"; then
	fail "a name nothing answered for should refuse"
else
	pass "a name nothing answered for refuses"
fi
assert_contains "with the tool's own reason, when there is a daemon to give one" \
	"$(cat "${work}/err")" "Timeout reached"
assert_eq "and nothing was started, because something was already running" "" \
	"$(cat "${work}/resolver.helper")"
rm -f "${work}/helper-works" "${work}/responder.up"
STUB_IFCONFIG_IP=""

cat >"${work}/bin/resolver" <<'STUB'
#!/usr/bin/env bash
echo "Failed to create client object: Daemon not running" >&2
exit 1
STUB
chmod 0755 "${work}/bin/resolver"

# THE BOUND, PROVED BY THE CLOCK. A lookup that never comes back must not hold
# a fetch open, and there is no timeout applet in this busybox, so the bound is
# kept by hand and this is what says it works.
cat >"${work}/bin/resolver" <<'STUB'
#!/usr/bin/env bash
exec sleep 60
STUB
chmod 0755 "${work}/bin/resolver"
# With a responder running, so that what is being measured is the lookup's own
# bound and not round 28c's on-demand start in front of it.
: >"${work}/responder.up"
started="$(date +%s)"
STUB_RESOLVE_TIMEOUT=1
if resolve max.local >"${work}/out" 2>"${work}/err"; then
	fail "a lookup that never answers should refuse"
else
	pass "a lookup that never answers refuses"
fi
elapsed=$(($(date +%s) - started))
if [ "${elapsed}" -le 5 ]; then
	pass "and it came back in ${elapsed}s rather than hanging"
else
	fail "the lookup took ${elapsed}s, so the bound is not being kept"
fi
assert_contains "and says nothing answered in time" "$(cat "${work}/err")" \
	"nothing answered within 1s"
STUB_RESOLVE_TIMEOUT=""
rm -f "${work}/responder.up"

# A name that is really a flag would reach avahi-resolve's own option parser.
if resolve -4 >"${work}/out" 2>"${work}/err"; then
	fail "a name starting with a dash should be refused"
else
	pass "a name starting with a dash is refused"
fi
assert_contains "and says why" "$(cat "${work}/err")" "would be read as an option"

if resolve >"${work}/out" 2>"${work}/err"; then
	fail "no name at all should be refused"
else
	pass "no name at all is refused"
fi

# ---------------------------------------------------------------------------
heading "the .local parser, run out of both files that carry it"

cat >"${work}/bin/ok-resolve" <<'STUB'
#!/usr/bin/env bash
printf '192.0.2.7\n'
STUB
cat >"${work}/bin/bad-resolve" <<'STUB'
#!/usr/bin/env bash
echo "max.local could not be found on this network. (Timeout reached)" >&2
exit 1
STUB
chmod 0755 "${work}/bin/ok-resolve" "${work}/bin/bad-resolve"

# The function's own text, lifted out of the file under test and run. Nothing
# is transcribed, so a change to either copy is a change to what is checked.
run_parser() {
	{
		printf 'die() { printf "%%s\\n" "$*" >&2; exit 1; }\n'
		printf 'RESOLVE=%s\n' "'$2'"
		sed -n '/^local_resolve_args() {$/,/^}$/p' "$1"
		printf 'local_resolve_args "$1"\n'
	} >"${work}/parser.sh"
	sh "${work}/parser.sh" "$3"
}

for f in "${WEATHER}" "${UPDATE}"; do
	who="$(basename "${f}")"

	body="$(sed -n '/^local_resolve_args() {$/,/^}$/p' "${f}")"
	if [ -n "${body}" ]; then
		pass "${who} carries local_resolve_args"
	else
		fail "${who} has no local_resolve_args to run"
		continue
	fi

	out="$(run_parser "${f}" "${work}/bin/ok-resolve" \
		"https://api.open-meteo.com/v1/forecast" 2>&1)"
	assert_eq "${who}: an ordinary public name adds nothing at all" "" "${out}"

	out="$(run_parser "${f}" "${work}/bin/ok-resolve" "http://max.local/opds" 2>&1)"
	assert_eq "${who}: a .local host over http is told to curl on port 80" \
		"--resolve
max.local:80:192.0.2.7" "${out}"

	out="$(run_parser "${f}" "${work}/bin/ok-resolve" "https://max.local/opds" 2>&1)"
	assert_contains "${who}: and over https on 443" "${out}" "max.local:443:192.0.2.7"

	out="$(run_parser "${f}" "${work}/bin/ok-resolve" "http://max.local:8080/opds?q=1" 2>&1)"
	assert_contains "${who}: a port in the URL is the port curl is told about" \
		"${out}" "max.local:8080:192.0.2.7"

	out="$(run_parser "${f}" "${work}/bin/ok-resolve" "http://reader:secret@max.local/x" 2>&1)"
	assert_contains "${who}: a user and password are not part of the host" \
		"${out}" "max.local:80:192.0.2.7"

	out="$(run_parser "${f}" "${work}/bin/ok-resolve" "http://[fe80::1]/x" 2>&1)"
	assert_eq "${who}: an address written out is not a name to look up" "" "${out}"

	out="$(run_parser "${f}" "${work}/bin/ok-resolve" "ftp://max.local/x" 2>&1)"
	assert_eq "${who}: and a scheme curl is not being given is left alone" "" "${out}"

	# THE FAILURE THAT MUST NOT BE QUIET. A lookup that did not answer has to
	# stop the fetch, not produce an empty argument list and send curl off to
	# resolve a name it cannot resolve.
	if out="$(run_parser "${f}" "${work}/bin/bad-resolve" "http://max.local/x" 2>&1)"; then
		fail "${who}: a failed lookup produced '${out}' instead of refusing"
	else
		pass "${who}: a failed lookup refuses rather than resolving to nothing"
	fi
done

# And the arguments reach curl on every call the two make.
weather_fetch="$(awk '/^fetch_with_curl\(\) \{/,/^\}/' "${WEATHER}")"
assert_contains "the weather fetch takes the parser's status, not just its words" \
	"${weather_fetch}" 'if ! resolve="$(local_resolve_args "$1")"; then'
assert_contains "and passes what it got to curl" "${weather_fetch}" '${resolve}'
update_fetch="$(awk '/^fetch_manifest_from_network\(\) \{/,/^\}/' "${UPDATE}")"
assert_contains "the updater's check does the same" "${update_fetch}" \
	'resolve="$(local_resolve_args "${url}")" || exit 1'
assert_eq "and puts it on both of its curl calls" "2" \
	"$(printf '%s\n' "${update_fetch}" | grep -c '\${resolve}')"

# ---------------------------------------------------------------------------
heading "the weather fetch, run end to end against a .local forecast service"

mkdir -p "${work}/w/state" "${work}/w/card" "${work}/w/net" "${work}/w/proc/$$"
printf '/usr/bin/libra2-launcher2\0' >"${work}/w/proc/$$/cmdline"
trap 'true' USR1
printf -- '-----BEGIN CERTIFICATE-----\n' >"${work}/w/ca.crt"
cat >"${work}/w/card/home.conf" <<'EOF'
weather-place=Waddesdon
weather-lat=51.8450
weather-lon=-0.9430
EOF
cat >"${work}/w/net/route-up" <<'EOF'
Iface	Destination	Gateway 	Flags	RefCnt	Use	Metric	Mask		MTU	Window	IRTT
wlan0	00000000	0102A8C0	0003	0	0	0	00000000	0	0	0
EOF
cat >"${work}/bin/curl-stub" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$*" >"${work}/w/curl.argv"
prev=""
for a in "\$@"; do
	if [ "\${prev}" = "--output" ]; then printf '{}\n' >"\${a}"; fi
	prev="\${a}"
done
exit 0
STUB
chmod 0755 "${work}/bin/curl-stub"

env \
	LIBRA2_WEATHER_LAYOUT=/nonexistent \
	LIBRA2_WEATHER_HOME="${work}/w/card/home.conf" \
	LIBRA2_WEATHER_STATE="${work}/w/state" \
	LIBRA2_WEATHER_ROUTE="${work}/w/net/route-up" \
	LIBRA2_WEATHER_PROC="${work}/w/proc" \
	LIBRA2_WEATHER_CURL="${work}/bin/curl-stub" \
	LIBRA2_WEATHER_CA_BUNDLE="${work}/w/ca.crt" \
	LIBRA2_WEATHER_RESOLVE="${work}/bin/ok-resolve" \
	LIBRA2_WEATHER_FORECAST_URL="http://max.local/v1/forecast" \
	LIBRA2_WEATHER_NOW=1000000 \
	sh "${WEATHER}" fetch >/dev/null 2>&1 || true
curl_argv="$(cat "${work}/w/curl.argv" 2>/dev/null || true)"
assert_contains "curl was told the address rather than sent to find it" \
	"${curl_argv}" "--resolve max.local:80:192.0.2.7"
assert_contains "and still asked for the forecast" "${curl_argv}" \
	"http://max.local/v1/forecast"

# And the refusal, which is the half that matters: a lookup that failed must
# stop the fetch rather than letting curl try the name itself.
: >"${work}/w/curl.argv"
if env \
	LIBRA2_WEATHER_LAYOUT=/nonexistent \
	LIBRA2_WEATHER_HOME="${work}/w/card/home.conf" \
	LIBRA2_WEATHER_STATE="${work}/w/state" \
	LIBRA2_WEATHER_ROUTE="${work}/w/net/route-up" \
	LIBRA2_WEATHER_PROC="${work}/w/proc" \
	LIBRA2_WEATHER_CURL="${work}/bin/curl-stub" \
	LIBRA2_WEATHER_CA_BUNDLE="${work}/w/ca.crt" \
	LIBRA2_WEATHER_RESOLVE="${work}/bin/bad-resolve" \
	LIBRA2_WEATHER_FORECAST_URL="http://max.local/v1/forecast" \
	LIBRA2_WEATHER_NOW=1000000 \
	sh "${WEATHER}" fetch >"${work}/w/out" 2>"${work}/w/err"; then
	fail "a fetch whose name could not be found should refuse"
else
	pass "a fetch whose name could not be found refuses"
fi
assert_eq "and curl was never run" "" "$(cat "${work}/w/curl.argv")"

# ---------------------------------------------------------------------------
heading "what Buildroot actually produced"

if [ ! -f "${OUT}/rootfs.tar" ]; then
	skip "out/rootfs.tar is missing; run ./build.sh rootfs"
else
	manifest="$(cat "${OUT}/rootfs-manifest.txt" 2>/dev/null ||
		tar --list --verbose --file "${OUT}/rootfs.tar")"

	for p in ./usr/sbin/avahi-daemon ./usr/bin/avahi-resolve \
		./usr/bin/avahi-resolve-host-name ./usr/sbin/libra2-mdns \
		./usr/sbin/libra2-resolve \
		./usr/share/dbus-1/system.d/avahi-dbus.conf; do
		assert_contains "the rootfs carries ${p}" "${manifest}" " ${p}"
	done

	# What must NOT be there, each for the reason the .mk gives.
	for p in ./usr/sbin/avahi-dnsconfd ./usr/sbin/avahi-autoipd \
		./etc/init.d/S50avahi-daemon ./etc/init.d/S05avahi-setup.sh \
		./etc/avahi/services/ssh.service ./usr/bin/avahi-publish \
		./usr/bin/avahi-set-host-name; do
		assert_not_contains "and does not carry ${p}" "${manifest}" " ${p}"
	done

	assert_contains "the services directory is a symlink into tmpfs" \
		"${manifest}" "./etc/avahi/services -> /tmp/avahi-services"

	# The daemon and the resolver have to be able to start on an image with
	# no dynamic loader at all.
	tmp="${work}/tar"
	mkdir -p "${tmp}"
	tar --extract --file "${OUT}/rootfs.tar" --directory "${tmp}" \
		./usr/sbin/avahi-daemon ./usr/bin/avahi-resolve \
		./usr/sbin/libra2-mdns ./usr/sbin/libra2-resolve 2>/dev/null
	for b in usr/sbin/avahi-daemon usr/bin/avahi-resolve; do
		desc="$(file -b "${tmp}/${b}" 2>/dev/null || echo missing)"
		assert_contains "${b} is ARM" "${desc}" "ARM"
		assert_contains "${b} is statically linked" "${desc}" "statically linked"
	done
	if cmp -s "${MDNS}" "${tmp}/usr/sbin/libra2-mdns"; then
		pass "the shipped libra2-mdns matches the repository's"
	else
		fail "the shipped libra2-mdns has drifted from the overlay"
	fi
	if cmp -s "${RESOLVE}" "${tmp}/usr/sbin/libra2-resolve"; then
		pass "the shipped libra2-resolve matches the repository's"
	else
		fail "the shipped libra2-resolve has drifted from the overlay"
	fi

	# And what it cost, printed rather than asserted: the p1 budget is 230
	# MiB and this is a line in it, so the number is worth having in the log
	# whenever somebody asks what the round weighed.
	bytes="$(awk '$NF ~ /avahi/ && $1 ~ /^-/ { n += $3 } END { print n + 0 }' \
		<<<"${manifest}")"
	printf '          avahi files in the rootfs: %s bytes\n' "${bytes}"
	if [ "${bytes}" -gt 0 ] && [ "${bytes}" -lt 4000000 ]; then
		pass "avahi is ${bytes} bytes of the image"
	else
		fail "avahi is ${bytes} bytes, which is not the two megabytes this round costed"
	fi

	# The daemon runs on this rootfs's architecture, asked rather than assumed.
	qemu="$(command -v qemu-arm-static 2>/dev/null || true)"
	if [ -z "${qemu}" ]; then
		skip "no qemu-arm-static here, so the armv7 daemon cannot be run"
	else
		version="$("${qemu}" "${tmp}/usr/sbin/avahi-daemon" -V 2>&1 | head -n 1)"
		assert_contains "avahi-daemon runs and says which version it is" \
			"${version}" "avahi-daemon 0.8"
		# -c is the check libra2-mdns and S47libra2-bluetooth both ask. With
		# nothing running it has to answer no, and it has to answer rather
		# than crashing: a -c that failed to run would leave S47 killing the
		# bus under a live responder.
		if "${qemu}" "${tmp}/usr/sbin/avahi-daemon" -c >/dev/null 2>&1; then
			fail "avahi-daemon -c said yes with no daemon running"
		else
			pass "avahi-daemon -c answers no when nothing is running"
		fi
		help="$("${qemu}" "${tmp}/usr/bin/avahi-resolve" --help 2>&1)"
		assert_contains "avahi-resolve takes the -4 this device passes" \
			"${help}" "-4"

		# AND THE CONFIGURATION THE HELPER WRITES IS ONE THE REAL DAEMON
		# ACCEPTS. Every key in it is asserted above against the text the
		# helper produced, which proves the helper and not avahi; this
		# hands that exact file to avahi 0.8 and reads what it says. The
		# run gets as far as looking for the avahi user, which the build
		# container does not have and the device does, so the daemon is
		# never expected to come up here - what is being read is whether
		# the configuration was refused before that.
		mdns start >/dev/null 2>&1
		written="${work}/run/${MDNS_RUN_SUBDIR}/${MDNS_CONF_NAME}"
		if [ -f "${written}" ]; then
			said="$("${qemu}" "${tmp}/usr/sbin/avahi-daemon" \
				-f "${written}" --no-drop-root 2>&1 | head -n 5)"
			assert_not_contains "avahi 0.8 accepts every key the helper writes" \
				"${said}" "Invalid configuration key"
			assert_not_contains "and every group it puts them in" \
				"${said}" "Invalid configuration"
			# The check only means something if a bad key really is
			# refused, so the refusal is shown as well.
			printf '[server]\nnot-a-key=1\n' >"${work}/bad.conf"
			said="$("${qemu}" "${tmp}/usr/sbin/avahi-daemon" \
				-f "${work}/bad.conf" --no-drop-root 2>&1 | head -n 5)"
			assert_contains "and refuses one that is not a key, so that check counts" \
				"${said}" "Invalid configuration key"
		else
			fail "no configuration was written, so there is nothing to check"
		fi
		mdns stop >/dev/null 2>&1
	fi
fi

finish

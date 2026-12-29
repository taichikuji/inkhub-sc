#!/usr/bin/env bash
#
# Round 28, connect over Wi-Fi: the pin, the wrapper, the bind rule and the
# off-at-sleep rule.
#
# THE WRAPPER IS RUN, not read. It is driven against a stub file server that
# records its whole argument vector and its working directory, a stub ifconfig
# that says what this test wants ${WIFI_IFACE} to be reporting, and a
# /proc/net/tcp this file writes - which is what lets the assertions about
# WHERE the server bound be made from the same table the wrapper reads rather
# than from the arguments it passed.
#
# AND THE REAL BINARY IS RUN TOO, when there is one. The last heading takes
# the pinned armv7 dufs out of the build volume, runs it under qemu-arm-static
# and puts a book in it over HTTP and takes one out over WebDAV. That is the
# check the round's survey rests on, and it is here rather than in a note so
# that it runs again whenever anything moves. With no fetched binary and no
# qemu it skips and says so: a build host from a clean tree has neither.
#
# Several assertions match literal script text, so single quotes are the point
# and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WRAPPER="${REPO}/mainline/rootfs/usr/sbin/libra2-share-wifi"
USB="${REPO}/mainline/rootfs/usr/sbin/libra2-usb"
PM="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/pm"
LOCK="${REPO}/mainline/tools/sources.lock"
FETCH="${REPO}/mainline/tools/fetch.sh"
P1="${REPO}/scripts/in-container/build-p1-image.sh"
LAYOUT="${REPO}/layout.conf"

work="$(mktemp -d)"
trap 'pkill -f "${work}" >/dev/null 2>&1; rm -rf "${work}"' EXIT
mkdir -p "${work}/bin" "${work}/run" "${work}/card/libra2-linux/log" "${work}/card/books"

export LIBRA2_SHARE_NOTES="${work}/card/libra2-linux/notes"

TAB="$(printf '\t')"

# The values under test come from layout.conf itself, so a key that moves moves
# here too rather than being restated in two places that can disagree.
# shellcheck source=/dev/null
. "${LAYOUT}"

# The address this test's stub ifconfig reports for the Wi-Fi interface, and
# the local_address field /proc/net/tcp would carry for it on a little endian
# machine. Written down once so the assertions can be about exactly these
# bytes.
WLAN_IP=192.168.1.34
WLAN_TCP=2201A8C0:0050
ANY_TCP=00000000:0050
USB_TCP=0202A8C0:0050

heading "the files exist, run and are executable"

assert_file "the wrapper exists" "${WRAPPER}"
if [ -x "${WRAPPER}" ]; then
	pass "the wrapper is executable"
else
	fail "the wrapper is not executable (mode $(stat -c%a "${WRAPPER}"))"
fi
assert_ok "the wrapper parses as POSIX sh" sh -n "${WRAPPER}"
assert_file "the tools lock exists" "${LOCK}"
assert_file "the tools fetch exists" "${FETCH}"
if [ -x "${FETCH}" ]; then
	pass "the tools fetch is executable"
else
	fail "the tools fetch is not executable"
fi
assert_ok "the tools fetch parses as bash" bash -n "${FETCH}"

wrapper_body="$(cat "${WRAPPER}")"
assert_contains "the wrapper has a start verb" "${wrapper_body}" "start) cmd_start"
assert_contains "and a stop verb" "${wrapper_body}" "stop) cmd_stop"
assert_contains "and a status verb" "${wrapper_body}" "status) cmd_status"

heading "the pin: one record, one archive, one member"

lock_records="$(grep -vE '^[[:space:]]*(#|$)' "${LOCK}")"
assert_eq "the lock holds exactly one record" "1" "$(printf '%s\n' "${lock_records}" | grep -c .)"
# shellcheck disable=SC2086
set -- ${lock_records}
assert_eq "its kind is tgz" "tgz" "$1"
assert_eq "its name is dufs" "dufs" "$2"
DUFS_VERSION="$3"
assert_eq "the digest is 64 characters" "64" "${#4}"
case "$4" in
*[!0-9a-f]*) fail "the digest is not lower case hex: $4" ;;
*) pass "the digest is lower case hex" ;;
esac
assert_contains "the url is the project's own release asset" "$5" \
	"https://github.com/sigoden/dufs/releases/download/"
assert_contains "and it is the armv7 musl one" "$5" "armv7-unknown-linux-musleabihf"
assert_eq "the member is a plain filename" "dufs" "$6"
# The version in the record and the version in the URL are two statements of
# one fact, and a bump that changed one would be a lie in the other.
assert_contains "the url carries the version the record names" "$5" "v$3/"

lock_body="$(cat "${LOCK}")"
assert_contains "the licence is recorded" "${lock_body}" "MIT OR Apache-2.0"
assert_contains "and so is the binary's own hash, as a fact" "${lock_body}" \
	"555cd4f791c99dc8c40b8a7819ece313dce00591a9b3243f7eb53f6eaab8a0bf"

heading "layout.conf carries the round's keys"

for key in SHARE_WIFI_SERVER SHARE_WIFI_BOOKS_SUBDIR SHARE_WIFI_PORT \
	SHARE_WIFI_PIDFILE_NAME SHARE_WIFI_LOG_NAME SHARE_WIFI_STOP_TRIES \
	SHARE_WIFI_START_TRIES; do
	if grep -q "^${key}=" "${LAYOUT}"; then
		pass "layout.conf sets ${key}"
	else
		fail "layout.conf has no ${key}"
	fi
done
assert_eq "the port is 80, so the address has nothing after it" "80" "${SHARE_WIFI_PORT}"
assert_eq "the server is /usr/bin/dufs" "/usr/bin/dufs" "${SHARE_WIFI_SERVER}"

heading "there is no switch file and nothing starts it at boot"

# The whole of "off by default" is that nothing starts it. Asserted against the
# tree rather than remembered: an init script added later would turn a door
# somebody opened once into a door that opens on every boot.
starters="$(grep -rl 'libra2-share-wifi' \
	"${REPO}/mainline/rootfs/etc/init.d" \
	"${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d" 2>/dev/null || true)"
assert_eq "no init script mentions the wrapper at all" "" "${starters}"
assert_not_contains "and the wrapper writes no switch file" "${wrapper_body}" "SWITCH"

heading "the stubs"

# The file server. It records its arguments and its working directory and then
# waits to be killed, which is what a server does.
cat >"${work}/bin/dufs" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$*" >"${work}/argv"
pwd >"${work}/cwd"
echo "stub server up"
exec sleep 300
STUB
chmod 0755 "${work}/bin/dufs"

# ifconfig. STUB_IFCONFIG_IP is what it reports for the interface it is asked
# about; empty means the interface has no address, which is a radio that is off
# or has not associated.
cat >"${work}/bin/ifconfig" <<'STUB'
#!/usr/bin/env bash
if [ -n "${STUB_IFCONFIG_IP:-}" ]; then
	printf '%s      Link encap:Ethernet\n' "$1"
	printf '          inet addr:%s  Bcast:192.168.1.255  Mask:255.255.255.0\n' "${STUB_IFCONFIG_IP}"
fi
exit 0
STUB
chmod 0755 "${work}/bin/ifconfig"

# Bind mounts are modelled by a marker, so this suite needs no mount rights.
cat >"${work}/bin/mount" <<'STUB'
#!/usr/bin/env bash
point="${@: -1}"
printf '%s\n' "$*" >>"${point%/*}/mount.log"
[ "$1" != "--bind" ] || touch "$point/.mounted"
STUB
cat >"${work}/bin/mountpoint" <<'STUB'
#!/usr/bin/env bash
[ -f "${@: -1}/.mounted" ]
STUB
cat >"${work}/bin/umount" <<'STUB'
#!/usr/bin/env bash
rm -f "$1/.mounted" "${1%/*}/mount.log"
STUB
chmod 0755 "${work}/bin/mount" "${work}/bin/mountpoint" "${work}/bin/umount"

export PATH="${work}/bin:${PATH}"

# /proc/net/tcp, in the kernel's own shape. STUB_TCP names which listening
# sockets exist.
write_tcp() {
	{
		printf '  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n'
		n=0
		for pair in "$@"; do
			printf '%4d: %s 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 0 1 0000000000000000 100 0 0 10 0\n' \
				"${n}" "${pair}"
			n=$((n + 1))
		done
	} >"${work}/tcp"
}
write_tcp

share() {
	env \
		LIBRA2_SHARE_LAYOUT="${LAYOUT}" \
		LIBRA2_SHARE_SERVER="${work}/bin/dufs" \
		LIBRA2_SHARE_BOOKS="${work}/card/books" \
		LIBRA2_SHARE_LOG_DIR="${work}/card/libra2-linux/log" \
		LIBRA2_SHARE_RUN_DIR="${work}/run" \
		LIBRA2_SHARE_PROC_NET_TCP="${work}/tcp" \
		LIBRA2_SHARE_SERVICES_DIR="${work}/services" \
		LIBRA2_SHARE_SERVICES_STATE_DIR="${work}/services" \
		LIBRA2_SHARE_MDNS_DAEMON="${work}/bin/avahi-daemon" \
		LIBRA2_SHARE_MDNS_HELPER="${work}/bin/libra2-mdns" \
		STUB_IFCONFIG_IP="${STUB_IFCONFIG_IP:-}" \
		sh "${WRAPPER}" "$@"
}

# The helper, stubbed. It records that it was asked and brings the responder up
# when the scenario says a start would have worked, which is the marker file
# the daemon stub answers -c out of.
cat >"${work}/bin/libra2-mdns" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$1" >>"${work}/mdns.calls"
if [ -f "${work}/mdns-starts" ]; then
	: >"${work}/avahi.up"
	exit 0
fi
echo "this device could not announce itself on the network." >&2
exit 1
STUB
chmod 0755 "${work}/bin/libra2-mdns"
: >"${work}/mdns.calls"

# The responder, stubbed. -c is what the wrapper asks before it asks for a
# reload, so a marker file is what decides whether there is one to ask.
cat >"${work}/bin/avahi-daemon" <<STUB
#!/usr/bin/env bash
case "\$1" in
-c) [ -f "${work}/avahi.up" ] ;;
-r) printf 'reload\n' >>"${work}/avahi.reload" ;;
*) : ;;
esac
STUB
chmod 0755 "${work}/bin/avahi-daemon"
: >"${work}/avahi.up"
SERVICE_FILE="${work}/services/${SHARE_WIFI_SERVICE_NAME}"

heading "status answers five keys, and says absent rather than stopped"

STUB_IFCONFIG_IP=""
out="$(share status 2>"${work}/err")"
assert_eq "status succeeds with the radio off" "0" "$?"
assert_contains "the server is stopped" "${out}" "server${TAB}stopped"
assert_contains "the radio is down" "${out}" "wifi${TAB}down"
assert_contains "there is no address" "${out}" "ip${TAB}-"
assert_contains "and no url" "${out}" "url${TAB}-"
assert_contains "the directory is the books directory" "${out}" "dir${TAB}${work}/card/books"

out="$(env LIBRA2_SHARE_LAYOUT="${LAYOUT}" \
	LIBRA2_SHARE_SERVER="${work}/no-such-server" \
	LIBRA2_SHARE_BOOKS="${work}/card/books" \
	LIBRA2_SHARE_LOG_DIR="${work}/card/libra2-linux/log" \
	LIBRA2_SHARE_RUN_DIR="${work}/run" \
	LIBRA2_SHARE_PROC_NET_TCP="${work}/tcp" \
	sh "${WRAPPER}" status)"
assert_contains "an image with no server says absent, not stopped" "${out}" "server${TAB}absent"

STUB_IFCONFIG_IP="${WLAN_IP}"
out="$(share status)"
assert_contains "with the radio up the address is reported" "${out}" "ip${TAB}${WLAN_IP}"
assert_contains "and the url is composed by the helper" "${out}" "url${TAB}http://${WLAN_IP}/"
port_out="$(LIBRA2_SHARE_PORT=8080 share status)"
assert_contains "non-default port is included in the address" "${port_out}" "url${TAB}http://${WLAN_IP}:8080/"
assert_contains "the radio is up" "${out}" "wifi${TAB}up"

heading "start refuses, in a sentence, when it cannot do what it was asked"

STUB_IFCONFIG_IP=""
if share start >"${work}/out" 2>"${work}/err"; then
	fail "start with the radio off should refuse"
else
	pass "start with the radio off refuses"
fi
assert_contains "and says why in a sentence a reader can act on" "$(cat "${work}/err")" \
	"Wi-Fi is not connected, so there is no address to serve on"
if [ -f "${work}/run/${SHARE_WIFI_PIDFILE_NAME}" ]; then
	fail "a refused start left a pidfile behind"
else
	pass "a refused start leaves no pidfile"
fi

# THE ONE REFUSAL THAT IS ABOUT THE USB CABLE. If the Wi-Fi interface ever
# answered with the gadget link's own address, serving there would put the
# reader's books on whatever is on the end of the cable.
STUB_IFCONFIG_IP="${USB_NET_ADDR}"
if share start >"${work}/out" 2>"${work}/err"; then
	fail "start should refuse to serve on the USB link's address"
else
	pass "start refuses to serve on the USB link's address"
fi
assert_contains "and names the cable as the reason" "$(cat "${work}/err")" \
	"which is the USB cable's own address"

STUB_IFCONFIG_IP="${WLAN_IP}"
if env LIBRA2_SHARE_LAYOUT="${LAYOUT}" \
	LIBRA2_SHARE_SERVER="${work}/no-such-server" \
	LIBRA2_SHARE_BOOKS="${work}/card/books" \
	LIBRA2_SHARE_LOG_DIR="${work}/card/libra2-linux/log" \
	LIBRA2_SHARE_RUN_DIR="${work}/run" \
	LIBRA2_SHARE_PROC_NET_TCP="${work}/tcp" \
	STUB_IFCONFIG_IP="${WLAN_IP}" \
	sh "${WRAPPER}" start >"${work}/out" 2>"${work}/err"; then
	fail "start on an image with no server should refuse"
else
	pass "start on an image with no server refuses"
fi
assert_contains "and says so plainly" "$(cat "${work}/err")" \
	"this device has no file server on it"

heading "explicit cable sharing cannot select another interface"
for mode in usb unknown; do
    if env LIBRA2_SHARE_LAYOUT="${LAYOUT}" LIBRA2_SHARE_TRANSPORT="$mode" \
        LIBRA2_SHARE_IFACE=wlan0 sh "${WRAPPER}" start >"${work}/out" 2>"${work}/err"; then
        fail "$mode transport must refuse the Wi-Fi interface"
    else
        pass "$mode transport refuses before starting a server"
    fi
done
assert_contains "unknown transport has an explicit error" "$(cat "${work}/err")" \
    "Unknown file sharing connection"

# THE CABLE IS usb1 ON THE reMARKABLE 2, and the literal usb0 refused every
# call there, stop included, which is the call the session makes before
# every sleep, restart and power off (18 September 2026). A USB gadget
# interface by name passes this check on any board; the Wi-Fi one still
# does not, just above.
for iface in usb0 usb1; do
    if share stop >"${work}/out" 2>"${work}/err" &&
        env LIBRA2_SHARE_TRANSPORT=usb LIBRA2_SHARE_IFACE="$iface" \
            LIBRA2_SHARE_LAYOUT="${LAYOUT}" LIBRA2_SHARE_RUN_DIR="${work}/run" \
            sh "${WRAPPER}" stop >"${work}/out" 2>"${work}/err"; then
        pass "a stop over the cable on $iface is answered"
    else
        fail "a stop over the cable on $iface was refused: $(cat "${work}/err")"
    fi
done

heading "the bind rule, proved from the kernel's own table"

# Nothing listening: the server started and did not bind, which is what a taken
# port looks like. The start must not report success, and must not leave a
# process behind either.
write_tcp
if share start >"${work}/out" 2>"${work}/err"; then
	fail "a start whose server never bound should refuse"
else
	pass "a start whose server never bound refuses"
fi
assert_contains "and says where it was meant to be listening" "$(cat "${work}/err")" \
	"never listened on ${WLAN_IP}:${SHARE_WIFI_PORT}"
if [ -f "${work}/run/${SHARE_WIFI_PIDFILE_NAME}" ]; then
	fail "the refused start left a pidfile"
else
	pass "the refused start left no pidfile"
fi

# Listening, but on the USB cable's link instead. That is the same refusal for
# a different reason, and it is the one that matters most: the wanted pair is
# what is looked for, so a listener anywhere else is not a start.
write_tcp "${USB_TCP}"
if share start >"${work}/out" 2>"${work}/err"; then
	fail "a start listening only on the USB link should refuse"
else
	pass "a start listening only on the USB link refuses"
fi
assert_contains "and names the address it was meant to be on" "$(cat "${work}/err")" \
	"never listened on ${WLAN_IP}:${SHARE_WIFI_PORT}"

# Listening on every interface. That is a server on the USB link as well, and
# it is refused even though --bind said otherwise, because the kernel is the
# fact and the argument is only an intention.
write_tcp "${WLAN_TCP}" "${ANY_TCP}"
if share start >"${work}/out" 2>"${work}/err"; then
	fail "a start that bound every interface should refuse"
else
	pass "a start that bound every interface refuses"
fi
assert_contains "and says what that would have cost" "$(cat "${work}/err")" \
	"would have been reachable over the USB cable as well"

# And a table that cannot be read at all is a different refusal, because it is
# a different thing wrong: there is no way to check where the server bound, and
# saying "it never listened" would be a sentence about something else.
if env LIBRA2_SHARE_LAYOUT="${LAYOUT}" \
	LIBRA2_SHARE_SERVER="${work}/bin/dufs" \
	LIBRA2_SHARE_BOOKS="${work}/card/books" \
	LIBRA2_SHARE_LOG_DIR="${work}/card/libra2-linux/log" \
	LIBRA2_SHARE_RUN_DIR="${work}/run" \
	LIBRA2_SHARE_PROC_NET_TCP="${work}/no-such-tcp-table" \
	STUB_IFCONFIG_IP="${WLAN_IP}" \
	sh "${WRAPPER}" start >"${work}/out" 2>"${work}/err"; then
	fail "a start that cannot read the socket table should refuse"
else
	pass "a start that cannot read the socket table refuses"
fi
assert_contains "and says that is what is wrong" "$(cat "${work}/err")" \
	"there is no way to check where the server bound"

heading "a start that worked"

write_tcp "${WLAN_TCP}"
if share start >"${work}/out" 2>"${work}/err"; then
	pass "start succeeds"
else
	fail "start failed: $(cat "${work}/err")"
fi
assert_contains "and prints the address as a sentence" "$(cat "${work}/out")" \
	"Books are being shared at http://${WLAN_IP}/"

argv="$(cat "${work}/argv")"
assert_contains "the server was bound to the Wi-Fi address" "${argv}" "--bind ${WLAN_IP}"
assert_contains "on the port layout.conf names" "${argv}" "--port ${SHARE_WIFI_PORT}"
assert_contains "the server sees only the two isolated folders" "${argv}" "${work}/run/libra2-share-files"
assert_contains "Books is writable and Notes is read only" "${argv}" "--auth @/Books:rw,/Notes"
assert_file "Books was bind mounted" "${work}/run/libra2-share-files/Books/.mounted"
assert_file "Notes was bind mounted" "${work}/run/libra2-share-files/Notes/.mounted"
assert_contains "Notes bind is read only" "$(cat "${work}/run/libra2-share-files/mount.log")" "remount,bind,ro"
assert_contains "uploads are allowed" "${argv}" "--allow-upload"
assert_contains "and deletes, which is rename and remove" "${argv}" "--allow-delete"
# The log is a REDIRECTION and not an argument, so it is asserted from the file
# rather than from the argument vector: dufs writes its request log on stdout,
# and passing --log-file as well would be two descriptors on one file.
assert_not_contains "the log is not passed as an argument" "${argv}" "--log-file"
share_log="${work}/card/libra2-linux/log/${SHARE_WIFI_LOG_NAME}"
assert_file "and the server's own output lands in the card's log directory" "${share_log}"
assert_contains "with what the server printed in it" "$(cat "${share_log}")" "stub server up"
assert_not_contains "it is NOT bound to every interface" "${argv}" "0.0.0.0"
assert_not_contains "and never to the USB link" "${argv}" "${USB_NET_ADDR}"
assert_not_contains "nothing is allowed wholesale" "${argv}" "--allow-all"
assert_not_contains "and links out of the books directory are not followed" "${argv}" "--allow-symlink"
assert_not_contains "and there is no search" "${argv}" "--allow-search"
assert_eq "it serves the books directory and it is standing in it" \
	"${work}/card/books" "$(cat "${work}/cwd")"

out="$(share status)"
assert_contains "status now says running" "${out}" "server${TAB}running"
assert_contains "and carries the address the page draws" "${out}" "url${TAB}http://${WLAN_IP}/"

# ROUND 28b. While the server is running, and only while it is running, the
# device says on the local network that it is here and what it is serving.
assert_file "a service record was published while the server is up" "${SERVICE_FILE}"
service="$(cat "${SERVICE_FILE}" 2>/dev/null || true)"
assert_contains "a browser finds it as an HTTP service" "${service}" "_http._tcp"
assert_contains "and Finder finds the same server as a WebDAV one" "${service}" "_webdav._tcp"
assert_eq "both on the one port this server listens on" "2" \
	"$(printf '%s\n' "${service}" | grep -c "<port>${SHARE_WIFI_PORT}</port>")"
# The name in the record is NOT written by this script: %h is what avahi
# substitutes with the host name it is publishing, and that name is read from
# the os-name file by /usr/sbin/libra2-mdns.
assert_contains "the name is the responder's own host name, not one written here" \
	"${service}" 'replace-wildcards="yes"'
assert_contains "and the wildcard is the whole of it" "${service}" "%h"
product="$(tr -d '\r\n' <"${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name")"
assert_not_contains "so the product is not named in the record" "${service}" "${product}"
if [ -s "${work}/avahi.reload" ]; then
	pass "and the responder was asked to read its services again"
else
	fail "nothing asked the responder to reload, so the record waits on an inotify watch"
fi

pid="$(cat "${work}/run/${SHARE_WIFI_PIDFILE_NAME}")"
if [ -d "/proc/${pid}" ]; then
	pass "the pidfile names a process that is really there"
else
	fail "the pidfile names ${pid}, which is not running"
fi

# A second start is not a second server.
out="$(share start)"
assert_contains "a second start says it is already shared" "${out}" "already being shared"
assert_eq "and did not start another one" "${pid}" "$(cat "${work}/run/${SHARE_WIFI_PIDFILE_NAME}")"

heading "stop"

if share stop >"${work}/out" 2>"${work}/err"; then
	pass "stop succeeds"
else
	fail "stop failed: $(cat "${work}/err")"
fi
assert_contains "and says so" "$(cat "${work}/out")" "no longer being shared"
if [ -d "/proc/${pid}" ]; then
	fail "the server is still running after a stop"
else
	pass "the server is gone"
fi
if [ -f "${work}/run/${SHARE_WIFI_PIDFILE_NAME}" ]; then
	fail "stop left the pidfile behind"
else
	pass "stop took the pidfile with it"
fi

if [ -d "${work}/run/libra2-share-files" ]; then
    fail "stop left shared bind mounts or their directories behind"
else
    pass "stop released both shared folders and removed their temporary root"
fi

# AND THE RECORD GOES WITH IT. A service record left behind by a stop puts
# this device in somebody's Finder sidebar and gives them an error when they
# click it, which is worse than not being there at all.
if [ -f "${SERVICE_FILE}" ]; then
	fail "stop left the service record behind, advertising a door that has shut"
else
	pass "and the network was told the share is gone"
fi

out="$(share stop)"
assert_contains "stopping nothing is not an error" "${out}" "not being shared over Wi-Fi"
out="$(share status)"
assert_contains "and status agrees" "${out}" "server${TAB}stopped"

heading "round 28c: a share nobody could find by name is not a share"

# On the bench the share came up, the page drew an address, and the device was
# in nobody's Finder sidebar: the responder had never started, so the record
# went into a directory nothing was watching and nothing anywhere said so.
# A record is read by a daemon or by nothing at all, so the daemon comes first.

# With the responder down and a helper that can start one, the start asks for
# it and carries on.
rm -f "${work}/avahi.up" "${work}/avahi.reload"
: >"${work}/mdns.calls"
: >"${work}/mdns-starts"
write_tcp "${WLAN_TCP}"
if share start >"${work}/out" 2>"${work}/err"; then
	pass "a start with the responder down starts one and shares the books"
else
	fail "start refused although the responder could be started: $(cat "${work}/err")"
fi
assert_eq "and the helper was asked for it once" "start" "$(cat "${work}/mdns.calls")"
assert_file "the record is there, with a daemon behind it" "${SERVICE_FILE}"
share stop >/dev/null 2>&1

# AND WHEN IT CANNOT HAVE ONE, THE BOOKS ARE STILL SHARED, BY ADDRESS.
#
# Round 28c killed the server it had just started and refused here, and said in
# DEVIATIONS 442 on the day it shipped that this was a real regression: a
# device whose avahi will not start could not share books at all. Round 14k
# puts it back. The name is a convenience on top of an address; the address is
# what the page draws and what has always worked, and taking the feature away
# to protect the convenience costs a reader their books to save them a typed
# name.
rm -f "${work}/avahi.up" "${work}/mdns-starts"
: >"${work}/mdns.calls"
: >"${work}/card/libra2-linux/log/${SHARE_WIFI_LOG_NAME}"
write_tcp "${WLAN_TCP}"
if share start >"${work}/out" 2>"${work}/err"; then
	pass "a start that cannot have a responder still shares the books"
else
	fail "start refused over a name, which is not what a name is worth: $(cat "${work}/err")"
fi
assert_contains "and the one line it prints is still the address" \
	"$(cat "${work}/out")" "Books are being shared at http://${WLAN_IP}/"
assert_eq "it did ask for a responder first" "start" "$(cat "${work}/mdns.calls")"

# The warning is in the share's own log, because nobody is standing in front of
# this when it happens: the reader tapped a switch and got an address.
sharelog="$(cat "${work}/card/libra2-linux/log/${SHARE_WIFI_LOG_NAME}" 2>/dev/null || true)"
assert_contains "the log says the books are being served by address alone" \
	"${sharelog}" "sharing by address alone"
assert_contains "and names the two programs behind that" "${sharelog}" \
	"${work}/bin/libra2-mdns could not start ${work}/bin/avahi-daemon"
assert_contains "and the address, which is the thing that does work" \
	"${sharelog}" "http://${WLAN_IP}/"
assert_contains "and it is dated, like every other log line on this device" \
	"${sharelog}" "$(date '+%Y-%m-%d')"

# NOTHING IS PUBLISHED. A record in a directory nothing is watching is a file,
# not an announcement, and a stop would have nothing to withdraw.
if [ -f "${SERVICE_FILE}" ]; then
	fail "a record was written into a directory nothing is watching"
else
	pass "and no record was written into a directory nothing is watching"
fi

# The server really is up, which is the whole difference from 28c.
if [ -f "${work}/run/${SHARE_WIFI_PIDFILE_NAME}" ]; then
	pass "the server it started is still running"
else
	fail "the server went down with the responder, which is what this round undid"
fi
out="$(share status)"
assert_contains "and status says running" "${out}" "server${TAB}running"
share stop >/dev/null 2>&1

# Put the responder back for everything below.
: >"${work}/avahi.up"

heading "the card goes to a computer: libra2-usb stands the server down"

usb_body="$(cat "${USB}")"
daemons="$(printf '%s\n' "${usb_body}" | sed -n 's/^SYSTEM_DAEMONS="\(.*\)"$/\1/p')"
assert_contains "libra2-usb may pause the file server" "${daemons}" "dufs"
# The PROGRAM's name, because that is what /proc/<pid>/comm says. A list
# carrying the wrapper's name would never match anything the scan finds.
assert_not_contains "and it is named as the program, not as the wrapper" \
	"${daemons}" "libra2-share-wifi"
assert_contains "and knows which script starts and stops it" "${usb_body}" \
	'dufs) printf '"'"'%s'"'"' "${SHARE_WIFI_HELPER}" ;;'
assert_contains "and what to call it in front of a reader" "${usb_body}" \
	"sharing books over Wi-Fi"
assert_contains "the helper path is the wrapper" "${usb_body}" \
	"SHARE_WIFI_HELPER=\"\${LIBRA2_USB_SHARE_WIFI:-/usr/sbin/libra2-share-wifi}\""

# The launcher says the same phrase, which is what the page draws. Held here as
# well as in the crate, because this is the file that would be edited first.
launcher_usb="${REPO}/mainline/src/libra2-launcher2/libra2-launcher/src/usb.rs"
assert_contains "and the launcher has a phrase for it too" "$(cat "${launcher_usb}")" \
	'"dufs" => Some("sharing books over Wi-Fi")'

heading "the device goes to sleep: pm stops it and does not start it again"

pm_body="$(cat "${PM}")"
assert_contains "pm knows the wrapper" "${pm_body}" \
	"SHARE_WIFI_HELPER=/usr/sbin/libra2-share-wifi"
assert_contains "and stops the share" "${pm_body}" \
	'run_quiet "${SHARE_WIFI_HELPER}" stop'

# BEFORE the radio goes down, because the server is bound to the radio's own
# address. Both line numbers come out of the file rather than being asserted
# from memory.
stop_line="$(grep -n 'run_quiet "${SHARE_WIFI_HELPER}" stop' "${PM}" | head -n 1 | cut -d: -f1)"
wifi_line="$(grep -n 'run_quiet "${WIFI_INIT}" stop' "${PM}" | head -n 1 | cut -d: -f1)"
if [ -n "${stop_line}" ] && [ -n "${wifi_line}" ] && [ "${stop_line}" -lt "${wifi_line}" ]; then
	pass "the share is stopped before the radio is taken down (line ${stop_line} before ${wifi_line})"
else
	fail "the share must be stopped before the radio: share at '${stop_line}', radio at '${wifi_line}'"
fi

# AND NOTHING STARTS IT AGAIN. The way up brings the radio and the USB link
# back; the share is deliberately not on that list, and this is the assertion
# that keeps it off. Round 14o split that half of pm in two, so both halves are
# read: restore_panel is the frame and the light, restore_links is the radio,
# the cable and the gadget.
restore="$(awk '/^restore_panel\(\) \{/,/^\}/;/^restore_links\(\) \{/,/^\}/' "${PM}")"
assert_ne "the way up's two halves were found in pm" "" "${restore}"
assert_not_contains "nothing on the way up starts it again" "${restore}" "SHARE_WIFI_HELPER"
assert_contains "and the plan says so out loud" "${pm_body}" \
	"does NOT come back on resume"

heading "the image build installs the server and the wrapper"

p1_body="$(cat "${P1}")"
assert_contains "the p1 build reads the tools lock" "${p1_body}" "mainline/tools/sources.lock"
assert_contains "and takes the binary out of the build volume" "${p1_body}" "/build/tools/bin"
assert_contains "and installs it into /usr/bin" "${p1_body}" \
	'cp -f "${t_from}" "${staging}/usr/bin/${t_member}"'
assert_contains "and refuses an image with no wrapper on it" "${p1_body}" \
	'die "mainline/rootfs is missing usr/sbin/libra2-share-wifi'
assert_contains "and skips rather than failing when there is no binary" "${p1_body}" \
	'say "${t_name} SKIPPED: nothing at ${t_from}."'

heading "the pinned binary itself, under qemu"

qemu="$(command -v qemu-arm-static 2>/dev/null || true)"
real_dufs=/build/tools/bin/dufs
if [ ! -x "${real_dufs}" ]; then
	skip "no ${real_dufs} in the build volume: run ./mainline/tools/fetch.sh (network)"
elif [ -z "${qemu}" ]; then
	skip "no qemu-arm-static here, so the armv7 binary cannot be run"
else
	desc="$(file -b "${real_dufs}")"
	case "${desc}" in
	*"ELF 32-bit"*ARM*"statically linked"*)
		pass "the pinned binary is a statically linked 32 bit ARM executable"
		;;
	*) fail "the pinned binary is ${desc}" ;;
	esac
	have="$(sha256sum "${real_dufs}" | cut -d' ' -f1)"
	assert_eq "and it is the one the lock records" \
		"555cd4f791c99dc8c40b8a7819ece313dce00591a9b3243f7eb53f6eaab8a0bf" "${have}"

	version="$("${qemu}" "${real_dufs}" --version 2>&1 | head -n 1)"
	assert_contains "it runs on this rootfs's architecture" "${version}" "dufs ${DUFS_VERSION}"

	# The six things the page promises, against a real server on a real
	# socket. The port is high and on the loopback, so this is a test of the
	# program and never of the network.
	serve="${work}/serve"
	mkdir -p "${serve}"
	printf 'a book\n' >"${serve}/existing.epub"
	# The wrapper's own argument vector, on the loopback and a high port: no
	# --log-file, output redirected, exactly as /usr/sbin/libra2-share-wifi
	# starts it on the device.
	"${qemu}" "${real_dufs}" --bind 127.0.0.1 --port 18088 \
		--allow-upload --allow-delete "${serve}" \
		>"${work}/dufs.out" 2>&1 &
	dufs_pid=$!
	ready=0
	for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
		sleep 1
		if curl -fsS -o /dev/null "http://127.0.0.1:18088/" 2>/dev/null; then
			ready=1
			break
		fi
	done
	if [ "${ready}" -ne 1 ]; then
		fail "the server never answered: $(head -c 400 "${work}/dufs.out")"
	else
		pass "GET / is a browsable page"

		printf 'dropped\n' >"${work}/drop.epub"
		code="$(curl -sS -o /dev/null -w '%{http_code}' -T "${work}/drop.epub" \
			http://127.0.0.1:18088/dropped.epub)"
		assert_eq "PUT drops a book in" "201" "${code}"
		assert_file "and the book is really there" "${serve}/dropped.epub"

		code="$(curl -sS -o /dev/null -w '%{http_code}' -X MKCOL http://127.0.0.1:18088/Fiction)"
		assert_eq "MKCOL makes a folder" "201" "${code}"

		code="$(curl -sS -o "${work}/propfind.xml" -w '%{http_code}' \
			-X PROPFIND -H 'Depth: 1' http://127.0.0.1:18088/)"
		assert_eq "PROPFIND answers, so this is a WebDAV share" "207" "${code}"
		assert_contains "with a multistatus body" "$(cat "${work}/propfind.xml")" \
			"<D:multistatus"

		code="$(curl -sS -o /dev/null -w '%{http_code}' -X MOVE \
			-H 'Destination: http://127.0.0.1:18088/renamed.epub' \
			http://127.0.0.1:18088/dropped.epub)"
		assert_eq "MOVE renames one" "204" "${code}"

		code="$(curl -sS -o /dev/null -w '%{http_code}' -X DELETE \
			http://127.0.0.1:18088/renamed.epub)"
		assert_eq "DELETE removes one" "204" "${code}"

		# AND THE BIND RULE'S OWN MECHANISM, against a real socket. The
		# wrapper decides a start worked by looking for this exact field in
		# /proc/net/tcp; 127.0.0.1 is 0100007F little endian and 18088 is
		# 0x46A8, and the row is in LISTEN. If a Rust bind to an IPv4
		# address ever stopped appearing here, the wrapper would refuse
		# every start on the device and this is where that shows first.
		if awk '$4 == "0A" && $2 == "0100007F:46A8" { f = 1 }
			END { exit f ? 0 : 1 }' /proc/net/tcp; then
			pass "and the kernel's own table carries the listening socket the wrapper looks for"
		else
			fail "no 0100007F:46A8 in LISTEN in /proc/net/tcp: the wrapper's bind check would refuse a good start"
		fi
		if [ -e "${serve}/renamed.epub" ]; then
			fail "DELETE said 204 and the file is still there"
		else
			pass "and the file is really gone"
		fi
	fi
	kill "${dufs_pid}" 2>/dev/null || true
	wait "${dufs_pid}" 2>/dev/null || true
fi

finish

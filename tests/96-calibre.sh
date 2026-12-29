#!/usr/bin/env bash
#
# Round 30, calibre wireless: the wrapper, the daemon, and the whole protocol
# against a calibre that answers.
#
# BOTH HALVES ARE RUN, not read.
#
#   The WRAPPER is driven against a stub daemon and an ifconfig this file
#   writes, so the assertions about the bind rule, the refusals and the state
#   file are made from its own behaviour.
#
#   The DAEMON is the real armv7 binary out of out/calibre/, run under
#   qemu-arm-static against a few dozen lines of Python speaking calibre's own
#   smart device protocol: the UDP handshake, the initialisation, the book
#   list, a book sent, a book asked for, a book deleted, and the eject. Without
#   the binary or without qemu it skips and says so, which is
#   tests/94-share-wifi.sh's own rule for the same situation.
#
# What it proves, in the order the headings run:
#
#   the wrapper exists, parses and is executable
#   layout.conf carries every value it and the daemon read
#   the launcher runs the wrapper at the path the image installs
#   the p1 build installs both, the daemon present or skipped
#   status answers four keys, and absent is not stopped
#   a start refuses with no radio, and refuses the USB cable's own address
#   a start, the daemon's own sentence, and a stop that takes it away
#   the daemon refuses arguments it cannot use
#   the whole protocol, against a calibre that answers
#   a sleep stops it and does not start it again
#   the card going to a computer stands it down
#   nothing in /etc/init.d starts it
#
# Several assertions match literal script text, so single quotes are the point
# and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

HELPER="${REPO}/mainline/rootfs/usr/sbin/libra2-calibre"
LAYOUT="${REPO}/layout.conf"
P1="${REPO}/scripts/in-container/build-p1-image.sh"
PM="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/pm"
USB="${REPO}/mainline/rootfs/usr/sbin/libra2-usb"
CALIBRE_RS="${REPO}/mainline/src/libra2-launcher2/libra2-launcher/src/calibre.rs"
DAEMON_BIN="${OUT}/calibre/libra2-calibred"

work="$(mktemp -d)"
cleanup() {
	[ -n "${fake_pid:-}" ] && kill "${fake_pid}" 2>/dev/null
	rm -rf "${work}"
}
trap cleanup EXIT
mkdir -p "${work}/bin" "${work}/run" "${work}/onboard/books"

TAB="$(printf '\t')"

# shellcheck source=/dev/null
. "${LAYOUT}"

heading "the wrapper exists, parses and is executable"

assert_file "the wrapper exists" "${HELPER}"
if [ ! -f "${HELPER}" ]; then
	finish
	exit $?
fi
if [ -x "${HELPER}" ]; then
	pass "the wrapper is executable"
else
	fail "the wrapper is not executable (mode $(stat -c%a "${HELPER}"))"
fi
assert_ok "the wrapper parses as POSIX sh" sh -n "${HELPER}"

heading "layout.conf carries every value it reads"

for key in CALIBRE_DAEMON CALIBRE_HELPER CALIBRE_BROADCAST_PORTS \
	CALIBRE_DISCOVERY_SECONDS CALIBRE_RETRY_SECONDS CALIBRE_PACKET_BYTES \
	CALIBRE_PIDFILE_NAME CALIBRE_STATE_NAME CALIBRE_LOG_NAME \
	CALIBRE_START_TRIES CALIBRE_STOP_TRIES CALIBRE_CONF_NAME \
	CALIBRE_DRIVE_NAME CALIBRE_LAUNCHER_SUBDIR CALIBRE_READER_SUBDIR \
	CALIBRE_INDEX_SUBPATH; do
	if grep -q "^${key}=" "${LAYOUT}"; then
		pass "layout.conf sets ${key}"
	else
		fail "layout.conf does not set ${key}, so the wrapper would read an unset variable"
	fi
done

# THE FIVE PORTS ARE CALIBRE'S OWN and not negotiable: calibre's driver.py says
# so in a comment above the same list. Held on both sides.
assert_eq "layout.conf carries calibre's own five broadcast ports" \
	"54982 48123 39001 44044 59678" "${CALIBRE_BROADCAST_PORTS}"
proto_rs="$(cat "${REPO}/mainline/src/libra2-launcher2/libra2-calibred/src/proto.rs" 2>/dev/null || true)"
assert_contains "and so does the daemon's own table" "${proto_rs}" \
	'pub const BROADCAST_PORTS: [u16; 5] = [54982, 48123, 39001, 44044, 59678];'

heading "the launcher and the image agree with it"

calibre_rs="$(cat "${CALIBRE_RS}" 2>/dev/null || true)"
assert_contains "the launcher runs the wrapper at the path the image installs" \
	"${calibre_rs}" 'pub const HELPER: &str = "/usr/sbin/libra2-calibre";'
assert_eq "and layout.conf names the same one" "/usr/sbin/libra2-calibre" \
	"${CALIBRE_HELPER}"

p1="$(cat "${P1}" 2>/dev/null || true)"
assert_contains "the p1 build asserts the wrapper is there" "${p1}" \
	'usr/sbin/libra2-calibre'
assert_contains "and installs the daemon present or skipped" "${p1}" \
	'/out/calibre/libra2-calibred'
assert_contains "saying so when it is not there" "${p1}" \
	'no calibre wireless daemon on this image'

heading "a fixture tree, a stub daemon and a stub ifconfig"

cat >"${work}/bin/ifconfig" <<'EOF'
#!/bin/sh
[ -n "${IFACE_ADDR:-}" ] || exit 1
printf '%s     Link encap:Ethernet\n' "$1"
printf '          inet addr:%s  Bcast:192.168.1.255  Mask:255.255.255.0\n' "${IFACE_ADDR}"
EOF
chmod 0755 "${work}/bin/ifconfig"

# A stub daemon that does what the real one does at the one moment the wrapper
# cares about: it writes its own sentence into the state file and then stays
# up. Everything else about it is the real binary's job, and the last heading
# in this file is where that is checked.
cat >"${work}/bin/libra2-calibred" <<'EOF'
#!/bin/sh
state=""
while [ $# -gt 0 ]; do
	case "$1" in --state)
		shift
		state="$1"
		;;
	esac
	shift
done
printf '%s\n' "${STUB_SAYS:-Looking for calibre on this network.}" >"${state}"
while :; do sleep 1; done
EOF
chmod 0755 "${work}/bin/libra2-calibred"

run_wrapper() {
	env PATH="${work}/bin:${PATH}" \
		LIBRA2_CALIBRE_LAYOUT="${LAYOUT}" \
		LIBRA2_CALIBRE_DAEMON="${work}/bin/libra2-calibred" \
		LIBRA2_CALIBRE_ONBOARD="${work}/onboard" \
		LIBRA2_CALIBRE_RUN_DIR="${work}/run" \
		IFACE_ADDR="${ADDR:-}" \
		sh "${HELPER}" "$@"
}

heading "status answers four keys, and absent is not stopped"

ADDR="" out="$(run_wrapper status)"
assert_eq "with no radio the daemon is stopped" "daemon${TAB}stopped" \
	"$(echo "${out}" | sed -n 1p)"
assert_eq "and the radio is down" "wifi${TAB}down" "$(echo "${out}" | sed -n 2p)"
assert_eq "with nothing to say" "note${TAB}-" "$(echo "${out}" | sed -n 3p)"
assert_eq "and the books directory named" "dir${TAB}${work}/onboard/books" \
	"$(echo "${out}" | sed -n 4p)"

ADDR="192.168.1.34" out="$(run_wrapper status)"
assert_eq "with a radio it is up" "wifi${TAB}up" "$(echo "${out}" | sed -n 2p)"

out="$(env PATH="${work}/bin:${PATH}" LIBRA2_CALIBRE_LAYOUT="${LAYOUT}" \
	LIBRA2_CALIBRE_DAEMON="${work}/bin/nothing-at-all" \
	LIBRA2_CALIBRE_ONBOARD="${work}/onboard" LIBRA2_CALIBRE_RUN_DIR="${work}/run" \
	IFACE_ADDR=192.168.1.34 sh "${HELPER}" status)"
assert_eq "an image with no daemon says absent and not stopped" \
	"daemon${TAB}absent" "$(echo "${out}" | sed -n 1p)"

heading "the bind rule, from the wrapper's own refusals"

ADDR="" run_wrapper start >/dev/null 2>"${work}/err"
assert_contains "a start with no Wi-Fi address refuses in a sentence" \
	"$(cat "${work}/err")" "Turn Wi-Fi on and join a network first"
assert_eq "and nothing was started" "0" \
	"$(find "${work}/run" -name "${CALIBRE_PIDFILE_NAME}" | wc -l | tr -d ' ')"

# THE ONE CHECK THAT IS NOT ABOUT THIS DEVICE WORKING. If the Wi-Fi interface
# ever answered with the USB gadget link's own address, this device would be
# broadcasting down a charging cable.
ADDR="${USB_NET_ADDR}" run_wrapper start >/dev/null 2>"${work}/err"
assert_contains "a start refuses the USB cable's own address" \
	"$(cat "${work}/err")" "which is the USB cable's own address"
assert_eq "and nothing was started then either" "0" \
	"$(find "${work}/run" -name "${CALIBRE_PIDFILE_NAME}" | wc -l | tr -d ' ')"

heading "a start, the daemon's own sentence, and a stop"

ADDR="192.168.1.34" out="$(run_wrapper start 2>"${work}/err")"
assert_eq "a start with a radio says what it is doing" \
	"Looking for calibre on this network" "${out}"
assert_file "and leaves a pidfile" "${work}/run/${CALIBRE_PIDFILE_NAME}"

ADDR="192.168.1.34" out="$(run_wrapper status)"
assert_eq "status now says running" "daemon${TAB}running" "$(echo "${out}" | sed -n 1p)"
assert_eq "and carries the DAEMON's own sentence rather than the wrapper's" \
	"note${TAB}Looking for calibre on this network." "$(echo "${out}" | sed -n 3p)"

# The daemon's situation changes without anybody pressing anything, and the
# page is only ever as fresh as the last poll: this is that path.
printf 'Connected to calibre on max.\n' >"${work}/run/${CALIBRE_STATE_NAME}"
ADDR="192.168.1.34" out="$(run_wrapper status)"
assert_eq "a sentence the daemon rewrote reaches the page" \
	"note${TAB}Connected to calibre on max." "$(echo "${out}" | sed -n 3p)"

ADDR="192.168.1.34" out="$(run_wrapper start)"
assert_contains "a second start says it is already looking" "${out}" "Already looking"

ADDR="192.168.1.34" out="$(run_wrapper stop)"
assert_eq "a stop says so" "No longer connected to calibre" "${out}"
if [ -f "${work}/run/${CALIBRE_STATE_NAME}" ]; then
	fail "the sentence outlived the daemon, so the page would claim a connection"
else
	pass "and the sentence goes with the daemon"
fi
ADDR="192.168.1.34" out="$(run_wrapper status)"
assert_eq "and status says stopped again" "daemon${TAB}stopped" \
	"$(echo "${out}" | sed -n 1p)"
assert_eq "with nothing to say" "note${TAB}-" "$(echo "${out}" | sed -n 3p)"

out="$(run_wrapper stop)"
assert_eq "a stop with nothing running is not an error" \
	"Not connected to calibre" "${out}"

heading "the daemon refuses what it cannot use"

if [ ! -x "${DAEMON_BIN}" ]; then
	skip "no ${DAEMON_BIN}, so the daemon itself cannot be run"
	daemon_ok=0
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	skip "no qemu-arm-static here, so the armv7 daemon cannot be run"
	daemon_ok=0
else
	daemon_ok=1
	qemu="$(command -v qemu-arm-static)"
	run_daemon() { "${qemu}" "${DAEMON_BIN}" "$@"; }

	run_daemon --help >"${work}/out" 2>&1
	assert_contains "the daemon prints its usage" "$(cat "${work}/out")" \
		"usage: libra2-calibred"
	run_daemon >"${work}/out" 2>&1
	assert_contains "and refuses to start with no arguments" "$(cat "${work}/out")" \
		"--books is required"
	run_daemon --books /tmp --index /tmp/i --data /tmp/d --state /tmp/s \
		--drive /tmp/dr --conf /tmp/c --name /tmp/n --bind not.an.address \
		>"${work}/out" 2>&1
	assert_contains "and refuses an address that is not one" "$(cat "${work}/out")" \
		"is not an IPv4 address"
	run_daemon --books /tmp --nonsense >"${work}/out" 2>&1
	assert_contains "and an option it does not take" "$(cat "${work}/out")" \
		"is not an option this daemon takes"
fi

heading "the whole protocol, against a calibre that answers"

if [ "${daemon_ok}" -ne 1 ]; then
	skip "the daemon could not be run, so the protocol cannot be flown"
elif ! command -v python3 >/dev/null 2>&1; then
	skip "no python3 here, so there is no calibre for the daemon to find"
else
	tree="${work}/live"
	mkdir -p "${tree}/books/Fiction" "${tree}/data" "${tree}/launcher"
	printf 'a book that is not really a book' >"${tree}/books/Fiction/Middlemarch.epub"
	printf 'Something\n' >"${tree}/os-name"
	# The launcher's own index, so that a book has a title and an author.
	printf '%s\t32\t1757030400\t-\tEPUB\t-\tMiddlemarch\tGeorge Eliot\t\n' \
		"${tree}/books/Fiction/Middlemarch.epub" >"${tree}/index.tab"

	cat >"${work}/calibre.py" <<'PYEOF'
import json, socket, struct, sys, threading

OPS = {
    "OK": 0, "SET_CALIBRE_DEVICE_INFO": 1, "GET_DEVICE_INFORMATION": 3,
    "TOTAL_SPACE": 4, "FREE_SPACE": 5, "GET_BOOK_COUNT": 6, "SEND_BOOK": 8,
    "GET_INITIALIZATION_INFO": 9, "NOOP": 12, "DELETE_BOOK": 13,
    "GET_BOOK_FILE_SEGMENT": 14, "SET_LIBRARY_INFO": 19,
}

class Wire:
    def __init__(self, sock):
        self.s = sock
        self.buf = b""

    def send(self, name, arg):
        body = json.dumps([OPS[name], arg]).encode()
        self.s.sendall(str(len(body)).encode() + body)

    def recv(self):
        while True:
            i = self.buf.find(b"[")
            if i >= 0:
                n = int(self.buf[:i])
                if len(self.buf) >= i + n:
                    body = self.buf[i:i + n]
                    self.buf = self.buf[i + n:]
                    return json.loads(body)
            more = self.s.recv(65536)
            if not more:
                raise SystemExit("the device closed the connection")
            self.buf += more

    def raw(self, n):
        while len(self.buf) < n:
            more = self.s.recv(65536)
            if not more:
                break
            self.buf += more
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

listen = socket.socket()
listen.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
listen.bind(("0.0.0.0", 0))
listen.listen(1)
port = listen.getsockname()[1]

udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
udp.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
udp.bind(("0.0.0.0", 54982))

print("ready", flush=True)

def answer_broadcasts():
    while True:
        try:
            _, who = udp.recvfrom(100)
        except OSError:
            return
        msg = ("calibre wireless device client (on fake);8080,%d" % port).encode()
        udp.sendto(msg, who)

threading.Thread(target=answer_broadcasts, daemon=True).start()

listen.settimeout(30)
sock, _ = listen.accept()
sock.settimeout(30)
w = Wire(sock)
said = {}

w.send("GET_INITIALIZATION_INFO", {"calibre_version": [7, 0, 0], "passwordChallenge": ""})
said["init"] = w.recv()[1]

w.send("GET_DEVICE_INFORMATION", {})
said["device"] = w.recv()[1]

w.send("SET_CALIBRE_DEVICE_INFO", {"device_store_uuid": "a-library-uuid"})
w.recv()

w.send("FREE_SPACE", {})
said["free"] = w.recv()[1]

w.send("SET_LIBRARY_INFO", {"libraryName": "fake"})
w.recv()

w.send("GET_BOOK_COUNT", {"canStream": True, "canScan": True})
count = w.recv()[1]
said["count"] = count
said["ids"] = [w.recv()[1] for _ in range(count["count"])]

w.send("NOOP", {"count": 1})
w.send("NOOP", {"priKey": 0})
said["metadata"] = w.recv()[1]

book = b"PK\x03\x04this is the book calibre sent"
w.send("SEND_BOOK", {
    "lpath": "Sent/A Book - Somebody.epub",
    "length": len(book),
    "thisBook": 0,
    "totalBooks": 1,
    "metadata": {"title": "A Book"},
})
said["sendbook"] = w.recv()[1]
sock.sendall(book)

w.send("GET_BOOK_COUNT", {"canStream": True, "canScan": True})
said["count2"] = w.recv()[1]
said["ids2"] = [w.recv()[1] for _ in range(said["count2"]["count"])]

w.send("GET_BOOK_FILE_SEGMENT", {"lpath": "Sent/A Book - Somebody.epub"})
head = w.recv()[1]
said["segment"] = head
said["segment_bytes"] = w.raw(head["fileLength"]).decode("latin-1")

# A path that is not a place on this device. The device answers with an ERROR
# and takes no bytes at all.
w.send("SEND_BOOK", {
    "lpath": "../../etc/passwd", "length": 4, "thisBook": 0, "totalBooks": 1,
})
said["escape"] = w.recv()

w.send("DELETE_BOOK", {"lpaths": ["Sent/A Book - Somebody.epub"]})
w.recv()
said["deleted"] = w.recv()[1]

w.send("NOOP", {"ejecting": True})
w.recv()

print(json.dumps(said), flush=True)
PYEOF

	python3 "${work}/calibre.py" >"${work}/calibre.out" 2>"${work}/calibre.err" &
	fake_pid=$!
	ready=""
	for _ in $(seq 1 60); do
		ready="$(head -n 1 "${work}/calibre.out" 2>/dev/null)"
		[ "${ready}" = "ready" ] && break
		sleep 0.1
	done

	# The address the daemon broadcasts FROM, which is this machine's own.
	# Bound explicitly, because on the device it is the Wi-Fi interface's and
	# never the USB cable's.
	me="$(python3 -c '
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
try:
    s.connect(("192.0.2.1", 9))
    print(s.getsockname()[0])
except OSError:
    print("127.0.0.1")
')"

	if [ "${ready}" != "ready" ]; then
		fail "the fake calibre did not start: $(cat "${work}/calibre.err")"
	else
		pass "a fake calibre is listening for a broadcast on port 54982"
		"${qemu}" "${DAEMON_BIN}" \
			--books "${tree}/books" \
			--index "${tree}/index.tab" \
			--data "${tree}/data" \
			--state "${tree}/state" \
			--drive "${tree}/launcher/calibre-drive.json" \
			--conf "${tree}/launcher/calibre.conf" \
			--name "${tree}/os-name" \
			--bind "${me}" \
			--discovery 5 --retry 1 --once \
			>"${work}/daemon.log" 2>&1
		wait "${fake_pid}" 2>/dev/null
		fake_pid=""

		said="$(sed -n 2p "${work}/calibre.out")"
		if [ -z "${said}" ]; then
			fail "the daemon never completed a session: $(tail -5 "${work}/daemon.log"); \
calibre said: $(tail -5 "${work}/calibre.err")"
		else
			pass "the daemon found the fake calibre and answered it to the eject"

			say() { printf '%s' "${said}" | python3 -c "
import json,sys
d = json.load(sys.stdin)
for k in sys.argv[1:]:
    d = d[int(k)] if isinstance(d, list) else d[k]
print(d if not isinstance(d, (dict, list)) else json.dumps(d))
" "$@"; }

			# The initialisation, which is where every capability of
			# this device is declared.
			assert_eq "the device names itself from the os-name file" \
				"Something" "$(say init deviceName)"
			assert_eq "and its kind the same way" "Something" "$(say init deviceKind)"
			assert_eq "it can take a book as binary" "True" \
				"$(say init canReceiveBookBinary)"
			assert_eq "and stream a book list" "True" "$(say init canStreamMetadata)"
			assert_eq "and calibre's cache may key on lpaths" "True" \
				"$(say init cacheUsesLpaths)"
			assert_eq "file names are the ones calibre composed, not uuids" \
				"False" "$(say init useUuidFileNames)"
			assert_eq "no password was asked for, so none is answered" "" \
				"$(say init passwordHash)"
			assert_eq "the packet length is layout.conf's" \
				"${CALIBRE_PACKET_BYTES}" "$(say init maxBookContentPacketLen)"
			# WITH NO calibre.conf THERE IS NO COLUMN NAMED, because a
			# device that guessed would put a message box in front of
			# half its owners.
			if printf '%s' "${said}" | grep -q 'isReadSyncCol'; then
				fail "the daemon named a calibre column nobody told it about"
			else
				pass "and no calibre column is named until somebody names one"
			fi

			# The library, out of the launcher's own index.
			assert_eq "one book is offered" "1" "$(say count count)"
			assert_eq "at the path under the books directory" \
				"Fiction/Middlemarch.epub" "$(say ids 0 lpath)"
			assert_eq "with the title the launcher's index knows" \
				"Middlemarch" "$(say metadata title)"
			assert_eq "and its author" '["George Eliot"]' "$(say metadata authors)"
			assert_eq "nothing has been read, so it is not finished" \
				"False" "$(say metadata _is_read_)"
			assert_eq "and the read state is the kind calibre syncs" \
				"1" "$(say metadata _sync_type_)"

			# A BOOK SENT, AND IT REALLY LANDED - proved from the next
			# book list rather than from the filesystem, because the
			# session goes on to delete it and the last heading here
			# checks that it is gone. Two assertions about one file's
			# existence at two different moments would be a test that
			# could only pass one of them.
			assert_eq "the library grew by the book calibre sent" "2" \
				"$(say count2 count)"
			assert_contains "at the path calibre named it" \
				"$(say ids2)" 'Sent/A Book - Somebody.epub'

			# And the bytes really are the bytes: the same book asked
			# for and handed back, which is the round trip through the
			# card.
			assert_eq "a book asked for comes back whole" \
				"$(printf 'PK\003\004this is the book calibre sent')" \
				"$(say segment_bytes)"
			# The length is declared before the bytes and has to be the
			# number of bytes that follow, or calibre would read into the
			# next message. Held against what actually arrived rather than
			# against a number typed here.
			assert_eq "and its length was declared first, correctly" \
				"$(printf 'PK\003\004this is the book calibre sent' | wc -c | tr -d ' ')" \
				"$(say segment fileLength)"

			# A path that would leave the library is refused with the
			# protocol's own ERROR rather than followed.
			assert_eq "a book offered at a path outside the library is refused" \
				"20" "$(say escape 0)"
			if [ -e "${work}/live/etc/passwd" ] || [ -e "${tree}/etc" ]; then
				fail "a book escaped the books directory"
			else
				pass "and nothing was written outside the books directory"
			fi

			# And a delete really deletes.
			if [ -e "${tree}/books/Sent/A Book - Somebody.epub" ]; then
				fail "calibre deleted a book and it is still there"
			else
				pass "a book calibre deleted is gone from the card"
			fi

			# calibre's own record of which library this is survives the
			# session, because it is a reader's library rather than a
			# cache of ours.
			assert_file "calibre's own drive record is kept on the card" \
				"${tree}/launcher/calibre-drive.json"
			assert_contains "with the library's uuid in it" \
				"$(cat "${tree}/launcher/calibre-drive.json")" "a-library-uuid"

			# The sentence the page draws, all the way through.
			assert_contains "the daemon said it was looking" \
				"$(cat "${work}/daemon.log")" "Looking for calibre on this network."
			assert_contains "and then that it was connected, naming the machine" \
				"$(cat "${work}/daemon.log")" "Connected to calibre on fake."
			if [ -f "${tree}/state" ]; then
				fail "the sentence outlived the daemon"
			else
				pass "and took the sentence away when it stopped"
			fi
		fi
	fi
fi

heading "a sleep stops it, and does not start it again"

pm="$(cat "${PM}" 2>/dev/null || true)"
assert_contains "pm knows the wrapper" "${pm}" 'CALIBRE_HELPER=/usr/sbin/libra2-calibre'
assert_contains "and stops it" "${pm}" '"${CALIBRE_HELPER}" stop'
assert_contains "and says out loud that it does not come back" "${pm}" \
	'the calibre connection does NOT come back on resume'
# BEFORE the radio goes down, which is the share's own rule: it is holding a
# socket on the link this function is about to take away.
before="$(printf '%s' "${pm}" | grep -n 'CALIBRE_HELPER}" stop' | head -n 1 | cut -d: -f1)"
after="$(printf '%s' "${pm}" | grep -n 'run_quiet "${WIFI_INIT}" stop' | head -n 1 | cut -d: -f1)"
if [ -n "${before}" ] && [ -n "${after}" ] && [ "${before}" -lt "${after}" ]; then
	pass "and it goes before the radio does"
else
	fail "the calibre connection is stopped after the radio (${before} vs ${after})"
fi
if printf '%s' "${pm}" | grep -q 'restore_[a-z]*.*CALIBRE'; then
	fail "something starts the calibre connection again on resume"
else
	pass "and nothing starts it again on the way up"
fi

heading "the card going to a computer stands it down"

usb="$(cat "${USB}" 2>/dev/null || true)"
assert_contains "libra2-usb knows the daemon by the name /proc gives it" \
	"${usb}" 'libra2-calibred'
assert_contains "and it is in the list of daemons that hold the card" \
	" $(sed -n 's/^SYSTEM_DAEMONS="\([^"]*\)"$/\1/p' "${USB}") " ' libra2-calibred '
assert_contains "with the wrapper behind it" "${usb}" \
	'libra2-calibred) printf '"'"'%s'"'"' "${CALIBRE_HELPER}" ;;'
assert_contains "and words a reader can read" "${usb}" 'the calibre connection'
# And the launcher has the same words for it, so the page and the helper do not
# read as two programs.
assert_contains "the launcher has the same words" \
	"$(cat "${REPO}/mainline/src/libra2-launcher2/libra2-launcher/src/usb.rs" 2>/dev/null || true)" \
	'"libra2-calibred" => Some("the calibre connection")'

heading "nothing starts it on its own"

found=""
for d in "${REPO}/mainline/rootfs/etc/init.d" \
	"${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d"; do
	[ -d "${d}" ] || continue
	if grep -rl 'libra2-calibre' "${d}" 2>/dev/null | grep -q .; then
		found="${found} ${d}"
	fi
done
if [ -z "${found}" ]; then
	pass "no init script names the wrapper or the daemon"
else
	fail "an init script names it:${found}"
fi

finish

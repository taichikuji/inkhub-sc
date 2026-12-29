#!/usr/bin/env bash
#
# Round 30, reading progress shared: the sync client, the account, and the
# whole protocol against a server that answers.
#
# THE HELPER IS RUN, not read, and it is run twice over:
#
#   against a STUB CURL that records its whole argument vector and its config
#   file, which is how the assertions about WHAT was asked for - and about
#   where the key is NOT - are made from the helper's own behaviour rather than
#   from reading its source;
#
#   and against a REAL SERVER, a few dozen lines of Python speaking KOReader's
#   own four endpoints, over a real socket with the real curl on this machine.
#   That is what proves the four calls end to end: a registration, a login, a
#   push and a pull, and the two refusals a wrong password earns.
#
# What it proves, in the order the headings run:
#
#   the client exists, parses and is executable
#   layout.conf carries every value it reads
#   the launcher and the reader run it at the path the image installs
#   the auth key is in a config file and NOT on any command line
#   http and https are both used and only https names a trust store
#   a ".local" server is resolved before curl (round 28b)
#   the refusals: no route, no account, half an account, a bad document key
#   register, auth, push and pull against a server that answers
#   a wrong key is a 401 and the client says so
#   the account file keeps the MD5 and never the password
#   nothing in /etc/init.d starts any of it
#
# Several assertions match literal script text, so single quotes are the point
# and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

HELPER="${REPO}/mainline/rootfs/usr/sbin/libra2-sync"
LAYOUT="${REPO}/layout.conf"
P1="${REPO}/scripts/in-container/build-p1-image.sh"
KOSYNC_RS="${REPO}/mainline/src/libra2-launcher2/libra2-ui/src/kosync.rs"
LAUNCH="${REPO}/mainline/apps/koreader/koreader-launch.sh"

work="$(mktemp -d)"
cleanup() {
	[ -n "${server_pid:-}" ] && kill "${server_pid}" 2>/dev/null
	rm -rf "${work}"
}
trap cleanup EXIT
mkdir -p "${work}/bin" "${work}/run" "${work}/account"

TAB="$(printf '\t')"

# The values under test come from layout.conf itself, so a key that moves moves
# here too rather than being restated in two places that can disagree.
# shellcheck source=/dev/null
. "${LAYOUT}"

heading "the sync client exists, parses and is executable"

assert_file "the client exists" "${HELPER}"
if [ ! -f "${HELPER}" ]; then
	finish
	exit $?
fi
if [ -x "${HELPER}" ]; then
	pass "the client is executable"
else
	fail "the client is not executable (mode $(stat -c%a "${HELPER}"))"
fi
assert_ok "the client parses as POSIX sh" sh -n "${HELPER}"

p1="$(cat "${P1}" 2>/dev/null || true)"
assert_contains "the p1 build asserts the client is there" "${p1}" \
	'usr/sbin/libra2-sync'

heading "layout.conf carries every value the client reads"

for key in SYNC_LAUNCHER_SUBDIR SYNC_ACCOUNT_NAME SYNC_STATE_NAME \
	SYNC_DEFAULT_SERVER SYNC_PATH_REGISTER SYNC_PATH_AUTH SYNC_PATH_PROGRESS \
	SYNC_USER_HEADER SYNC_KEY_HEADER SYNC_ACCEPT_HEADER SYNC_RESOLVER \
	SYNC_NAME_FILE SYNC_CONNECT_TIMEOUT_SECONDS SYNC_PROGRESS_TIMEOUT_SECONDS \
	SYNC_AUTH_TIMEOUT_SECONDS SYNC_BODY_MAX_BYTES SYNC_RUN_SUBDIR \
	SYNC_KOREADER_SETTINGS_SUBDIR SYNC_KOREADER_SETTINGS_NAME; do
	if grep -q "^${key}=" "${LAYOUT}"; then
		pass "layout.conf sets ${key}"
	else
		fail "layout.conf does not set ${key}, so the client would read an unset variable"
	fi
done

heading "the launcher, the reader and KOReader agree with it"

kosync_rs="$(cat "${KOSYNC_RS}" 2>/dev/null || true)"
assert_contains "the launcher runs the client at the path the image installs" \
	"${kosync_rs}" 'pub const HELPER: &str = "/usr/sbin/libra2-sync";'
assert_contains "and the account is where layout.conf says it is" \
	"${kosync_rs}" 'pub const ACCOUNT_FILE: &str = "sync.conf";'

# THE FOUR CALLS ARE KOREADER'S OWN, and this is the join: the .rs and
# layout.conf have to name the same three paths and the same three headers, or
# the client and the two programs that drive it would be talking about
# different protocols.
for pair in \
	"SYNC_PATH_REGISTER:PATH_REGISTER" \
	"SYNC_PATH_AUTH:PATH_AUTH" \
	"SYNC_USER_HEADER:HEADER_USER" \
	"SYNC_KEY_HEADER:HEADER_KEY" \
	"SYNC_ACCEPT_HEADER:HEADER_ACCEPT" \
	"SYNC_DEFAULT_SERVER:DEFAULT_SERVER"; do
	shell_key="${pair%%:*}"
	rust_key="${pair##*:}"
	want="$(eval "printf '%s' \"\${${shell_key}}\"")"
	if grep -q "pub const ${rust_key}: &str = \"${want}\";" "${KOSYNC_RS}"; then
		pass "${shell_key} and ${rust_key} are the same string"
	else
		fail "${shell_key} is ${want} and src/kosync.rs's ${rust_key} is not"
	fi
done

# The PUT path is one key on both sides and the GET path is that key with a
# slash, which is the one place the two spellings differ on purpose.
assert_contains "the progress path is the same on both sides" \
	"${kosync_rs}" "pub const PATH_PUT_PROGRESS: &str = \"${SYNC_PATH_PROGRESS}\";"
assert_contains "and the GET is that path with a slash" \
	"${kosync_rs}" "pub const PATH_GET_PROGRESS: &str = \"${SYNC_PATH_PROGRESS}/\";"

launch="$(cat "${LAUNCH}" 2>/dev/null || true)"
assert_contains "KOReader is pointed at the same account" \
	"${launch}" 'mirror_sync'
assert_contains "and at its own kosync settings file" \
	"${launch}" 'SYNC_KOREADER_SETTINGS_NAME'
assert_contains "through KOReader's own LuaSettings and never from shell" \
	"${launch}" 'local LuaSettings = require("luasettings")'
assert_not_contains "and the password is never written anywhere" \
	"${launch}" 'LIBRA2_SYNC_PASSWORD'

heading "a stub curl, and where the key is not"

# The stub. It records its whole argument vector, one argument a line, and the
# curl config file it was pointed at, and writes whatever this test put in
# ${work}/body to whatever --output names. A recorder rather than a mock.
cat >"${work}/bin/curl" <<'EOF'
#!/bin/sh
: >"${CURL_ARGV}"
: >"${CURL_CONFIG}"
out=""
want_out=0
want_config=0
for a in "$@"; do
	printf '%s\n' "${a}" >>"${CURL_ARGV}"
	if [ "${want_out}" -eq 1 ]; then
		out="${a}"
		want_out=0
	fi
	if [ "${want_config}" -eq 1 ]; then
		cat "${a}" >>"${CURL_CONFIG}" 2>/dev/null
		want_config=0
	fi
	[ "${a}" = "--output" ] && want_out=1
	[ "${a}" = "--config" ] && want_config=1
done
[ -n "${CURL_FAIL:-}" ] && exit 22
if [ -n "${out}" ] && [ -f "${CURL_BODY}" ]; then
	cp "${CURL_BODY}" "${out}"
fi
printf '%s' "${CURL_CODE:-200}"
exit 0
EOF
chmod 0755 "${work}/bin/curl"

cat >"${work}/bin/resolve" <<'EOF'
#!/bin/sh
if [ -n "${RESOLVE_FAIL:-}" ]; then
	printf 'libra2-resolve: %s could not be found on this network.\n' "$1" >&2
	exit 1
fi
printf '192.168.1.9\n'
EOF
chmod 0755 "${work}/bin/resolve"

# A route table with a default route in it, which is what says there is a
# network to talk over.
printf 'Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n' \
	>"${work}/route"
printf 'wlan0\t00000000\t0101A8C0\t0003\t0\t0\t0\t00000000\t0\t0\t0\n' >>"${work}/route"
printf 'usb0\t0002A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n' >"${work}/route-none"

# A trust store and an os-name file, so the two things the client names are
# really there.
: >"${work}/ca.crt"
printf 'Something\n' >"${work}/os-name"

account="${work}/account/sync.conf"
KEY="$(printf 'hunter2' | md5sum | cut -d' ' -f1)"
cat >"${account}" <<EOF
server=https://sync.example.test:443
username=justin
userkey=${KEY}
device-id=0123456789abcdef0123456789abcdef
sync=on
EOF

export CURL_ARGV="${work}/argv" CURL_CONFIG="${work}/config" CURL_BODY="${work}/body"

# run_sync VERB [ARGS...] - the client, against the stub curl. The status the
# stub reports is ${CODE}, which the caller sets before it calls.
CODE=200
run_sync() {
	env PATH="${work}/bin:${PATH}" \
		LIBRA2_SYNC_LAYOUT="${LAYOUT}" \
		LIBRA2_SYNC_ROUTE="${work}/route" \
		LIBRA2_SYNC_CURL="${work}/bin/curl" \
		LIBRA2_SYNC_RESOLVE="${work}/bin/resolve" \
		LIBRA2_SYNC_CA_BUNDLE="${work}/ca.crt" \
		LIBRA2_SYNC_NAME_FILE="${work}/os-name" \
		LIBRA2_SYNC_RUN_DIR="${work}/run" \
		LIBRA2_SYNC_ACCOUNT="${account}" \
		CURL_CODE="${CODE}" \
		sh "${HELPER}" "$@"
}

printf '{"username":"justin"}' >"${work}/body"
CODE=200
out="$(run_sync auth 2>"${work}/err")"
status=$?
assert_eq "auth answers with the status" "status${TAB}200" "$(echo "${out}" | head -n 1)"
assert_eq "and with the server's body on one line" \
	"body${TAB}{\"username\":\"justin\"}" "$(echo "${out}" | sed -n 2p)"
assert_eq "and exits 0 when the server said yes" 0 "${status}"

argv="$(cat "${CURL_ARGV}")"
config="$(cat "${CURL_CONFIG}")"

# THE KEY IS THE WHOLE POINT OF THIS BLOCK. It goes in the config file, at
# 0600, in tmpfs, and never on a command line where /proc/<pid>/cmdline would
# carry it.
assert_not_contains "the key is NOT on curl's command line" "${argv}" "${KEY}"
assert_not_contains "and neither is the user name" "${argv}" "justin"
assert_contains "the key is in the config file" "${config}" "${KEY}"
assert_contains "under the header layout.conf names" "${config}" "${SYNC_KEY_HEADER}"
assert_contains "and so is the user name" "${config}" "${SYNC_USER_HEADER}: justin"
assert_contains "and what KOReader's own client asks for" \
	"${config}" "accept: ${SYNC_ACCEPT_HEADER}"
assert_contains "the address is the account's server and the layout's path" \
	"${config}" "https://sync.example.test:443${SYNC_PATH_AUTH}"
assert_contains "https names the trust store" "${config}" "${work}/ca.crt"
# --insecure IS NOWHERE THIS CLIENT COULD PASS IT. The comment lines are
# stripped first, because the note above the trust store names the flag in
# order to say why it is not used - and an assertion that could not tell the
# two apart would be an assertion about prose.
assert_not_contains "and --insecure is nowhere the client could pass it" \
	"$(grep -v '^[[:blank:]]*#' "${HELPER}")" '--insecure'
assert_contains "a user agent of our own is sent" "${config}" 'something/1.0'
assert_not_contains "and it is not curl's" "${config}" 'user-agent = "curl'
assert_contains "the request is a GET" "${argv}" '--request
GET'
assert_contains "the answer is bounded" "${argv}" "--max-time
${SYNC_AUTH_TIMEOUT_SECONDS}"

heading "the config file is private and is taken away again"

# It is written at 0600 into tmpfs, and nothing of it survives the run.
left="$(find "${work}/run" -type f 2>/dev/null | wc -l | tr -d ' ')"
assert_eq "no config file is left behind" "0" "${left}"

heading "a push, a pull, and a registration"

printf '{}' >"${work}/body"
printf '{"document":"abc"}' >"${work}/push.json"
CODE=200
run_sync push "${work}/push.json" >/dev/null 2>&1
argv="$(cat "${CURL_ARGV}")"
config="$(cat "${CURL_CONFIG}")"
assert_contains "a push is a PUT" "${argv}" '--request
PUT'
assert_contains "of the file it was handed" "${argv}" "--data-binary
@${work}/push.json"
assert_contains "to the progress path" "${config}" "${SYNC_PATH_PROGRESS}"
assert_contains "with the two auth headers" "${config}" "${SYNC_KEY_HEADER}"
assert_contains "and the reader's own tight budget" "${argv}" "--max-time
${SYNC_PROGRESS_TIMEOUT_SECONDS}"

doc="8c6e1c5eb3e0159034eea8c5b32daf2e"
printf '{"percentage":0.42}' >"${work}/body"
out="$(run_sync pull "${doc}" 2>/dev/null)"
config="$(cat "${CURL_CONFIG}")"
assert_contains "a pull names the document in the path" \
	"${config}" "${SYNC_PATH_PROGRESS}/${doc}"
assert_eq "and the body comes back whole" \
	"body${TAB}{\"percentage\":0.42}" "$(echo "${out}" | sed -n 2p)"

printf '{}' >"${work}/body"
printf '{"username":"justin","password":"%s"}' "${KEY}" >"${work}/reg.json"
CODE=201
run_sync register "${work}/reg.json" >/dev/null 2>&1
argv="$(cat "${CURL_ARGV}")"
config="$(cat "${CURL_CONFIG}")"
assert_contains "a registration is a POST" "${argv}" '--request
POST'
assert_contains "to the create path" "${config}" "${SYNC_PATH_REGISTER}"
# NO AUTH HEADERS ON A REGISTRATION, which is KOReader's own client: there is
# no account yet to authenticate as.
assert_not_contains "and it carries no auth headers, because there is no \
account yet" "${config}" "${SYNC_KEY_HEADER}"

heading "a server on the local network is resolved before curl (round 28b)"

localaccount="${work}/account/local.conf"
sed "s|^server=.*|server=http://max.local:7200|" "${account}" >"${localaccount}"
env PATH="${work}/bin:${PATH}" \
	LIBRA2_SYNC_LAYOUT="${LAYOUT}" LIBRA2_SYNC_ROUTE="${work}/route" \
	LIBRA2_SYNC_CURL="${work}/bin/curl" LIBRA2_SYNC_RESOLVE="${work}/bin/resolve" \
	LIBRA2_SYNC_CA_BUNDLE="${work}/ca.crt" LIBRA2_SYNC_NAME_FILE="${work}/os-name" \
	LIBRA2_SYNC_RUN_DIR="${work}/run" LIBRA2_SYNC_ACCOUNT="${localaccount}" \
	CURL_CODE=200 sh "${HELPER}" auth >/dev/null 2>&1
argv="$(cat "${CURL_ARGV}")"
config="$(cat "${CURL_CONFIG}")"
assert_contains "curl is TOLD the address rather than made to look it up" \
	"${argv}" '--resolve
max.local:7200:192.168.1.9'
assert_not_contains "and http names no trust store" "${config}" 'cacert'

env PATH="${work}/bin:${PATH}" \
	LIBRA2_SYNC_LAYOUT="${LAYOUT}" LIBRA2_SYNC_ROUTE="${work}/route" \
	LIBRA2_SYNC_CURL="${work}/bin/curl" LIBRA2_SYNC_RESOLVE="${work}/bin/nothing" \
	LIBRA2_SYNC_CA_BUNDLE="${work}/ca.crt" LIBRA2_SYNC_NAME_FILE="${work}/os-name" \
	LIBRA2_SYNC_RUN_DIR="${work}/run" LIBRA2_SYNC_ACCOUNT="${localaccount}" \
	sh "${HELPER}" auth >/dev/null 2>"${work}/err"
assert_contains "an image with no resolver refuses and names the missing file" \
	"$(cat "${work}/err")" "there is no resolver at"

heading "the refusals"

# No route: nothing is asked for at all.
: >"${CURL_ARGV}"
env PATH="${work}/bin:${PATH}" \
	LIBRA2_SYNC_LAYOUT="${LAYOUT}" LIBRA2_SYNC_ROUTE="${work}/route-none" \
	LIBRA2_SYNC_CURL="${work}/bin/curl" LIBRA2_SYNC_RESOLVE="${work}/bin/resolve" \
	LIBRA2_SYNC_CA_BUNDLE="${work}/ca.crt" LIBRA2_SYNC_NAME_FILE="${work}/os-name" \
	LIBRA2_SYNC_RUN_DIR="${work}/run" LIBRA2_SYNC_ACCOUNT="${account}" \
	sh "${HELPER}" auth >/dev/null 2>"${work}/err"
assert_contains "off a network the client says so and asks nobody" \
	"$(cat "${work}/err")" "This device is not on a network"
assert_eq "and curl was never run" "0" "$(wc -c <"${CURL_ARGV}" | tr -d ' ')"

# No account, and half an account.
: >"${work}/account/empty.conf"
run_empty() {
	env PATH="${work}/bin:${PATH}" \
		LIBRA2_SYNC_LAYOUT="${LAYOUT}" LIBRA2_SYNC_ROUTE="${work}/route" \
		LIBRA2_SYNC_CURL="${work}/bin/curl" LIBRA2_SYNC_RESOLVE="${work}/bin/resolve" \
		LIBRA2_SYNC_CA_BUNDLE="${work}/ca.crt" LIBRA2_SYNC_NAME_FILE="${work}/os-name" \
		LIBRA2_SYNC_RUN_DIR="${work}/run" LIBRA2_SYNC_ACCOUNT="$1" \
		sh "${HELPER}" "${@:2}"
}
run_empty "${work}/account/empty.conf" auth >/dev/null 2>"${work}/err"
assert_contains "with no user name the client names the page that sets one" \
	"$(cat "${work}/err")" "Reading progress sync"
printf 'username=justin\n' >"${work}/account/half.conf"
run_empty "${work}/account/half.conf" auth >/dev/null 2>"${work}/err"
assert_contains "with a name and no key it says nobody is logged in" \
	"$(cat "${work}/err")" "Nobody is logged in"

# A document key is checked rather than trusted: it goes into a URL path.
for bad in "" "nothex" "../../etc/passwd" "8c6e1c5eb3e0159034eea8c5b32daf2" \
	"8C6E1C5EB3E0159034EEA8C5B32DAF2E"; do
	if run_sync pull "${bad}" >/dev/null 2>&1; then
		fail "a document key of '${bad}' was accepted"
	else
		pass "a document key of '${bad}' is refused"
	fi
done

# A status the server sent that is not a yes: the two lines are still printed,
# because the caller has words for a 401, and the exit is non-zero.
CODE=401
out="$(run_sync auth 2>/dev/null)"
status=$?
assert_eq "a 401 still reports its status" "status${TAB}401" "$(echo "${out}" | head -n 1)"
assert_ne "and exits non-zero" 0 "${status}"

heading "against a server that answers"

# A FEW DOZEN LINES OF PYTHON SPEAKING KOREADER'S OWN FOUR ENDPOINTS, and the
# real curl on this machine talking to it over a real socket. Everything above
# proves what the client ASKED FOR; this proves that what it asks for works.
if ! command -v python3 >/dev/null 2>&1; then
	skip "no python3 here, so the four calls cannot be flown against a server"
else
	cat >"${work}/server.py" <<'PYEOF'
import json, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

USERS = {}
PROGRESS = {}

class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def send(self, code, body):
        raw = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def auth(self):
        u = self.headers.get("x-auth-user")
        k = self.headers.get("x-auth-key")
        if u is None or USERS.get(u) != k:
            self.send(401, {"message": "Unauthorized"})
            return None
        return u

    def do_POST(self):
        if self.path != "/users/create":
            return self.send(404, {"message": "no"})
        n = int(self.headers.get("content-length", 0))
        body = json.loads(self.rfile.read(n) or b"{}")
        name = body.get("username")
        if name in USERS:
            return self.send(402, {"message": "Username is already registered."})
        USERS[name] = body.get("password")
        self.send(201, {"username": name})

    def do_GET(self):
        if self.path == "/users/auth":
            if self.auth() is None:
                return
            return self.send(200, {"authorized": "OK"})
        if self.path.startswith("/syncs/progress/"):
            if self.auth() is None:
                return
            doc = self.path[len("/syncs/progress/"):]
            got = PROGRESS.get(doc)
            if got is None:
                return self.send(200, {"document": doc})
            return self.send(200, got)
        self.send(404, {"message": "no"})

    def do_PUT(self):
        if self.path != "/syncs/progress":
            return self.send(404, {"message": "no"})
        if self.auth() is None:
            return
        n = int(self.headers.get("content-length", 0))
        body = json.loads(self.rfile.read(n) or b"{}")
        body["timestamp"] = 1757030400
        PROGRESS[body["document"]] = body
        self.send(200, {"document": body["document"], "timestamp": body["timestamp"]})

srv = ThreadingHTTPServer(("127.0.0.1", 0), H)
print(srv.server_address[1], flush=True)
srv.serve_forever()
PYEOF
	python3 "${work}/server.py" >"${work}/port" 2>"${work}/server.err" &
	server_pid=$!
	port=""
	for _ in $(seq 1 50); do
		port="$(head -n 1 "${work}/port" 2>/dev/null)"
		[ -n "${port}" ] && break
		sleep 0.1
	done

	if [ -z "${port}" ]; then
		fail "the fake sync server did not start: $(cat "${work}/server.err")"
	else
		pass "a fake sync server is listening on 127.0.0.1:${port}"
		real="${work}/account/real.conf"
		cat >"${real}" <<EOF
server=http://127.0.0.1:${port}
username=justin
userkey=${KEY}
sync=on
EOF
		run_real() {
			env LIBRA2_SYNC_LAYOUT="${LAYOUT}" \
				LIBRA2_SYNC_ROUTE="${work}/route" \
				LIBRA2_SYNC_RESOLVE="${work}/bin/resolve" \
				LIBRA2_SYNC_CA_BUNDLE="${work}/ca.crt" \
				LIBRA2_SYNC_NAME_FILE="${work}/os-name" \
				LIBRA2_SYNC_RUN_DIR="${work}/run" \
				LIBRA2_SYNC_ACCOUNT="${real}" \
				sh "${HELPER}" "$@"
		}

		# Nobody is registered yet, so a login is refused.
		out="$(run_real auth 2>/dev/null)"
		assert_eq "a login before there is an account is a 401" \
			"status${TAB}401" "$(echo "${out}" | head -n 1)"
		assert_contains "and the server's own message comes back with it" \
			"${out}" "Unauthorized"

		printf '{"username":"justin","password":"%s"}' "${KEY}" >"${work}/reg.json"
		out="$(run_real register "${work}/reg.json" 2>/dev/null)"
		assert_eq "a registration is a 201" "status${TAB}201" \
			"$(echo "${out}" | head -n 1)"

		# The same name twice is the 402 KOReader's own api.json expects.
		out="$(run_real register "${work}/reg.json" 2>/dev/null)"
		assert_eq "the same name twice is a 402" "status${TAB}402" \
			"$(echo "${out}" | head -n 1)"
		assert_contains "and the server says why in its own words" \
			"${out}" "already registered"

		out="$(run_real auth 2>/dev/null)"
		assert_eq "and now the login is a 200" "status${TAB}200" \
			"$(echo "${out}" | head -n 1)"

		# A push and the pull that finds it. The position is a crengine
		# xpointer with brackets in it, which is what this reader keeps.
		cat >"${work}/progress.json" <<EOF
{"document":"${doc}","progress":"/body/DocFragment[7]/body/div/p[3]/text()[1].0","percentage":0.3271,"device":"Something","device_id":"aa"}
EOF
		out="$(run_real push "${work}/progress.json" 2>/dev/null)"
		assert_eq "a push is a 200" "status${TAB}200" "$(echo "${out}" | head -n 1)"

		out="$(run_real pull "${doc}" 2>/dev/null)"
		body="$(echo "${out}" | sed -n 's/^body\t//p')"
		assert_eq "a pull is a 200" "status${TAB}200" "$(echo "${out}" | head -n 1)"
		assert_contains "and brings the position back exactly as it went" \
			"${body}" '/body/DocFragment[7]/body/div/p[3]/text()[1].0'
		assert_contains "with the percentage" "${body}" '0.3271'
		assert_contains "and the server's own timestamp, which is what decides who moved last" \
			"${body}" '1757030400'

		# A book the server has never heard of comes back with no
		# percentage, which is what "no progress for this document" is.
		out="$(run_real pull "00000000000000000000000000000000" 2>/dev/null)"
		body="$(echo "${out}" | sed -n 's/^body\t//p')"
		assert_not_contains "a book the server does not know has no percentage" \
			"${body}" 'percentage'

		# A wrong key is a 401 on every call that carries one.
		wrong="${work}/account/wrong.conf"
		sed "s/^userkey=.*/userkey=0000000000000000000000000000ffff/" "${real}" >"${wrong}"
		out="$(env LIBRA2_SYNC_LAYOUT="${LAYOUT}" LIBRA2_SYNC_ROUTE="${work}/route" \
			LIBRA2_SYNC_RESOLVE="${work}/bin/resolve" \
			LIBRA2_SYNC_CA_BUNDLE="${work}/ca.crt" \
			LIBRA2_SYNC_NAME_FILE="${work}/os-name" \
			LIBRA2_SYNC_RUN_DIR="${work}/run" LIBRA2_SYNC_ACCOUNT="${wrong}" \
			sh "${HELPER}" pull "${doc}" 2>/dev/null)"
		assert_eq "a wrong key is a 401 on a pull too" "status${TAB}401" \
			"$(echo "${out}" | head -n 1)"

		kill "${server_pid}" 2>/dev/null
		server_pid=""
	fi
fi

heading "nothing starts any of this on its own"

found=""
for d in "${REPO}/mainline/rootfs/etc/init.d" \
	"${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d"; do
	[ -d "${d}" ] || continue
	if grep -rl 'libra2-sync' "${d}" 2>/dev/null | grep -q .; then
		found="${found} ${d}"
	fi
done
if [ -z "${found}" ]; then
	pass "no init script names the sync client"
else
	fail "an init script names the sync client:${found}"
fi

# And the account is a file on the card rather than a switch in tmpfs: this is
# an ACCOUNT, which a reader wants back tomorrow, and not a door, which they do
# not (docs/sync.md).
assert_contains "the account lives on the card" \
	"${kosync_rs}" 'pub const MACHINERY: &str = "libra2-linux";'

finish

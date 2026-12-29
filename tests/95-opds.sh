#!/usr/bin/env bash
#
# Round 29, catalogues in My Library: the fetcher, its refusals and its lines.
#
# THE HELPER IS RUN, not read. It is driven against a stub curl that records
# its whole argument vector and writes whatever body this test asks for, a stub
# resolver that answers or refuses on demand, and a /proc/net/route this file
# writes - which is what lets the assertions about WHAT was asked for, and
# about what happens when there is nothing to ask, be made from the helper's
# own behaviour rather than from reading its source.
#
# What it proves, in the order the headings run:
#
#   the file exists, parses and is executable
#   layout.conf carries every value it reads
#   a feed lands, whole and renamed, and the byte count is reported
#   a book lands, and the progress lines say how far it got
#   a half-written file never becomes a book
#   http and https are both fetched and only https names a trust store
#   a ".local" host is resolved before curl and refused clearly with no
#     resolver (round 28b)
#   a user agent of our own is sent, and it is not curl's
#   the refusals: no route, no trust store, a scheme this device will not
#     fetch, a destination it cannot write, and a book it already has
#   nothing in /etc/init.d starts any of it
#
# Several assertions match literal script text, so single quotes are the point
# and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

HELPER="${REPO}/mainline/rootfs/usr/sbin/libra2-opds"
LAYOUT="${REPO}/layout.conf"
P1="${REPO}/scripts/in-container/build-p1-image.sh"
OPDS_RS="${REPO}/mainline/src/libra2-launcher2/libra2-launcher/src/opds.rs"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
mkdir -p "${work}/bin" "${work}/state" "${work}/books" "${work}/etc"

TAB="$(printf '\t')"

# The values under test come from layout.conf itself, so a key that moves moves
# here too rather than being restated in two places that can disagree.
# shellcheck source=/dev/null
. "${LAYOUT}"

heading "the fetcher exists, parses and is executable"

assert_file "the fetcher exists" "${HELPER}"
if [ ! -f "${HELPER}" ]; then
	finish
	exit $?
fi
if [ -x "${HELPER}" ]; then
	pass "the fetcher is executable"
else
	fail "the fetcher is not executable (mode $(stat -c%a "${HELPER}"))"
fi
assert_ok "the fetcher parses as POSIX sh" sh -n "${HELPER}"

# The p1 build has to put it on the image and has to fail loudly without it: a
# Get books page with no fetcher behind it is a page of catalogues nothing can
# open.
p1="$(cat "${P1}" 2>/dev/null || true)"
assert_contains "the p1 build asserts the fetcher is there" "${p1}" \
	'usr/sbin/libra2-opds'

heading "layout.conf carries every value the fetcher reads"

for key in OPDS_RESOLVER OPDS_NAME_FILE OPDS_FEED_TIMEOUT_SECONDS \
	OPDS_FEED_MAX_BYTES OPDS_CONNECT_TIMEOUT_SECONDS \
	OPDS_STALL_BYTES_PER_SECOND OPDS_STALL_SECONDS OPDS_PROGRESS_SECONDS; do
	if grep -q "^${key}=" "${LAYOUT}"; then
		pass "layout.conf sets ${key}"
	else
		fail "layout.conf does not set ${key}, so the fetcher would read an unset variable"
	fi
done

# The launcher and the helper have to agree about where the helper is and where
# it writes, or the page would run nothing.
opds_rs="$(cat "${OPDS_RS}" 2>/dev/null || true)"
assert_contains "the launcher runs the helper at the path the image installs" \
	"${opds_rs}" 'pub const HELPER: &str = "/usr/sbin/libra2-opds";'

heading "a fixture tree, a stub curl and a stub resolver"

# The stub curl. It records its whole argument vector, one argument a line, and
# writes whatever this test put in ${work}/body to whatever --output names. A
# recorder rather than a mock: every assertion below is about the arguments the
# helper actually passed.
cat >"${work}/bin/curl" <<'EOF'
#!/bin/sh
: >"${CURL_ARGV}"
out=""
want_out=0
for a in "$@"; do
	printf '%s\n' "${a}" >>"${CURL_ARGV}"
	if [ "${want_out}" -eq 1 ]; then
		out="${a}"
		want_out=0
	fi
	[ "${a}" = "--output" ] && want_out=1
done
[ -n "${CURL_FAIL:-}" ] && exit 22
if [ -n "${out}" ] && [ -f "${CURL_BODY}" ]; then
	cp "${CURL_BODY}" "${out}"
fi
exit 0
EOF
chmod 0755 "${work}/bin/curl"

cat >"${work}/bin/resolve" <<'EOF'
#!/bin/sh
if [ -n "${RESOLVE_FAIL:-}" ]; then
	printf 'libra2-resolve: %s could not be found on this network.\n' "$1" >&2
	exit 1
fi
printf '%s\n' "${RESOLVE_IP:-10.0.0.7}"
EOF
chmod 0755 "${work}/bin/resolve"

# A default route, in the shape /proc/net/route has one.
{
	printf 'Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n'
	printf 'wlan0\t00000000\t0101A8C0\t0003\t0\t0\t0\t00000000\t0\t0\t0\n'
} >"${work}/route-up"
# And one with no default route at all, which is a device that has not joined a
# network.
{
	printf 'Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n'
	printf 'wlan0\t0101A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n'
} >"${work}/route-down"

printf 'a trust store\n' >"${work}/ca.crt"
printf 'ProbeName\n' >"${work}/os-name"

# One real feed to fetch, which is the same document the parser's own tests
# read: a fetcher that reported bytes nobody could parse would pass a test
# about bytes.
FEED="${REPO}/mainline/src/libra2-launcher2/libra2-ui/fixtures/opds-gutenberg-root.xml"
assert_file "the feed fixture is there" "${FEED}"

# run_opds VERB ARGS... - the helper, with the whole stubbed world around it.
# Prints stdout; stderr goes to ${work}/err and the status to ${work}/status.
run_opds() {
	CURL_ARGV="${work}/argv" \
		CURL_BODY="${CURL_BODY:-${FEED}}" \
		CURL_FAIL="${CURL_FAIL:-}" \
		RESOLVE_FAIL="${RESOLVE_FAIL:-}" \
		LIBRA2_OPDS_LAYOUT="${LAYOUT}" \
		LIBRA2_OPDS_ROUTE="${ROUTE:-${work}/route-up}" \
		LIBRA2_OPDS_CURL="${work}/bin/curl" \
		LIBRA2_OPDS_RESOLVE="${RESOLVER:-${work}/bin/resolve}" \
		LIBRA2_OPDS_NAME_FILE="${work}/os-name" \
		LIBRA2_OPDS_CA_BUNDLE="${CA:-${work}/ca.crt}" \
		LIBRA2_OPDS_PROGRESS_SECONDS=0 \
		sh "${HELPER}" "$@" 2>"${work}/err"
	printf '%s' "$?" >"${work}/status"
}

# What curl was given, one argument a line.
argv() {
	cat "${work}/argv" 2>/dev/null
}

# The value after a flag in the recorded vector.
argv_after() {
	awk -v want="$1" 'p { print; exit } $0 == want { p = 1 }' "${work}/argv"
}

heading "a feed lands, whole and renamed, and the byte count is reported"

out="$(run_opds fetch https://m.gutenberg.org/ebooks.opds/ "${work}/state/feed.xml")"
assert_eq "the fetch succeeds" "$(cat "${work}/status")" "0"
assert_eq "the feed is on disk byte for byte" \
	"$(wc -c <"${work}/state/feed.xml" | tr -d ' ')" \
	"$(wc -c <"${FEED}" | tr -d ' ')"
assert_eq "and the line on stdout says how many bytes came back" \
	"${out}" "bytes${TAB}$(wc -c <"${FEED}" | tr -d ' ')"
if [ -e "${work}/state/feed.xml.part" ]; then
	fail "the .part file is still there, so a reader could catch half a feed"
else
	pass "nothing is left of the .part file it was written through"
fi
assert_contains "curl was told to fail on an HTTP error rather than write the page" \
	"$(argv)" "--fail"
assert_contains "and to follow a redirect, which the mobile Gutenberg host issues" \
	"$(argv)" "--location"
assert_eq "the feed's own limit is passed and it is layout.conf's" \
	"$(argv_after --max-filesize)" "${OPDS_FEED_MAX_BYTES}"
assert_eq "and so is its timeout" \
	"$(argv_after --max-time)" "${OPDS_FEED_TIMEOUT_SECONDS}"

heading "a user agent of our own, out of the one file the product is named in"

agent="$(argv_after --user-agent)"
assert_eq "the agent is the product's name, lower cased" "${agent}" "probename/1.0"
case "${agent}" in
curl/*) fail "the agent begins curl/, which gallica.bnf.fr answers 403 to" ;;
*) pass "and it does not begin curl/, which one of the five catalogues refuses" ;;
esac
# And with no name file at all it is still not curl's.
LIBRA2_OPDS_NAME_FILE_MISSING=1 \
	CURL_ARGV="${work}/argv" CURL_BODY="${FEED}" \
	LIBRA2_OPDS_LAYOUT="${LAYOUT}" LIBRA2_OPDS_ROUTE="${work}/route-up" \
	LIBRA2_OPDS_CURL="${work}/bin/curl" \
	LIBRA2_OPDS_NAME_FILE="${work}/no-such-name" \
	LIBRA2_OPDS_CA_BUNDLE="${work}/ca.crt" \
	sh "${HELPER}" fetch https://x.invalid/opds "${work}/state/f2.xml" >/dev/null 2>&1
assert_eq "with no name file it falls back to the project's own name" \
	"$(argv_after --user-agent)" "libra2-linux/1.0"

heading "http and https are both fetched, and only https names a trust store"

run_opds fetch https://x.invalid/opds "${work}/state/f3.xml" >/dev/null
assert_eq "an https fetch names the trust store" \
	"$(argv_after --cacert)" "${work}/ca.crt"
assert_eq "https redirects stay secure" "$(argv_after --proto-redir)" "=https"
assert_eq "only web protocols can be fetched" "$(argv_after --proto)" "=http,https"
run_opds fetch http://max.local/opds "${work}/state/f4.xml" >/dev/null
assert_eq "the http fetch succeeds, because a reader's own server has no certificate" \
	"$(cat "${work}/status")" "0"
if argv | grep -q -- '--cacert'; then
	fail "an http fetch named a trust store, which is a certificate check on a plain socket"
else
	pass "and it names no trust store, because there is no certificate to check"
fi

assert_eq "an explicitly plain catalogue may redirect to http or https" "$(argv_after --proto-redir)" "=http,https"

heading "a .local host is resolved before curl, not by it (round 28b)"

run_opds fetch http://max.local:8080/opds "${work}/state/f5.xml" >/dev/null
assert_eq "the resolved answer reaches curl as --resolve" \
	"$(argv_after --resolve)" "max.local:8080:10.0.0.7"
run_opds fetch https://max.local/opds "${work}/state/f6.xml" >/dev/null
assert_eq "and the port is the scheme's own when the address carries none" \
	"$(argv_after --resolve)" "max.local:443:10.0.0.7"
run_opds fetch https://standardebooks.org/feeds/opds "${work}/state/f7.xml" >/dev/null
if argv | grep -q -- '--resolve'; then
	fail "an ordinary public name was resolved by hand, which is DNS's job"
else
	pass "an ordinary public name is left to the resolver in libc"
fi

RESOLVE_FAIL=1 run_opds fetch http://max.local/opds "${work}/state/f8.xml" >/dev/null
assert_ne "a name nothing answers to is a refusal" "$(cat "${work}/status")" "0"
assert_contains "and the sentence names the host" "$(cat "${work}/err")" "max.local"

RESOLVER="${work}/no-such-resolver" \
	run_opds fetch http://max.local/opds "${work}/state/f9.xml" >/dev/null
assert_ne "and with no resolver on the image at all it refuses" \
	"$(cat "${work}/status")" "0"
assert_contains "naming the file that is not there, rather than timing out" \
	"$(cat "${work}/err")" "no-such-resolver"

heading "a book lands, and the progress lines say how far it got"

printf 'a book, or near enough\n' >"${work}/book"
CURL_BODY="${work}/book" run_opds download \
	https://x.invalid/a.epub "${work}/books/Book.epub" 22 >"${work}/dl"
assert_eq "book redirects also stay secure" "$(argv_after --proto-redir)" "=https"
assert_eq "the download succeeds" "$(cat "${work}/status")" "0"
assert_file "and the book is where it was asked for" "${work}/books/Book.epub"
assert_contains "the last line says it is done, with the size it landed at" \
	"$(cat "${work}/dl")" "done${TAB}$(wc -c <"${work}/book" | tr -d ' ')"
assert_contains "and a progress line carries the total it was given" \
	"$(cat "${work}/dl")" "progress${TAB}"
if grep -q "^progress${TAB}[0-9]*${TAB}22$" "${work}/dl"; then
	pass "the total in a progress line is the one the catalogue published"
else
	fail "no progress line carried the published total"
fi
# NO WALL CLOCK LIMIT ON A BOOK, and a stall limit instead. A big illustrated
# EPUB over a slow link is a long download and not a broken one.
if argv | grep -q -- '--max-time'; then
	fail "a book download was given a wall clock limit, which refuses a slow link"
else
	pass "a book download has no wall clock limit"
fi
assert_eq "it has a stall floor instead, and it is layout.conf's" \
	"$(argv_after --speed-limit)" "${OPDS_STALL_BYTES_PER_SECOND}"
assert_eq "with layout.conf's own window under it" \
	"$(argv_after --speed-time)" "${OPDS_STALL_SECONDS}"

# The total is "-" when the catalogue published none, and the launcher then
# says a byte count rather than a percentage of a guess.
CURL_BODY="${work}/book" run_opds download \
	https://x.invalid/b.epub "${work}/books/Two.epub" >"${work}/dl2"
if grep -q "^progress${TAB}[0-9]*${TAB}-$" "${work}/dl2"; then
	pass "with no published size the total is a dash and not a made up number"
else
	fail "a download with no published size invented one"
fi

heading "a half-written file never becomes a book"

CURL_FAIL=1 CURL_BODY="${work}/book" run_opds download \
	https://x.invalid/c.epub "${work}/books/Half.epub" >/dev/null
assert_ne "a failed download is a failure" "$(cat "${work}/status")" "0"
if [ -e "${work}/books/Half.epub" ] || [ -e "${work}/books/Half.epub.part" ]; then
	fail "a failed download left a file behind, which My Library would list"
else
	pass "and it leaves nothing at all on the card"
fi

CURL_FAIL=1 run_opds fetch https://x.invalid/opds "${work}/state/f10.xml" >/dev/null
assert_ne "a failed fetch is a failure" "$(cat "${work}/status")" "0"
if [ -e "${work}/state/f10.xml" ] || [ -e "${work}/state/f10.xml.part" ]; then
	fail "a failed fetch left a file the launcher would try to parse"
else
	pass "and it leaves no feed behind either"
fi

heading "the refusals, each in its own sentence"

ROUTE="${work}/route-down" run_opds fetch https://x.invalid/opds \
	"${work}/state/f11.xml" >/dev/null
assert_ne "with no default route nothing is asked" "$(cat "${work}/status")" "0"
assert_contains "and the sentence says to join a network" \
	"$(cat "${work}/err")" "Wi-Fi"

CA="${work}/no-such-bundle" run_opds fetch https://x.invalid/opds \
	"${work}/state/f12.xml" >/dev/null
assert_ne "with no trust store an https fetch refuses" "$(cat "${work}/status")" "0"
assert_contains "rather than fetching without one" \
	"$(cat "${work}/err")" "secure connection"
# The code and not the commentary: the note at the top of the fetcher says
# what --insecure would cost, and a grep of the whole file would match its own
# argument against it.
if sed 's/#.*//' "${HELPER}" | grep -q -- '--insecure'; then
	fail "the fetcher can be told to skip the certificate check"
else
	pass "and there is no --insecure in the fetcher's own code"
fi

run_opds fetch ftp://x.invalid/opds "${work}/state/f13.xml" >/dev/null
assert_ne "a scheme this device will not fetch is refused" "$(cat "${work}/status")" "0"
assert_contains "and the sentence says which two it takes" \
	"$(cat "${work}/err")" "https://"

run_opds download https://x.invalid/a.epub "${work}/books/Book.epub" >/dev/null
assert_ne "a book that is already on the card is not downloaded again" \
	"$(cat "${work}/status")" "0"
assert_contains "and the sentence says where the one they have is" \
	"$(cat "${work}/err")" "${work}/books/Book.epub"

run_opds >/dev/null
assert_ne "no verb at all is a refusal" "$(cat "${work}/status")" "0"
assert_contains "with the usage on stderr" "$(cat "${work}/err")" "usage: libra2-opds"
run_opds fetch https://x.invalid/opds >/dev/null
assert_ne "and a fetch with no destination is one too" "$(cat "${work}/status")" "0"

heading "nothing starts any of this on its own"

# Get books is a page a reader presses. There is no daemon, no init script and
# no crontab entry: a device that fetched catalogues on its own would be a
# device opening sockets nobody asked it to.
strays=""
for d in "${REPO}/mainline/rootfs/etc/init.d" \
	"${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d"; do
	[ -d "${d}" ] || continue
	found="$(grep -rl "libra2-opds" "${d}" 2>/dev/null || true)"
	strays="${strays}${found}"
done
if [ -z "${strays}" ]; then
	pass "no init script names the fetcher"
else
	fail "an init script starts the fetcher: ${strays}"
fi

finish

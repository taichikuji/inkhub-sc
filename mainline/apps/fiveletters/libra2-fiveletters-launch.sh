#!/bin/sh
#
# libra2-fiveletters-launch.sh - run Five letters under the app contract.
# Round 41d (docs/round-41d-games.md; the contract is docs/apps.md sections 1
# and 4).
#
# The Blocks wrapper with one name changed and one check added: this app has a
# DATA FILE beside its binary, the word list the image build derived from
# WordNet, and an app image without one is an app that cannot play. It is named
# here as well as refused by the binary, because the wrapper is what a reader
# sees in the log when an app will not open.
#
# It writes its record to the CARD: LIBRA2_DATA_DIR is the contract's durable
# home and LIBRA2_STATE_DIR is cache-class by design, so the streak goes in the
# first and the second is the fallback for a device whose card is not mounted.
#
# No restart loop, no sleep hook, no drawing through fbink. The Chess wrapper
# carries all three arguments in full and they are the same here.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
five="${app}/libra2-fiveletters"

say() {
	printf 'libra2-fiveletters-launch: %s\n' "$*"
	logger -t libra2-fiveletters-launch "$*" 2>/dev/null || true
	return 0
}

fail() {
	say "$*"
	say "returning to the launcher"
	exit 1
}

[ -x "${five}" ] ||
	fail "no Five letters binary at ${five}: the image was built without out/fiveletters (run ./mainline/build-fiveletters.sh, then ./mainline/mkp1.sh)"

[ -s "${app}/words.txt" ] ||
	fail "no word list at ${app}/words.txt: this image was built without the WordNet database (run ./mainline/reader/fetch.sh, then ./mainline/mkp1.sh)"

state="${LIBRA2_STATE_DIR:-/var/lib/libra2/fiveletters}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

if [ -n "${LIBRA2_DATA_DIR}" ]; then
	mkdir -p "${LIBRA2_DATA_DIR}" 2>/dev/null ||
		say "WARNING: could not make ${LIBRA2_DATA_DIR}, so the record stays in ${state}"
fi

cd "${app}" || fail "cannot cd into ${app}"
exec "${five}"

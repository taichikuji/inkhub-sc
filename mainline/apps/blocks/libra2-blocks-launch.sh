#!/bin/sh
#
# libra2-blocks-launch.sh - run Blocks under the app contract.
# Round 41d (docs/round-41d-games.md; the contract is docs/apps.md sections 1
# and 4).
#
# The 2048 wrapper with one name changed. One binary, everything in it ours,
# and it writes one saved game to the CARD: LIBRA2_DATA_DIR is the contract's
# durable home and LIBRA2_STATE_DIR is cache-class by design, so the field and
# the BEST SCORE go in the first and the second is the fallback for a device
# whose card is not mounted. A best score that a p1 rebuild took away would be
# a record nobody keeps.
#
# No restart loop, no sleep hook, no drawing through fbink. The Chess wrapper
# beside this one carries all three arguments in full and they are the same
# here.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
blocks="${app}/libra2-blocks"

say() {
	printf 'libra2-blocks-launch: %s\n' "$*"
	logger -t libra2-blocks-launch "$*" 2>/dev/null || true
	return 0
}

fail() {
	say "$*"
	say "returning to the launcher"
	exit 1
}

[ -x "${blocks}" ] ||
	fail "no Blocks binary at ${blocks}: the image was built without out/blocks (run ./mainline/build-blocks.sh, then ./mainline/mkp1.sh)"

state="${LIBRA2_STATE_DIR:-/var/lib/libra2/blocks}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

if [ -n "${LIBRA2_DATA_DIR}" ]; then
	mkdir -p "${LIBRA2_DATA_DIR}" 2>/dev/null ||
		say "WARNING: could not make ${LIBRA2_DATA_DIR}, so the game stays in ${state}"
fi

cd "${app}" || fail "cannot cd into ${app}"
exec "${blocks}"

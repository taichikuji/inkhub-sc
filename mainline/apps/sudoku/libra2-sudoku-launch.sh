#!/bin/sh
#
# libra2-sudoku-launch.sh - run Sudoku under the app contract.
# Round 41b (docs/round-41b-games.md; the contract is docs/apps.md sections 1
# and 4).
#
# The Chess wrapper with the engine taken out: this app has one binary and
# everything in it is ours. It still writes, and what it writes goes on the
# CARD: LIBRA2_DATA_DIR is the contract's durable home and LIBRA2_STATE_DIR is
# cache-class by design, so a half-filled puzzle goes in the first and the
# second is the fallback for a device whose card is not mounted.
#
# No restart loop, no sleep hook, no drawing through fbink. The Chess wrapper
# beside this one carries all three arguments in full and they are the same
# here.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
sudoku="${app}/libra2-sudoku"

say() {
	printf 'libra2-sudoku-launch: %s\n' "$*"
	logger -t libra2-sudoku-launch "$*" 2>/dev/null || true
	return 0
}

fail() {
	say "$*"
	say "returning to the launcher"
	exit 1
}

[ -x "${sudoku}" ] ||
	fail "no sudoku binary at ${sudoku}: the image was built without out/sudoku (run ./mainline/build-sudoku.sh, then ./mainline/mkp1.sh)"

state="${LIBRA2_STATE_DIR:-/var/lib/libra2/sudoku}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

if [ -n "${LIBRA2_DATA_DIR}" ]; then
	mkdir -p "${LIBRA2_DATA_DIR}" 2>/dev/null ||
		say "WARNING: could not make ${LIBRA2_DATA_DIR}, so the puzzle stays in ${state}"
fi

cd "${app}" || fail "cannot cd into ${app}"
exec "${sudoku}"

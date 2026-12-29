#!/bin/sh
#
# libra2-chess-launch.sh - run Chess under the app contract.
# Round 41b (docs/round-41b-games.md; the contract is docs/apps.md sections 1
# and 4).
#
# It is the Calculator's wrapper with two things added, and both are what makes
# this app different from that one:
#
#   TWO BINARIES. `libra2-chess` is ours and `gnuchess` is GNU Chess 6.2.9,
#   GPL-3.0-or-later, which our binary starts and talks to over a pipe. Both
#   are checked here, because an app whose engine is missing has nothing to
#   play against and must say so in the log rather than drawing a board that
#   never moves.
#
#   IT WRITES. One saved game, and it goes on the CARD: LIBRA2_DATA_DIR is the
#   contract's durable home and LIBRA2_STATE_DIR is cache-class by design, so
#   a half-played game goes in the first and the second is the fallback for a
#   device whose card is not mounted. Both are made here, because the contract
#   says the launcher makes them and an app started by hand has no launcher to
#   have made it.
#
# WHAT IT DOES NOT DO, and each is a decision:
#
#   No restart loop. The contract's rule is that the reader is never trapped
#   outside the launcher, and exiting satisfies it.
#
#   No sleep hook. This app draws a board and waits, so libra2-powerd's idle
#   clock and short press are the daemon's throughout, which is what
#   docs/apps.md section 4 grants an app that does NOT take the hook.
#
#   No drawing. Not one line through fbink, ever, for the reason docs/apps.md
#   section 4 states at length: fbink writes in the framebuffer's native
#   landscape and latches the driver's explicit-update mode. The binary owns
#   the panel and is the only thing that touches it.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
chess="${app}/libra2-chess"
engine="${app}/gnuchess"

say() {
	printf 'libra2-chess-launch: %s\n' "$*"
	logger -t libra2-chess-launch "$*" 2>/dev/null || true
	return 0
}

fail() {
	say "$*"
	say "returning to the launcher"
	exit 1
}

[ -x "${chess}" ] ||
	fail "no chess binary at ${chess}: the image was built without out/chess (run ./mainline/build-chess.sh, then ./mainline/mkp1.sh)"
[ -x "${engine}" ] ||
	fail "no engine at ${engine}: the image was built without out/gnuchess (run ./mainline/build-gnuchess.sh, then ./mainline/mkp1.sh)"

state="${LIBRA2_STATE_DIR:-/var/lib/libra2/chess}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

# The card, when there is one. The contract leaves LIBRA2_DATA_DIR unset
# entirely when p3 is not mounted, which is why this is a test and not a
# default: a game written to a directory that is about to be a mount point
# would be a game nobody sees again.
if [ -n "${LIBRA2_DATA_DIR}" ]; then
	mkdir -p "${LIBRA2_DATA_DIR}" 2>/dev/null ||
		say "WARNING: could not make ${LIBRA2_DATA_DIR}, so the game stays in ${state}"
fi

# exec, so there is no shell left holding the framebuffer open behind the
# binary. The driver's explicit-update latch releases when the LAST opener of
# /dev/fb0 closes it, and a wrapper waiting on a child is one more process in
# the way of the launcher getting a panel it can drive.
cd "${app}" || fail "cannot cd into ${app}"
exec "${chess}"

#!/bin/sh
#
# libra2-files-launch.sh - run the Files app under the app contract.
# Round 26 (docs/round-26-files.md; the contract is docs/apps.md sections 1
# and 4).
#
# It is the shortest wrapper in this tree after the reader's, and for the same
# reason: this binary is ours. It is static, it takes the panel and the input
# nodes out of the environment the launcher already sets, it writes nothing
# outside the card, and it exits 0 when the reader leaves.
#
# WHAT IT DOES NOT DO, and each is a decision:
#
#   No restart loop. The contract's rule is that the reader is never trapped
#   outside the launcher, and exiting satisfies it: the launcher logs the code,
#   rescans and redraws.
#
#   No sleep hook. This app does not own the power key: it draws a list and
#   waits, so libra2-powerd's idle clock and short press are the daemon's
#   throughout, which is what docs/apps.md section 4 grants an app that does
#   NOT take the hook. Nothing here opens the power-key node.
#
#   No drawing. Not one line through fbink, ever, for the reason docs/apps.md
#   section 4 states at length: fbink writes in the framebuffer's native
#   landscape and latches the driver's explicit-update mode. The binary owns
#   the panel and is the only thing that touches it.
#
#   No state directory of its own to keep. This app remembers nothing between
#   sittings - not the folder you were in, not the page you were on, and not
#   whether hidden files were showing. That is deliberate: those are ways of
#   looking at a card and not settings, and a file manager that reopened three
#   folders deep in a card that has since been swapped would be a file manager
#   showing a place that is not there.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
files="${app}/libra2-files"

say() {
	printf 'libra2-files-launch: %s\n' "$*"
	logger -t libra2-files-launch "$*" 2>/dev/null || true
	return 0
}

# Loud in the log and straight back to the launcher. There is nothing to put on
# the glass: the launcher owns the panel again the moment this exits, and it
# repaints.
fail() {
	say "$*"
	say "returning to the launcher"
	exit 1
}

[ -x "${files}" ] ||
	fail "no files binary at ${files}: the image was built without out/files (run ./mainline/build-files.sh, then ./mainline/mkp1.sh)"

# The contract's own state directory, made before the binary starts because the
# contract says the launcher makes it and an app started by hand has no
# launcher to have made it. It holds one thing and only while this app is
# exiting: the request file of docs/apps.md section 4c, which is where a tap on
# a book is written down for the launcher to read. It is cache class by the
# contract and losing it costs nothing - the request is read within a second of
# being written.
state="${LIBRA2_STATE_DIR:-/var/lib/libra2/files}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

# The card. This app is ABOUT the card, so with the card away there is nothing
# to browse - and the binary says so on the page rather than refusing to start,
# because "the card is not here" is a sentence a reader can act on and an app
# that would not open is not.
if ! grep -q ' /mnt/onboard ' /proc/mounts 2>/dev/null; then
	say "the card is not mounted, so the page will say so rather than list an empty folder"
fi

# exec, so there is no shell left holding the framebuffer open behind the
# binary. That matters more than it looks: the driver's explicit-update latch
# releases when the LAST opener of /dev/fb0 closes it, and a wrapper waiting on
# a child is one more process in the way of the launcher getting a panel it can
# drive.
cd "${app}" || fail "cannot cd into ${app}"
exec "${files}"

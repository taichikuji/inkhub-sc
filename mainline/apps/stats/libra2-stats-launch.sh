#!/bin/sh
#
# libra2-stats-launch.sh - run Reading stats under the app contract.
# Round 63 (docs/round-63-stats-app-note.md; the contract is docs/apps.md
# sections 1 and 4).
#
# It is Notes' wrapper with the card check kept and the folder-making taken
# out, and the difference is the whole of what this app is: it READS the
# reader's records and writes nothing at all.
#
# WHAT IT DOES NOT DO, and each is a decision:
#
#   No restart loop. The contract's rule is that the reader is never trapped
#   outside the launcher, and exiting satisfies it: the launcher logs the code,
#   rescans and redraws.
#
#   No sleep hook. This app draws a page and waits, so libra2-powerd's idle
#   clock and short press are the daemon's throughout, which is what
#   docs/apps.md section 4 grants an app that does NOT take the hook. Nothing
#   here opens the power-key node.
#
#   THAT IS SAFE HERE BECAUSE THERE IS NOTHING TO LOSE. This app holds no state
#   of the reader's at all: the record is on the card, it was read on the way
#   in, and a device that sleeps mid-page loses a page it can draw again.
#
#   No drawing. Not one line through fbink, ever, for the reason docs/apps.md
#   section 4 states at length: fbink writes in the framebuffer's native
#   landscape and latches the driver's explicit-update mode. The binary owns
#   the panel and is the only thing that touches it.
#
#   No folder made on the card. Notes makes its own because it writes into it;
#   this app makes none anywhere, because it writes nothing anywhere.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
stats="${app}/libra2-stats"

say() {
	printf 'libra2-stats-launch: %s\n' "$*"
	logger -t libra2-stats-launch "$*" 2>/dev/null || true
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

[ -x "${stats}" ] ||
	fail "no stats binary at ${stats}: the image was built without out/stats (run ./mainline/build-stats.sh, then ./mainline/mkp1.sh)"

# A WORD IN THE LOG AND NOT A REFUSAL. The durable records live on the card and
# the pages say what the device has read, which on a device with no card is
# whatever p1's own copy of reader.conf can answer. This line is so that a
# reader who asks why their figures look thin leaves evidence.
if ! grep -q ' /mnt/onboard ' /proc/mounts 2>/dev/null; then
	say "the card is not mounted, so the record is whatever p1 still holds"
fi

# The contract's own state directory, made before the binary starts because the
# contract says the launcher makes it and an app started by hand has no
# launcher to have made it. NOTHING IS WRITTEN INTO IT AND NOTHING IS READ OUT
# OF IT - this app is read only - and it exists because the contract promises
# every app one.
state="${LIBRA2_STATE_DIR:-/var/lib/libra2/stats}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

# exec, so there is no shell left holding the framebuffer open behind the
# binary. That matters more than it looks: the driver's explicit-update latch
# releases when the LAST opener of /dev/fb0 closes it, and a wrapper waiting on
# a child is one more process in the way of the launcher getting a panel it can
# drive.
cd "${app}" || fail "cannot cd into ${app}"
exec "${stats}"

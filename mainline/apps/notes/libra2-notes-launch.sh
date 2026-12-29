#!/bin/sh
#
# libra2-notes-launch.sh - run Notes under the app contract.
# Round 41c (docs/round-41c-notes.md; the contract is docs/apps.md sections 1
# and 4).
#
# It is the Calculator's wrapper with the card check put back, and for the one
# reason the Calculator did not need one: this app is ABOUT the card. Notes are
# files under /mnt/onboard/libra2-linux/notes/ and there is nothing to list
# without them. It still OPENS with no card, because the page says so in words
# and coming back to a mounted card is a rescan rather than a restart - which
# is the Files app's own rule about the same situation.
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
#   THAT IS SAFE HERE BECAUSE THE NOTE IS ALREADY ON THE CARD. The binary
#   writes it back on every pause of two seconds and on every way out, so a
#   device that sleeps mid-word has at most the word since the last pause in
#   RAM and nothing else. An app that held a page of somebody's writing and
#   took no hook would be an app that loses it.
#
#   No drawing. Not one line through fbink, ever, for the reason docs/apps.md
#   section 4 states at length: fbink writes in the framebuffer's native
#   landscape and latches the driver's explicit-update mode. The binary owns
#   the panel and is the only thing that touches it.
#
#   No folder made here. The binary makes /mnt/onboard/libra2-linux/notes/ when
#   it is not there and says so when it cannot, because it is the thing that
#   knows whether the card came back.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
notes="${app}/libra2-notes"

say() {
	printf 'libra2-notes-launch: %s\n' "$*"
	logger -t libra2-notes-launch "$*" 2>/dev/null || true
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

[ -x "${notes}" ] ||
	fail "no notes binary at ${notes}: the image was built without out/notes (run ./mainline/build-notes.sh, then ./mainline/mkp1.sh)"

# A WORD IN THE LOG AND NOT A REFUSAL. The page itself says the card is not
# there, which is better than an app that would not open; this line is so that
# a reader who asks why their notes are missing leaves evidence.
if ! grep -q ' /mnt/onboard ' /proc/mounts 2>/dev/null; then
	say "the card is not mounted, so there are no notes to list; the page says so"
fi

# The contract's own state directory, made before the binary starts because the
# contract says the launcher makes it and an app started by hand has no
# launcher to have made it. Nothing is written into it today and nothing is
# read out of it - the notes themselves live on the card, where a reader can
# reach them - and it exists because the contract promises every app one.
state="${LIBRA2_STATE_DIR:-/var/lib/libra2/notes}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

# exec, so there is no shell left holding the framebuffer open behind the
# binary. That matters more than it looks: the driver's explicit-update latch
# releases when the LAST opener of /dev/fb0 closes it, and a wrapper waiting on
# a child is one more process in the way of the launcher getting a panel it can
# drive.
cd "${app}" || fail "cannot cd into ${app}"
exec "${notes}"

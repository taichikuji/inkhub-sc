#!/bin/sh
#
# libra2-reader-launch.sh - run the built-in reader under the app contract.
# Reader round 3 (docs/reader/round-3-page-on-glass.md; the contract is
# docs/apps.md sections 1 and 4).
#
# It is deliberately the shortest wrapper in this tree, and the comparison
# with mainline/apps/koreader/koreader-launch.sh says why. That one is 800
# lines because KOReader is a foreign program: it needs its own glibc loader,
# its own library path, a settings tree in a durable place, an idle-timer
# mirror, a restart loop and an exit-code routing table. This binary is ours.
# It is static, it takes its book from the environment the launcher already
# sets, it keeps one position file, and it exits 0 when the reader closes the
# book. Everything the wrapper does not do here is something the binary does
# not need.
#
# WHAT IT DOES NOT DO, and each is a decision:
#
#   No restart loop. A reader that crashed and was restarted under the
#   reader's thumb would be a reader that lost their page twice. The contract's
#   rule is that the user is never trapped outside the launcher, and exiting
#   satisfies it: the launcher logs the code, rescans and redraws.
#
#   No sleep hook HERE, and round 9 is why the wording changed rather than the
#   list. The hook is taken now - the reader owns sleep and the power key for
#   as long as it is in front, which is what docs/apps.md section 4 grants an
#   app that holds the daemon off - but it is taken by the BINARY and not by
#   this wrapper. It has to be: the binary releases the hook every time it
#   parks and takes it again every time it comes back (docs/apps.md section
#   4a), and a wrapper that had exec'd cannot see either moment.
#   src/reader/hold.rs carries the argument and the `inhibit_ours` rule this
#   shares with koreader-launch.sh, and `S45libra2-power` removes a stale hook
#   at boot for the one case neither can cover, which is a SIGKILL.
#
#   No park loop. This wrapper runs the binary once and the binary stays: a
#   reader that goes Home does not exit any more, it gives the panel back and
#   waits for the signal that asks for it again. So there is still nothing here
#   between the launcher and the binary, which is what the exec below is about.
#
#   No drawing. Not one line through fbink, ever, for the reason
#   docs/apps.md section 4 states at length: fbink writes in the framebuffer's
#   native landscape and latches the driver's explicit-update mode. The binary
#   owns the panel and is the only thing that touches it.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
reader="${app}/libra2-reader"

say() {
	printf 'libra2-reader-launch: %s\n' "$*"
	logger -t libra2-reader-launch "$*" 2>/dev/null || true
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

[ -x "${reader}" ] ||
	fail "no reader binary at ${reader}: the image was built without out/reader (run ./mainline/build-reader.sh, then ./mainline/mkp1.sh)"

# The contract's own state directory, made before the binary starts because the
# contract says the launcher makes it and a reader started by hand has no
# launcher to have made it. It is cache class by that same contract, and reader
# round 11 is where that was finally taken seriously: what is left in here now
# is the residency handshake's two files and the powered-off face, all three of
# which are about a running process or are a re-render, and losing any of them
# to a p1 rebuild costs nothing a reader would notice.
state="${LIBRA2_STATE_DIR:-/var/lib/libra2/reader}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

# And the durable one, which the launcher sets ONLY when the card is mounted
# (docs/apps.md section 4). Every position, note, highlight, setting and the
# reading record live here. With no such variable the binary falls back to the
# state directory above and says so twice; this wrapper only has to know where
# to look for the last book read.
data="${LIBRA2_DATA_DIR:-}"

# THE LAST BOOK READ, out of face.conf, and the reason this is here at all.
#
# Tapping the Reader tile with no book named used to exit 2 into a log, so what
# a reader saw was the "Opening Reader" card and then My Apps again - which
# reads as a crash. The reader writes face.conf every time it opens or closes a
# book, for the launcher's sleep and Home faces, and its `path=` is the book it
# was last in. So the tile opens that, which is what the Home row's own
# continue-reading does and is what a person tapping a reader with no browser
# in it means. LIBRA2_OPEN_FROM is home, because a tile is not My Library.
last_book() {
	for dir in "${data}" "${state}"; do
		[ -n "${dir}" ] || continue
		[ -f "${dir}/face.conf" ] || continue
		sed -n 's/^path=//p' "${dir}/face.conf" | head -1
		return 0
	done
	return 0
}

# Where the books are, from the contract. This reader has no browser of its
# own yet, so a tile launch with no last book has nothing to open and says so
# here rather than leaving the binary to explain it: the message a person can
# act on is "tap a book", and the books are in this folder. Exit 2 is the
# contract's "nothing to open", and the launcher puts a sentence in the band
# rather than treating it as a failure.
books="${LIBRA2_BOOKS_DIR:-/mnt/onboard/books}"
if [ -z "${LIBRA2_OPEN:-}" ]; then
	last="$(last_book)"
	if [ -n "${last}" ] && [ -f "${last}" ]; then
		say "no book was named, so this opens the last one read: ${last}"
		LIBRA2_OPEN="${last}"
		LIBRA2_OPEN_FROM=home
		export LIBRA2_OPEN LIBRA2_OPEN_FROM
	else
		if [ -n "${last}" ]; then
			say "the last book read was ${last}, which is not there any more"
		fi
		say "no book was named, so there is nothing to open"
		say "tap a book in My Library: this reader has no file browser of its own yet"
		say "the books folder is ${books}"
		exit 2
	fi
fi

# Checked here as well as in the binary, and the duplication is deliberate: the
# listing the reader tapped can be a minute old on a panel that holds its last
# frame with no power, and a card can be pulled between the listing and the
# tap. The binary says the same thing again because it can also be started by
# hand, by tools/page-turn-probe.sh, with no wrapper in front of it.
[ -f "${LIBRA2_OPEN}" ] ||
	fail "${LIBRA2_OPEN} is not there any more, so there is nothing to open"

say "opening ${LIBRA2_OPEN}"

# exec, so there is no shell left holding the framebuffer open behind the
# binary. That matters more here than it looks: the driver's explicit-update
# latch releases when the LAST opener of /dev/fb0 closes it, and a wrapper
# waiting on a child is one more process in the way of the launcher getting a
# panel it can drive (mainline/src/libra2-launcher2/src/panel.rs has the field
# measurement of exactly that failure).
cd "${app}" || fail "cannot cd into ${app}"
exec "${reader}"

#!/bin/sh
#
# libra2-calculator-launch.sh - run the Calculator under the app contract.
# Round 41a (docs/round-41a-calculator.md; the contract is docs/apps.md
# sections 1 and 4).
#
# It is the Files app's wrapper with two lines taken out, and for the same
# reason: this binary is ours. It is static, it takes the panel and the input
# nodes out of the environment the launcher already sets, it writes nothing at
# all, and it exits 0 when the reader leaves.
#
# WHAT IT DOES NOT DO, and each is a decision:
#
#   No restart loop. The contract's rule is that the reader is never trapped
#   outside the launcher, and exiting satisfies it: the launcher logs the code,
#   rescans and redraws.
#
#   No sleep hook. This app does not own the power key: it draws a pad and
#   waits, so libra2-powerd's idle clock and short press are the daemon's
#   throughout, which is what docs/apps.md section 4 grants an app that does
#   NOT take the hook. Nothing here opens the power-key node.
#
#   No drawing. Not one line through fbink, ever, for the reason docs/apps.md
#   section 4 states at length: fbink writes in the framebuffer's native
#   landscape and latches the driver's explicit-update mode. The binary owns
#   the panel and is the only thing that touches it.
#
#   No card, and no check for one. The Files app tests /proc/mounts because it
#   is ABOUT the card; this app never touches it. A calculator that would not
#   open because a card was out would be a calculator with an invented
#   dependency.
#
#   No state directory of its own to keep. This app remembers nothing between
#   sittings - not the display and not the memory - and the reason is in the
#   binary's own header: a sum is a thing you finish, and a calculator that
#   opened holding somebody's shopping bill from Tuesday is one you have to
#   clear before you can use it.
#
# POSIX sh, busybox-clean, and tests/10-shellcheck.sh holds it to that.

app="${LIBRA2_APP_DIR:-$(pwd)}"
calculator="${app}/libra2-calculator"

say() {
	printf 'libra2-calculator-launch: %s\n' "$*"
	logger -t libra2-calculator-launch "$*" 2>/dev/null || true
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

[ -x "${calculator}" ] ||
	fail "no calculator binary at ${calculator}: the image was built without out/calculator (run ./mainline/build-calculator.sh, then ./mainline/mkp1.sh)"

# The contract's own state directory, made before the binary starts because the
# contract says the launcher makes it and an app started by hand has no
# launcher to have made it. Nothing is written into it today and nothing is
# read out of it; it exists because the contract promises every app one.
state="${LIBRA2_STATE_DIR:-/var/lib/libra2/calculator}"
mkdir -p "${state}" 2>/dev/null || say "WARNING: could not make ${state}"

# exec, so there is no shell left holding the framebuffer open behind the
# binary. That matters more than it looks: the driver's explicit-update latch
# releases when the LAST opener of /dev/fb0 closes it, and a wrapper waiting on
# a child is one more process in the way of the launcher getting a panel it can
# drive.
cd "${app}" || fail "cannot cd into ${app}"
exec "${calculator}"

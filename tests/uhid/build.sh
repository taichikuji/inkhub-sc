#!/usr/bin/env bash
#
# Build uhid-turner, round 34a's page turner that is not there.
#
# TWO TARGETS, AND ONLY ONE OF THEM IS USEFUL ON A DEVICE:
#
#   build.sh [REPO] [OUTDIR]        the build host's own compiler, which is
#                                   what tests/53c-page-turner-uhid.sh uses to
#                                   prove the source compiles clean. The
#                                   binary it produces cannot create a page
#                                   turner on this machine and is not meant to.
#   build.sh --arm [REPO] [OUTDIR]  arm-linux-gnueabihf, static, which is the
#                                   binary Fable copies to the device.
#
# IT IS NOT IN THE IMAGE, deliberately. scripts/in-container/build-p1-image.sh
# does not know about it and must not: a tool that can invent key presses is
# not something to leave lying about on a reader's device, and this one exists
# only because the round that added page-turner support had no clip-on remote
# to prove itself against. It is copied to the device for a bench run and
# deleted afterwards.
#
# -Werror here and not in the image build, for tests/input/build.sh's reason:
# a warning from a cross toolchain we do not control must not break an image,
# and a warning in this code on this compiler is a bug to fix now.
#
# Prints the binary path on stdout.
set -euo pipefail

arm=0
if [ "${1:-}" = "--arm" ]; then
	arm=1
	shift
fi

repo="${1:-/repo}"
out="${2:-/tmp/libra2-uhid-test}"
src="${repo}/tests/uhid/uhid-turner.c"

[ -f "${src}" ] || {
	echo "build.sh: no uhid-turner source at ${src}" >&2
	exit 1
}

mkdir -p "${out}"

if [ "${arm}" -eq 1 ]; then
	# Static, because the device's rootfs has no dynamic loader at all: a
	# dynamically linked binary there is not a slower binary, it is one
	# that cannot start. The same flags build-p1-image.sh gives
	# libra2-input.
	"${CC_ARM:-arm-linux-gnueabihf-gcc}" \
		-std=gnu99 -Wall -Wextra -Werror -O2 -static \
		-o "${out}/uhid-turner" \
		"${src}" >&2
else
	"${CC:-cc}" \
		-std=gnu99 -Wall -Wextra -Werror -O1 -g \
		-o "${out}/uhid-turner" \
		"${src}" >&2
fi

printf '%s\n' "${out}/uhid-turner"

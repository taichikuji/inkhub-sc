#!/usr/bin/env bash
#
# Build libra2-input for the BUILD HOST - the same single source file the
# p1 image cross-compiles (scripts/in-container/build-p1-image.sh), built
# here with the bench compiler so tests/43-input-helper.sh can drive its
# decode logic with synthetic event streams. Same philosophy as
# tests/powerd/build.sh: what is tested is what ships, or the test is
# about a copy.
#
# -Werror here and not in the image build, for the same reason powerd
# does it: a warning from a cross toolchain we do not control must not
# break the image, but a warning in this code on this compiler is a bug
# to fix now.
#
# usage: build.sh [REPO] [OUTDIR]; prints the binary path on stdout.
set -euo pipefail

repo="${1:-/repo}"
out="${2:-/tmp/libra2-input-test}"
src="${repo}/mainline/src/libra2-input/libra2-input.c"

[ -f "${src}" ] || {
	echo "build.sh: no libra2-input source at ${src}" >&2
	exit 1
}

mkdir -p "${out}"

"${CC:-cc}" \
	-std=gnu99 -Wall -Wextra -Werror -O1 -g \
	-o "${out}/libra2-input" \
	"${src}" >&2

printf '%s\n' "${out}/libra2-input"

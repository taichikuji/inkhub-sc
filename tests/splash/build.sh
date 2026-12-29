#!/usr/bin/env bash
#
# Build libra2-splash, and its unit test, for the BUILD HOST.
#
# The same single source file the p1 image cross-compiles
# (scripts/in-container/build-p1-image.sh), built here with the bench compiler
# so tests/36-splash.sh can drive it. Same philosophy as tests/input/build.sh
# and tests/powerd/build.sh: what is tested is what ships, or the test is about
# a copy.
#
# Two binaries come out:
#
#   libra2-splash   the whole tool, for the asset parsing and the refusals.
#   test_map        the same source with its main renamed away, plus a test
#                   main that checks the rotation arithmetic against fb.rs's
#                   own definition. That arithmetic is the one part of this
#                   program that cannot be checked by looking at the panel
#                   from here, so it is checked algebraically instead.
#
# -Werror here and not in the image build, for the reason powerd's builder
# gives: a warning from a cross toolchain we do not control must not break the
# image, but a warning in this code on this compiler is a bug to fix now.
#
# usage: build.sh [REPO] [OUTDIR]; prints the path of test_map on stdout.
set -euo pipefail

repo="${1:-/repo}"
out="${2:-/tmp/libra2-splash-test}"
src="${repo}/mainline/src/libra2-splash/libra2-splash.c"

[ -f "${src}" ] || {
	echo "build.sh: no libra2-splash source at ${src}" >&2
	exit 1
}

mkdir -p "${out}"

"${CC:-cc}" \
	-std=gnu99 -Wall -Wextra -Werror -O1 -g \
	-o "${out}/libra2-splash" \
	"${src}" >&2

# The unit test includes the source rather than linking it: everything it
# needs to reach is static, which is right for a single-file program and
# would be wrong to loosen for a test. -Dmain renames the tool's entry point
# out of the way; nothing else in the file collides.
"${CC:-cc}" \
	-std=gnu99 -Wall -Wextra -Werror -O1 -g \
	-Dmain=splash_tool_main \
	-I "${repo}/mainline/src/libra2-splash" \
	-o "${out}/test_map" \
	"${repo}/tests/splash/test_map.c" >&2

printf '%s\n' "${out}/test_map"

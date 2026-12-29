#!/usr/bin/env bash
#
# Build libra2-orientd, and its unit tests, for the BUILD HOST.
#
# The same source that goes into the ARM image, built here with the container's
# own compiler. Two binaries come out:
#
#   test_core       orientd_core.c + orientd_sysfs.c + the unit tests. The half
#                   with no I/O in it, exercised against gravity vectors and a
#                   fake /sys/bus/iio tree.
#   libra2-orientd  the whole daemon, poll loop and all.
#                   tests/62-orientd-daemon.sh drives it against a synthetic
#                   sysfs tree and a fifo standing in for /dev/uinput, which is
#                   as close to the device as a build host gets.
#
# usage: build.sh [REPO] [OUTDIR]
# prints the path of test_core on stdout; everything else goes to stderr.
set -euo pipefail

repo="${1:-/repo}"
out="${2:-/tmp/libra2-orientd-test}"
src="${repo}/br2-external/package/libra2-orientd/src"

[ -d "${src}" ] || {
	echo "build.sh: no orientd source at ${src}" >&2
	exit 1
}

mkdir -p "${out}"

# -Werror here and not in the package makefile on purpose: a warning from a
# cross toolchain we do not control must not be able to break the image, but a
# warning in this code, on this compiler, is a bug we can fix now.
"${CC:-cc}" \
	-std=gnu99 -Wall -Wextra -Werror -O1 -g \
	-I "${src}" \
	-o "${out}/test_core" \
	"${repo}/tests/orientd/test_core.c" \
	"${src}/orientd_core.c" \
	"${src}/orientd_sysfs.c" -lm >&2

"${CC:-cc}" \
	-std=gnu99 -Wall -Wextra -Werror -O1 -g \
	-DLIBRA2_ORIENTD_VERSION='"host-test"' \
	-I "${src}" \
	-o "${out}/libra2-orientd" \
	"${src}/orientd.c" \
	"${src}/orientd_core.c" \
	"${src}/orientd_sysfs.c" -lm >&2

printf '%s\n' "${out}/test_core"

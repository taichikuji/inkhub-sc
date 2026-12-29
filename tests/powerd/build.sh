#!/usr/bin/env bash
#
# Build libra2-powerd, and its unit tests, for the BUILD HOST.
#
# The same source that goes into the ARM image, built here with the container's
# own compiler. Two binaries come out:
#
#   test_core       powerd_core.c + powerd_sysfs.c + the unit tests. The half
#                   with no I/O in it, exercised against synthetic events and a
#                   fake sysfs tree.
#   libra2-powerd   the whole daemon, poll loop and all, including the three
#                   transparent-idle modules the Makefile has always linked
#                   in. They were missing from this list for as long as
#                   nothing called them, so the daemon built here and the
#                   daemon on the device were not the same program. tests/48-powerd-daemon.sh
#                   drives it through named pipes standing in for the evdev
#                   nodes, which is as close to the device as a build host gets.
#
# usage: build.sh [REPO] [OUTDIR]
# prints the path of test_core on stdout; everything else goes to stderr.
set -euo pipefail

repo="${1:-/repo}"
out="${2:-/tmp/libra2-powerd-test}"
src="${repo}/br2-external/package/libra2-powerd/src"

[ -d "${src}" ] || {
	echo "build.sh: no powerd source at ${src}" >&2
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
	"${repo}/tests/powerd/test_core.c" \
	"${src}/powerd_core.c" \
	"${src}/powerd_sysfs.c" >&2

"${CC:-cc}" \
	-std=gnu99 -Wall -Wextra -Werror -O1 -g \
	-DLIBRA2_POWERD_VERSION='"host-test"' \
	-I "${src}" \
	-o "${out}/libra2-powerd" \
	"${src}/powerd.c" \
	"${src}/powerd_core.c" \
	"${src}/powerd_sysfs.c" \
	"${src}/powerd_idle.c" \
	"${src}/powerd_idle_lock.c" \
	"${src}/powerd_idle_exec.c" >&2

"${CC:-cc}" -std=gnu99 -Wall -Wextra -Werror -O1 -g \
    -I "${src}" -o "${out}/test_deadline" \
    "${repo}/tests/powerd/test_deadline.c" \
    "${src}/powerd_core.c" "${src}/powerd_sysfs.c" \
    "${src}/powerd_idle.c" "${src}/powerd_idle_lock.c" \
    "${src}/powerd_idle_exec.c" >&2

printf '%s\n' "${out}/test_core"

"${CC:-cc}" -std=gnu99 -Wall -Wextra -Werror -O1 -g \
    -I "${src}" -o "${out}/test_idle" \
    "${repo}/tests/powerd/test_idle.c" "${src}/powerd_idle.c" >&2
"${CC:-cc}" -std=gnu99 -Wall -Wextra -Werror -O1 -g \
    -I "${src}" -o "${out}/test_idle_lock" \
    "${repo}/tests/powerd/test_idle_lock.c" "${src}/powerd_idle_lock.c" >&2
"${out}/test_idle" >&2
"${out}/test_idle_lock" >&2
"${CC:-cc}" -std=gnu99 -Wall -Wextra -Werror -O1 -g \
    -I "${src}" -o "${out}/test_idle_exec" \
    "${repo}/tests/powerd/test_idle_exec.c" "${src}/powerd_idle_exec.c" >&2
"${out}/test_idle_exec" >&2
"${CC:-cc}" -std=gnu99 -Wall -Wextra -Werror -O1 -g \
    -I "${src}" -o "${out}/test_transparent_clock" \
    "${repo}/tests/powerd/test_transparent_clock.c" "${src}/powerd_core.c" >&2
"${out}/test_transparent_clock" >&2

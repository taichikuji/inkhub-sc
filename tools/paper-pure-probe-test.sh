#!/bin/sh
# Run explicitly on a Linux build host. Never invokes the hardware inventory.
# CC selects one compiler executable; no remote access or deployment is used.
set -eu
source_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
test_dir=$(mktemp -d "${TMPDIR:-/tmp}/paper-pure-probe-test.XXXXXXXX")
trap 'rm -f "$test_dir/probe-test"; rmdir "$test_dir"' EXIT
trap 'exit 1' HUP INT TERM
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -O2 \
    -DPAPER_PURE_PROBE_TEST "$source_dir/paper-pure-probe.c" \
    -o "$test_dir/probe-test"
"$test_dir/probe-test"

#!/usr/bin/env bash
#
# tests/lib.sh - assertions shared by every test file. Sourced, never executed.
#
# Each test file prints a line per assertion and exits non-zero if any failed,
# so a failure names itself rather than needing the log read backwards.

TESTS_PASSED=0
TESTS_FAILED=0
TESTS_SKIPPED=0

# Used by every file that sources this one. The container mounts the repo at
# /repo; on a bare host, override from the environment (round 2c pass 2 made
# 57's compile check runnable outside the container, which is pointless if
# REPO cannot point at the checkout).
# shellcheck disable=SC2034
REPO="${REPO:-/repo}"
# shellcheck disable=SC2034
OUT="${OUT:-/out}"

pass() {
	TESTS_PASSED=$((TESTS_PASSED + 1))
	printf '    ok    %s\n' "$*"
}

fail() {
	TESTS_FAILED=$((TESTS_FAILED + 1))
	printf '    FAIL  %s\n' "$*"
}

skip() {
	TESTS_SKIPPED=$((TESTS_SKIPPED + 1))
	printf '    SKIP  %s\n' "$*"
}

heading() {
	printf '\n  %s\n' "$*"
}

finish() {
	printf '\n  %s: %d passed, %d failed, %d skipped\n' \
		"$(basename "$0")" "${TESTS_PASSED}" "${TESTS_FAILED}" "${TESTS_SKIPPED}"
	[ "${TESTS_FAILED}" -eq 0 ]
}

# assert_eq NAME EXPECTED ACTUAL
assert_eq() {
	if [ "$2" = "$3" ]; then
		pass "$1"
	else
		fail "$1: expected '$2', got '$3'"
	fi
}

# assert_ne NAME NOT_EXPECTED ACTUAL
assert_ne() {
	if [ "$2" != "$3" ]; then
		pass "$1"
	else
		fail "$1: did not expect '$2'"
	fi
}

# ---------------------------------------------------------------------------
# Writing a new assertion? Never end a pipeline with `grep -q`.
#
# Every test file runs under `set -uo pipefail`. `grep -q` exits the instant it
# matches, so the command upstream can be killed by SIGPIPE with writes still
# pending. It exits 141, pipefail makes 141 the pipeline's status, and
#
#     if producer | grep -q PATTERN; then ... else ... fi
#
# takes the ELSE branch with the pattern sitting right there in the input.
# Written as `if ...; then fail; else pass; fi` that is an assertion which
# certifies the very bug it exists to catch, and says nothing while doing it.
#
# Measured on the build container, needle on an early line, 200 runs per size:
# with under 64 KiB still to write after the match it never fired; at 64 KiB,
# the pipe capacity, it fired 99 times in 200; above that, every single run.
# But size is not the whole story, because a slow producer lets grep overtake
# it well inside the buffer: `busybox --list | grep -qx` on an early applet is
# 1,673 bytes of output and still returned 141 in 21 of 600 runs, and the dtc
# pipeline in DEVIATIONS 208 flaked 6 in 25 on 8.6 KiB. Assume any of them can.
#
# Write one of these instead, in order of preference:
#
#     grep -q PATTERN FILE                      # no pipeline at all
#     out="$(producer)"                         # then assert_contains, or
#     case "${out}" in *needle*) ... esac       # `case` for a plain substring
#     grep -qE PATTERN <<<"${out}"              # a herestring when you need an ERE
#     [ -n "$(find ... -name X)" ]              # not `find ... | grep -q .`
#
# When the producer is itself the thing under test, take its status and its
# output separately rather than flattening both into one pipeline status.
#
# There is no shellcheck diagnostic for this shape, so this note is the only
# guard. The full audit and its measurements: DEVIATIONS 208, 210.
# ---------------------------------------------------------------------------

# assert_contains NAME HAYSTACK NEEDLE
assert_contains() {
	case "$2" in
	*"$3"*) pass "$1" ;;
	*) fail "$1: '$3' not found in: $(printf '%s' "$2" | head -c 200)" ;;
	esac
}

# assert_not_contains NAME HAYSTACK NEEDLE
assert_not_contains() {
	case "$2" in
	*"$3"*) fail "$1: '$3' should not appear" ;;
	*) pass "$1" ;;
	esac
}

# assert_file NAME PATH
assert_file() {
	if [ -f "$2" ]; then
		pass "$1"
	else
		fail "$1: no such file: $2"
	fi
}

# assert_ok NAME CMD...  - the command must succeed
assert_ok() {
	local name="$1"
	shift
	if "$@" >/dev/null 2>&1; then
		pass "${name}"
	else
		fail "${name}: command failed: $*"
	fi
}

# assert_refuses NAME CMD... - the command must fail
assert_refuses() {
	local name="$1"
	shift
	if "$@" >/dev/null 2>&1; then
		fail "${name}: command succeeded but should have refused: $*"
	else
		pass "${name}"
	fi
}

# hex_at FILE OFFSET COUNT - print COUNT bytes at OFFSET as lowercase hex.
#
# -v matters. Without it od collapses any run of identical 16 byte lines to a
# single "*", so a long stretch of padding comes back as "00...00*" and an
# assertion about it compares two different things without saying so.
hex_at() {
	dd if="$1" bs=1 skip="$2" count="$3" 2>/dev/null | od -An -v -tx1 |
		tr -d ' \n'
}

# str_at FILE OFFSET COUNT - print COUNT printable bytes at OFFSET.
#
# ' -~' rather than '[:print:]', to match pf_read_string in
# installer/preflight.sh exactly. Kobo's busybox 1.31 tr emits nothing at all
# for the [:print:] class, so the production helper cannot use it, and a test
# helper that filtered differently could pass against bytes the device would
# handle differently.
str_at() {
	dd if="$1" bs=1 skip="$2" count="$3" 2>/dev/null | tr -cd ' -~'
}

# le32_at FILE OFFSET - read a little endian uint32 as a decimal number.
le32_at() {
	python3 -c "
import struct,sys
with open(sys.argv[1],'rb') as f:
    f.seek(int(sys.argv[2]))
    print(struct.unpack('<I', f.read(4))[0])
" "$1" "$2"
}

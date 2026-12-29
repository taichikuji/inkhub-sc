#!/usr/bin/env bash
#
# Runs INSIDE the container. Executes the test files matching the glob it is
# given and reports a single summary.
#
# usage: run-tests.sh '<glob>'
set -uo pipefail

glob="${1:?usage: run-tests.sh '<glob>'}"

total_pass=0
total_fail=0
total_skip=0
failed_files=()

mapfile -t files < <(find /repo/tests -maxdepth 1 -type f -name "${glob}" | sort)

if [ "${#files[@]}" -eq 0 ]; then
	printf 'run-tests: no test files matched %s\n' "${glob}" >&2
	exit 1
fi

for f in "${files[@]}"; do
	printf '\n=== %s ===\n' "$(basename "${f}")"
	out="$(bash "${f}" 2>&1)"
	status=$?
	printf '%s\n' "${out}"

	line="$(printf '%s\n' "${out}" | tail -n 2 | grep -E '[0-9]+ passed, [0-9]+ failed, [0-9]+ skipped' || true)"
	if [ -n "${line}" ]; then
		p="$(sed -E 's/.* ([0-9]+) passed.*/\1/' <<<"${line}")"
		fl="$(sed -E 's/.*, ([0-9]+) failed.*/\1/' <<<"${line}")"
		s="$(sed -E 's/.*, ([0-9]+) skipped.*/\1/' <<<"${line}")"
		total_pass=$((total_pass + p))
		total_fail=$((total_fail + fl))
		total_skip=$((total_skip + s))
	elif [ "${status}" -ne 0 ]; then
		total_fail=$((total_fail + 1))
	fi

	[ "${status}" -eq 0 ] || failed_files+=("$(basename "${f}")")
done

printf '\n========================================\n'
printf 'total: %d passed, %d failed, %d skipped\n' \
	"${total_pass}" "${total_fail}" "${total_skip}"

if [ "${#failed_files[@]}" -gt 0 ]; then
	printf 'failing files: %s\n' "${failed_files[*]}"
	exit 1
fi
exit 0

#!/usr/bin/env bash
#
# Every shell script in the repository must pass shellcheck, including the ones
# with no .sh suffix: the init scripts are where a typo costs a boot.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

heading "shellcheck"

# SC1091 is "cannot follow a sourced file". Everything sourced here is either
# in a Docker volume or on the device, so it is never followable from a static
# check. The scripts carry per-file directives for anything else.
excludes="SC1091"

mapfile -t scripts < <(
	find "${REPO}" \
		-path "${REPO}/out" -prune -o \
		-path "${REPO}/vendor" -prune -o \
		-path "${REPO}/.git" -prune -o \
		-type f -print |
		while read -r f; do
			case "${f}" in
			*.sh) echo "${f}" ;;
			*.patch | *.md | *.conf | *.fragment) : ;;
			*)
				# Anything with a shell shebang counts, suffix or not.
				#
				# Read into a variable and feed grep a herestring
				# rather than a pipe. Under `set -o pipefail` a
				# `producer | grep -q` reports 141 when grep
				# matches and exits while the producer still has
				# writes pending (DEVIATIONS 208/210). Here that
				# would SILENTLY drop a script from the lint list
				# through the `&&`, the one failure this file
				# cannot afford, because nothing downstream would
				# ever say so. No pipeline, no such status.
				#
				# tr strips NULs: this walks binaries too, and a
				# raw command substitution would warn "ignored
				# null byte in input" on every one of them. tr
				# also reads to EOF, so unlike grep -q it can
				# never leave head writing into a closed pipe.
				shebang="$(head -c 40 "${f}" 2>/dev/null | tr -d '\0')"
				if grep -qE '^#!(/usr/bin/env |/bin/)(ba)?sh' \
					<<<"${shebang}"; then
					echo "${f}"
				fi
				;;
			esac
		done | sort
)

[ "${#scripts[@]}" -gt 0 ] || fail "found no shell scripts to check"

for s in "${scripts[@]}"; do
	rel="${s#"${REPO}"/}"
	if out="$(shellcheck --exclude="${excludes}" "${s}" 2>&1)"; then
		pass "shellcheck ${rel}"
	else
		fail "shellcheck ${rel}"
		printf '%s\n' "${out}" | sed 's/^/          /'
	fi
done

finish

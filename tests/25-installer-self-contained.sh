#!/usr/bin/env bash
#
# Stage 2 of the installer overwrites the partition that its own PATH points
# at. Every command it runs therefore has to come out of the tmpfs staging
# directory, and "therefore" is not good enough: this file reads the script and
# checks it, command word by command word.
#
# The defect this exists for, from the device's own /mnt/onboard/flash2.log:
# the dd finished ("256+0 records out", "written") and the script then died on
#
#     tr: not found
#     wc: not found          (installer/preflight.sh line 43)
#     cut: not found
#     sha256sum: not found   (installer/flash-rootfs.sh line 412)
#
# so it never verified the write and never rebooted, and the device was left
# with no working SSH auth to log back in with. It had to be power-cycled blind.
#
# tests/sh-command-words.py does the reading. It reports anything it cannot
# classify rather than dropping it, and this file fails if that list is not
# empty, so a construct the lint does not understand cannot hide a command.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

installer="${REPO}/installer/flash-rootfs.sh"
preflight="${REPO}/installer/preflight.sh"
words="${REPO}/tests/sh-command-words.py"

# The scope: stage 2's own function, everything it calls, the top level
# statements that run before stage 2 dispatches, and the whole of preflight.sh,
# which stage 2 sources in its entirety.
scope() {
	python3 "${words}" \
		--root stage2_main \
		--root-toplevel "${installer}" --stop-at stage2_main \
		--root-all "${preflight}" \
		--show "$1" \
		"${installer}" "${preflight}"
}

# Builtins of any shell that can run this script. None of them runs a file, so
# none of them can be lost with the rootfs. Deliberately short: busybox has an
# applet for echo, printf, test, [, true, false, pwd, kill and sleep, so those
# are staged rather than assumed to be builtins.
BUILTINS="
. : break cd command continue eval exec exit export getopts hash local read
readonly return set shift times trap type ulimit umask unset wait
"

in_list() {
	needle="$1"
	shift
	for item in "$@"; do
		[ "${item}" = "${needle}" ] && return 0
	done
	return 1
}

heading "the lint reads the script the way the shell does"

assert_file "sh-command-words.py exists" "${words}"

mapfile -t commands < <(scope commands)
mapfile -t ignored < <(scope ignored)
mapfile -t absolute < <(scope absolute)
mapfile -t reachable < <(scope calls)

if [ "${#commands[@]}" -gt 20 ]; then
	pass "found ${#commands[@]} command words in stage 2's reach"
else
	fail "found only ${#commands[@]} command words: the lint is not seeing the script"
fi

if in_list stage2_main "${reachable[@]}"; then
	pass "stage2_main is in scope"
else
	fail "stage2_main is not in scope: the lint is pointed at the wrong thing"
fi

# The four commands the field failure named, plus the dd that had already
# succeeded by then. If the lint stops finding these it has stopped working.
for c in sha256sum tr wc cut dd; do
	if in_list "${c}" "${commands[@]}"; then
		pass "the lint sees ${c}, which is one of the commands that died in the field"
	else
		fail "the lint does not see ${c}: it would not have caught the defect it exists for"
	fi
done

if [ "${#ignored[@]}" -eq 0 ]; then
	pass "nothing in command position went unclassified"
else
	fail "the lint could not classify: ${ignored[*]} - it may be hiding a command"
fi

heading "every command stage 2 can run is staged from busybox"

applets="$(sed -n 's/^STAGE2_APPLETS="\(.*\)"$/\1/p' "${installer}")"
optional="$(sed -n 's/^STAGE2_APPLETS_OPTIONAL="\(.*\)"$/\1/p' "${installer}")"

if [ -n "${applets}" ]; then
	pass "flash-rootfs.sh declares STAGE2_APPLETS"
else
	fail "flash-rootfs.sh declares no STAGE2_APPLETS list"
fi

# shellcheck disable=SC2206  # deliberate word split of a declared list
staged=(${applets} ${optional} ${BUILTINS})

unstaged=()
for c in "${commands[@]}"; do
	in_list "${c}" "${staged[@]}" || unstaged+=("${c}")
done

if [ "${#unstaged[@]}" -eq 0 ]; then
	pass "all ${#commands[@]} of them are staged applets or shell builtins"
else
	fail "stage 2 would resolve these through PATH onto the overwritten rootfs: ${unstaged[*]}"
fi

# The other direction, so the list cannot quietly fill up with applets nothing
# uses: every declared applet is either used, or one of the few staged on
# purpose for a path the current code does not take.
DELIBERATE_EXTRAS=(reboot test umount)
unused=()
for a in ${applets}; do
	in_list "${a}" "${commands[@]}" && continue
	in_list "${a}" "${DELIBERATE_EXTRAS[@]}" && continue
	unused+=("${a}")
done
if [ "${#unused[@]}" -eq 0 ]; then
	pass "no applet is staged that nothing accounts for"
else
	fail "staged but unused and undeclared as deliberate: ${unused[*]}"
fi

heading "commands given as a path point into the staging directory"

if [ "${#absolute[@]}" -gt 0 ]; then
	pass "stage 2 runs ${#absolute[@]} commands by absolute path"
else
	fail "no absolute command words found: the lint is not seeing them"
fi
for a in "${absolute[@]}"; do
	# shellcheck disable=SC2016  # matching literal script text, not expanding it
	case "${a}" in
	'"${STAGE_DIR}'/*) pass "runs ${a} out of the staging directory" ;;
	*) fail "stage 2 runs ${a}, which is not under \${STAGE_DIR}" ;;
	esac
done

heading "stage 2 replaces PATH rather than trusting it"

src="$(cat "${installer}")"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "PATH is set to the staging directory" "${src}" 'PATH="${STAGE_DIR}/bin"'
assert_contains "and exported to what it runs" "${src}" "export PATH"
assert_contains "stage 2 asserts its own self-containment" "${src}" "assert_self_contained"
assert_contains "and it refuses rather than warns" "${src}" \
	"stage 2 is not self-contained"

# Order matters more than presence: the assertion is only free to abort while
# userspace is still up and nothing has been written.
body="$(sed -n '/^stage2_main()/,/^}/p' "${installer}")"
at_assert="$(grep -n 'assert_self_contained' <<<"${body}" | head -1 | cut -d: -f1)"
for later in start_rescue_ssh make_target_readonly write_image; do
	at_later="$(grep -n "${later}" <<<"${body}" | head -1 | cut -d: -f1)"
	if [ -n "${at_assert}" ] && [ -n "${at_later}" ] && [ "${at_assert}" -lt "${at_later}" ]; then
		pass "the assertion runs before ${later}"
	else
		fail "the assertion does not run before ${later}"
	fi
done

heading "the applet links are proved against the busybox that is staged"

# A symlink named sha256sum pointing at a busybox with no sha256sum applet is a
# command that exists right up to the moment it is needed.
assert_contains "staging asks busybox what applets it has" "${src}" 'busybox" --list'
assert_contains "and refuses if it cannot ask" "${src}" "does not answer --list"
assert_contains "a missing required applet stops the flash" "${src}" \
	"the staged busybox has no applet for"

heading "the reboot is reached through the staging directory too"

# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "reboot is called by absolute staged path" "${src}" \
	'"${STAGE_DIR}/bin/reboot" -f'
if grep -qE '^[[:space:]]*reboot([[:space:]]|$)' "${installer}"; then
	fail "a bare 'reboot' would resolve through PATH to the overwritten partition"
else
	pass "no bare reboot that would resolve through PATH"
fi

finish

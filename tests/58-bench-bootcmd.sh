#!/usr/bin/env bash
#
# The bench validation of the phase 2 boot command
# (scripts/in-container/bench-bootcmd.sh). This device has no working fastboot
# recovery that anyone has demonstrated, so the boot command gets executed in
# an emulator, by a U-Boot built from Kobo's own tree, before it is written.
#
# These assertions read the transcript that run produced. They are about what
# was actually observed, not about what the script intended to do.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/phase2.conf
. "${REPO}/mainline/phase2/phase2.conf"

bench="${OUT}/phase2/bench"
strict="${LIBRA2_STRICT:-0}"

heading "the bench ran"

if [ ! -f "${bench}/transcript.txt" ]; then
	if [ "${strict}" -eq 1 ]; then
		fail "no bench transcript: run ./mainline/phase2.sh bench (--strict)"
	else
		skip "no bench transcript: run ./mainline/phase2.sh bench"
	fi
	finish
	exit
fi

t="$(cat "${bench}/transcript.txt")"

# U-Boot echoes each command it is given back to the console, so a marker can
# appear in the transcript as part of a "=> setenv ..." line without ever
# having been executed. Every "this must not have run" assertion below is made
# against the OUTPUT only, with the echoed command lines stripped out.
# The console emits CR LF, so every line starts with a stray carriage return
# and an anchored match for the prompt would never fire without stripping it.
output_only="$(printf '%s\n' "${t}" | tr -d '\r' | grep -v '^=> ')"
assert_file "the provenance record" "${bench}/PROVENANCE.txt"
assert_file "the command script that was fed in" "${bench}/commands.txt"

assert_contains "it was Kobo's U-Boot, not some other one" "${t}" "U-Boot 2016.03"
assert_contains "on the emulated i.MX6" "${t}" "Board: SABRE Lite"
assert_contains "and it reached its command prompt" "${t}" "BENCH-PROMPT-REACHED"

heading "hush parses the whole command list before running any of it"

# This is the load-bearing one. The negative control is a string whose FIRST
# command is an echo and whose LAST token is a stray "fi". If hush parsed
# incrementally, the echo would run and then the parse would fail. It does not
# run, so a string that begins executing at all has already parsed completely,
# which is what lets the real string below be trusted even though the emulator
# cannot finish it.
assert_contains "the negative control was rejected" "${t}" "syntax error"
assert_not_contains "and nothing in it executed first" "${output_only}" \
	"NEGATIVE-SHOULD-NOT-RUN"

heading "the flag branch, executed"

assert_contains "the taken branch ran the consume step" "${t}" "TWIN-CONSUMED-FLAG"
assert_contains "and then fell through" "${t}" "TWIN-FELL-THROUGH"
# mw.l wrote the token, itest.l matched it, mw.l cleared it, md.l read back 0.
assert_contains "the token really was cleared in memory" "${t}" "12000000: 00000000"

heading "the flag branch, not taken"

assert_contains "the missed case still fell through" "${t}" "BENCH-TWIN-MISSED-END"
assert_not_contains "and did not run the experiment" "${output_only}" \
	"TWIN-SHOULD-NOT-RUN"

heading "source refuses anything that is not a valid image"

# The fall-through depends on this: a truncated or corrupt boot.scr must be
# rejected by the bootloader rather than half-executed (cmd/source.c:54-71).
assert_contains "source rejected sixteen zero bytes" "${t}" "Wrong image format"

heading "every command the boot command names exists"

# Matched with `case` on the transcript rather than `printf | grep -q`. Both
# assertions here are the silent direction: a 141 takes the else branch and
# announces that every command exists and that the transcript is clean, which
# is the answer they would give for a transcript full of failures. The
# transcript is a few KB today and grows with the bench (tests/lib.sh,
# DEVIATIONS 208/210).
for c in mmc itest mw fatload source bootz setenv printenv run echo test; do
	case "${t}" in
	*"Unknown command '${c}'"*) fail "${c} does not exist in this U-Boot" ;;
	*) pass "${c} exists" ;;
	esac
done
# Nothing at all should have come back unknown; a dropped serial character
# would show up here and would make the rest of the transcript untrustworthy.
case "${t}" in
*"Unknown command"*)
	fail "the transcript contains an unknown command: $(grep -m1 'Unknown command' <<<"${t}")"
	;;
*)
	pass "no unknown commands anywhere in the transcript"
	;;
esac

heading "the real string, stored and read back"

bootcmd="${PHASE2_BOOTCMD_PROLOGUE}${PHASE2_STOCK_BOOTCMD}"

assert_contains "the string under test was the one phase2.conf defines" \
	"${t}" "setenv bootcmd '${bootcmd}'"
# printenv echoes what U-Boot actually stored, so this proves the round trip
# through the environment, trailing space included.
assert_contains "printenv gave it back verbatim" "${t}" "bootcmd=${bootcmd}"
assert_contains "and it was run" "${t}" "BENCH-REAL-RUN"

# It stops at the first mmc command, because qemu's eSDHC is not reachable by
# this U-Boot at all. That is expected and documented; what matters is that no
# syntax error appeared when it was run.
real_section="$(printf '%s\n' "${t}" | sed -n '/BENCH-REAL-RUN/,$p')"
assert_not_contains "no syntax error when the real string ran" "${real_section}" "syntax error"
assert_not_contains "and no unknown command either" "${real_section}" "Unknown command"

heading "the bench build is honest about what it changed"

prov="$(cat "${bench}/PROVENANCE.txt")"
assert_contains "it names the bench patch" "${prov}" "0001-bench-make-the-sabrelite-target-run-under-qemu.patch"
assert_contains "it names the link stubs" "${prov}" "bench_stubs.c"
assert_contains "it records the emulator version" "${prov}" "QEMU"

# If a stub is ever actually executed on the parser path, the transcript says
# so, and the only one that should ever fire is the one main_loop calls after
# autoboot gives up.
stub_lines="$(printf '%s\n' "${t}" | grep -c 'bench stub:' || true)"
if [ "${stub_lines}" -le 1 ]; then
	pass "at most one bench stub fired (main_loop's, as expected)"
else
	fail "${stub_lines} bench stub calls in the transcript; the build is doing more than parsing"
fi

finish

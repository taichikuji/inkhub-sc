#!/usr/bin/env bash
#
# Runs INSIDE the vendor build container (docker/Dockerfile.vendor).
#
# Executes the phase-2 boot command under an emulated i.MX6, using a U-Boot
# built from KOBO'S OWN SOURCE TREE, before that command is written to a device
# that has no fastboot recovery path (docs/kernel-boot-experiments.md section 8
# item 3).
#
# What this can and cannot prove is stated plainly, because the difference
# matters:
#
#   CAN:  that hush parses the exact string; that it parses the WHOLE string
#         before executing any of it (so reaching execution proves the whole
#         string is syntactically valid); that every command named in it exists
#         in this tree's command table; that the control flow reaches both
#         branches; that "itest.l *addr", "mw.l" and "source" behave as the
#         plan assumes; and that the stock fall-through suffix runs and returns
#         to the prompt when the experiment path fails.
#
#   CANNOT: that "mmc read", "mmc write" and "fatload" succeed against the real
#         card. QEMU's eSDHC model is not reachable by this U-Boot at all
#         ("mmc dev 0" never returns), so those three are proven to exist and
#         to dispatch, and are executed only in the structural twin below.
#
# The board is the SABRE Lite, because it is the only i.MX6 QEMU emulates. Our
# own u-boot.imx cannot be run instead: it is linked for the i.MX6SLL's DDR at
# 0x87800000, and QEMU's sabrelite has no RAM at that address. What is shared
# with the real target is what is being tested: common/cli_hush.c,
# common/command.c and every cmd/*.c in this tree.
set -euo pipefail

repo=/repo
src=/build/bench-src
work=/build/uboot-bench
out=/out/phase2/bench
bench="${repo}/mainline/bench"
vendor_src=/vendor/boot

# shellcheck source=mainline/phase2/phase2.conf
. "${repo}/mainline/phase2/phase2.conf"

die() {
	printf 'bench-bootcmd: error: %s\n' "$*" >&2
	exit 1
}

command -v qemu-system-arm >/dev/null 2>&1 ||
	die "qemu-system-arm is missing. Rebuild the vendor image: ./build.sh docker"
[ -d "${vendor_src}" ] || die "no U-Boot tree at ${vendor_src} - run ./fetch-sources.sh"

# ---------------------------------------------------------------------------
# build
# ---------------------------------------------------------------------------

if [ ! -f "${src}/.libra2-bench-patched" ] || [ "${LIBRA2_CLEAN:-0}" = "1" ]; then
	echo "==> copying Kobo's U-Boot tree into ${src}"
	rm -rf "${src}" "${work}"
	cp -a "${vendor_src}" "${src}"

	echo "==> applying the bench patch"
	patch -p1 --directory="${src}" --forward --silent \
		<"${bench}/0001-bench-make-the-sabrelite-target-run-under-qemu.patch" ||
		die "the bench patch did not apply"

	# Kobo patched three call sites in the generic parts of this tree to call
	# functions only their own board files define, so no other board target
	# links any more. mainline/bench/bench_stubs.c says the rest.
	echo "==> adding the link stubs"
	d="${src}/board/boundary/nitrogen6x"
	cp -f "${bench}/bench_stubs.c" "${d}/"
	grep -q bench_stubs "${d}/Makefile" ||
		printf 'obj-y += bench_stubs.o\n' >>"${d}/Makefile"

	: >"${src}/.libra2-bench-patched"
fi

if [ ! -f "${work}/u-boot" ] || [ "${LIBRA2_CLEAN:-0}" = "1" ]; then
	echo "==> building mx6qsabrelite_defconfig from Kobo's tree"
	mkdir -p "${work}"
	make -C "${src}" O="${work}" ARCH=arm CROSS_COMPILE=arm-linux-gnueabi- \
		mx6qsabrelite_defconfig >/dev/null
	make -C "${src}" O="${work}" ARCH=arm CROSS_COMPILE=arm-linux-gnueabi- \
		KCFLAGS="-fno-PIE" \
		HOSTCFLAGS="-Wall -O2 -fomit-frame-pointer -std=gnu89 -fcommon -Wno-error" \
		-j"$(nproc)" >"${work}/build.log" 2>&1 ||
		{
			tail -20 "${work}/build.log"
			die "the bench U-Boot did not build"
		}
fi
[ -f "${work}/u-boot" ] || die "no ${work}/u-boot after the build"

mkdir -p "${out}"

# ---------------------------------------------------------------------------
# the strings under test
# ---------------------------------------------------------------------------

bootcmd="${PHASE2_BOOTCMD_PROLOGUE}${PHASE2_STOCK_BOOTCMD}"

# Every ${...} from here down is a U-Boot variable reference that must reach
# U-Boot unexpanded, so these strings stay in single quotes on purpose.
# shellcheck disable=SC2016
#
# The structural twin. Identical nesting, identical expansions, identical
# itest/mw/source; only the three commands QEMU cannot execute are stood in
# for, and each stand-in is chosen to drive a specific branch.
#   FLAGREAD  true  -> pretend the flag sector was read
#   FLAGWRITE echo  -> show the consume step running, without a card
#   SCRIPTLOAD false-> the script is absent, so "source" is never reached
# shellcheck disable=SC2016
twin_taken='if true; then if itest.l *${loadaddr} == 0x4c425232; then mw.l ${loadaddr} 0 4;echo TWIN-CONSUMED-FLAG;if false; then source 0x82000000;fi;fi;fi;echo TWIN-FELL-THROUGH'
# shellcheck disable=SC2016
twin_missed='if true; then if itest.l *${loadaddr} == 0x4c425232; then echo TWIN-SHOULD-NOT-RUN;fi;fi;echo TWIN-FELL-THROUGH'

# A deliberate syntax error, late in an otherwise valid string, with an echo in
# front of it. If hush parses the whole list before running any of it, the echo
# must NOT appear. That is what turns "the real string reached execution" into
# "the real string parsed completely".
negative='echo NEGATIVE-SHOULD-NOT-RUN;if true; then echo x; fi; fi'

# ---------------------------------------------------------------------------
# drive it
# ---------------------------------------------------------------------------

cmds="${out}/commands.txt"
{
	printf '\n\n\n'
	echo 'echo BENCH-PROMPT-REACHED'

	echo '# --- every command the boot command names must exist ---'
	for c in mmc itest mw fatload source bootz setenv printenv run echo test; do
		printf 'echo BENCH-HELP-%s\nhelp %s\n' "${c}" "${c}"
	done

	echo '# --- negative control: hush parses before it executes ---'
	printf 'echo BENCH-NEGATIVE-START\n'
	printf 'setenv negcmd %s\n' "'${negative}'"
	printf 'run negcmd\n'
	printf 'echo BENCH-NEGATIVE-END\n'

	echo '# --- the structural twin, flag present ---'
	printf 'echo BENCH-TWIN-TAKEN-START\n'
	# shellcheck disable=SC2016
	printf 'mw.l ${loadaddr} 0x4c425232 1\n'
	printf 'setenv twin %s\n' "'${twin_taken}'"
	printf 'run twin\n'
	# shellcheck disable=SC2016
	printf 'md.l ${loadaddr} 1\n'
	printf 'echo BENCH-TWIN-TAKEN-END\n'

	echo '# --- the structural twin, flag absent ---'
	printf 'echo BENCH-TWIN-MISSED-START\n'
	# shellcheck disable=SC2016
	printf 'mw.l ${loadaddr} 0 1\n'
	printf 'setenv twin %s\n' "'${twin_missed}'"
	printf 'run twin\n'
	printf 'echo BENCH-TWIN-MISSED-END\n'

	echo '# --- source refuses anything without a valid image header ---'
	printf 'echo BENCH-SOURCE-START\n'
	printf 'mw.l 0x82000000 0 16\n'
	printf 'source 0x82000000\n'
	printf 'echo BENCH-SOURCE-END\n'

	echo '# --- the real string: store it, read it back, then run it ---'
	printf 'echo BENCH-REAL-STORE\n'
	printf 'setenv bootcmd %s\n' "'${bootcmd}'"
	printf 'printenv bootcmd\n'
	printf 'echo BENCH-REAL-RUN\n'
	printf 'run bootcmd\n'
	printf 'echo BENCH-REAL-RETURNED\n'
} >"${cmds}"

echo "==> running U-Boot under qemu-system-arm -M sabrelite"
transcript="${out}/transcript.txt"

# UART2 is nitrogen6x's console (CONFIG_MXC_UART_BASE = UART2_BASE), which is
# QEMU's second serial port. The run is bounded because the last step, the real
# string, is expected to stop at "mmc dev": see the header.
#
# The input is paced. Feeding the whole script at once loses characters: the
# emulated UART has no flow control and U-Boot's line editor drops what arrives
# while it is busy, which showed up in an earlier run as "cho" for "echo". A
# short sleep between lines costs a few seconds and removes the whole class of
# problem.
set +e
(
	while IFS= read -r line; do
		printf '%s\n' "${line}"
		sleep 0.08
	done <"${cmds}"
	# Nothing more to send: hold the pipe open until qemu is killed, so
	# U-Boot does not see EOF on its console and start guessing.
	sleep "${LIBRA2_BENCH_TIMEOUT:-75}"
) | timeout "${LIBRA2_BENCH_TIMEOUT:-75}" qemu-system-arm \
	-M sabrelite -m 1G -display none -no-reboot \
	-serial null -serial mon:stdio \
	-kernel "${work}/u-boot" >"${transcript}" 2>&1
set -e

{
	echo "u-boot:      $(sed -n 's/^U-Boot \(2[0-9.]*\).*/\1/p' "${transcript}" | head -1)"
	echo "tree:        Kobo GPL drop, board target mx6qsabrelite"
	echo "bench patch: mainline/bench/0001-bench-make-the-sabrelite-target-run-under-qemu.patch"
	echo "stubs:       mainline/bench/bench_stubs.c"
	echo "emulator:    $(qemu-system-arm --version | head -1)"
	echo "machine:     sabrelite (i.MX6Q), the only i.MX6 qemu emulates"
	echo "ran:         $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo ""
	echo "bootcmd under test:"
	echo "  ${bootcmd}"
} >"${out}/PROVENANCE.txt"

echo "==> transcript in ${transcript}"
grep -c . "${transcript}" >/dev/null || die "the transcript is empty"
echo "==> $(grep -c 'BENCH-' "${transcript}") bench markers in the transcript"

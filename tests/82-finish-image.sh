#!/usr/bin/env bash
#
# out/phase2/finish/: the finisher, the last step of a browser install.
#
# This is modelled on tests/76-live-image.sh, which asserts the same class of
# claim about a payload that writes nothing, and it is different in the one way
# that matters: THIS PAYLOAD WRITES. It writes the sector the loader checks on
# every boot to find the device tree, and it writes it on a stranger's device
# after a browser has overwritten their system partition. So the assertions
# here are not "nothing can write"; they are:
#
#   1. the header sector it builds is byte for byte the one
#      tools/ntx-bin-header.py builds, over the device tree this release
#      actually flies, and over the edges of the u32 size word;
#   2. it writes that sector ONLY when all three read-backs matched, proved by
#      driving the whole verification against a card this file builds and
#      mutating one byte of each slot in turn;
#   3. the write list is four items long and the scripts agree with it;
#   4. the two verdicts a reader sees are the words the round asked for, and
#      no line that reaches the glass talks like an engineer;
#   5. the image stays below the line the payloads that have booted respect;
#   6. tools/release.sh refuses a finisher built against another release's
#      artefacts, which is the failure that would tell a reader their
#      correctly written device did not match.
#
# Nothing here touches a device. The bench proof is the owner's: RAM-boot the
# finisher on the dev unit after a real browser install.
#
# Two kinds of assertion, in this order:
#   1. the payload's sources and its behaviour, driven, which run whether or
#      not the image has been built;
#   2. the built payload, read out of the artefacts. These skip without a
#      build (./mainline/phase2.sh finish), or fail under --strict.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/fastboot.conf
. "${REPO}/mainline/phase2/fastboot.conf"
# shellcheck source=mainline/phase2/finish.conf
. "${REPO}/mainline/phase2/finish.conf"
# The backup pass's own constants. This payload does not build anything from
# them; it reads ONE of them, the name of the checksum file the pass writes
# beside the Bluetooth pair, so that the finisher's copy of that name and the
# pass's cannot part company.
# shellcheck source=mainline/phase2/backup.conf
. "${REPO}/mainline/phase2/backup.conf"
# shellcheck source=layout.conf
. "${REPO}/layout.conf"

payload="${REPO}/mainline/phase2/finish"
gate_payload="${REPO}/mainline/phase2/wifi-test"
shipped="${REPO}/mainline/rootfs"
ntx_tool="${REPO}/tools/ntx-bin-header.py"
release_sh="${REPO}/tools/release.sh"
out="${OUT}/phase2/finish"
img="${out}/${FINISH_IMAGE_FILE}"
initramfs="${out}/${FINISH_INITRAMFS_FILE}"
mkcpio="${REPO}/tools/mkcpio.py"
strict="${LIBRA2_STRICT:-0}"

work="${TMPDIR:-/tmp}/libra2-finish-test"
rm -rf "${work}"
mkdir -p "${work}"
trap 'rm -rf "${work}"' EXIT

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1"
	else
		skip "$1"
	fi
}

size_of() { wc -c <"$1" | tr -d ' '; }

# The sectors this payload works on, derived here the same way the payload
# derives them, so a drift in layout.conf fails here rather than on glass.
KERNEL_SECTOR=$(( $((KERNEL_OFFSET)) / 512 ))
DTB_SECTOR=$(( $((DTB_OFFSET)) / 512 ))
DTB_HEADER_SECTOR=$((DTB_SECTOR - 1))
HWCONFIG_SECTOR=$(( $((HWCONFIG_OFFSET)) / 512 ))

# ---------------------------------------------------------------------------
heading "the payload's own sources"

for f in "${payload}/init" "${payload}/libra2-finish" "${payload}/ntx-header"; do
	assert_file "$(basename "${f}") is in the tree" "${f}"
	if [ -x "${f}" ]; then
		pass "$(basename "${f}") is executable"
	else
		fail "$(basename "${f}") is not executable"
	fi
done
assert_file "the constants are in the tree" "${REPO}/mainline/phase2/finish.conf"
assert_file "the builder is in the tree" "${REPO}/scripts/in-container/build-finish-image.sh"

# The gate is not forked. There is one implementation of "is this the board our
# device tree was derived from" in this project and this payload borrows it.
if [ -f "${payload}/hwcfg-gate" ]; then
	fail "there is a second hwcfg-gate in ${payload}: this payload must use the wifi test payload's gate, not a fork of it"
else
	pass "the finisher has no gate of its own to drift from the wifi test's"
fi
assert_file "the shared gate exists" "${gate_payload}/hwcfg-gate"

# The gate has to come first, asserted against /init's own text.
init_gate="$(grep -n 'FINISH_HWCFG_GATE' "${payload}/init" | grep -v '^[0-9]*:#' | tail -1 | cut -d: -f1)"
init_first="$(grep -n '^[^#]*\(S05libra2-usbgadget\|S30libra2-usbnet\|S50dropbear\|S20libra2-display\|libra2-finish$\)' "${payload}/init" | head -1 | cut -d: -f1)"
if [ -n "${init_gate}" ] && [ -n "${init_first}" ] && [ "${init_gate}" -lt "${init_first}" ]; then
	pass "/init runs the gate before it starts anything"
else
	fail "/init does not run the gate before it starts something"
fi

# ---------------------------------------------------------------------------
# The lifeline, which round 13 moved into userspace.
#
# CONFIG_USB_ETH is off (DEVIATIONS 359), so this kernel brings up no USB
# gadget by itself. usb0 does not exist until S05libra2-usbgadget has built it
# out of configfs and bound it to the controller, and S30libra2-usbnet is what
# puts an address on the interface that appears. This payload never hands over
# to rc.d, so the order in its own lifeline is the only order there is, and the
# wrong one is a device whose boot sector has just been written and which
# nobody can reach to find out how it went.
init_s05="$(grep -n '^[^#]*S05libra2-usbgadget' "${payload}/init" | head -1 | cut -d: -f1)"
init_s30="$(grep -n '^[^#]*S30libra2-usbnet' "${payload}/init" | head -1 | cut -d: -f1)"
if [ -n "${init_s05}" ]; then
	pass "/init starts S05libra2-usbgadget"
else
	fail "/init never starts S05libra2-usbgadget, so this payload writes the boot sector with no ssh on the cable"
fi
if [ -n "${init_s05}" ] && [ -n "${init_s30}" ] && [ "${init_s05}" -lt "${init_s30}" ]; then
	pass "and it starts it before S30libra2-usbnet"
else
	fail "/init configures the network before the gadget that provides it exists"
fi

# The finisher's gadget is the network and no drive, and one file says so. What
# this payload writes is on a list four items long; a drive onto the card it is
# in the middle of checking is not one of them.
gadget_conf="${REPO}/mainline/phase2/gadget.conf"
gadget_init="${shipped}/etc/init.d/S05libra2-usbgadget"
assert_file "the network-only drop-in is in the tree" "${gadget_conf}"
assert_file "and the shipped gadget builder it is read by" "${gadget_init}"
if grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}" 2>/dev/null; then
	pass "it empties USB_GADGET_STORAGE_FUNCTION, so no drive is offered"
else
	fail "${gadget_conf} does not empty USB_GADGET_STORAGE_FUNCTION: this payload would offer a computer a drive onto a card it is checking"
fi
if [ -f "${payload}/S05libra2-usbgadget" ]; then
	fail "there is a second gadget builder in ${payload}: this payload runs the shipped one, not a fork of it"
else
	pass "the finisher has no gadget builder of its own to drift from the shipped one"
fi

# It must never reboot. The manual power cycle is the step everywhere in this
# project, and a payload that reboots a device it has just written to takes
# away the one moment a person can read what it said.
reboots="$(grep -nE '(^|[;&|[:space:]])(reboot|halt|poweroff)([[:space:]]|$)' \
	"${payload}/init" "${payload}/libra2-finish" |
	grep -vE ':[0-9]+:[[:space:]]*#' | grep -v 'power-cycle' || true)"
if [ -z "${reboots}" ]; then
	pass "nothing in this payload reboots the device"
else
	fail "this payload reboots the device: ${reboots}"
fi

# The product name comes out of the one file that holds it (tests/36 enforces
# that repository wide; this is the local half, that the payload READS it).
if grep -q 'usr/share/libra2-linux/os-name' "${payload}/libra2-finish"; then
	pass "the finisher reads the product name out of the one file that holds it"
else
	fail "the finisher does not read the product name from os-name, so a rename would go stale"
fi

# ---------------------------------------------------------------------------
heading "finish.conf is plain KEY=VALUE and says where the payload writes"

assert_ok "finish.conf parses as sh" busybox sh -n "${REPO}/mainline/phase2/finish.conf"
for v in FINISH_IMAGE_NAME FINISH_IMAGE_FILE FINISH_INITRAMFS_FILE \
	FINISH_HWCFG_GATE FINISH_HWCFG_CONF FINISH_EXPECT_SYSPARTTYPE \
	FINISH_RAMDISK_ADDR FINISH_CEILING FINISH_RAMDISK_COMPRESSION \
	FINISH_CMDLINE FINISH_ROOTFS_MOUNT FINISH_REPORT_SUFFIX FINISH_REPORT \
	FINISH_PAYLOAD_CONF FINISH_DRAW_ROW_FIRST FINISH_DRAW_ROW_STEP \
	FINISH_FB_WAIT_SECONDS; do
	if [ -n "${!v:-}" ]; then
		pass "finish.conf defines ${v}=${!v}"
	else
		fail "finish.conf does not define ${v}"
	fi
done

assert_eq "the ceiling is the address U-Boot is linked for" \
	"$((FASTBOOT_UBOOT_TEXT_BASE))" "$((FINISH_CEILING))"
assert_eq "the ramdisk goes where the one flown RAM-boot payload put its own" \
	"$((0x84000000))" "$((FINISH_RAMDISK_ADDR))"
assert_contains "the command line says ro, because this payload mounts what it mounts by hand" \
	"${FINISH_CMDLINE}" " ro "
assert_not_contains "and it names no root=, because an initramfs boot never looks at one" \
	"${FINISH_CMDLINE}" "root="

# The storage layout this whole flow rests on. layout.conf's own header says
# getting it backwards destroys the recovery net. The synthetic board fixture
# encodes the documented development-unit partition type.
hwcfg="${REPO}/tests/fixtures/hwconfig/dev.bin"
if [ -f "${hwcfg}" ]; then
	measured="$(od -An -tu1 -v -j "${HWCONFIG_OFF_SYSPARTTYPE}" -N 1 "${hwcfg}" | tr -d ' \n')"
	assert_eq "the expected bSysPartType matches the documented board fixture" \
		"${measured}" "${FINISH_EXPECT_SYSPARTTYPE}"
else
	missing "no ${hwcfg}, so bSysPartType could not be checked against the board fixture"
fi

# ---------------------------------------------------------------------------
heading "the sector numbers are derived from layout.conf, never typed again"

if grep -qE '^[^#]*(KERNEL_SECTOR|DTB_SECTOR|DTB_HEADER_SECTOR|HWCONFIG_SECTOR)=[0-9]+' \
	"${payload}/libra2-finish"; then
	fail "a raw slot sector is written as a literal instead of derived"
else
	pass "no raw slot sector is a literal in the finisher"
fi
assert_eq "the kernel is at sector 2048" "2048" "${KERNEL_SECTOR}"
assert_eq "the device tree body is at sector 1286" "1286" "${DTB_SECTOR}"
assert_eq "and the header sector no fastboot target covers is 1285" "1285" "${DTB_HEADER_SECTOR}"

# ---------------------------------------------------------------------------
heading "the header sector this payload builds is the one the tool builds"

# THE PORT. tools/ntx-bin-header.py wrap is the reference and the payload
# carries a shell port of it, because there is no python in this image. The
# proof is byte comparison, over the device tree this release actually flies
# and over the edges of the u32 size word.
port="${payload}/ntx-header"

# sparse_file PATH BYTES - a file of that length without writing that many
# bytes, so a 4 GiB size word can be checked in a test that runs in a second.
sparse_file() {
	dd if=/dev/zero of="$1" bs=1 count=0 seek="$2" 2>/dev/null
}

flown_dtb="${OUT}/mainline/imx6sll-kobo-libra2.dtb"
if [ -f "${flown_dtb}" ]; then
	flown_size="$(size_of "${flown_dtb}")"
	python3 "${ntx_tool}" wrap "${flown_dtb}" "${work}/flown-tool.bin" >/dev/null 2>&1
	busybox sh "${port}" "${flown_size}" "${work}/flown-port.bin" 2>/dev/null
	if cmp -s "${work}/flown-tool.bin" "${work}/flown-port.bin"; then
		pass "over the flown device tree (${flown_size} bytes), the port is byte for byte the tool's"
	else
		fail "the port and the tool disagree on the header sector for the flown device tree"
	fi
	if python3 "${ntx_tool}" verify "${work}/flown-port.bin" "${flown_dtb}" >/dev/null 2>&1; then
		pass "and the tool reads the port's sector back as describing that device tree"
	else
		fail "the tool does not accept the sector the port wrote"
	fi
else
	missing "no ${flown_dtb}, so the port could not be checked against the flown device tree"
fi

# The edges. 1 is the smallest legal payload, 255/256 and 65535/65536 are the
# byte-boundary carries, and 4294967295 is the largest value the size word can
# hold. A port that got the little-endian order or a carry wrong passes on a
# 28 KB device tree and fails on one of these.
for n in 1 255 256 65535 65536 16777215 16777216 4294967295; do
	sparse_file "${work}/payload.bin" "${n}"
	python3 "${ntx_tool}" wrap "${work}/payload.bin" "${work}/tool.bin" >/dev/null 2>&1
	busybox sh "${port}" "${n}" "${work}/port.bin" 2>/dev/null
	if cmp -s "${work}/tool.bin" "${work}/port.bin"; then
		pass "size word ${n}: the port matches the tool"
	else
		fail "size word ${n}: the port does not match the tool"
	fi
done

# Every sector is exactly one sector, and every byte outside the three fields
# is zero. The tool asserts this of itself in tests/71; this asserts it of the
# port, because a stray byte in this sector is a device that will not boot.
busybox sh "${port}" 28627 "${work}/one.bin" 2>/dev/null
assert_eq "the sector is 512 bytes" "512" "$(size_of "${work}/one.bin")"
outside="$(od -An -tx1 -v "${work}/one.bin" | tr -d ' \n' |
	cut -c1-992)$(od -An -tx1 -v "${work}/one.bin" | tr -d ' \n' | cut -c1017-)"
if [ -z "${outside//0/}" ]; then
	pass "and every byte outside offsets 496 to 507 is zero"
else
	fail "the port writes something outside the three fields"
fi

# The refusals. A zero size word would make the loader load nothing at all,
# and a number that does not fit the field would be silently truncated.
for bad in 0 "" abc 4294967296 -1; do
	if busybox sh "${port}" "${bad}" "${work}/refused.bin" >/dev/null 2>&1; then
		fail "the port accepted '${bad}' as a payload length"
	else
		pass "the port refuses '${bad}' as a payload length"
	fi
done
if busybox sh "${port}" 512 >/dev/null 2>&1; then
	fail "the port ran with no output path"
else
	pass "the port refuses to run without an output path"
fi

# ---------------------------------------------------------------------------
heading "the write list, checked against the scripts that run"

finish_src="$(cat "${payload}/libra2-finish")"

hits="$(grep -nE 'mkfs|mkswap|swapon|swapoff' "${payload}/libra2-finish" \
	"${payload}/init" "${payload}/ntx-header" || true)"
if [ -z "${hits}" ]; then
	pass "nothing in this payload makes a filesystem or touches swap"
else
	fail "a script this payload runs makes a filesystem or touches swap: ${hits}"
fi

# shellcheck disable=SC2016  # the pattern is the line as written, not an expansion
disk_writes="$(grep -c 'of="${disk}"' "${payload}/libra2-finish" || true)"
assert_eq "there are exactly two writes to the card device" "2" "${disk_writes}"
# shellcheck disable=SC2016  # likewise
bad="$(grep -n 'of="${disk}"' "${payload}/libra2-finish" |
	grep -v 'seek="${DTB_HEADER_SECTOR}"' || true)"
if [ -z "${bad}" ]; then
	pass "and both of them are at the derived header sector"
else
	fail "a write to the card device is not at the derived header sector: ${bad}"
fi
# shellcheck disable=SC2016  # likewise
bad="$(grep -n 'of="${disk}"' "${payload}/libra2-finish" | grep -v 'count=1' || true)"
if [ -z "${bad}" ]; then
	pass "and both of them are one sector long"
else
	fail "a write to the card device is longer than one sector: ${bad}"
fi

hits="$(grep -nE '>>?[[:space:]]*"?/dev/(mmcblk|sd)' "${payload}/libra2-finish" \
	"${payload}/init" || true)"
if [ -z "${hits}" ]; then
	pass "nothing redirects output into a storage device node"
else
	fail "a script redirects into a storage device node: ${hits}"
fi

# The three writing mounts are finish.conf's write list. The fourth is round
# 18b's and it is READ ONLY: the finisher looks for the pair the backup pass
# left on the FAT partition so that the Bluetooth sentence it draws is the true
# one, and looking is not writing.
#
# ROUND 25 ADDED A THIRD WRITE, the reader's app image onto the card, and
# round 25c took it out again: it did not fit under the address the kernel is
# copied to, and an installer does not choose a reader's apps. So the count
# below went back to three, and the section further down holds it there.
# shellcheck disable=SC2016  # the mounts as written, matched literally
for verb in 'mount -t vfat -o rw "${LOG_PART}"' 'mount -t ext4 -o rw "${rootfs}"'; do
	assert_contains "the finisher's mounts are the two finish.conf names" \
		"${finish_src}" "${verb}"
done
# shellcheck disable=SC2016  # likewise
assert_contains "and the Bluetooth look is a third mount, read only" \
	"${finish_src}" 'mount -t vfat -o ro "${LOG_PART}"'
# shellcheck disable=SC2016  # every mount of the card in this payload, as written
card_mounts="$(grep -c 'mount -t [a-z0-9]* -o [a-z]* "${LOG_PART}"\|mount -t [a-z0-9]* -o [a-z]* "${rootfs}"' \
	"${payload}/libra2-finish" || true)"
assert_eq "and there are three card mounts in the payload and no more" "3" "${card_mounts}"
umounts="$(grep -c 'umount' "${payload}/libra2-finish" || true)"
if [ "${umounts}" -ge 3 ]; then
	pass "and every one of them is unmounted again"
else
	fail "the finisher mounts three card partitions and unmounts ${umounts}"
fi

# /init mounts nothing off the card. The two card mounts are the finisher's,
# which is the one script that states them.
hits="$(grep -nE '(^|[;&|[:space:]])mount[[:space:]]' "${payload}/init" |
	grep -E 'mmcblk|LOG_PART|rootfs' | grep -vE ':[0-9]+:[[:space:]]*#' || true)"
if [ -z "${hits}" ]; then
	pass "/init mounts no card partition at all"
else
	fail "/init mounts a card partition: ${hits}"
fi

# ---------------------------------------------------------------------------
heading "only fbink flags somebody has watched work on hardware"

# tests/35-fbink-flags.sh's rule two, applied to the one payload in this
# project that draws through fbink on purpose. FBInk parses every short option
# it was ever built to have and fails at run time rather than at parse time,
# so an unverified flag is a blank panel that says nothing about why.
VERIFIED_FLAGS="cmyb"
# shellcheck disable=SC2001  # a regex sed handles it
calls="$(sed 's/#.*//' "${payload}/libra2-finish" |
	grep -oE '\bfbink [^|;&"]*' | sed 's/[[:space:]]*$//')"

# ROUND 18c: ONE CALL THAT IS NOT A DRAW, AND IT IS HELD TO A DIFFERENT RULE.
#
# The rule above exists because FBInk parses every short option it was ever
# built to have and fails LATER, inside the handler: an unverified drawing
# flag is a blank panel that says nothing about why. -e is not a drawing flag.
# It prints FBInk's own state on stdout, writes no pixels, and is how this
# payload asks how wide a row is instead of folding its report to a width it
# guessed. A failed -e costs nothing: the payload says so and folds at its own
# floor. So it is allowed, and it is fenced: exactly one such call.
queries=""
draws=""
while IFS= read -r fbink_call; do
	[ -n "${fbink_call}" ] || continue
	case "${fbink_call}" in
	'fbink -e' | 'fbink -e '*) queries="${queries}${fbink_call}|" ;;
	*) draws="${draws}${fbink_call}|" ;;
	esac
done <<EOF
${calls}
EOF
query_count="$(printf '%s' "${queries}" | tr -cd '|' | wc -c | tr -d ' ')"
if [ "${query_count}" = "1" ]; then
	pass "the finisher asks fbink for its own geometry exactly once, and that call draws nothing"
else
	fail "the finisher makes ${query_count} non-drawing fbink calls and there may be exactly one: the geometry read that tells it how wide a row is"
fi

calls="$(printf '%s' "${draws}" | tr '|' '\n')"
if [ -z "${calls}" ]; then
	fail "the finisher draws nothing at all, so the reader is told nothing on the glass"
else
	flags="$(printf '%s\n' "${calls}" | grep -oE ' -[a-zA-Z]+' | tr -d ' -' | tr -d '\n')"
	bad=""
	i=0
	while [ "${i}" -lt "${#flags}" ]; do
		f="${flags:${i}:1}"
		case "${VERIFIED_FLAGS}" in
		*"${f}"*) ;;
		*) bad="${bad}${f}" ;;
		esac
		i=$((i + 1))
	done
	if [ -z "${bad}" ]; then
		pass "every fbink flag the finisher uses is in the verified set (${flags})"
	else
		fail "the finisher uses fbink flags nobody has watched work: -${bad}"
	fi
fi

# ---------------------------------------------------------------------------
heading "the report is folded at words before fbink sees them"

# WHY THIS SECTION EXISTS. The backup pass ran end to end on the dev unit on
# build 300 and every long sentence on the glass was broken mid-word: "memory
# ca / rd.", "copied and chec / ked.", "screen goes dar / k." fbink breaks a
# string that does not fit BY CHARACTER. This payload draws its verification
# report through the same idiom and would break the same way, so it folds its
# own sentences at spaces first and draws each folded row itself. Not one word
# of the report changed.
#
# THE COLUMN COUNT IS 51 AND IT IS NOT A GUESS. It is fbink's own arithmetic
# for a centred draw (fbink.c, "available_cols"): MAXCOLS, which is
# viewWidth / FONTW = 1264 / 24 = 52 on this panel, less the one column a
# centred draw keeps as left padding. The payload reads the same number off
# fbink -e at run time rather than carrying it.
GLASS_COLUMNS=51
# And the page is 35 rows: 1680 px on the panel's long side over a 48 px cell.
GLASS_ROWS=35

for fn in glass_measure glass_fold; do
	assert_contains "the finisher carries ${fn}" "${finish_src}" "${fn}() {"
done
# shellcheck disable=SC2016  # the call as written, matched literally
assert_contains "and every sentence the reader is shown goes through the fold" \
	"${finish_src}" 'glass_text="$(glass_fold "$*")"'
# shellcheck disable=SC2016  # likewise
assert_contains "and each folded row is a draw of its own, a row further down" \
	"${finish_src}" 'fbink -b -m -y "${draw_row}" "${glass_line}"'
# shellcheck disable=SC2016  # the call as written
assert_contains "and the width comes off fbink rather than out of this file" \
	"${finish_src}" 'gm_state="$(fbink -e'

# THE TWO PAYLOADS CARRY THE SAME FOLD, byte for byte, and this is what keeps
# the copy honest. There is no library on either payload, they are built into
# separate images out of separate directories, and a shell function copied is
# allowed here on exactly the terms libra2-backup's stream_slot and this
# file's read_slot already state. What is not allowed is the two drifting.
backup_payload="${REPO}/mainline/phase2/backup/libra2-backup"
for fn in glass_measure glass_fold; do
	sed -n "/^${fn}() {$/,/^}$/p" "${payload}/libra2-finish" >"${work}/${fn}.finish"
	sed -n "/^${fn}() {$/,/^}$/p" "${backup_payload}" >"${work}/${fn}.backup"
	if [ ! -s "${work}/${fn}.finish" ] || [ ! -s "${work}/${fn}.backup" ]; then
		fail "${fn} could not be read out of both payloads"
	elif cmp -s "${work}/${fn}.finish" "${work}/${fn}.backup"; then
		pass "${fn} is the same in both payloads, line for line"
	else
		fail "${fn} has drifted between the finisher and the backup pass:
$(diff "${work}/${fn}.backup" "${work}/${fn}.finish" | head -20)"
	fi
done

# The fold itself, driven, out of THIS payload and under the shell the device
# runs it under.
fold_sh="${work}/fold.sh"
# shellcheck disable=SC2016  # the harness is written for the shell it runs in
{
	echo '#!/bin/sh'
	echo 'set -u'
	echo 'glass_cols="$1"'
	sed -n '/^glass_fold() {$/,/^}$/p' "${payload}/libra2-finish"
	echo 'glass_fold "$2"'
} >"${fold_sh}"
fold() { busybox sh "${fold_sh}" "$1" "$2"; }

folded_bad=""
for sentence in \
	"Making a copy of this device onto its own memory card." \
	"The part that starts this device is copied and checked. (24 MiB in 4 s)" \
	"Kobo's own restore copy is copied and checked. (384 MiB in 69 s)" \
	"Then hold the top page button, press power once, and keep holding that button for ten seconds." \
	"The screen is set up for this device. (this panel's own waveform, off its own slot)" \
	"The file it needs belongs to Realtek and only your own device had a copy." \
	"The backup pass on the page takes that copy, before an install writes anything."; do
	rows="$(fold "${GLASS_COLUMNS}" "${sentence}")"
	while IFS= read -r row; do
		[ -n "${row}" ] || continue
		if [ "${#row}" -gt "${GLASS_COLUMNS}" ]; then
			folded_bad="${folded_bad}
  ${#row} characters on one row: ${row}"
		fi
	done <<EOF
${rows}
EOF
	# Rejoined with single spaces it has to be the sentence again: no word
	# broken where it could have wrapped, and none dropped on the way.
	rejoined="$(printf '%s' "${rows}" | tr '\n' ' ')"
	rejoined="${rejoined% }"
	if [ "${rejoined}" != "${sentence}" ]; then
		folded_bad="${folded_bad}
  a word was broken or lost: ${rejoined}"
	fi
done
if [ -z "${folded_bad}" ]; then
	pass "every sentence the photograph broke folds to whole words inside ${GLASS_COLUMNS} columns"
else
	fail "the fold is not folding at words:${folded_bad}"
fi

long_word="AAAAAAAAAABBBBBBBBBBCCCCCCCCCCDDDDDDDDDDEEEEEEEEEEFFFFFFFFFF"
rows="$(fold "${GLASS_COLUMNS}" "${long_word}")"
joined="$(printf '%s' "${rows}" | tr -d '\n')"
too_wide=0
while IFS= read -r row; do
	[ -n "${row}" ] || continue
	[ "${#row}" -le "${GLASS_COLUMNS}" ] || too_wide=1
done <<EOF
${rows}
EOF
if [ "${joined}" = "${long_word}" ] && [ "${too_wide}" = "0" ]; then
	pass "and a ${#long_word}-character word is broken across rows rather than lost"
else
	fail "a word longer than a row came back as '${joined}'"
fi

# THE ROWS THIS PAGE BUDGETS, COUNTED. Folding buys whole words at the price
# of rows, and this payload's longest run is its longest: three read-backs,
# the boot gate, the waveform and the three Bluetooth sentences it prints when
# the backup pass did not run. The byte counts are the real shape of the ones
# a release puts in the payload conf.
# The name is read out of the one file that holds it, never written here:
# tests/36 holds that rule repository wide, and a second copy of the product's
# name in a test file is exactly what it is looking for. "this system" is the
# payload's own fallback when that file is missing, so this stays honest
# either way.
product="this system"
name_file="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"
[ ! -f "${name_file}" ] || product="$(tr -d '\r\n' <"${name_file}")"
draw_row="${FINISH_DRAW_ROW_FIRST}"
draw_row=$((draw_row + FINISH_DRAW_ROW_STEP)) # the banner, and the row of air after it
run_rows=0
for sentence in \
	"Checking what was written." \
	"This takes a couple of minutes. Do not unplug the cable." \
	"The system is correct. (268435456 bytes, sha256 matched)" \
	"The kernel is correct. (10485760 bytes, sha256 matched)" \
	"The device tree is correct. (65536 bytes, sha256 matched)" \
	"Checking the device will start from it." \
	"The screen is set up for this device. (this panel's own waveform, off its own slot)" \
	"Bluetooth will not work after installing this way." \
	"The file it needs belongs to Realtek and only your own device had a copy." \
	"The backup pass on the page takes that copy, before an install writes anything." \
	"${product} is installed. Hold the power button until the screen goes dark, then press it again to start."; do
	n="$(fold "${GLASS_COLUMNS}" "${sentence}" | grep -c . || true)"
	run_rows=$((run_rows + n))
	draw_row=$((draw_row + n + FINISH_DRAW_ROW_STEP - 1))
done
last_row=$((draw_row - FINISH_DRAW_ROW_STEP))
if [ "${last_row}" -lt "${GLASS_ROWS}" ]; then
	pass "the longest report is ${run_rows} folded rows and ends on row ${last_row} of ${GLASS_ROWS}"
else
	fail "the longest report ends on row ${last_row} and the panel has ${GLASS_ROWS}: fbink would move it up the page or wrap it"
fi

# ---------------------------------------------------------------------------
heading "the two verdicts, in the words the reader gets"

# shellcheck disable=SC2016  # the verdicts as the script writes them
assert_contains "the success verdict is the one the round asked for" \
	"${finish_src}" \
	'line "${OS_NAME} is installed. Hold the power button until the screen goes dark, then press it again to start."'
# shellcheck disable=SC2016  # likewise
assert_contains "the failure verdict is the one the round asked for" \
	"${finish_src}" \
	'line "Do not power-cycle yet. Connect the cable again and run the installer once more from the step named Install."'
# And it says WHICH slot, rather than only that something failed. The
# sentence is written once, with the slot's own name in front of it, and the
# three names are the ones the reader sees.
# shellcheck disable=SC2016  # the line as the script writes it
assert_contains "a failed read-back says the slot does not match" \
	"${finish_src}" 'line "${vs_name} does not match what was sent."'
for slot in "The system" "The kernel" "The device tree"; do
	assert_contains "and one of the three names it can carry is ${slot}" \
		"${finish_src}" "verify_slot \"${slot}\""
done
# Bluetooth, which round 18b made conditional. Both sentences are pinned,
# because the whole of this round is that the payload says the true one: the
# pass ran and the pair is on the card, or it did not and the reader is told
# what would have kept it.
# shellcheck disable=SC2016  # the lines as the script writes them
assert_contains "the kept verdict is the one the round asked for" \
	"${finish_src}" 'line "Bluetooth will work. The backup pass kept the two files it needs."'
# shellcheck disable=SC2016  # likewise
assert_contains "and the old sentence survives for an install with no pass in front of it" \
	"${finish_src}" 'line "Bluetooth will not work after installing this way."'
# shellcheck disable=SC2016  # likewise
assert_contains "and that one now says what would have kept it" \
	"${finish_src}" 'line "The backup pass on the page takes that copy, before an install writes anything."'

# The path and the checksum file's name are the backup pass's, and they are
# composed here from layout.conf the same way S47libra2-bluetooth composes them
# on the installed system. Three readers of one directory: the payload that
# writes it, the init script that installs from it, and this payload, which
# only looks.
# shellcheck disable=SC2016  # the composition as written
assert_contains "the finisher composes the pair's directory out of layout.conf" \
	"${finish_src}" \
	'BACKUP_FW_DIR="${LOG_MOUNTPOINT}/${LOG_SUBDIR}/${BT_FIRMWARE_SUBDIR}/${BT_FIRMWARE_DIR##*/}"'
s47="${shipped}/etc/init.d/S47libra2-bluetooth"
assert_file "and S47libra2-bluetooth is in the tree to be held to it" "${s47}"
# shellcheck disable=SC2016  # likewise
assert_contains "and S47 composes the same path from the same four names" \
	"$(cat "${s47}")" \
	'BACKUP_FW_DIR="${LOG_MOUNTPOINT}/${LOG_SUBDIR}/${BT_FIRMWARE_SUBDIR}/${BT_FIRMWARE_DIR##*/}"'
assert_contains "and the checksum file it looks for is the one the pass writes" \
	"${finish_src}" "BACKUP_SUMS_NAME=${BACKUP_SUMS_FILE}"
# shellcheck disable=SC2016  # the name as S47 writes it
assert_contains "and S47 looks for that same name" \
	"$(cat "${s47}")" "\${BACKUP_FW_DIR}/${BACKUP_SUMS_FILE}"

# ---------------------------------------------------------------------------
heading "round 25c: this payload carries no app image, and nothing writes one"

# ROUND 25 PUT ONE IN HERE AND IT DID NOT FIT. KOReader lives in an ext4 image
# on the FAT card rather than on p1 (docs/apps.md section 2), and a browser
# cannot put it there because fastboot on this bootloader has three targets and
# none of them is the card. Round 25's answer was to carry a compressed copy
# inside this payload and write it from the device; at 32 MB it made an image
# of 46.3 MiB whose download reached 0x83649800, past the address the kernel is
# copied to, and the build refused to write it.
#
# So the finisher installs the system and only the system, and a reader chooses
# their apps (docs/plans/round-25b-optional-apps.md). What is asserted here is
# the absence, in all four places it could come back: the constants, the build
# script, the payload conf it generates, and the device script.

for k in FINISH_APPS_PAYLOAD FINISH_APPS_SUBDIR; do
	if grep -q "^${k}=" "${REPO}/mainline/phase2/finish.conf"; then
		fail "finish.conf still defines ${k}, so an app image has a path back into this payload"
	else
		pass "finish.conf defines no ${k}"
	fi
done

fbuild="$(cat "${REPO}/scripts/in-container/build-finish-image.sh" 2>/dev/null || true)"
assert_not_contains "the build compresses no app image into the payload" \
	"${fbuild}" "xz -6"
assert_not_contains "and the payload conf it writes has no app keys" \
	"${fbuild}" "FINISH_APPS"
# The positive half of the same question: the build refuses one that arrives by
# some other route rather than leaving it to the size arithmetic, which would
# catch a 32 MB one with an address and would not catch a small one at all.
assert_contains "and it refuses an image that carries one anyway" "${fbuild}" \
	"this image carries an app image"
# shellcheck disable=SC2016  # the line of the script under test, quoted verbatim
assert_contains "reading the assembled listing rather than the spec" "${fbuild}" \
	'stowaway="$(grep -E '"'"'\.img(\.[a-z0-9]+)?$'"'"' "${work}/names.txt" || true)"'

# The device script. Not one of the three keys, not the write, not the two
# sentences it used to draw.
assert_not_contains "libra2-finish reads no app keys" "${finish_src}" "FINISH_APPS"
assert_not_contains "and writes no app image onto the card" "${finish_src}" \
	"apps_written"
assert_not_contains "and says nothing on the glass about a reading app" \
	"${finish_src}" "The reading app"
# xzcat was in here for one payload and one payload only. Its absence is worth
# an assertion of its own: it is the tool that would unpack a stowaway.
assert_not_contains "and unpacks nothing onto the card" "${finish_src}" "xzcat"

# The write list in finish.conf is four items long and was never edited when
# round 25 added a fifth write. The code agrees with it again, and this is the
# assertion that holds the two together.
fconf="$(cat "${REPO}/mainline/phase2/finish.conf" 2>/dev/null || true)"
assert_contains "finish.conf still states the write list" "${fconf}" \
	"where the payload writes, and it is a short list"
assert_contains "and the report is the only thing it puts on the card" \
	"${fconf}" "one file on the FAT partition, the report below"

# ---------------------------------------------------------------------------
heading "no line this payload can put on the glass talks like an engineer"

# The round 7e guard, the same word list tests/79 holds the updater to
# (docs/plans/round-9c-2-updater-words.md). The launcher is not involved here,
# but the register question is identical: these sentences are read by somebody
# who has just handed their reader to a web page.
guard_out="${work}/register.txt"
python3 - "${payload}/libra2-finish" "${payload}/init" >"${guard_out}" 2>&1 <<'PYEOF'
import re
import sys

BANNED = [
    "tmpfs", "sha256", "minisign", "sector", "dtb", "p1", "mmcblk",
    "applet", "stage 2", "busybox", "manifest", "URL",
]

bad = []
checked = 0
for path in sys.argv[1:]:
    lines = open(path, encoding="utf-8").read().splitlines()
    for n, raw in enumerate(lines, 1):
        if raw.lstrip().startswith("#"):
            continue
        m = re.search(r'\bline "', raw)
        if not m:
            continue
        checked += 1
        stripped = raw.rstrip()
        if not (stripped.endswith('"') or stripped.endswith('" ;;')):
            bad.append("%s:%d: this line runs onto the next one: %s"
                       % (path, n, stripped))
            continue
        msg = raw[raw.index('"', m.end() - 1) + 1:stripped.rindex('"')]
        # A variable name is not a word the reader sees, and neither is a
        # command substitution. The brackets are where the detail belongs.
        msg = re.sub(r"\$\{[^}]*\}", " ", msg)
        msg = re.sub(r"\$\([^)]*\)", " ", msg)
        msg = re.sub(r"\([^)]*\)", " ", msg)
        low = msg.lower()
        words = [w for w in re.split(r"[^a-z0-9]+", low) if w]
        for banned in BANNED:
            b = banned.lower()
            hit = b in low if " " in b else b in words
            if hit:
                bad.append("%s:%d: %r outside the brackets in %r"
                           % (path, n, banned, msg))

print("checked %d" % checked)
for b in bad:
    print(b)
sys.exit(1 if bad else 0)
PYEOF
guard_status=$?
guard_checked="$(sed -n 's/^checked \([0-9]*\)$/\1/p' "${guard_out}")"
if [ -n "${guard_checked}" ] && [ "${guard_checked}" -ge 15 ]; then
	pass "the guard read ${guard_checked} lines the reader can be shown"
else
	fail "the guard found only ${guard_checked:-0} of them: it is not seeing the payload"
fi
if [ "${guard_status}" = "0" ]; then
	pass "and not one of them uses a developer's word outside the brackets"
else
	fail "these lines reach the glass and talk to a developer:
$(sed -n '2,$p' "${guard_out}")"
fi

# ---------------------------------------------------------------------------
heading "driven: the whole verification, against a card this file builds"

# THE POINT OF THIS SECTION. The read-back arithmetic is the thing most likely
# to be silently wrong: a slot read one sector short, a length taken from the
# partition instead of the payload, a hash over the wrong bytes. None of that
# can be asserted about as text, so the finisher is DRIVEN, in its bench mode,
# against a synthetic card. No device, no block device, no loop.

card="${work}/card.img"
system="${work}/system.img"

# The system image is one whole mebibyte plus 300 bytes on purpose: it
# exercises both halves of the reader, the fast whole-mebibyte path and the
# trimmed tail, and a reader that quietly rounded to a sector boundary would
# pass on a 256 MiB image and fail here.
dd if=/dev/urandom of="${system}" bs=1048576 count=1 2>/dev/null
dd if=/dev/urandom bs=300 count=1 2>/dev/null >>"${system}"
dd if=/dev/urandom of="${work}/kernel.bin" bs=3000 count=1 2>/dev/null
dd if=/dev/urandom of="${work}/dtb.bin" bs=1500 count=1 2>/dev/null

# A card with the three things the finisher looks at and nothing else: the
# hwconfig record where the layout says it is, the kernel at its sector, the
# device tree body at its own, and zero where the header sector goes.
dd if=/dev/zero of="${card}" bs=512 count=$((KERNEL_SECTOR + 16)) 2>/dev/null
if [ -f "${hwcfg}" ]; then
	dd if="${hwcfg}" of="${card}" bs=512 seek="${HWCONFIG_SECTOR}" count=1 \
		conv=notrunc 2>/dev/null
fi
dd if="${work}/kernel.bin" of="${card}" bs=512 seek="${KERNEL_SECTOR}" \
	conv=notrunc 2>/dev/null
dd if="${work}/dtb.bin" of="${card}" bs=512 seek="${DTB_SECTOR}" \
	conv=notrunc 2>/dev/null
cp "${card}" "${work}/card-pristine.img"

# The conf pair the payload reads. The report goes to a file in the work
# directory rather than to the payload's own path, because this is a bench.
bench_conf="${work}/finish.conf"
sed "s|^FINISH_REPORT=.*|FINISH_REPORT=${work}/report.txt|" \
	"${REPO}/mainline/phase2/finish.conf" >"${bench_conf}"

write_payload_conf() {
	{
		echo "FINISH_ROOTFS_BYTES=$(size_of "${system}")"
		echo "FINISH_ROOTFS_SHA256=$(sha256sum "${system}" | cut -d' ' -f1)"
		echo "FINISH_KERNEL_BYTES=$(size_of "${work}/kernel.bin")"
		echo "FINISH_KERNEL_SHA256=$(sha256sum "${work}/kernel.bin" | cut -d' ' -f1)"
		echo "FINISH_DTB_BYTES=$(size_of "${work}/dtb.bin")"
		echo "FINISH_DTB_SHA256=$(sha256sum "${work}/dtb.bin" | cut -d' ' -f1)"
	} >"${work}/payload.conf"
}
write_payload_conf

run_finisher() {
	PATH="${payload}:${PATH}" busybox sh "${payload}/libra2-finish" --bench \
		--disk "${card}" --rootfs "${system}" \
		--conf "${bench_conf}" --layout "${REPO}/layout.conf" \
		--payload-conf "${work}/payload.conf" "$@" \
		>"${work}/run.out" 2>"${work}/run.err"
}

if run_finisher; then
	pass "with all three slots as written, the finisher reports success"
else
	fail "the finisher refused a card that holds exactly what it was told to expect: $(tail -n 5 "${work}/run.err")"
fi
run_out="$(cat "${work}/run.out")"
assert_contains "and it says the system is correct" "${run_out}" "The system is correct."
assert_contains "and the kernel" "${run_out}" "The kernel is correct."
assert_contains "and the device tree" "${run_out}" "The device tree is correct."
assert_contains "and it ends with the sentence a reader acts on" "${run_out}" \
	"Hold the power button until the screen goes dark, then press it again to start."
assert_file "and the report is written where the conf says" "${work}/report.txt"

# THE SECTOR. It has to be the tool's bytes, and nothing else on the card may
# have moved.
dd if="${card}" of="${work}/written-header.bin" bs=512 skip="${DTB_HEADER_SECTOR}" \
	count=1 2>/dev/null
python3 "${ntx_tool}" wrap "${work}/dtb.bin" "${work}/expect-header.bin" >/dev/null 2>&1
if cmp -s "${work}/written-header.bin" "${work}/expect-header.bin"; then
	pass "the header sector on the card is byte for byte the tool's"
else
	fail "the header sector the finisher wrote is not the one the tool builds"
fi
if python3 "${ntx_tool}" verify "${work}/written-header.bin" "${work}/dtb.bin" >/dev/null 2>&1; then
	pass "and it describes the device tree that is in the slot"
else
	fail "the header sector on the card does not describe the device tree in the slot"
fi

# Nothing else changed. Compared by zeroing the one sector in both copies and
# then comparing whole files, which catches a write anywhere on the card.
cp "${card}" "${work}/card-after.img"
for f in "${work}/card-after.img" "${work}/card-pristine.img"; do
	dd if=/dev/zero of="${f}" bs=512 seek="${DTB_HEADER_SECTOR}" count=1 \
		conv=notrunc 2>/dev/null
done
if cmp -s "${work}/card-after.img" "${work}/card-pristine.img"; then
	pass "and not one other byte of the card was written"
else
	fail "the finisher wrote somewhere other than the header sector"
fi

# THE CASE A REAL DEVICE IS IN. The bootloader writes that sector itself out of
# the device tree body sent to its dtb target (DEVIATIONS 344), so by the time
# this payload runs after a browser install the sector is already right. It
# must check it, leave it alone, and still say the device is ready. Driven by
# running the whole thing a second time over the card the first run finished.
cp "${card}" "${work}/card-with-header.img"
if run_finisher; then
	pass "run again with the header sector already right, it still reports success"
else
	fail "the finisher refused a card whose header sector was already right: $(tail -n 5 "${work}/run.err")"
fi
if cmp -s "${card}" "${work}/card-with-header.img"; then
	pass "and it wrote nothing at all the second time"
else
	fail "the finisher rewrote a header sector that was already the right one"
fi
assert_contains "and it says in the log that it found the sector already written" \
	"$(cat "${work}/run.err")" "already holds this device tree's header"

# ---------------------------------------------------------------------------
heading "driven: one byte wrong in each slot in turn, and it writes nothing"

# The failure this whole payload exists for. A browser cannot read back what it
# wrote, so a single flipped byte in a 256 MiB transfer is invisible to it.
flip_byte() { # FILE OFFSET
	printf '\xa5' | dd of="$1" bs=1 seek="$2" count=1 conv=notrunc 2>/dev/null
}

for case_name in system kernel dtb; do
	cp "${work}/card-pristine.img" "${card}"
	# card-pristine has the header sector zeroed by the loop above, which is
	# the state a fresh install is in: no gate written yet.
	case "${case_name}" in
	system)
		cp "${system}" "${work}/system-good.img"
		# Inside the 300 byte tail, which is the half a reader that rounded
		# to a sector boundary would never have hashed.
		flip_byte "${system}" 1048800
		label="The system"
		;;
	kernel)
		flip_byte "${card}" $((KERNEL_SECTOR * 512 + 17))
		label="The kernel"
		;;
	dtb)
		flip_byte "${card}" $((DTB_SECTOR * 512 + 1499))
		label="The device tree"
		;;
	esac

	if run_finisher; then
		fail "${case_name}: the finisher accepted a slot with a byte wrong in it"
	else
		pass "${case_name}: a single wrong byte is refused"
	fi
	out_text="$(cat "${work}/run.out")"
	assert_contains "${case_name}: it names the slot that did not match" \
		"${out_text}" "${label} does not match what was sent."
	assert_contains "${case_name}: and tells the reader what to do next" \
		"${out_text}" "Do not power-cycle yet."
	assert_not_contains "${case_name}: and never says the device is installed" \
		"${out_text}" "Hold the power button until the screen goes dark"

	# THE THING THAT MATTERS: the header sector is still zero, so the loader
	# still boots the stock kernel and device tree and the factory restore is
	# intact.
	dd if="${card}" of="${work}/hdr-after-fail.bin" bs=512 \
		skip="${DTB_HEADER_SECTOR}" count=1 2>/dev/null
	zeros="$(od -An -tx1 -v "${work}/hdr-after-fail.bin" | tr -d ' \n')"
	if [ -z "${zeros//0/}" ]; then
		pass "${case_name}: the header sector is untouched, so the device still boots its own firmware"
	else
		fail "${case_name}: the header sector was written after a failed read-back"
	fi

	if [ "${case_name}" = "system" ]; then
		cp "${work}/system-good.img" "${system}"
	fi
done

# A truncated slot is not the same failure as a wrong one, and saying so is
# the difference between "the transfer stopped" and "the bytes are wrong".
cp "${work}/card-pristine.img" "${card}"
dd if="${system}" of="${work}/short.img" bs=1024 count=8 2>/dev/null
system_keep="${system}"
system="${work}/short.img"
if run_finisher; then
	fail "the finisher accepted a system partition shorter than the image"
else
	pass "a slot that ends before the payload does is refused"
fi
assert_contains "and it says it could not be read back rather than that it is wrong" \
	"$(cat "${work}/run.out")" "The system could not be read back."
system="${system_keep}"

# A card whose storage layout is not the one this flow is built on. The value
# is the byte layout.conf's own header warns about: get it backwards and the
# recovery filesystem is what gets overwritten.
cp "${work}/card-pristine.img" "${card}"
printf '\x01' | dd of="${card}" bs=1 \
	seek=$((HWCONFIG_SECTOR * 512 + HWCONFIG_OFF_SYSPARTTYPE)) count=1 \
	conv=notrunc 2>/dev/null
if run_finisher; then
	fail "the finisher wrote to a device whose partition roles it cannot read"
else
	pass "a device that lays its storage out differently is refused"
fi
assert_contains "and it says so in words a reader can act on" \
	"$(cat "${work}/run.out")" "does not lay its storage out the way this installer expects"

# ---------------------------------------------------------------------------
heading "driven: the Bluetooth sentence follows what is on the card"

# ROUND 18b. The finisher used to say Bluetooth would not work on every run.
# That is now true only of an install with no backup pass in front of it, and
# which sentence a reader gets is decided by looking at the card. The look is
# driven here in every state it can be in, through --bt-firmware, which points
# the payload at a directory instead of mounting the FAT partition.
cp "${work}/card-pristine.img" "${card}"

kept="The backup pass kept the two files it needs."
notkept="Bluetooth will not work after installing this way."
would="The backup pass on the page takes that copy, before an install writes anything."

btdir="${work}/rtl_bt"
write_bt_pair() { # DIR
	mkdir -p "$1"
	printf 'a Realtek firmware blob stands in for the real one here\n' \
		>"$1/${BT_FIRMWARE_FW}"
	printf 'and its config blob\n' >"$1/${BT_FIRMWARE_CONFIG}"
}
write_bt_sums() { # DIR
	(cd "$1" && md5sum "${BT_FIRMWARE_FW}" "${BT_FIRMWARE_CONFIG}" >"${BACKUP_SUMS_FILE}")
}

# 1. No pass. The finisher still installs and still says so, and Bluetooth is
#    the sentence it always was, with the thing that would have kept it added.
rm -rf "${btdir}"
mkdir -p "${btdir}"
if run_finisher --bt-firmware "${btdir}"; then
	pass "with no Bluetooth pair on the card, the install still finishes"
else
	fail "the finisher refused an install because the backup pass had not run: $(tail -n 5 "${work}/run.err")"
fi
run_out="$(cat "${work}/run.out")"
assert_contains "and it says Bluetooth will not work" "${run_out}" "${notkept}"
assert_contains "and names what would have kept it" "${run_out}" "${would}"
assert_not_contains "and does not claim it was kept" "${run_out}" "${kept}"

# 2. The pass ran and both files match their md5. This is the whole point of
#    the round: the sentence the reader gets is the true one.
write_bt_pair "${btdir}"
write_bt_sums "${btdir}"
if run_finisher --bt-firmware "${btdir}"; then
	pass "with the pair on the card and matching, the install finishes"
else
	fail "the finisher refused a card carrying the harvested pair: $(tail -n 5 "${work}/run.err")"
fi
run_out="$(cat "${work}/run.out")"
assert_contains "and it says Bluetooth will work" "${run_out}" "${kept}"
assert_not_contains "and never says it will not" "${run_out}" "${notkept}"
assert_contains "and it still ends with the sentence a reader acts on" "${run_out}" \
	"Hold the power button until the screen goes dark, then press it again to start."

# 3. A pair with no checksum file beside it. An unchecked firmware blob is not
#    counted as kept: what is on the other end of these files is a radio's
#    firmware loader, which is the same rule S47libra2-bluetooth keeps.
rm -f "${btdir}/${BACKUP_SUMS_FILE}"
run_finisher --bt-firmware "${btdir}" || true
run_out="$(cat "${work}/run.out")"
assert_contains "a pair with no checksum file is not counted as kept" \
	"${run_out}" "${notkept}"
assert_contains "and the log says why" \
	"$(cat "${work}/run.err")" "an unchecked firmware blob is not counted as kept"

# 4. A pair whose checksum file does not describe it. Same refusal, and the
#    log names the file and both hashes.
write_bt_sums "${btdir}"
printf 'tampered\n' >>"${btdir}/${BT_FIRMWARE_CONFIG}"
run_finisher --bt-firmware "${btdir}" || true
run_out="$(cat "${work}/run.out")"
assert_contains "a pair that does not match its checksum is not counted as kept" \
	"${run_out}" "${notkept}"
assert_contains "and the log names the file that did not match" \
	"$(cat "${work}/run.err")" "${BT_FIRMWARE_CONFIG}"

# 5. One of the two files missing. Both are mandatory: the config blob is the
#    only source of the baud rate and the flow-control flag.
rm -rf "${btdir}"
write_bt_pair "${btdir}"
write_bt_sums "${btdir}"
rm -f "${btdir}/${BT_FIRMWARE_CONFIG}"
run_finisher --bt-firmware "${btdir}" || true
assert_contains "one file of the pair on its own is not counted as kept" \
	"$(cat "${work}/run.out")" "${notkept}"

# And nothing about any of that wrote to the card. The look is read only, and
# the pristine copy still has the header sector zeroed, so this compares whole.
cp "${card}" "${work}/card-after-bt.img"
dd if=/dev/zero of="${work}/card-after-bt.img" bs=512 seek="${DTB_HEADER_SECTOR}" \
	count=1 conv=notrunc 2>/dev/null
if cmp -s "${work}/card-after-bt.img" "${work}/card-pristine.img"; then
	pass "and looking for the pair wrote nothing to the card"
else
	fail "the Bluetooth check wrote to the card"
fi

# The option is a bench option, the way --disk and --rootfs are. On a device it
# is refused before anything is read.
if busybox sh "${payload}/libra2-finish" --bt-firmware "${btdir}" \
	--conf "${bench_conf}" >/dev/null 2>&1; then
	fail "--bt-firmware was accepted without --bench"
else
	pass "--bt-firmware is refused without --bench, like --disk and --rootfs"
fi

# ---------------------------------------------------------------------------
heading "tools/release.sh refuses a finisher built against another release"

# The failure being prevented: a finisher carrying yesterday's hashes reads a
# correctly written device back, finds a hash it does not know, and tells the
# reader not to power-cycle. It is the worst outcome this round can produce, so
# the pipeline is driven rather than read.
shim="${REPO}/tests/minisign-shim.py"
if [ ! -f "${shim}" ] || ! command -v xz >/dev/null 2>&1; then
	missing "no minisign shim or no xz here, so the pipeline could not be driven"
else
	bin="${work}/bin"
	mkdir -p "${bin}"
	cat >"${bin}/minisign" <<EOF
#!/bin/sh
for a in "\$@"; do
	case "\${a}" in
	-*G*) exec python3 "${shim}" "\$@" -W ;;
	esac
done
exec python3 "${shim}" "\$@"
EOF
	chmod 0755 "${bin}/minisign"
	keys="${work}/keys"
	pubs="${work}/pubs"
	mkdir -p "${keys}" "${pubs}"
	PATH="${bin}:${PATH}" minisign -G -p "${pubs}/primary.pub" \
		-s "${keys}/primary.key" -c "test primary" >/dev/null 2>&1 || true

	fout="${work}/fake-out"
	mkdir -p "${fout}/mainline" "${fout}/phase2/finish"
	dd if=/dev/urandom of="${fout}/p1-mainline.ext4" bs=1048576 count=1 2>/dev/null
	dd if=/dev/urandom of="${fout}/mainline/zImage" bs=1024 count=64 2>/dev/null
	cp "${work}/dtb.bin" "${fout}/mainline/imx6sll-kobo-libra2.dtb"
	printf 'a finisher image stands in for the real one here\n' \
		>"${fout}/phase2/finish/fastboot-finish.img"

	git config --global --add safe.directory "${REPO}" >/dev/null 2>&1 || true
	build_no="$(git -C "${REPO}" rev-list --count HEAD 2>/dev/null || echo 0)"
	commit="$(git -C "${REPO}" rev-parse --short HEAD 2>/dev/null || echo unknown)"
	if [ -n "$(git -C "${REPO}" status --porcelain --untracked-files=no 2>/dev/null)" ]; then
		commit="${commit}-dirty"
	fi

	if [ "${build_no}" = "0" ]; then
		missing "no git history reachable here, so the pipeline could not be driven"
	else
		{
			echo "# out/p1-mainline.ext4: content manifest + provenance"
			echo "# sha256 $(sha256sum "${fout}/p1-mainline.ext4" | cut -d' ' -f1)"
			echo "# Version: 0.7.0"
			echo "# Build number: ${build_no}"
			echo "# Commit: ${commit}"
			echo "# SSH access: owner keys only"
		} >"${fout}/p1-manifest.txt"
		notes="${work}/notes.md"
		printf 'The last step of a browser install now exists.\n' >"${notes}"

		good_conf() {
			{
				echo "FINISH_ROOTFS_BYTES=$(size_of "${fout}/p1-mainline.ext4")"
				echo "FINISH_ROOTFS_SHA256=$(sha256sum "${fout}/p1-mainline.ext4" | cut -d' ' -f1)"
				echo "FINISH_KERNEL_BYTES=$(size_of "${fout}/mainline/zImage")"
				echo "FINISH_KERNEL_SHA256=$(sha256sum "${fout}/mainline/zImage" | cut -d' ' -f1)"
				echo "FINISH_DTB_BYTES=$(size_of "${fout}/mainline/imx6sll-kobo-libra2.dtb")"
				echo "FINISH_DTB_SHA256=$(sha256sum "${fout}/mainline/imx6sll-kobo-libra2.dtb" | cut -d' ' -f1)"
			} >"${fout}/phase2/finish/finish-payload.conf"
		}

		stage_release() { # WORKDIR
			PATH="${bin}:${PATH}" MINISIGN="${bin}/minisign" \
				INKHUB_PUB_DIR="${pubs}" \
				bash "${release_sh}" stage --allow-dirty \
				--out "${fout}" --work "$1" --notes "${notes}" \
				--key "${keys}/primary.key" \
				>"${work}/rel.out" 2>"${work}/rel.err"
		}

		good_conf
		if stage_release "${work}/staged-good"; then
			pass "a finisher built against this release's own artefacts is staged"
		else
			fail "the pipeline refused a matching finisher: $(tail -n 5 "${work}/rel.err")"
		fi
		assert_file "and the image is beside the bundle" \
			"${work}/staged-good/fastboot-finish.img"
		assert_contains "and the manifest carries its key for the page" \
			"$(cat "${work}/staged-good/manifest.json" 2>/dev/null || true)" \
			'"finisher_url": "/dl/fastboot-finish.img"'

		good_conf
		sed -i "s|^FINISH_ROOTFS_SHA256=.*|FINISH_ROOTFS_SHA256=$(printf '0%.0s' $(seq 64))|" \
			"${fout}/phase2/finish/finish-payload.conf"
		if stage_release "${work}/staged-stale"; then
			fail "a finisher built against a different system image was staged: $(tail -n 3 "${work}/rel.err")"
		else
			pass "a finisher built against a different system image is refused"
		fi
		assert_contains "and the refusal says how to fix it" \
			"$(cat "${work}/rel.err")" "./mainline/phase2.sh finish"

		rm -f "${fout}/phase2/finish/finish-payload.conf"
		if stage_release "${work}/staged-nameless"; then
			fail "a finisher with nothing saying which release it is for was staged"
		else
			pass "a finisher with no record of what it checks is refused"
		fi

		# ROUND 25 AND ROUND 25C, WHICH PULL IN OPPOSITE DIRECTIONS AND
		# ARE BOTH TRUE. The bundle the device downloads still carries the
		# app image, with the manifest keys the updater reads, because the
		# device's own updater can put a file on the card. The FINISHER
		# does not carry it and must not: it did not fit, and a browser
		# install writes the system and stops there. So the pipeline is
		# driven twice, once for each half.
		dd if=/dev/urandom of="${fout}/koreader.img" bs=1024 count=64 2>/dev/null
		apps_bytes="$(size_of "${fout}/koreader.img")"
		apps_sha="$(sha256sum "${fout}/koreader.img" | cut -d' ' -f1)"
		{
			echo "# out/p1-mainline.ext4: content manifest + provenance"
			echo "# sha256 $(sha256sum "${fout}/p1-mainline.ext4" | cut -d' ' -f1)"
			echo "# Version: 0.7.0"
			echo "# Build number: ${build_no}"
			echo "# Commit: ${commit}"
			echo "# SSH access: owner keys only"
			echo "# KOReader: ON THE CARD, v2026.07.1 (the pin is scripts/fetch-koreader.sh)"
			echo "#   out/koreader.img, ${apps_bytes} bytes of ext4, NOT in this image."
			# ROUND 25b's line, which is the one the pipeline actually reads:
			# everything the release manifest needs about an image the host
			# cannot open, written by the build that made it. Tab separated,
			# because a blurb is a sentence with spaces and commas in it.
			printf '# Card app\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
				koreader koreader.img "${apps_bytes}" KOReader \
				"v2026.07.1 (build ${build_no})" AGPL-3.0 "Books, PDFs and comics"
		} >"${fout}/p1-manifest.txt"
		good_conf
		if stage_release "${work}/staged-apps"; then
			pass "a release whose build made an app image is staged with it"
		else
			fail "the pipeline refused a matching app image: $(tail -n 5 "${work}/rel.err")"
		fi
		assert_file "and the image is published as its own asset" \
			"${work}/staged-apps/koreader.img.xz"
		apps_manifest="$(cat "${work}/staged-apps/manifest.json" 2>/dev/null || true)"
		# ROUND 25b: one key names the images and every fact about one lives
		# under its own stem, which is also the name it mounts under on the
		# device, so an app is spelled once in the whole document.
		assert_contains "the manifest names the images this release offers" \
			"${apps_manifest}" '"apps_offered": "koreader"'
		assert_contains "and the bundle member for this one" "${apps_manifest}" \
			'"koreader_file": "koreader.img.xz"'
		assert_contains "and what it is called once it is on the card" \
			"${apps_manifest}" '"koreader_name": "koreader.img"'
		assert_contains "and the plain sha256 the install reads back against" \
			"${apps_manifest}" "\"koreader_plain_sha256\": \"${apps_sha}\""
		assert_contains "and its own url, for a person putting it back by hand" \
			"${apps_manifest}" '"koreader_url": "/dl/koreader.img.xz"'
		# The four the Add apps page draws before a reader downloads 90 MB of
		# somebody else's software, and the URL a device fetches it from.
		assert_contains "the title the page draws" "${apps_manifest}" \
			'"koreader_title": "KOReader"'
		assert_contains "the one line under it" "${apps_manifest}" \
			'"koreader_blurb": "Books, PDFs and comics"'
		assert_contains "the licence its own text ships under" "${apps_manifest}" \
			'"koreader_licence": "AGPL-3.0"'
		assert_contains "the version the device compares with what it has" \
			"${apps_manifest}" "\"koreader_version\": \"v2026.07.1 (build ${build_no})\""
		assert_contains "and the absolute url a device fetches it from, which is not the page's" \
			"${apps_manifest}" '/releases/download/v'"$(cat "${REPO}/VERSION")"'-b'"${build_no}"'/koreader.img.xz"'
		assert_contains "and the schema moved with the meaning" "${apps_manifest}" \
			'"schema": 3'
		in_bundle="$(tar --list --file "${work}/staged-apps/inkhub-$(cat "${REPO}/VERSION")-b${build_no}.tar" 2>/dev/null || true)"
		assert_contains "and it is inside the bundle the device downloads" \
			"${in_bundle}" "koreader.img.xz"
		sums="$(tar --extract --to-stdout --file "${work}/staged-apps/inkhub-$(cat "${REPO}/VERSION")-b${build_no}.tar" SHA256SUMS 2>/dev/null || true)"
		assert_contains "and the bundle's own checksum file accounts for it" \
			"${sums}" "koreader.img.xz"
		# The finisher in that same staging run carries nothing of it. The
		# manifest's finisher key is the browser's copy, and what the browser
		# installs is the system.
		assert_file "the finisher is staged beside it" \
			"${work}/staged-apps/fastboot-finish.img"

		# THE OTHER HALF. A finisher built before round 25c still names the
		# image it carries in its payload conf, and publishing one would put
		# a file on a reader's card that this release's own manifest does not
		# describe. It is refused, whether or not the release has an image.
		good_conf
		{
			echo "FINISH_APPS_NAME=koreader.img"
			echo "FINISH_APPS_BYTES=${apps_bytes}"
			echo "FINISH_APPS_SHA256=${apps_sha}"
		} >>"${fout}/phase2/finish/finish-payload.conf"
		if stage_release "${work}/staged-carrying-apps"; then
			fail "a finisher that still carries an app image was staged"
		else
			pass "a finisher that still carries an app image is refused"
		fi
		assert_contains "and the refusal says which key gave it away" \
			"$(cat "${work}/rel.err")" "FINISH_APPS_NAME"
		assert_contains "and how to fix it" \
			"$(cat "${work}/rel.err")" "./mainline/phase2.sh finish"

		# And with no image in the release at all, which is the shape every
		# build has once an app is the reader's own choice: the same finisher
		# is refused for the same reason.
		rm -f "${fout}/koreader.img"
		{
			echo "# out/p1-mainline.ext4: content manifest + provenance"
			echo "# sha256 $(sha256sum "${fout}/p1-mainline.ext4" | cut -d' ' -f1)"
			echo "# Version: 0.7.0"
			echo "# Build number: ${build_no}"
			echo "# Commit: ${commit}"
			echo "# SSH access: owner keys only"
		} >"${fout}/p1-manifest.txt"
		good_conf
		{
			echo "FINISH_APPS_NAME=koreader.img"
			echo "FINISH_APPS_BYTES=${apps_bytes}"
			echo "FINISH_APPS_SHA256=${apps_sha}"
		} >>"${fout}/phase2/finish/finish-payload.conf"
		if stage_release "${work}/staged-orphan-apps"; then
			fail "a finisher carrying an app image no manifest describes was staged"
		else
			pass "a finisher carrying an app image this release has none of is refused"
		fi
		# And the release without one is a whole release: same artefacts,
		# a finisher with no app keys, and it stages.
		good_conf
		if stage_release "${work}/staged-no-apps"; then
			pass "a release with no app image and a finisher carrying none is staged"
		else
			fail "the pipeline refused a release with no app image: $(tail -n 5 "${work}/rel.err")"
		fi
		assert_file "and the browser still gets its finisher" \
			"${work}/staged-no-apps/fastboot-finish.img"
	fi
fi

# ---------------------------------------------------------------------------
heading "the built payload"

if [ ! -f "${img}" ]; then
	missing "no ${img}: run ./mainline/phase2.sh finish"
	finish
	exit
fi

imgsize="$(size_of "${img}")"
initramfs_size="$(size_of "${initramfs}")"
end_of_download=$(( $((FASTBOOT_LOAD_ADDR)) + imgsize ))
ramdisk_end=$(( $((FINISH_RAMDISK_ADDR)) + initramfs_size ))

# THE LINE, three times over, the same three assertions round 8a-2 asked of
# Live: the downloaded copy, the resident copy, and the highest address
# anything in the map reaches.
if [ "${end_of_download}" -le "$((FINISH_CEILING))" ]; then
	pass "the downloaded image ends $(printf '0x%08X' "${end_of_download}"), below the line"
else
	fail "the downloaded image ends $(printf '0x%08X' "${end_of_download}"), past ${FINISH_CEILING}"
fi
if [ "${ramdisk_end}" -le "$((FINISH_CEILING))" ]; then
	pass "the resident ramdisk ends $(printf '0x%08X' "${ramdisk_end}"), below the line"
else
	fail "the resident ramdisk ends $(printf '0x%08X' "${ramdisk_end}"), past ${FINISH_CEILING}"
fi
if [ "${end_of_download}" -le "$((FASTBOOT_KERNEL_ADDR))" ]; then
	pass "and it ends below the address its own kernel is copied to, which is what binds"
else
	fail "the download reaches past ${FASTBOOT_KERNEL_ADDR}, where its own kernel goes"
fi
if [ "${imgsize}" -le "$((FASTBOOT_BUF_SIZE))" ]; then
	pass "and cb_download() will take it"
else
	fail "the image is larger than the download buffer"
fi

# What is in it, read out of the archive rather than out of the build log.
if [ -f "${initramfs}" ] && [ -f "${mkcpio}" ]; then
	python3 "${mkcpio}" list "${initramfs}" >"${work}/listing.txt" 2>/dev/null
	awk '{print $5}' "${work}/listing.txt" >"${work}/names.txt"
	for path in init sbin/hwcfg-gate sbin/libra2-finish sbin/ntx-header \
		"etc/libra2-linux/${FINISH_PAYLOAD_CONF##*/}" \
		etc/libra2-linux/finish.conf etc/libra2-linux/layout.conf \
		etc/libra2-linux/gadget.conf etc/init.d/S05libra2-usbgadget \
		etc/init.d/S30libra2-usbnet \
		etc/init.d/S20libra2-display usr/sbin/libra2-waveform \
		usr/sbin/libra2-vcom usr/bin/fbink; do
		if grep -qx "${path}" "${work}/names.txt"; then
			pass "the image carries ${path}"
		else
			fail "the image has no ${path}"
		fi
	done

	# The one path that must NOT be in it. DEVIATIONS 316 and 321: no image
	# this project publishes carries E Ink's waveform, and this one is
	# published beside the release.
	if grep -qx 'lib/firmware/imx/epdc/epdc.fw' "${work}/names.txt"; then
		fail "the image carries E Ink's waveform, which is not ours to hand out"
	else
		pass "and no E Ink waveform: it reads the device's own off its slot at boot"
	fi

	# AND NO APP IMAGE, round 25c, read out of the archive for the same
	# reason: the size arithmetic above would catch a big one and would say
	# nothing about a small one, and either way this payload is not how an
	# app gets onto a reader's card.
	stowaway="$(grep -E '\.img(\.[a-z0-9]+)?$' "${work}/names.txt" || true)"
	if [ -n "${stowaway}" ]; then
		fail "the image carries an app image: ${stowaway}"
	else
		pass "and no app image: this payload installs the system and stops"
	fi

	# Not a fork of anything. The gate, the display bring-up and the two
	# per-unit readers are the shipped files, byte for byte.
	for pair in "sbin/hwcfg-gate:${gate_payload}/hwcfg-gate" \
		"etc/init.d/S20libra2-display:${shipped}/etc/init.d/S20libra2-display" \
		"etc/init.d/S05libra2-usbgadget:${gadget_init}" \
		"etc/libra2-linux/gadget.conf:${gadget_conf}" \
		"usr/sbin/libra2-vcom:${shipped}/usr/sbin/libra2-vcom" \
		"usr/sbin/libra2-waveform:${shipped}/usr/sbin/libra2-waveform"; do
		inside="${pair%%:*}"
		src_file="${pair##*:}"
		python3 "${mkcpio}" cat "${initramfs}" "${inside}" \
			>"${work}/from-image.bin" 2>/dev/null
		if cmp -s "${src_file}" "${work}/from-image.bin"; then
			pass "${inside} in the image is the shipped file"
		else
			fail "${inside} in the image is not ${src_file}"
		fi
	done

	# And the finisher in the image is the finisher in the tree, fold and
	# all. The fold is the whole of round 18c and it is the kind of change
	# that passes every source assertion in this file while the image beside
	# it still carries yesterday's payload.
	python3 "${mkcpio}" cat "${initramfs}" sbin/libra2-finish \
		>"${work}/from-image.bin" 2>/dev/null
	if cmp -s "${payload}/libra2-finish" "${work}/from-image.bin"; then
		pass "sbin/libra2-finish in the image is the finisher in the tree"
	else
		fail "sbin/libra2-finish in the image is not ${payload}/libra2-finish"
	fi
	if grep -q '^glass_fold() {$' "${work}/from-image.bin"; then
		pass "and the copy in the image folds its own sentences before fbink sees them"
	else
		fail "the finisher in the image has no glass_fold: it would break words mid-word on the glass"
	fi
fi

# And what it checks the card against, read out of the file the build leaves
# beside the image.
built_conf="${out}/finish-payload.conf"
if [ -f "${built_conf}" ]; then
	# shellcheck source=/dev/null
	. "${built_conf}"
	for pair in "FINISH_ROOTFS_SHA256:${FINISH_ROOTFS_SHA256:-}" \
		"FINISH_KERNEL_SHA256:${FINISH_KERNEL_SHA256:-}" \
		"FINISH_DTB_SHA256:${FINISH_DTB_SHA256:-}"; do
		key="${pair%%:*}"
		value="${pair##*:}"
		case "${value}" in
		[0-9a-f]*)
			if [ "${#value}" -eq 64 ]; then
				pass "${key} is a sha256"
			else
				fail "${key} is ${#value} characters, not 64"
			fi
			;;
		*) fail "${key} is not a hash: '${value}'" ;;
		esac
	done
	if [ -f "${OUT}/p1-mainline.ext4" ]; then
		want="$(sha256sum "${OUT}/p1-mainline.ext4" | cut -d' ' -f1)"
		assert_eq "and the system it checks is the one in out/" \
			"${want}" "${FINISH_ROOTFS_SHA256:-}"
	fi
	if [ -f "${OUT}/mainline/zImage" ]; then
		want="$(sha256sum "${OUT}/mainline/zImage" | cut -d' ' -f1)"
		assert_eq "and the kernel is the bare zImage in out/" \
			"${want}" "${FINISH_KERNEL_SHA256:-}"
	fi
	# Three payloads and no fourth, in the file the release pipeline reads.
	if grep -q '^FINISH_APPS' "${built_conf}"; then
		fail "${built_conf} still names an app image, so this image was built before round 25c"
	else
		pass "and it names no app image at all"
	fi
else
	missing "no ${built_conf} beside the image"
fi

finish

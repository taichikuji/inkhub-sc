#!/usr/bin/env bash
#
# tools/arm-experiment.sh against a REAL block device, not a file.
#
# tests/67-arm-experiment.sh drives it against images, which exercises the
# logic but not the thing it will actually be pointed at: a block device, where
# writes go through the block layer and a read-back can come from a cache
# rather than the medium. This runs in the privileged stage, on a loop device,
# for the same reason tests/90-installer-loop.sh does.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/phase2.conf
. "${REPO}/mainline/phase2/phase2.conf"
# shellcheck source=layout.conf
. "${REPO}/layout.conf"

tool="${REPO}/tools/arm-experiment.sh"
tmp="$(mktemp -d)"
loopdev=""

cleanup() {
	[ -n "${loopdev}" ] && losetup --detach "${loopdev}" 2>/dev/null
	rm -rf "${tmp}"
}
trap cleanup EXIT

heading "a loop device standing in for the card"

if ! command -v losetup >/dev/null 2>&1; then
	skip "no losetup here"
	finish
	exit
fi

img="${tmp}/card.img"
dd if=/dev/zero of="${img}" bs=1M count=4 2>/dev/null
"${REPO}/tools/ubootenv.sh" build \
	"bootcmd=mmc dev 0;if run loadimage; then run mmcboot; fi; " \
	"bootdelay=1" --to "${tmp}/env.bin" 2>/dev/null
dd if="${tmp}/env.bin" of="${img}" bs=512 seek=1536 conv=notrunc 2>/dev/null

if ! loopdev="$(losetup --find --show "${img}" 2>/dev/null)"; then
	skip "could not attach a loop device (needs --privileged)"
	finish
	exit
fi
pass "attached ${loopdev}"

if [ -b "${loopdev}" ]; then pass "it is a block device"; else fail "it is not a block device"; fi

heading "arm and disarm, on the block device"

out="$("${tool}" status --disk "${loopdev}" 2>&1)"
assert_contains "status reads it" "${out}" "disarmed"

assert_ok "arm" "${tool}" arm --disk "${loopdev}" --i-have-a-verified-backup

# Read it back through the block device...
want="$(printf '%s' "${PHASE2_FLAG_TOKEN_UBOOT#0x}" | sed -E 's/(..)(..)(..)(..)/\4\3\2\1/')"
assert_eq "the token is there, read through the device" "${want}" \
	"$(hex_at "${loopdev}" $((PHASE2_FLAG_SECTOR * 512)) 4)"

# ...and out of the backing file, which is what proves the write reached the
# medium rather than a page cache the tool itself just wrote.
sync
losetup --detach "${loopdev}"
loopdev=""
assert_eq "and it is in the backing file too" "${want}" \
	"$(hex_at "${img}" $((PHASE2_FLAG_SECTOR * 512)) 4)"

loopdev="$(losetup --find --show "${img}")"
assert_ok "disarm" "${tool}" disarm --disk "${loopdev}" --i-have-a-verified-backup
sync
assert_eq "the sector is zeros again" "00000000" \
	"$(hex_at "${loopdev}" $((PHASE2_FLAG_SECTOR * 512)) 4)"

heading "the environment block is untouched by all of that"

assert_ok "it still verifies" "${REPO}/tools/ubootenv.sh" verify \
	--from "${loopdev}" --offset "$((UBOOT_ENV_OFFSET))"

heading "writing the phase 2 environment onto a device, then reading it back"

# Not a device write in this round: this is the loop device, and it is the
# rehearsal for the one command in ENV-DIFF.md that phase 2 runs for real.
if [ -f "${OUT}/phase2/new-env.bin" ]; then
	dd if="${OUT}/phase2/new-env.bin" of="${loopdev}" bs=512 seek=1536 \
		conv=fsync 2>/dev/null
	sync
	if dd if="${loopdev}" bs=512 skip=1536 count=16 2>/dev/null |
		cmp -s - "${OUT}/phase2/new-env.bin"; then
		pass "the block read back byte for byte, as ENV-DIFF.md's recipe expects"
	else
		fail "the block did not read back byte for byte"
	fi
	assert_ok "and the written environment verifies on the device" \
		"${REPO}/tools/ubootenv.sh" verify --from "${loopdev}" \
		--offset "$((UBOOT_ENV_OFFSET))"
	assert_eq "with the phase 2 bootcmd in it" \
		"${PHASE2_BOOTCMD_PROLOGUE}${PHASE2_STOCK_BOOTCMD}" \
		"$("${REPO}/tools/ubootenv.sh" get bootcmd --from "${loopdev}" \
			--offset "$((UBOOT_ENV_OFFSET))" 2>/dev/null)"

	# And the tool still recognises the card afterwards, which it must,
	# because arming happens after the environment is written.
	assert_ok "arm still works against the rewritten card" \
		"${tool}" arm --disk "${loopdev}" --i-have-a-verified-backup
else
	skip "out/phase2/new-env.bin is absent: run ./mainline/phase2.sh build"
fi

# The fastboot alternative, docs/fastboot-entry.md section 10 procedure A. The
# same rehearsal, over the top of the block just written, because on the device
# it is one or the other and the second write has to land on the first.
if [ -f "${OUT}/phase2/new-env-fastboot.bin" ]; then
	dd if="${OUT}/phase2/new-env-fastboot.bin" of="${loopdev}" bs=512 seek=1536 \
		conv=fsync 2>/dev/null
	sync
	if dd if="${loopdev}" bs=512 skip=1536 count=16 2>/dev/null |
		cmp -s - "${OUT}/phase2/new-env-fastboot.bin"; then
		pass "the fastboot block read back byte for byte"
	else
		fail "the fastboot block did not read back byte for byte"
	fi
	assert_ok "and it verifies on the device" \
		"${REPO}/tools/ubootenv.sh" verify --from "${loopdev}" \
		--offset "$((UBOOT_ENV_OFFSET))"
	assert_eq "with the fastboot bootcmd in it, over the top of the other one" \
		"${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}${PHASE2_STOCK_BOOTCMD}" \
		"$("${REPO}/tools/ubootenv.sh" get bootcmd --from "${loopdev}" \
			--offset "$((UBOOT_ENV_OFFSET))" 2>/dev/null)"

	# The flag lives one sector past the environment, so writing 8192 bytes
	# at 1536 must not disturb it. Kobo's own 128 KiB write does; ours does
	# not, and that difference is the reason arm/disarm survives ours.
	assert_ok "and the armed flag survived the write" \
		"${tool}" status --disk "${loopdev}"
	# The producer here is the thing under test, so its status and its
	# output are taken separately rather than flattened into one pipeline.
	# Under pipefail `tool | grep -q ARMED` meant "exited 0 AND said ARMED",
	# and that is the claim kept; a status command that fell over now says
	# so instead of being reported as a cleared flag (tests/lib.sh,
	# DEVIATIONS 208/210).
	if arm_out="$("${tool}" status --disk "${loopdev}" 2>&1)"; then
		arm_rc=0
	else
		arm_rc=$?
	fi
	case "${arm_rc}:${arm_out}" in
	0:*ARMED*) pass "the flag is still armed after an 8 KiB environment write" ;;
	0:*) fail "the environment write cleared the flag sector" ;;
	*) fail "the flag could not be read back: ${tool} status exited ${arm_rc}" ;;
	esac
else
	skip "out/phase2/new-env-fastboot.bin is absent: run ./mainline/phase2.sh build"
fi

finish

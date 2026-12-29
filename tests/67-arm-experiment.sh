#!/usr/bin/env bash
#
# tools/arm-experiment.sh is the only thing round 2c produces that writes to
# the device, so every refusal it makes is tested, against synthetic cards
# built here. tests/91-arm-experiment-loop.sh runs the same tool against a real
# loop device in the privileged stage.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/phase2.conf
. "${REPO}/mainline/phase2/phase2.conf"
# shellcheck source=layout.conf
. "${REPO}/layout.conf"

tool="${REPO}/tools/arm-experiment.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

# A card is 2 MiB with a valid U-Boot environment at 0xC0000 and zeros at the
# flag sector: the smallest thing the tool will agree to look at.
make_card() {
	dd if=/dev/zero of="$1" bs=1M count=2 2>/dev/null
	"${REPO}/tools/ubootenv.sh" build \
		"bootcmd=mmc dev 0;if run loadimage; then run mmcboot; fi; " \
		"bootdelay=1" --to "${tmp}/env.bin" 2>/dev/null
	dd if="${tmp}/env.bin" of="$1" bs=512 seek=1536 conv=notrunc 2>/dev/null
}

heading "the tool exists and explains itself"

assert_file "tools/arm-experiment.sh" "${tool}"
if [ -x "${tool}" ]; then pass "it is executable"; else fail "it is not executable"; fi
out="$("${tool}" --help 2>&1)"
assert_contains "the help explains what the flag is" "${out}" "one-shot"
assert_contains "and names the sector" "${out}" "1552"

heading "status on a fresh card"

make_card "${tmp}/card.img"
out="$("${tool}" status --disk "${tmp}/card.img" 2>&1)"
assert_contains "reports the sector it looked at" "${out}" "sector 1552"
assert_contains "and calls it disarmed" "${out}" "disarmed"

heading "arming and disarming"

assert_refuses "arm without the backup flag" \
	"${tool}" arm --disk "${tmp}/card.img"
out="$("${tool}" arm --disk "${tmp}/card.img" 2>&1 || true)"
assert_contains "and says which flag is missing" "${out}" "--i-have-a-verified-backup"

assert_ok "arm with it" \
	"${tool}" arm --disk "${tmp}/card.img" --i-have-a-verified-backup

# The bytes on the card are what U-Boot's itest.l will read as the token.
want="$(printf '%s' "${PHASE2_FLAG_TOKEN_UBOOT#0x}" | sed -E 's/(..)(..)(..)(..)/\4\3\2\1/')"
assert_eq "the four bytes at the flag sector are the token, low byte first" \
	"${want}" "$(hex_at "${tmp}/card.img" $((PHASE2_FLAG_SECTOR * 512)) 4)"
assert_contains "status now says armed" \
	"$("${tool}" status --disk "${tmp}/card.img" 2>&1)" "ARMED"

# Arming twice is not an error: the sector already holds our own token.
assert_ok "arming an already armed card is allowed" \
	"${tool}" arm --disk "${tmp}/card.img" --i-have-a-verified-backup

assert_ok "disarm" \
	"${tool}" disarm --disk "${tmp}/card.img" --i-have-a-verified-backup
assert_eq "the sector is zeros again" "00000000" \
	"$(hex_at "${tmp}/card.img" $((PHASE2_FLAG_SECTOR * 512)) 4)"

heading "nothing outside the flag sector is touched"

make_card "${tmp}/before.img"
cp "${tmp}/before.img" "${tmp}/after.img"
"${tool}" arm --disk "${tmp}/after.img" --i-have-a-verified-backup >/dev/null 2>&1
# Compare everything except the one sector.
dd if="${tmp}/before.img" of="${tmp}/b1.bin" bs=512 count=1552 2>/dev/null
dd if="${tmp}/after.img" of="${tmp}/a1.bin" bs=512 count=1552 2>/dev/null
dd if="${tmp}/before.img" of="${tmp}/b2.bin" bs=512 skip=1553 2>/dev/null
dd if="${tmp}/after.img" of="${tmp}/a2.bin" bs=512 skip=1553 2>/dev/null
if cmp -s "${tmp}/b1.bin" "${tmp}/a1.bin"; then
	pass "everything before the flag sector is unchanged"
else
	fail "something before the flag sector changed"
fi
if cmp -s "${tmp}/b2.bin" "${tmp}/a2.bin"; then
	pass "everything after the flag sector is unchanged"
else
	fail "something after the flag sector changed"
fi
assert_ok "and the environment still verifies" "${REPO}/tools/ubootenv.sh" verify \
	--from "${tmp}/after.img" --offset "$((UBOOT_ENV_OFFSET))"

heading "it refuses what it should refuse"

assert_refuses "a partition instead of the whole disk" \
	"${tool}" status --disk /dev/mmcblk0p1
out="$("${tool}" status --disk /dev/mmcblk0p1 2>&1 || true)"
assert_contains "and says why" "${out}" "looks like a partition"

dd if=/dev/zero of="${tmp}/blank.img" bs=1M count=2 2>/dev/null
assert_refuses "a card with no U-Boot environment" \
	"${tool}" arm --disk "${tmp}/blank.img" --i-have-a-verified-backup
out="$("${tool}" arm --disk "${tmp}/blank.img" --i-have-a-verified-backup 2>&1 || true)"
assert_contains "and says it does not look like a Kobo card" "${out}" "does not look like a Kobo card"

make_card "${tmp}/badenv.img"
printf 'X' | dd of="${tmp}/badenv.img" bs=1 seek=$((UBOOT_ENV_OFFSET + 64)) conv=notrunc 2>/dev/null
assert_refuses "a card whose environment fails its CRC" \
	"${tool}" arm --disk "${tmp}/badenv.img" --i-have-a-verified-backup

make_card "${tmp}/junk.img"
printf 'JUNKJUNK' | dd of="${tmp}/junk.img" bs=1 \
	seek=$((PHASE2_FLAG_SECTOR * 512)) conv=notrunc 2>/dev/null
assert_refuses "a flag sector holding something that is not ours" \
	"${tool}" arm --disk "${tmp}/junk.img" --i-have-a-verified-backup
out="$("${tool}" arm --disk "${tmp}/junk.img" --i-have-a-verified-backup 2>&1 || true)"
assert_contains "and refuses to overwrite it" "${out}" "Refusing to overwrite"

make_card "${tmp}/dirty.img"
printf 'x' | dd of="${tmp}/dirty.img" bs=1 \
	seek=$((PHASE2_FLAG_SECTOR * 512 + 300)) conv=notrunc 2>/dev/null
assert_refuses "a flag sector with anything after the first four bytes" \
	"${tool}" arm --disk "${tmp}/dirty.img" --i-have-a-verified-backup

assert_refuses "a device that is not there" "${tool}" status --disk "${tmp}/nope.img"
assert_refuses "an unknown command" "${tool}" frobnicate --disk "${tmp}/card.img"
assert_refuses "an unknown option" "${tool}" status --disk "${tmp}/card.img" --wat
assert_refuses "a non-numeric sector" \
	"${tool}" status --disk "${tmp}/card.img" --sector twelve

heading "its default target is the whole card, not a partition"

assert_eq "default disk" "${TARGET_DISK}" \
	"$(sed -n 's/^DEFAULT_DISK=//p' "${tool}")"

finish

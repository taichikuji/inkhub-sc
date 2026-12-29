#!/usr/bin/env bash
#
# The whole-card image. Secondary in round 1, but assembling it is what turns
# docs/boot-chain.md from a claim into something checkable: every offset in
# layout.conf is cited from Kobo's U-Boot, and this asserts the bytes land
# there.
#
# Also checks --donor semantics: the parts of the raw region that identify this
# specific device must come through byte for byte, and the parts we build must
# overwrite the donor's.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"

for f in "${OUT}/rootfs.ext4" "${OUT}/uboot/u-boot.imx" "${OUT}/kernel/zImage"; do
	[ -f "${f}" ] || {
		skip "card image needs ${f}; run ./build.sh first"
		finish
		exit
	}
done

work=/build/test-card
rm -rf "${work}"
mkdir -p "${work}"
donor="${work}/donor.img"

heading "building a synthetic donor card"

if "${REPO}/tests/make-synthetic-card.sh" "${donor}" 2 >/dev/null 2>&1; then
	pass "synthetic donor built"
else
	fail "could not build the synthetic donor"
	finish
	exit
fi

heading "image without a donor"

if LIBRA2_DONOR="" "${REPO}/scripts/in-container/make-card-image.sh" >/dev/null 2>&1; then
	pass "make-card-image.sh runs without a donor"
else
	fail "make-card-image.sh failed without a donor"
fi

nodonor="${OUT}/libra2-linux-nodonor.img"
assert_file "no-donor image is named -nodonor" "${nodonor}"
if [ -f "${nodonor}" ]; then
	assert_ne "no serial number without a donor" "SN-" "$(str_at "${nodonor}" "$((SERIAL_OFFSET))" 3)"
	assert_ne "no hwconfig without a donor" "HW CONFIG " \
		"$(str_at "${nodonor}" "$((HWCONFIG_OFFSET))" 10)"
fi

heading "image with a donor"

if LIBRA2_DONOR="${donor}" "${REPO}/scripts/in-container/make-card-image.sh" >/dev/null 2>&1; then
	pass "make-card-image.sh runs with a donor"
else
	fail "make-card-image.sh failed with a donor"
	finish
	exit
fi

img="${OUT}/libra2-linux.img"
assert_file "donor image produced" "${img}"

heading "donor blocks came through byte for byte"

# The serial number block and the hwconfig block identify this specific device
# and cannot be regenerated. They must be identical to the donor's.
assert_eq "serial block identical" \
	"$(hex_at "${donor}" "$((SERIAL_OFFSET))" "$((SERIAL_LENGTH))")" \
	"$(hex_at "${img}" "$((SERIAL_OFFSET))" "$((SERIAL_LENGTH))")"
assert_eq "serial reads back as SN-" "SN-N418000000000001" \
	"$(str_at "${img}" "$((SERIAL_OFFSET))" 19)"

assert_eq "hwconfig block identical" \
	"$(hex_at "${donor}" "$((HWCONFIG_OFFSET))" "${HWCONFIG_LENGTH}")" \
	"$(hex_at "${img}" "$((HWCONFIG_OFFSET))" "${HWCONFIG_LENGTH}")"
assert_eq "hwconfig magic present" "HW CONFIG " \
	"$(str_at "${img}" "$((HWCONFIG_OFFSET))" 10)"

heading "our own blobs overwrote the donor's"

assert_eq "IVT tag at 0x400" "d1" "$(hex_at "${img}" "$((UBOOT_OFFSET))" 1)"
assert_eq "u-boot.imx first 64 bytes match our build" \
	"$(hex_at "${OUT}/uboot/u-boot.imx" 0 64)" \
	"$(hex_at "${img}" "$((UBOOT_OFFSET))" 64)"

assert_eq "zImage magic at the kernel offset" "18286f01" \
	"$(hex_at "${img}" "$((KERNEL_OFFSET + 36))" 4)"
assert_eq "device tree magic at the DTB offset" "d00dfeed" \
	"$(hex_at "${img}" "$((DTB_OFFSET))" 4)"

heading "NTX blob headers"

# U-Boot reads a 16 byte record in the sector before each raw blob: magic
# FF F5 AF FF at 0x1F0, 78 56 34 12 at 0x1F4, payload size as u32 LE at 0x1F8.
for pair in "kernel:$((KERNEL_OFFSET)):${OUT}/kernel/zImage" \
	"device tree:$((DTB_OFFSET)):${OUT}/kernel/imx6sll-e70k14b00.dtb"; do
	name="${pair%%:*}"
	rest="${pair#*:}"
	off="${rest%%:*}"
	src="${rest#*:}"
	hdr=$((off - 512))
	assert_eq "${name} header magic" "fff5afff" "$(hex_at "${img}" "$((hdr + 0x1F0))" 4)"
	assert_eq "${name} header pattern" "78563412" "$(hex_at "${img}" "$((hdr + 0x1F4))" 4)"
	assert_eq "${name} header size" "$(stat -c%s "${src}")" \
		"$(le32_at "${img}" "$((hdr + 0x1F8))")"
done

heading "partition table"

assert_eq "MBR signature" "55aa" "$(hex_at "${img}" 510 2)"

p1_start="$(le32_at "${img}" $((0x1BE + 8)))"
p1_size="$(le32_at "${img}" $((0x1BE + 12)))"
p1_type="$(hex_at "${img}" $((0x1BE + 4)) 1)"
p2_start="$(le32_at "${img}" $((0x1CE + 8)))"
p2_size="$(le32_at "${img}" $((0x1CE + 12)))"
p2_type="$(hex_at "${img}" $((0x1CE + 4)) 1)"

assert_eq "p1 starts where layout.conf says" "${IMAGE_PART1_START_SECTOR}" "${p1_start}"
assert_eq "p1 is the configured size" "$((IMAGE_PART1_SIZE_MIB * 2048))" "${p1_size}"
assert_eq "p1 type is FAT32 LBA" "0c" "${p1_type}"
assert_eq "p2 follows p1" "$((IMAGE_PART1_START_SECTOR + IMAGE_PART1_SIZE_MIB * 2048))" "${p2_start}"
assert_eq "p2 is the configured size" "$((IMAGE_PART2_SIZE_MIB * 2048))" "${p2_size}"
assert_eq "p2 type is Linux" "83" "${p2_type}"

# The first partition must start after the last raw blob, or a filesystem would
# sit on top of the logo region.
if [ "$((p1_start * 512))" -ge "$((DONOR_REGION_END))" ]; then
	pass "p1 starts after the raw front region"
else
	fail "p1 starts at byte $((p1_start * 512)), inside the raw region that ends at $((DONOR_REGION_END))"
fi

heading "partition contents"

assert_contains "p1 holds a FAT filesystem" \
	"$(str_at "${img}" $((p1_start * 512 + 82)) 8)" "FAT"
assert_eq "p2 holds an ext filesystem" "53ef" \
	"$(hex_at "${img}" $((p2_start * 512 + 1080)) 2)"
assert_eq "p2 is our rootfs image" \
	"$(hex_at "${OUT}/rootfs.ext4" 1024 256)" \
	"$(hex_at "${img}" $((p2_start * 512 + 1024)) 256)"

rm -f "${nodonor}" "${nodonor}.sha256" "${img}" "${img}.sha256"
rm -rf "${work}"

finish

#!/usr/bin/env bash
#
# out/phase2/fastboot-boot.img: the Android boot image this bootloader's
# do_boota() would accept, and the address arithmetic that makes it safe.
#
# The invariant assertions run whether or not the image has been built. The
# artefact assertions skip without it (./mainline/phase2.sh build), or fail
# under --strict.
#
# What this file does NOT assert, because it cannot: that fastboot can be
# entered. It cannot, on this hardware. docs/fastboot-entry.md section 2 is the
# trace, and tests/60-uboot.sh carries the one assertion about it that can be
# made from our own build.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/fastboot.conf
. "${REPO}/mainline/phase2/fastboot.conf"

out="${OUT}/phase2"
img="${out}/fastboot-boot.img"
mainline_out="${OUT}/mainline"
strict="${LIBRA2_STRICT:-0}"

# Header field offsets, from struct andr_img_hdr in the vendor tree's
# include/android_image.h. Named rather than inlined so a wrong one is wrong in
# one place.
OFF_MAGIC=0
OFF_KERNEL_SIZE=8
OFF_KERNEL_ADDR=12
OFF_RAMDISK_SIZE=16
OFF_RAMDISK_ADDR=20
OFF_SECOND_SIZE=24
OFF_SECOND_ADDR=28
OFF_TAGS_ADDR=32
OFF_PAGE_SIZE=36
OFF_UNUSED0=40
OFF_UNUSED1=44
OFF_NAME=48
OFF_CMDLINE=64
HDR_BYTES=608

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1"
	else
		skip "$1"
	fi
}

heading "the addresses, before anything is built"

# 0x10008000 is not a load address to this bootloader. android_image_get_kernel_addr()
# returns hdr+page_size for exactly that value (common/image-android.c:16 and :33-36),
# so an image carrying it boots in place and silently ignores where it was
# asked to go.
assert_ne "the kernel address is not the AOSP boot-in-place sentinel" \
	"$((0x10008000))" "$((FASTBOOT_KERNEL_ADDR))"

for name in FASTBOOT_LOAD_ADDR FASTBOOT_KERNEL_ADDR FASTBOOT_SECOND_ADDR FASTBOOT_TAGS_ADDR; do
	v="$((${!name}))"
	if [ "${v}" -ge "$((FASTBOOT_DRAM_BASE))" ] && [ "${v}" -lt "$((FASTBOOT_DRAM_END))" ]; then
		pass "${name} is inside DRAM"
	else
		fail "${name} = ${!name} is outside DRAM"
	fi
	if [ "${v}" -lt "$((FASTBOOT_UBOOT_TEXT_BASE))" ]; then
		pass "${name} is below U-Boot's link address"
	else
		fail "${name} = ${!name} is at or above ${FASTBOOT_UBOOT_TEXT_BASE}"
	fi
done

# do_boota() memmoves the device tree out of the downloaded image and into
# hdr->second_addr. If second_addr sat inside the kernel's landing zone, one of
# the two moves would eat the other.
if [ "$((FASTBOOT_SECOND_ADDR))" -gt "$((FASTBOOT_KERNEL_ADDR))" ]; then
	pass "the device tree lands above the kernel"
else
	fail "the device tree at ${FASTBOOT_SECOND_ADDR} is not above the kernel at ${FASTBOOT_KERNEL_ADDR}"
fi
if [ "$((FASTBOOT_KERNEL_ADDR))" -gt "$((FASTBOOT_LOAD_ADDR))" ]; then
	pass "the kernel lands above the downloaded image"
else
	fail "the kernel at ${FASTBOOT_KERNEL_ADDR} is not above the download buffer at ${FASTBOOT_LOAD_ADDR}"
fi

# Both halves of the ramdisk pair have to be zero together. With size 0 and
# address 0, do_boota() moves nothing and boot_get_ramdisk() takes the
# rd_data == 0 exit and reports no ramdisk (common/image.c:1072-1073). A
# non-zero address with a zero size instead leaves rd_start == rd_end at that
# address, which is a different code path for no benefit.
assert_eq "the ramdisk address is zero, matching a zero-length ramdisk" \
	"0" "$((FASTBOOT_RAMDISK_ADDR))"

assert_eq "the page size is 2048" "2048" "$((FASTBOOT_PAGE_SIZE))"

# hdr->cmdline is 512 bytes including its terminator (ANDR_BOOT_ARGS_SIZE).
if [ "${#FASTBOOT_CMDLINE}" -lt 512 ]; then
	pass "the command line fits the header field"
else
	fail "the command line is ${#FASTBOOT_CMDLINE} bytes and the field holds 511"
fi
# hdr->name is 16 including its terminator (ANDR_BOOT_NAME_SIZE).
if [ "${#FASTBOOT_IMAGE_NAME}" -lt 16 ]; then
	pass "the image name fits the header field"
else
	fail "the image name is ${#FASTBOOT_IMAGE_NAME} bytes and the field holds 15"
fi

# The command line is only read when bootargs is empty, and on the only entry
# path in the source it is not empty. It still has to be a command line that
# would boot, because the one time it is read is the time it matters.
assert_contains "the command line names a root filesystem" "${FASTBOOT_CMDLINE}" "root=/dev/mmcblk0p1"
assert_contains "the command line names its type" "${FASTBOOT_CMDLINE}" "rootfstype=ext4"

heading "the built image"

if [ ! -f "${img}" ]; then
	missing "no ${img} - run ./mainline/phase2.sh build"
	finish
	exit
fi

assert_eq "the magic is ANDROID!" "ANDROID!" "$(str_at "${img}" "${OFF_MAGIC}" 8)"

page_size="$(le32_at "${img}" "${OFF_PAGE_SIZE}")"
assert_eq "the page size in the header" "$((FASTBOOT_PAGE_SIZE))" "${page_size}"

assert_eq "the kernel load address" "$((FASTBOOT_KERNEL_ADDR))" \
	"$(le32_at "${img}" "${OFF_KERNEL_ADDR}")"
assert_eq "the ramdisk load address" "$((FASTBOOT_RAMDISK_ADDR))" \
	"$(le32_at "${img}" "${OFF_RAMDISK_ADDR}")"
assert_eq "the second-stage load address" "$((FASTBOOT_SECOND_ADDR))" \
	"$(le32_at "${img}" "${OFF_SECOND_ADDR}")"
assert_eq "the tags address" "$((FASTBOOT_TAGS_ADDR))" \
	"$(le32_at "${img}" "${OFF_TAGS_ADDR}")"

assert_eq "the ramdisk is empty" "0" "$(le32_at "${img}" "${OFF_RAMDISK_SIZE}")"
assert_eq "unused[0] is zero" "0" "$(le32_at "${img}" "${OFF_UNUSED0}")"
assert_eq "unused[1] is zero" "0" "$(le32_at "${img}" "${OFF_UNUSED1}")"

assert_eq "the image name" "${FASTBOOT_IMAGE_NAME}" \
	"$(str_at "${img}" "${OFF_NAME}" 16)"
assert_eq "the command line" "${FASTBOOT_CMDLINE}" \
	"$(str_at "${img}" "${OFF_CMDLINE}" 512)"

# The header is one page; nothing may follow it before the page boundary.
assert_eq "the header's tail is padding" \
	"$(printf '00%.0s' $(seq 1 $((page_size - HDR_BYTES))))" \
	"$(hex_at "${img}" "${HDR_BYTES}" $((page_size - HDR_BYTES)))"

kernel_size="$(le32_at "${img}" "${OFF_KERNEL_SIZE}")"
second_size="$(le32_at "${img}" "${OFF_SECOND_SIZE}")"

if [ -f "${mainline_out}/zImage" ]; then
	assert_eq "the kernel size is the mainline zImage's" \
		"$(stat -c%s "${mainline_out}/zImage")" "${kernel_size}"
	if cmp -s -i "${page_size}:0" -n "${kernel_size}" "${img}" "${mainline_out}/zImage"; then
		pass "the kernel bytes are the mainline zImage, unmodified"
	else
		fail "the kernel section does not match ${mainline_out}/zImage"
	fi
else
	missing "no ${mainline_out}/zImage to compare the kernel section against"
fi

# ALIGN(kernel_size, page_size), which is where do_boota() looks for the next
# section (f_fastboot.c:1988).
kernel_pages=$(((kernel_size + page_size - 1) / page_size))
second_off=$((page_size + kernel_pages * page_size))

if [ -f "${mainline_out}/imx6sll-kobo-libra2.dtb" ]; then
	assert_eq "the second-stage size is the device tree's" \
		"$(stat -c%s "${mainline_out}/imx6sll-kobo-libra2.dtb")" "${second_size}"
	if cmp -s -i "${second_off}:0" -n "${second_size}" \
		"${img}" "${mainline_out}/imx6sll-kobo-libra2.dtb"; then
		pass "the second-stage bytes are the device tree, unmodified"
	else
		fail "the second-stage section does not match the device tree"
	fi
	# Belt and braces: it has to still be a device tree where the bootloader
	# will look for one. 0xd00dfeed, big endian, is the FDT magic.
	assert_eq "the second-stage section starts with the FDT magic" \
		"d00dfeed" "$(hex_at "${img}" "${second_off}" 4)"
else
	missing "no ${mainline_out}/imx6sll-kobo-libra2.dtb to compare against"
fi

# android_image_get_end(): header page, then each section rounded up.
second_pages=$(((second_size + page_size - 1) / page_size))
expected=$((page_size + kernel_pages * page_size + second_pages * page_size))
assert_eq "the file is exactly android_image_get_end()" \
	"${expected}" "$(stat -c%s "${img}")"

heading "the image against the memory map it will be dropped into"

size="$(stat -c%s "${img}")"

# do_boota() reads the kernel and the device tree out of the downloaded image
# after it has started writing to their load addresses. Overlap here is silent
# corruption, not an error.
if [ $((FASTBOOT_LOAD_ADDR + size)) -le $((FASTBOOT_KERNEL_ADDR)) ]; then
	pass "the downloaded image ends before the kernel's load address"
else
	fail "the image would reach ${size} bytes past ${FASTBOOT_LOAD_ADDR}, into ${FASTBOOT_KERNEL_ADDR}"
fi
if [ $((FASTBOOT_KERNEL_ADDR + kernel_size)) -le $((FASTBOOT_SECOND_ADDR)) ]; then
	pass "the loaded kernel ends before the device tree's load address"
else
	fail "the kernel would reach past ${FASTBOOT_SECOND_ADDR}"
fi
if [ "${size}" -le $((FASTBOOT_BUF_SIZE)) ]; then
	pass "the image is inside CONFIG_FASTBOOT_BUF_SIZE"
else
	fail "the image is ${size} bytes and cb_download() refuses over ${FASTBOOT_BUF_SIZE}"
fi

heading "tools/mkbootimg.py refuses what the bootloader would misread"

mk="${REPO}/tools/mkbootimg.py"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT
printf 'kernel' >"${tmp}/k"
printf 'dtb' >"${tmp}/d"
printf 'rd' >"${tmp}/r"

# The sentinel again, this time against the writer rather than the constant.
# An image carrying 0x10008000 boots in place and ignores where it was asked to
# go, so building one by accident has to be impossible.
assert_refuses "the AOSP boot-in-place kernel address is refused" \
	python3 "${mk}" --kernel "${tmp}/k" --kernel-addr 0x10008000 -o "${tmp}/o.img"
assert_ok "and permitted when it is asked for explicitly" \
	python3 "${mk}" --kernel "${tmp}/k" --kernel-addr 0x10008000 \
	--allow-boot-in-place -o "${tmp}/o.img"

assert_refuses "a missing kernel is refused" \
	python3 "${mk}" --kernel "${tmp}/absent" --kernel-addr 0x82000000 -o "${tmp}/o.img"
assert_refuses "a page size that is not a power of two is refused" \
	python3 "${mk}" --kernel "${tmp}/k" --kernel-addr 0x82000000 \
	--page-size 3000 -o "${tmp}/o.img"
assert_refuses "a ramdisk with no load address is refused" \
	python3 "${mk}" --kernel "${tmp}/k" --kernel-addr 0x82000000 \
	--ramdisk "${tmp}/r" --ramdisk-addr 0 -o "${tmp}/o.img"
assert_refuses "a second stage with no load address is refused" \
	python3 "${mk}" --kernel "${tmp}/k" --kernel-addr 0x82000000 \
	--second "${tmp}/d" --second-addr 0 -o "${tmp}/o.img"

# ANDR_BOOT_ARGS_SIZE and ANDR_BOOT_NAME_SIZE include the terminator, so the
# last usable byte is one short of each. Off by one here would truncate the
# command line silently.
long_cmdline="$(printf 'a%.0s' $(seq 1 512))"
assert_refuses "a 512 byte command line is refused" \
	python3 "${mk}" --kernel "${tmp}/k" --kernel-addr 0x82000000 \
	--cmdline "${long_cmdline}" -o "${tmp}/o.img"
assert_ok "a 511 byte command line fits" \
	python3 "${mk}" --kernel "${tmp}/k" --kernel-addr 0x82000000 \
	--cmdline "${long_cmdline%a}" -o "${tmp}/o.img"
assert_refuses "a 16 byte image name is refused" \
	python3 "${mk}" --kernel "${tmp}/k" --kernel-addr 0x82000000 \
	--name "0123456789abcdef" -o "${tmp}/o.img"

# The writer must be deterministic, or "rebuild and compare" is not a check.
python3 "${mk}" --kernel "${tmp}/k" --second "${tmp}/d" --kernel-addr 0x82000000 \
	--second-addr 0x83000000 --cmdline x --name y -o "${tmp}/a.img" 2>/dev/null
python3 "${mk}" --kernel "${tmp}/k" --second "${tmp}/d" --kernel-addr 0x82000000 \
	--second-addr 0x83000000 --cmdline x --name y -o "${tmp}/b.img" 2>/dev/null
if cmp -s "${tmp}/a.img" "${tmp}/b.img"; then
	pass "the same inputs produce the same bytes"
else
	fail "the writer is not deterministic"
fi

finish

#!/usr/bin/env bash
#
# Runs INSIDE the build container, as root.
#
# Assembles a whole-card image: raw front region, MBR, FAT32 partition, ext4
# rootfs partition. SECONDARY deliverable - round 1 never opens the device, so
# nothing here is written to hardware. It exists for a future card-swap path
# and because it is what makes the raw layout in docs/boot-chain.md testable.
#
# Every offset comes from layout.conf, which in turn cites Kobo's U-Boot
# sources. Nothing here is invented.
#
# Environment:
#   LIBRA2_DONOR   path to a backup image whose raw front region is copied
#                  verbatim. Without it the image is marked -nodonor and is a
#                  build test only: it carries no device serial number and no
#                  hwconfig block, so U-Boot would build a garbage kernel
#                  command line from an uninitialised struct.
set -euo pipefail

die() {
	printf 'make-card-image: error: %s\n' "$*" >&2
	exit 1
}

# shellcheck source=/dev/null
. /repo/layout.conf

donor="${LIBRA2_DONOR:-}"
if [ -n "${donor}" ]; then
	out=/out/libra2-linux.img
else
	out=/out/libra2-linux-nodonor.img
fi

uboot=/out/uboot/u-boot.imx
zimage=/out/kernel/zImage
rootfs=/out/rootfs.ext4
dtb="${LIBRA2_DTB:-/out/kernel/imx6sll-e70k14b00.dtb}"

[ -f "${rootfs}" ] || die "${rootfs} is missing - run ./mkrootfs.sh first"
[ -f "${uboot}" ] || die "${uboot} is missing - run ./build.sh uboot first"
[ -f "${zimage}" ] || die "${zimage} is missing - run ./build.sh kernel first"
[ -f "${dtb}" ] || die "${dtb} is missing - run ./build.sh kernel first"

p1_start=${IMAGE_PART1_START_SECTOR}
p1_sectors=$((IMAGE_PART1_SIZE_MIB * 2048))
p2_start=$((p1_start + p1_sectors))
p2_sectors=$((IMAGE_PART2_SIZE_MIB * 2048))
total_sectors=$((p2_start + p2_sectors))

rootfs_bytes="$(stat -c%s "${rootfs}")"
[ "${rootfs_bytes}" -le $((p2_sectors * 512)) ] ||
	die "rootfs.ext4 is ${rootfs_bytes} bytes, larger than partition 2"

echo "==> creating ${out} ($((total_sectors / 2048)) MiB)"
rm -f "${out}"
truncate -s $((total_sectors * 512)) "${out}"

# --- raw front region -------------------------------------------------------
donor_start=$((DONOR_REGION_START))
donor_end=$((DONOR_REGION_END))

if [ -n "${donor}" ]; then
	[ -r "${donor}" ] || die "cannot read the donor image ${donor}"
	donor_bytes="$(stat -c%s "${donor}")"
	[ "${donor_bytes}" -ge "${donor_end}" ] ||
		die "the donor image is only ${donor_bytes} bytes, shorter than the raw front region (${donor_end})"
	echo "==> copying the donor raw region ${donor_start}..${donor_end} from ${donor}"
	dd if="${donor}" of="${out}" bs=512 \
		skip=$((donor_start / 512)) seek=$((donor_start / 512)) \
		count=$(((donor_end - donor_start) / 512)) \
		conv=notrunc status=none
else
	echo "==> no donor: the raw region stays zeroed (serial and hwconfig absent)"
fi

# --- NTX blob headers -------------------------------------------------------
# Each raw blob is preceded by a 16 byte record in the last bytes of the sector
# before it: magic FF F5 AF FF at 0x1F0, 78 56 34 12 at 0x1F4, then the payload
# size as a little endian u32 at 0x1F8. U-Boot reads that record to learn how
# many sectors to load. See docs/boot-chain.md.
write_ntx_header() {
	python3 - "${out}" "$1" "$2" <<'PY'
import struct, sys
path, offset, size = sys.argv[1], int(sys.argv[2], 0), int(sys.argv[3])
if offset % 512:
    sys.exit("blob offset %#x is not sector aligned" % offset)
with open(path, "r+b") as f:
    f.seek(offset - 512 + 0x1F0)
    f.write(struct.pack("<4sII", b"\xff\xf5\xaf\xff", 0x12345678, size))
PY
}

place() {
	local name="$1" file="$2" offset="$3" maxlen="${4:-0}"
	local size
	size="$(stat -c%s "${file}")"
	if [ "${maxlen}" -gt 0 ] && [ "${size}" -gt "${maxlen}" ]; then
		die "${name} is ${size} bytes, larger than its ${maxlen} byte slot"
	fi
	dd if="${file}" of="${out}" bs=512 seek=$((offset / 512)) \
		conv=notrunc status=none
	echo "==> ${name}: ${size} bytes at $(printf '%#x' "${offset}")"
}

place "u-boot.imx" "${uboot}" "$((UBOOT_OFFSET))" "$((UBOOT_MAX_LENGTH))"
place "zImage" "${zimage}" "$((KERNEL_OFFSET))" "$((KERNEL_MAX_LENGTH))"
place "$(basename "${dtb}")" "${dtb}" "$((DTB_OFFSET))" 0

write_ntx_header "$((KERNEL_OFFSET))" "$(stat -c%s "${zimage}")"
write_ntx_header "$((DTB_OFFSET))" "$(stat -c%s "${dtb}")"
echo "==> NTX blob headers written before the kernel and the device tree"

# --- partition table --------------------------------------------------------
echo "==> writing the MBR: p1 FAT32 ${IMAGE_PART1_SIZE_MIB} MiB, p2 ext4 ${IMAGE_PART2_SIZE_MIB} MiB"
python3 - "${out}" "${p1_start}" "${p1_sectors}" "${IMAGE_PART1_TYPE}" \
	"${p2_start}" "${p2_sectors}" "${IMAGE_PART2_TYPE}" <<'PY'
import struct, sys
path = sys.argv[1]
parts = [
    (int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4], 16)),
    (int(sys.argv[5]), int(sys.argv[6]), int(sys.argv[7], 16)),
]
with open(path, "r+b") as f:
    for i, (start, count, ptype) in enumerate(parts):
        # status, CHS start (unused, LBA only), type, CHS end, LBA start, count
        entry = struct.pack("<B3sB3sII", 0x00, b"\xff\xff\xff", ptype,
                            b"\xff\xff\xff", start, count)
        f.seek(0x1BE + 16 * i)
        f.write(entry)
    f.seek(0x1FE)
    f.write(b"\x55\xaa")
PY

# --- partition contents -----------------------------------------------------
work="$(mktemp -d /build/card-image.XXXXXX)"
trap 'rm -rf "${work}"' EXIT

echo "==> building the FAT32 partition"
truncate -s $((p1_sectors * 512)) "${work}/p1.img"
mkfs.vfat -F 32 -n LIBRA2DATA "${work}/p1.img" >/dev/null
mkdir -p "${work}/fat/${LOG_SUBDIR}/log"
: >"${work}/fat/${LOG_SUBDIR}/log/.keep"
(cd "${work}/fat" && MTOOLS_SKIP_CHECK=1 mcopy -s -i "${work}/p1.img" "${LOG_SUBDIR}" ::)
dd if="${work}/p1.img" of="${out}" bs=512 seek="${p1_start}" conv=notrunc status=none

echo "==> placing the rootfs in partition 2"
dd if="${rootfs}" of="${out}" bs=1M seek=$((p2_start / 2048)) conv=notrunc status=none

sha="$(sha256sum "${out}" | cut -d' ' -f1)"
printf '%s  %s\n' "${sha}" "$(basename "${out}")" >"${out}.sha256"

echo "==> ${out} ready, $(stat -c%s "${out}") bytes, sha256 ${sha}"
if [ -z "${donor}" ]; then
	echo "==> THIS IMAGE IS NOT FLASHABLE: no donor, so no serial number and no hwconfig block"
fi

#!/usr/bin/env bash
#
# Runs INSIDE the build container, as the builder user.
#
# Builds Kobo's U-Boot 2016.x for the i.MX6SLL NTX board. SECONDARY deliverable:
# round 1 keeps the stock bootloader, so nothing here is written to the device.
# It exists to prove the tree builds and to back docs/boot-chain.md.
#
# The source tree is copied out of /vendor into /build first, so /vendor stays
# exactly as fetch-sources.sh unpacked it.
set -euo pipefail

src=/vendor/boot
work=/build/uboot
out=/out/uboot

# CONFIG_TARGET_MX6SLL_NTX is the only board target for every mx6sll NTX
# device; the model-specific bits are read from the hwconfig block at run time.
# The two 512M defconfigs differ only in DDR trim values in their imximage
# .cfg, so this is the right default for a 512MB Libra 2. See docs/boot-chain.md.
defconfig="${LIBRA2_UBOOT_DEFCONFIG:-mx6sll_ntx_lpddr2_512m_defconfig}"
cross="${LIBRA2_CROSS_COMPILE:-arm-linux-gnueabi-}"

die() {
	printf 'build-uboot: error: %s\n' "$*" >&2
	exit 1
}

[ -d "${src}" ] || die "no U-Boot tree at ${src} - run ./fetch-sources.sh"
[ -f "${src}/configs/${defconfig}" ] || die "no such defconfig: ${defconfig}"

if [ ! -d "${work}" ] || [ "${LIBRA2_CLEAN:-0}" = "1" ]; then
	echo "==> copying the U-Boot tree into ${work}"
	rm -rf "${work}"
	mkdir -p "${work}"
	cp -a "${src}/." "${work}/"
fi

# This tree predates every modern-GCC accommodation:
#   -fno-PIE     Debian's cross GCC defaults to PIE; U-Boot 2016 has no
#                -fno-PIE of its own and the link fails without it.
#   -fcommon     GCC 10 flipped the default to -fno-common, which turns this
#                tree's tentative definitions into multiple-definition errors.
#   -Wno-error   plus the specific warnings GCC 12 invented since 2016.
kcflags="-fno-PIE -fcommon -Wno-error"
kcflags="${kcflags} -Wno-address-of-packed-member -Wno-stringop-overflow"
kcflags="${kcflags} -Wno-stringop-truncation -Wno-array-bounds -Wno-maybe-uninitialized"
kcflags="${kcflags} -Wno-dangling-pointer -Wno-use-after-free -Wno-enum-int-mismatch"

# HOSTCFLAGS is set with += in the Makefile and includes -ansi, which breaks
# the host tools against modern glibc headers. A command line assignment wins
# over every += in the makefile, which is exactly what we want here.
hostcflags="-Wall -O2 -fomit-frame-pointer -Wno-error"

mk() {
	make -C "${work}" \
		ARCH=arm \
		CROSS_COMPILE="${cross}" \
		KCFLAGS="${kcflags}" \
		HOSTCFLAGS="${hostcflags}" \
		"$@"
}

echo "==> configuring U-Boot with ${defconfig}"
mk "${defconfig}"

echo "==> building U-Boot"
mk -j"$(nproc)"

[ -f "${work}/u-boot.imx" ] || die "no u-boot.imx was produced"

mkdir -p "${out}"
cp -f "${work}/u-boot.imx" "${out}/u-boot.imx"
cp -f "${work}/u-boot.bin" "${out}/u-boot.bin"
cp -f "${work}/.config" "${out}/uboot.config"
printf '%s\n' "${defconfig}" >"${out}/DEFCONFIG"

size="$(stat -c%s "${out}/u-boot.imx")"
echo "==> u-boot.imx is ${size} bytes, from ${defconfig}"

# The i.MX6 boot ROM reads the imx image from byte 0x400 of the card, and the
# image starts with its own IVT header tag 0xD1.
first="$(od -An -tx1 -N1 "${out}/u-boot.imx" | tr -d ' ')"
[ "${first}" = "d1" ] ||
	die "u-boot.imx does not start with an IVT header tag (got 0x${first})"
echo "==> IVT header tag 0xD1 present at the start of u-boot.imx"

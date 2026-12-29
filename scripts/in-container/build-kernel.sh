#!/usr/bin/env bash
#
# Runs INSIDE the build container, as the builder user.
#
# Builds Kobo's Linux 4.1.15 vendor kernel for the i.MX6SLL NTX boards.
# SECONDARY deliverable: round 1 boots the STOCK kernel and this one is never
# written to the device. It exists to prove the tree builds, to produce a
# module set we can compare against the stock one, and to be the starting point
# for round 2.
#
# Built out of tree with O=, so /vendor/kernel stays exactly as
# fetch-sources.sh unpacked it.
set -euo pipefail

vendor_src=/vendor/kernel
src=/build/kernel-src
work=/build/kernel
out=/out/kernel
fragment=/repo/kernel/libra2.fragment
patches=/repo/kernel/patches

# Kobo's own product defconfig. imx_v7_ntx_defconfig is the generic NTX one and
# imx_v7_ntx_mfg_defconfig is the factory-test build; the "kobo" variant is the
# one that matches shipped firmware.
defconfig="${LIBRA2_KERNEL_DEFCONFIG:-imx_v7_kobo_defconfig}"
cross="${LIBRA2_CROSS_COMPILE:-arm-linux-gnueabi-}"

# The Libra 2's exact board is not resolved from the sources alone; Phase 0
# reads hwconfig.bPCB off the card to settle it. Build every 7 inch candidate.
# See docs/boot-chain.md.
dtbs="${LIBRA2_KERNEL_DTBS:-imx6sll-e70k02.dtb imx6sll-e70k14.dtb imx6sll-e70k14b00.dtb}"

die() {
	printf 'build-kernel: error: %s\n' "$*" >&2
	exit 1
}

[ -d "${vendor_src}" ] || die "no kernel tree at ${vendor_src} - run ./fetch-sources.sh"
[ -f "${fragment}" ] || die "no config fragment at ${fragment}"

# Work on a copy so /vendor stays exactly as fetch-sources.sh unpacked it and
# the patches below are always applied to a clean tree.
if [ ! -f "${src}/.libra2-patched" ] || [ "${LIBRA2_CLEAN:-0}" = "1" ]; then
	echo "==> copying the kernel tree into ${src}"
	rm -rf "${src}" "${work}"
	mkdir -p "${src}"
	cp -a "${vendor_src}/." "${src}/"

	shopt -s nullglob
	for p in "${patches}"/*.patch; do
		echo "==> applying $(basename "${p}")"
		patch -p1 --directory="${src}" --forward --silent <"${p}" ||
			die "failed to apply $(basename "${p}")"
	done
	shopt -u nullglob

	# 0002 renames the EPDC blob to a plain object name so kbuild's _shipped
	# rule picks it up. Unpack it out of the archive Kobo shipped, so no
	# binary has to live in this repository.
	mxc="${src}/drivers/video/fbdev/mxc"
	archive="${mxc}/lib.a_shipped-imx6sl-noaa"
	[ -f "${archive}" ] ||
		die "the EPDC object archive is missing from the vendor tree: ${archive}"
	(cd "${mxc}" && ar x "$(basename "${archive}")" eink_processing2.o)
	[ -f "${mxc}/eink_processing2.o" ] ||
		die "could not extract eink_processing2.o from ${archive}"
	mv -f "${mxc}/eink_processing2.o" "${mxc}/eink_processing2.o_shipped"
	echo "==> unpacked the shipped EPDC object as eink_processing2.o_shipped"

	: >"${src}/.libra2-patched"
fi

[ -f "${src}/arch/arm/configs/${defconfig}" ] || die "no such defconfig: ${defconfig}"

# Linux 4.1 is from 2015 and predates every accommodation modern GCC needs:
#   -fno-PIE      Debian's cross GCC defaults to PIE; -fno-PIE arrived in 4.9
#   -fcommon      GCC 10 flipped the default, turning this tree's tentative
#                 definitions into multiple-definition link errors
#   the -Wno-*    warnings GCC invented after 2015, several of which this tree
#                 trips constantly
kcflags="-fno-PIE -fcommon -Wno-error"
for w in address-of-packed-member stringop-overflow stringop-truncation \
	array-bounds maybe-uninitialized dangling-pointer use-after-free \
	enum-int-mismatch misleading-indentation shift-negative-value \
	format-truncation format-overflow int-in-bool-context \
	unused-const-variable memset-elt-size sizeof-pointer-memaccess \
	implicit-fallthrough restrict nonnull attribute-alias \
	old-style-declaration incompatible-pointer-types \
	discarded-qualifiers pointer-sign; do
	kcflags="${kcflags} -Wno-${w}"
done

# The host tools need -fcommon too: scripts/dtc has yylloc as a tentative
# definition in both the lexer and the parser, which GCC 10 and later turn into
# a multiple-definition link error. KCFLAGS does not reach host builds, so
# HOSTCFLAGS is set outright (this replaces the Makefile's own value, which is
# the point - it is the only way to add to it from the command line).
hostcflags="-Wall -O2 -fomit-frame-pointer -std=gnu89 -fcommon -Wno-error"

mk() {
	make -C "${src}" O="${work}" \
		ARCH=arm \
		CROSS_COMPILE="${cross}" \
		KCFLAGS="${kcflags}" \
		HOSTCFLAGS="${hostcflags}" \
		"$@"
}

mkdir -p "${work}"

echo "==> configuring with ${defconfig}"
mk "${defconfig}"

echo "==> merging kernel/libra2.fragment"
# merge_config.sh writes the merged result in the directory it is run from and
# then re-runs olddefconfig through the kernel's own Makefile.
(
	cd "${work}"
	ARCH=arm "${src}/scripts/kconfig/merge_config.sh" -m -O "${work}" \
		"${work}/.config" "${fragment}"
)
mk olddefconfig

echo "==> checking the merged .config honours the fragment"
missing=0
while read -r line; do
	case "${line}" in '' | \#*) continue ;; esac
	sym="${line%%=*}"
	want="${line#*=}"
	got="$(sed -n "s/^${sym}=//p" "${work}/.config")"
	if [ -z "${got}" ]; then
		printf '  MISSING %s (wanted %s)\n' "${sym}" "${want}"
		missing=$((missing + 1))
	elif [ "${got}" != "${want}" ]; then
		printf '  WRONG   %s=%s (wanted %s)\n' "${sym}" "${got}" "${want}"
		missing=$((missing + 1))
	fi
done <"${fragment}"
[ "${missing}" -eq 0 ] ||
	die "${missing} required kernel option(s) did not survive olddefconfig"
echo "  every option in the fragment is present in the generated .config"

echo "==> building zImage"
mk -j"$(nproc)" zImage

echo "==> building device trees: ${dtbs}"
# Specific targets rather than "dtbs": arch/arm/boot/dts/Makefile lists
# imx6sll-e70k02-nightmode.dtb, for which no .dts exists in this drop, so the
# blanket target cannot succeed. See DEVIATIONS.md.
# shellcheck disable=SC2086
mk -j"$(nproc)" ${dtbs}

echo "==> building modules"
mk -j"$(nproc)" modules

mkdir -p "${out}"
cp -f "${work}/arch/arm/boot/zImage" "${out}/zImage"
cp -f "${work}/.config" "${out}/kernel.config"
printf '%s\n' "${defconfig}" >"${out}/DEFCONFIG"
for d in ${dtbs}; do
	cp -f "${work}/arch/arm/boot/dts/${d}" "${out}/${d}"
done

rm -rf "${out}/modules"
mk INSTALL_MOD_PATH="${out}/modules" INSTALL_MOD_STRIP=1 modules_install >/dev/null

release="$(cat "${work}/include/config/kernel.release")"
kocount="$(find "${out}/modules" -name '*.ko' | wc -l | tr -d ' ')"

{
	echo "defconfig:       ${defconfig}"
	echo "fragment:        kernel/libra2.fragment"
	echo "cross compiler:  $("${cross}gcc" --version | head -1)"
	echo "kernel release:  ${release}"
	echo "modules built:   ${kocount}"
	echo "device trees:    ${dtbs}"
	echo "built:           $(date -u +%Y-%m-%dT%H:%M:%SZ)"
} >"${out}/PROVENANCE.txt"

echo "==> zImage is $(stat -c%s "${out}/zImage") bytes, release ${release}, ${kocount} modules"

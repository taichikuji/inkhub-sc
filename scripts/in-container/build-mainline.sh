#!/usr/bin/env bash
#
# Runs INSIDE the build container (docker/Dockerfile, the modern one), as the
# builder user.
#
# Builds the mainline-ish kernel round 2c targets: Andreas Kemnade's i.MX
# e-reader fork, pinned by mainline/sources.lock, configured from the fork's
# own arch/arm/configs/kobo_defconfig plus mainline/config/libra2.fragment,
# with our board's device tree added.
#
# NOTHING THIS PRODUCES IS FLASHED IN PHASE 1. See docs/kernel-boot-experiments.md.
#
# Unlike the vendor kernel, this tree is current, so it gets the current
# compiler out of docker/Dockerfile rather than the period one out of
# docker/Dockerfile.vendor. No -Wno-* wall is needed and none is added: if a
# modern kernel warns, we want to see it.
set -euo pipefail

vendor_src=/vendor/mainline
src=/build/mainline-src
work=/build/mainline
out=/out/mainline
repo=/repo
fragment="${repo}/mainline/config/libra2.fragment"
profile="${LIBRA2_MAINLINE_PROFILE:-normal}"
case "${profile}" in
normal) ;;
watchdog)
	# Isolate source, objects, artifacts and module release from the working
	# kernel. A diagnostic build must never become the next default flash.
	src=/build/mainline-watchdog-src
	work=/build/mainline-watchdog
	out=/out/mainline-watchdog
	;;
*) printf 'build-mainline: unknown profile: %s\n' "${profile}" >&2; exit 1 ;;
esac
patches="${repo}/mainline/patches"
dts_src="${repo}/mainline/dts/imx6sll-kobo-libra2.dts"

# The fork's own defconfig. postmarketOS's linux-postmarketos-imx-ereader
# APKBUILD says "Kernel config based on: arch/arm/configs/kobo_defconfig", so
# this is the same starting point their shipped kernel has.
defconfig="${LIBRA2_MAINLINE_DEFCONFIG:-kobo_defconfig}"
cross="${LIBRA2_MAINLINE_CROSS_COMPILE:-arm-linux-gnueabi-}"
dtb="imx6sll-kobo-libra2.dtb"
dtb_dir="arch/arm/boot/dts/nxp/imx"
# kbuild's device tree targets are named relative to arch/$ARCH/boot/dts, not
# to the top of the tree.
dtb_target="nxp/imx/${dtb}"

die() {
	printf 'build-mainline: error: %s\n' "$*" >&2
	exit 1
}

[ -d "${vendor_src}" ] ||
	die "no kernel tree at ${vendor_src} - run ./mainline/fetch.sh first"
[ -f "${fragment}" ] || die "no config fragment at ${fragment}"
[ -f "${dts_src}" ] || die "no device tree at ${dts_src}"

pinned="$(awk '$1 == "kernel" { print $2 }' "${repo}/mainline/sources.lock")"
[ -n "${pinned}" ] || die "mainline/sources.lock names no kernel commit"
# safe.directory: the checkout is owned by root and this runs as the builder.
have="$(git -c safe.directory='*' -C "${vendor_src}" rev-parse HEAD 2>/dev/null || echo none)"
[ "${have}" = "${pinned}" ] ||
	die "the checkout is at ${have} but sources.lock pins ${pinned}. Run ./mainline/fetch.sh."

# Work on a copy so /vendor stays exactly as fetch.sh left it, and so the
# patches below always apply to a clean tree. The stamp records a checksum of
# the whole patch series (series file plus every patch it names), so adding or
# editing a patch forces a fresh copy: round 3b's 0002 patch was silently
# never applied because the stamp used to be empty and the round-2c copy
# looked current.
series_sum="$( (cat "${patches}/series" 2>/dev/null;
	while read -r p; do
		case "${p}" in '' | \#*) continue ;; esac
		cat "${patches}/${p}" 2>/dev/null
	done <"${patches}/series" 2>/dev/null) | md5sum | cut -d' ' -f1)"
if [ "$(cat "${src}/.libra2-patched" 2>/dev/null)" != "${series_sum}" ] ||
	[ "${LIBRA2_CLEAN:-0}" = "1" ]; then
	echo "==> copying the kernel tree into ${src} (this takes a minute)"
	rm -rf "${src}" "${work}"
	mkdir -p "${src}"
	tar --create --directory "${vendor_src}" --exclude=.git . |
		tar --extract --directory "${src}"

	# Quilt-style series. postmarketOS ships no kernel patches at all, so
	# everything here is ours; mainline/patches/series says what each is for.
	if [ -f "${patches}/series" ]; then
		while read -r p; do
			case "${p}" in '' | \#*) continue ;; esac
			[ -f "${patches}/${p}" ] || die "series names a missing patch: ${p}"
			echo "==> applying ${p}"
			patch -p1 --directory="${src}" --forward --silent <"${patches}/${p}" ||
				die "failed to apply ${p}"
		done <"${patches}/series"
	fi

	printf '%s\n' "${series_sum}" >"${src}/.libra2-patched"
fi

# The device tree is copied rather than patched in, so that the file in this
# repository is the one dtc compiles and the one tests/57-mainline-dts.sh
# lints. The patch series only adds its Makefile entry.
echo "==> installing ${dts_src##*/} into ${dtb_dir}"
cp -f "${dts_src}" "${src}/${dtb_dir}/imx6sll-kobo-libra2.dts"

[ -f "${src}/arch/arm/configs/${defconfig}" ] || die "no such defconfig: ${defconfig}"
grep -q 'imx6sll-kobo-libra2\.dtb' "${src}/${dtb_dir}/Makefile" ||
	die "${dtb_dir}/Makefile does not list imx6sll-kobo-libra2.dtb; the patch series should have added it"

mk() {
	make -C "${src}" O="${work}" ARCH=arm CROSS_COMPILE="${cross}" "$@"
}

mkdir -p "${work}"

echo "==> configuring with ${defconfig}"
mk "${defconfig}"

echo "==> merging mainline/config/libra2.fragment"
(
	cd "${work}"
	ARCH=arm "${src}/scripts/kconfig/merge_config.sh" -m -O "${work}" \
		"${work}/.config" "${fragment}"
	if [ "${profile}" = watchdog ]; then
		ARCH=arm "${src}/scripts/kconfig/merge_config.sh" -m -O "${work}" \
			"${work}/.config" "${repo}/mainline/config/watchdog.fragment"
	fi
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
if [ "${profile}" = watchdog ]; then
	while read -r line; do
		case "${line}" in '' | \#*) continue ;; esac
		grep -Fqx "${line}" "${work}/.config" || {
			printf '  WRONG diagnostic option: %s\n' "${line}"
			missing=$((missing + 1))
		}
	done <"${repo}/mainline/config/watchdog.fragment"
fi
[ "${missing}" -eq 0 ] ||
	die "${missing} required kernel option(s) did not survive olddefconfig"
echo "  every option in the fragment is present in the generated .config"

echo "==> building zImage"
mk -j"$(nproc)" zImage

echo "==> building ${dtb}"
mk -j"$(nproc)" "${dtb_target}"

echo "==> building modules"
mk -j"$(nproc)" modules

mkdir -p "${out}"
cp -f "${work}/arch/arm/boot/zImage" "${out}/zImage"
cp -f "${work}/${dtb_dir}/${dtb}" "${out}/${dtb}"
cp -f "${work}/.config" "${out}/kernel.config"
printf '%s\n' "${defconfig}" >"${out}/DEFCONFIG"

rm -rf "${out}/modules"
mk INSTALL_MOD_PATH="${out}/modules" INSTALL_MOD_STRIP=1 modules_install >/dev/null

release="$(cat "${work}/include/config/kernel.release")"
kocount="$(find "${out}/modules" -name '*.ko' | wc -l | tr -d ' ')"

{
	echo "tree:            $(awk '$1 == "kernel" { print $3 }' "${repo}/mainline/sources.lock")"
	echo "commit:          ${pinned}"
	echo "defconfig:       ${defconfig}"
	echo "fragment:        mainline/config/libra2.fragment"
	echo "profile:         ${profile}"
	if [ "${profile}" = watchdog ]; then
		echo "extra fragment:  mainline/config/watchdog.fragment"
	fi
	echo "device tree:     mainline/dts/imx6sll-kobo-libra2.dts"
	echo "cross compiler:  $("${cross}gcc" --version | head -1)"
	echo "kernel release:  ${release}"
	echo "modules built:   ${kocount}"
	echo "built:           $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo ""
	echo "NOT FLASHED. Round 2c phase 1 writes nothing to the device."
	echo "See docs/kernel-boot-experiments.md for how phase 2 would boot this."
} >"${out}/PROVENANCE.txt"

echo "==> zImage is $(stat -c%s "${out}/zImage") bytes, release ${release}, ${kocount} modules"

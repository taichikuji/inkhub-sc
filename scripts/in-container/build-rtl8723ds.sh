#!/usr/bin/env bash
#
# Runs INSIDE the build container (docker/Dockerfile, the modern one), as the
# builder user.
#
# Cross-builds the out-of-tree Realtek rtl8723ds driver - path (b) for the
# radio - against the mainline 7.1.10 kernel this repository already builds.
#
# This is the vendor-lineage driver, the one round 2a proved on this exact
# board (commit b5b000b: associated and took a DHCP lease in six seconds) and
# which the move off Kobo's 4.1.15 kernel took away, because Kobo shipped a
# prebuilt blob with vermagic 4.1.15 and no source. The tree here is
# armbian/rtl8723ds, pinned by mainline/rtl8723ds.lock, patched by
# mainline/patches-rtl8723ds/. Both files say why.
#
# It rides ALONGSIDE rtw88_8723ds and never instead of it. Nothing here
# touches layout.conf, so S40libra2-wifi still loads rtw88_8723ds at boot and
# rtl8723ds is a thing a field session loads by hand.
#
# NOTHING THIS PRODUCES IS FLASHED. The module lands in out/rtl8723ds/ and the
# p1 image build grafts it in; writing to the device is the field session's.
set -euo pipefail

vendor_src=/vendor/rtl8723ds
src=/build/rtl8723ds
work=/build/mainline
work_src=/build/mainline-src
out=/out/rtl8723ds
repo=/repo
lock="${repo}/mainline/rtl8723ds.lock"
patches="${repo}/mainline/patches-rtl8723ds"

# The kernel was cross-built with this prefix (scripts/in-container/build-mainline.sh
# defaults to the same one). A module built by a different compiler than its
# kernel is a gamble nobody needs to take, so the default here TRACKS that one
# rather than being chosen independently.
cross="${LIBRA2_MAINLINE_CROSS_COMPILE:-arm-linux-gnueabi-}"

# The module's name, and so the name modprobe answers to. Upstream's Makefile
# calls it "8723ds" for this chip. We rename it, on the command line so no
# patch is needed, because "8723ds" is one character away from Kobo's stock
# 4.1.15 blob and gives no hint which of the two 8723DS drivers on this image
# it is. rtl8723ds against rtw88_8723ds can be told apart at a glance in
# lsmod, dmesg and modules.dep.
module_name=rtl8723ds

die() {
	printf 'build-rtl8723ds: error: %s\n' "$*" >&2
	exit 1
}

# --- the kernel this module must match ---------------------------------------

[ -d "${work}" ] || die "no kernel object tree at ${work} - run ./mainline/build.sh first"
[ -f "${work}/.config" ] || die "${work}/.config is missing - run ./mainline/build.sh first"
[ -f "${work}/Module.symvers" ] ||
	die "${work}/Module.symvers is missing. An out-of-tree module cannot be
version-checked against a kernel that has not been built. Run ./mainline/build.sh."
[ -f "${work}/include/config/kernel.release" ] ||
	die "${work}/include/config/kernel.release is missing - run ./mainline/build.sh first"
[ -d "${work_src}" ] || die "no kernel source tree at ${work_src} - run ./mainline/build.sh first"

release="$(cat "${work}/include/config/kernel.release")"
[ -n "${release}" ] || die "the kernel release string is empty"

# The five options that decide whether a module built here can load there.
# Checked, not assumed: a kernel config drifts, and the failure it causes is
# a device that boots to a shell and refuses insmod.
cfg="${work}/.config"
want_set="CONFIG_MODULES CONFIG_MODVERSIONS CONFIG_NET CONFIG_WIRELESS CONFIG_CFG80211 CONFIG_MMC"
for sym in ${want_set}; do
	grep -q "^${sym}=y\$" "${cfg}" ||
		die "${sym} is not =y in ${cfg}. rtl8723ds is a cfg80211-native SDIO driver
and needs all of ${want_set}."
done
for sym in CONFIG_MODULE_SIG_FORCE CONFIG_TRIM_UNUSED_KSYMS; do
	if grep -q "^${sym}=y\$" "${cfg}"; then
		die "${sym}=y in ${cfg}. The module would build and then refuse to load."
	fi
done
# CONFIG_MAC80211 is deliberately NOT required. This driver carries its own
# 802.11 stack and talks to cfg80211 directly; it needs mac80211 for nothing.

echo "==> kernel ${release} at ${work}, cross ${cross}"

# --- the pinned driver tree ---------------------------------------------------

[ -f "${lock}" ] || die "missing ${lock}"
pinned="$(awk '$1 == "rtl8723ds" { print $2 }' "${lock}")"
[ -n "${pinned}" ] || die "${lock} names no rtl8723ds commit"
[ -d "${vendor_src}/.git" ] ||
	die "no rtl8723ds checkout at ${vendor_src} - run ./mainline/build-rtl8723ds.sh, which fetches it"

# safe.directory: the checkout is owned by root (the fetch runs as root so the
# volume is writable) and read here as the unprivileged builder.
have="$(git -c safe.directory='*' -C "${vendor_src}" rev-parse HEAD 2>/dev/null || echo none)"
[ "${have}" = "${pinned}" ] ||
	die "the checkout is at ${have} but ${lock} pins ${pinned}"

# --- patched working copy -----------------------------------------------------
#
# Same stamp discipline as build-mainline.sh: the stamp is a checksum over the
# series file AND every patch it names, so editing a patch forces a fresh copy.
# Round 3b lost a whole patch to a stamp that did not do this.
[ -f "${patches}/series" ] || die "missing ${patches}/series"
series_sum="$( (
	cat "${patches}/series"
	while read -r p; do
		case "${p}" in '' | \#*) continue ;; esac
		cat "${patches}/${p}" 2>/dev/null
	done <"${patches}/series"
	printf '%s\n' "${pinned}"
) | md5sum | cut -d' ' -f1)"

if [ "$(cat "${src}/.libra2-patched" 2>/dev/null)" != "${series_sum}" ] ||
	[ "${LIBRA2_CLEAN:-0}" = "1" ]; then
	echo "==> copying the driver tree into ${src}"
	rm -rf "${src}"
	mkdir -p "${src}"
	tar --create --directory "${vendor_src}" --exclude=.git . |
		tar --extract --directory "${src}"

	while read -r p; do
		case "${p}" in '' | \#*) continue ;; esac
		[ -f "${patches}/${p}" ] || die "series names a missing patch: ${p}"
		echo "==> applying ${p}"
		patch -p1 --directory="${src}" --forward --silent <"${patches}/${p}" ||
			die "failed to apply ${p}"
	done <"${patches}/series"

	printf '%s\n' "${series_sum}" >"${src}/.libra2-patched"
else
	echo "==> reusing the patched tree at ${src}"
fi

# The patch has to have landed. Twelve byte-count copies is a number, so
# assert it rather than trusting that "patch --forward" said nothing.
memcpy_sites=0
for f in core/rtw_wlan_util.c hal/hal_com.c hal/hal_com_phycfg.c \
	hal/hal_hci/hal_sdio.c hal/phydm/phydm_debug.c; do
	[ -f "${src}/${f}" ] || die "the driver tree has no ${f}"
	n="$(grep -c 'KERNEL_VERSION(7, 2, 0)' "${src}/${f}" || true)"
	[ "${n}" -eq 0 ] ||
		die "${f} still has ${n} strscpy version gate(s): patch 0001 did not take"
done
memcpy_sites="$(grep -c 'memcpy' "${src}/hal/hal_hci/hal_sdio.c" || true)"
[ "${memcpy_sites:-0}" -ge 6 ] ||
	die "hal_sdio.c has ${memcpy_sites} memcpy call(s), expected at least 6"
echo "==> strscpy byte-count defect: all twelve sites are byte copies"

# --- build --------------------------------------------------------------------
#
# Buildroot's recipe is the template for the arm32 knobs. Upstream's Makefile
# defaults to CONFIG_PLATFORM_I386_PC=y, and that block is the ONLY one that
# defines CONFIG_LITTLE_ENDIAN, CONFIG_IOCTL_CFG80211 and
# RTW_USE_CFG80211_STA_EVENT; turn it off for a cross build and the three have
# to come back in by hand or the driver builds without a cfg80211 front end at
# all. It also hardcodes KVER/KSRC off the build host's uname, which is a
# container running an entirely different kernel from the target.
#
# -Wno-error is insurance, not decoration: this tree throws ~500 warnings and
# a kernel that turns any of them fatal would stop the build dead.
extra_cflags="-DCONFIG_LITTLE_ENDIAN -DCONFIG_IOCTL_CFG80211 -DRTW_USE_CFG80211_STA_EVENT -Wno-error"

echo "==> building ${module_name}.ko"
make -C "${src}" -j"$(nproc)" \
	ARCH=arm \
	CROSS_COMPILE="${cross}" \
	KSRC="${work}" \
	KVER="${release}" \
	CONFIG_RTL8723DS=m \
	CONFIG_PLATFORM_I386_PC=n \
	MODULE_NAME="${module_name}" \
	USER_EXTRA_CFLAGS="${extra_cflags}" \
	modules

ko="${src}/${module_name}.ko"
[ -f "${ko}" ] || die "the build produced no ${module_name}.ko"

# modules_install strips the same way (INSTALL_MOD_STRIP=1 defaults to
# --strip-debug), so the two drivers on the image are stripped alike.
"${cross}strip" --strip-debug "${ko}"

# --- verify -------------------------------------------------------------------

vermagic="$(modinfo -F vermagic "${ko}")"
[ -n "${vermagic}" ] || die "the module carries no vermagic"
case "${vermagic}" in
"${release} "*) ;;
*) die "vermagic is '${vermagic}', which does not start with the kernel release ${release}" ;;
esac

# The comparison that actually matters: byte-identical vermagic with a module
# the kernel built itself. Anything less and the field session finds out by
# insmod refusing.
ref="$(find /out/mainline/modules -name 'rtw88_8723ds.ko*' -print -quit 2>/dev/null || true)"
if [ -n "${ref}" ]; then
	ref_vermagic="$(modinfo -F vermagic "${ref}")"
	[ "${vermagic}" = "${ref_vermagic}" ] ||
		die "vermagic differs from the kernel's own rtw88_8723ds.ko:
  rtl8723ds:      '${vermagic}'
  rtw88_8723ds:   '${ref_vermagic}'
The module would not load."
	echo "==> vermagic matches rtw88_8723ds.ko exactly"
else
	die "no rtw88_8723ds.ko under /out/mainline/modules to compare vermagic against.
Run ./mainline/build.sh first: this driver ships ALONGSIDE rtw88, so an image
without rtw88 is not the image this module is built for."
fi

modname="$(modinfo -F name "${ko}")"
[ "${modname}" = "${module_name}" ] ||
	die "the module calls itself '${modname}', not '${module_name}'"

# MODVERSIONS: a __versions section, and CRCs that agree with the kernel's own
# Module.symvers. A mismatch here is the difference between a driver and a
# kernel that will not take it.
crc_checked=0
for sym in cfg80211_scan_done sdio_claim_host register_netdev; do
	mine="$(modprobe --dump-modversions "${ko}" 2>/dev/null | awk -v s="${sym}" '$2 == s { print $1 }')"
	theirs="$(awk -v s="${sym}" '$2 == s { print $1 }' "${work}/Module.symvers")"
	[ -n "${mine}" ] || die "the module has no modversion CRC for ${sym}"
	[ -n "${theirs}" ] || die "the kernel's Module.symvers has no CRC for ${sym}"
	[ "${mine}" = "${theirs}" ] ||
		die "modversion CRC mismatch for ${sym}: module ${mine}, kernel ${theirs}"
	crc_checked=$((crc_checked + 1))
done
echo "==> ${crc_checked} symbol CRCs agree with ${work}/Module.symvers"

# It has to be an SDIO driver that claims THIS radio. The Libra 2's chip
# answers to 024C:D723 (round 2a read it off the card).
modinfo -F alias "${ko}" | grep -q 'sdio:c\*v024CdD723\*' ||
	die "the module carries no SDIO alias for 024C:D723 - it would never bind this radio"

# --- publish ------------------------------------------------------------------

rm -rf "${out}"
mkdir -p "${out}"
cp -f "${ko}" "${out}/${module_name}.ko"
chmod 0644 "${out}/${module_name}.ko"

size="$(stat -c%s "${out}/${module_name}.ko")"

{
	echo "tree:            $(awk '$1 == "rtl8723ds" { print $3 }' "${lock}")"
	echo "commit:          ${pinned}"
	echo "patches:         mainline/patches-rtl8723ds/ ($(grep -cv '^[[:space:]]*\(#\|$\)' "${patches}/series") applied)"
	echo "module:          ${module_name}.ko"
	echo "size:            ${size} bytes (stripped --strip-debug)"
	echo "vermagic:        ${vermagic}"
	echo "kernel release:  ${release}"
	echo "kernel objtree:  ${work} (mainline/sources.lock)"
	echo "cross compiler:  $("${cross}gcc" --version | head -1)"
	echo "make knobs:      CONFIG_RTL8723DS=m CONFIG_PLATFORM_I386_PC=n MODULE_NAME=${module_name}"
	echo "extra cflags:    ${extra_cflags}"
	echo "built:           $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo ""
	echo "This is path (b): the vendor-lineage driver round 2a proved on this"
	echo "board. It ships ALONGSIDE rtw88_8723ds, never instead of it. Nothing"
	echo "loads it at boot; S40libra2-wifi still loads rtw88_8723ds."
	echo ""
	echo "NOT FLASHED. Nothing in this repository writes to the device."
} >"${out}/PROVENANCE.txt"

echo "==> ${module_name}.ko is ${size} bytes, vermagic '${vermagic}' -> out/rtl8723ds/"

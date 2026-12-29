#!/usr/bin/env bash
#
# Runs INSIDE the build container, as the unprivileged builder user.
# Builds the Buildroot rootfs for board kobo/libra2 and leaves the tar in /out.
#
# Buildroot itself lives in the image at /usr/src/buildroot and is never
# written to; the whole build happens out of tree in /build/buildroot, which is
# a Docker volume and therefore a real case-sensitive filesystem.
set -euo pipefail

BR="${BUILDROOT_DIR:?BUILDROOT_DIR is not set}"
O=/build/buildroot
EXT=/repo/br2-external

[ -d "${BR}" ] || {
	echo "error: no Buildroot at ${BR}" >&2
	exit 1
}
[ -f /repo/layout.conf ] || {
	echo "error: /repo/layout.conf is missing" >&2
	exit 1
}
[ -f /vendor-dl/kernel.tar.bz2 ] || {
	echo "error: /vendor-dl/kernel.tar.bz2 is missing - run ./fetch-sources.sh" >&2
	exit 1
}

mkdir -p "${O}"

# post-build.sh reads these.
export LIBRA2_LAYOUT_CONF=/repo/layout.conf
export LIBRA2_VERSION="${LIBRA2_VERSION:-unknown}"

if [ -n "${LIBRA2_MODULES_DIR:-}" ]; then
	export LIBRA2_MODULES_DIR
	echo "==> grafting kernel modules from ${LIBRA2_MODULES_DIR}"
else
	echo "==> WARNING building without stock kernel modules (/lib/modules will be empty)"
fi

# The .config lives in a docker volume and outlives the checkout, so a changed
# defconfig lands nowhere unless it is re-read. This used to exit 0 having
# silently built the OLD config: round 6c added BR2_PACKAGE_IW=y and the first
# build produced a rootfs with no iw while reporting success, which is the
# silent-fallback shape this tree forbids everywhere else. The defconfig's own
# mtime now decides, so a stale answer cannot happen by accident.
_defconfig="${EXT}/configs/kobo_libra2_defconfig"
_stale=0
if [ -f "${O}/.config" ] && [ -f "${_defconfig}" ] &&
	[ "${_defconfig}" -nt "${O}/.config" ]; then
	_stale=1
	echo "==> ${_defconfig##*/} is newer than the existing .config; re-reading it"
fi
if [ ! -f "${O}/.config" ] || [ "${LIBRA2_RECONFIGURE:-0}" = "1" ] ||
	[ "${_stale}" = "1" ]; then
	echo "==> configuring Buildroot from kobo_libra2_defconfig"
	make -C "${BR}" O="${O}" BR2_EXTERNAL="${EXT}" kobo_libra2_defconfig
fi

# Patches from BR2_GLOBAL_PATCH_DIR are applied once, at .stamp_patched, and
# that stamp lives in the build tree inside the docker volume. So a patch that
# is added or edited after a package has already been built lands nowhere: the
# stamp is there, the package is skipped, and the build reports success with
# the old binary in the image. That is the same silent-fallback shape the
# defconfig mtime check above exists to stop, so it gets the same treatment.
#
# The stamp is a checksum over every patch file's PATH and CONTENT, so adding
# one, editing one and deleting one all count. When it moves, every package
# with a patch directory is dircleaned, which throws away its build tree and
# every stamp in it; the make below then re-extracts, re-patches, rebuilds and
# re-installs it. -rebuild would not do: it re-runs the build step and leaves
# .stamp_patched alone, which is exactly the stamp that has to go.
_patch_dir="${EXT}/patches"
_patch_stamp="${O}/.libra2-global-patches"
if [ -d "${_patch_dir}" ]; then
	_patch_sum="$(find "${_patch_dir}" -type f -name '*.patch' | sort |
		while read -r p; do
			printf '%s\n' "${p#"${_patch_dir}/"}"
			cat "${p}"
		done | md5sum | cut -d' ' -f1)"
	if [ "$(cat "${_patch_stamp}" 2>/dev/null)" != "${_patch_sum}" ]; then
		for _pkg_dir in "${_patch_dir}"/*/; do
			[ -d "${_pkg_dir}" ] || continue
			_pkg="$(basename "${_pkg_dir}")"
			echo "==> ${_pkg}: the patch set changed, dircleaning so it is re-patched"
			make -C "${O}" "${_pkg}-dirclean"
		done
		printf '%s\n' "${_patch_sum}" >"${_patch_stamp}"
	fi
fi

# Dropbear's generated localoptions.h survives a package reconfigure. When
# reverse lookup is disabled, remove an older package build that enabled it
# so the incremental rootfs cannot silently keep DNS-dependent USB logins.
if grep -q '^BR2_PACKAGE_DROPBEAR_DISABLE_REVERSEDNS=y' "${O}/.config"; then
    for options in "${O}"/build/dropbear-*/localoptions.h; do
        [ -f "${options}" ] || continue
        if grep -Eq '^#define[[:space:]]+DO_HOST_LOOKUP[[:space:]]+1([[:space:]]|$)' "${options}"; then
            echo "==> rebuilding Dropbear without the cached reverse-DNS option"
            make -C "${O}" dropbear-dirclean
            break
        fi
    done
fi

# libra2-powerd is built from source in this repository, through Buildroot's
# "local" site method, and Buildroot's stamps do not notice when that source
# changes: a second run reuses .stamp_built and the image quietly keeps the
# previous binary. That was caught with a rootfs whose daemon was two edits
# behind the tree it was built from. Forcing the rebuild costs about a second
# and removes the whole class of it.
if [ -f "${O}/.config" ] && grep -q '^BR2_PACKAGE_LIBRA2_POWERD=y' "${O}/.config"; then
	echo "==> rebuilding libra2-powerd from source (Buildroot's stamps do not track it)"
	make -C "${O}" libra2-powerd-rebuild
	make -C "${O}" libra2-orientd-rebuild
fi

echo "==> building Buildroot (this is the long one)"
make -C "${O}"

[ -f "${O}/images/rootfs.tar" ] || {
	echo "error: Buildroot produced no images/rootfs.tar" >&2
	exit 1
}

mkdir -p /out
cp -f "${O}/images/rootfs.tar" /out/rootfs.tar
cp -f "${O}/.config" /out/buildroot.config

echo "==> rootfs.tar is $(stat -c%s /out/rootfs.tar) bytes"

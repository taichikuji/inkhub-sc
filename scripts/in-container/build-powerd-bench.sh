#!/usr/bin/env bash
#
# Runs INSIDE the container. Cross-compiles libra2-powerd for the device with
# the rootfs build's own toolchain and the package's own flags, and puts the
# binary in /out/powerd/. tools/bench-powerd.sh runs this on the Max through
# tools/remote-build.sh; nothing here touches the device.
#
# usage: build-powerd-bench.sh [VERSION-SUFFIX]
#
# THE TOOLCHAIN IS BUILDROOT'S, NOT DEBIAN'S. The rootfs is static musl
# (br2-external/configs/kobo_libra2_defconfig: BR2_TOOLCHAIN_BUILDROOT_MUSL
# and BR2_STATIC_LIBS), so the device has no dynamic loader at all: a binary
# linked against Debian's arm-linux-gnueabihf glibc would not exec, and a
# static glibc one would be a different libc from the one every other daemon
# on the device was built and tested against. Buildroot's output lives in the
# build volume at /build/buildroot from the last ./build.sh rootfs on this
# machine, with the wrapper at host/bin/arm-buildroot-linux-musleabihf-gcc,
# and the flags are asked of Buildroot itself (make printvars) rather than
# copied here, so a change to the defconfig's optimisation or defines reaches
# this build the day it is made. What the package .mk does is repeated
# exactly: the Makefile in src/ with CC, CFLAGS and LDFLAGS on the command
# line, -static said twice, and the version string as a define.
#
# The version carries a suffix ("+bench.<commit>") so that "libra2-powerd -V"
# on the device tells a bench push from the image's own binary, which the
# package .mk says is the whole point of the version.
#
# Compiled in a scratch directory under /build, never in /repo: the package
# .mk's rule that nothing is compiled inside the repository working copy.
set -euo pipefail

br=/build/buildroot
src=/repo/br2-external/package/libra2-powerd/src
work=/build/bench-powerd
out=/out/powerd
suffix="${1:-+bench}"

say() { printf 'build-powerd-bench: %s\n' "$*" >&2; }
die() { say "$*"; exit 1; }

[ -f "${br}/Makefile" ] ||
	die "no Buildroot output at ${br}: run ./build.sh rootfs (or ./mkrootfs.sh) once on this machine first"
[ -d "${src}" ] || die "no powerd source at ${src}"

# What the package build gets from Buildroot. printvars prints KEY=VALUE, one
# a line, for the names asked; stdout only, its warnings are not values.
vars="$(make -s -C "${br}" printvars \
	VARS="TARGET_CC TARGET_CFLAGS TARGET_LDFLAGS LIBRA2_POWERD_VERSION" 2>/dev/null)" ||
	die "make printvars failed in ${br}"
cc="$(printf '%s\n' "${vars}" | sed -n 's/^TARGET_CC=//p')"
cflags="$(printf '%s\n' "${vars}" | sed -n 's/^TARGET_CFLAGS=//p')"
ldflags="$(printf '%s\n' "${vars}" | sed -n 's/^TARGET_LDFLAGS=//p')"
pkgver="$(printf '%s\n' "${vars}" | sed -n 's/^LIBRA2_POWERD_VERSION=//p')"
[ -n "${cc}" ] || die "Buildroot names no TARGET_CC (is ${br} configured?)"
[ -x "${cc}" ] || die "${cc} is not there: the toolchain has not been built on this machine"
[ -n "${pkgver}" ] || die "Buildroot names no LIBRA2_POWERD_VERSION (is br2-external in this output?)"
version="${pkgver}${suffix}"

say "toolchain ${cc}"
say "CFLAGS ${cflags} -static"
say "LDFLAGS ${ldflags} -static"
say "version ${version}"

rm -rf "${work}"
mkdir -p "${work}" "${out}"
cp -a "${src}/." "${work}/"

# The wrapper wants host/bin on PATH the way TARGET_MAKE_ENV puts it there.
export PATH="${br}/host/bin:${br}/host/sbin:${PATH}"
make -C "${work}" \
	CC="${cc}" \
	CFLAGS="${cflags} -static" \
	LDFLAGS="${ldflags} -static" \
	VERSION="${version}" >&2

install -m 0755 "${work}/libra2-powerd" "${out}/libra2-powerd"
rm -rf "${work}"

desc="$(file -b "${out}/libra2-powerd")"
case "${desc}" in
*ARM*"statically linked"*) ;;
*) die "the binary is not a static ARM executable: ${desc}" ;;
esac

# The image has qemu-user-static; a static binary runs without a sysroot, so
# the version it will answer on the device is read here.
if command -v qemu-arm-static >/dev/null 2>&1; then
	said="$(qemu-arm-static "${out}/libra2-powerd" -V 2>/dev/null || true)"
	say "qemu says: ${said:-nothing (qemu could not run it)}"
	[ "${said}" = "libra2-powerd ${version}" ] ||
		die "the binary answers -V with '${said}', not 'libra2-powerd ${version}'"
fi

size="$(stat -c%s "${out}/libra2-powerd")"
sum="$(sha256sum "${out}/libra2-powerd" | cut -d' ' -f1)"
printf '%s\n' "${version}" >"${out}/VERSION"
say "out/powerd/libra2-powerd ${size} B sha256 ${sum}: ${desc}"

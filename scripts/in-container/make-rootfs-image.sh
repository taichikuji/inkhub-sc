#!/usr/bin/env bash
#
# Runs INSIDE the build container, as root (tar ownership and device nodes have
# to survive, which they do not under an unprivileged unpack).
#
# Turns Buildroot's rootfs.tar into out/rootfs.ext4 at the size layout.conf
# asks for, then assembles out/installer/ - the directory you copy to the
# device and run flash-rootfs.sh from.
#
# The image size lives in layout.conf rather than in the Buildroot defconfig so
# that Phase 0's measurement of the real partition can change it without a
# Buildroot reconfigure.
set -euo pipefail

die() {
	printf 'make-rootfs-image: error: %s\n' "$*" >&2
	exit 1
}

# shellcheck source=/dev/null
. /repo/layout.conf

tar_in=/out/rootfs.tar
img_out=/out/rootfs.ext4
staging=/build/rootfs-staging
inst=/out/installer

[ -f "${tar_in}" ] || die "${tar_in} is missing - run the rootfs build first"
[ "$(id -u)" = "0" ] || die "must run as root inside the container"

echo "==> unpacking ${tar_in} into ${staging}"
rm -rf "${staging}"
mkdir -p "${staging}"
tar --extract --file "${tar_in}" --directory "${staging}" --numeric-owner

for required in bin/busybox usr/bin/fbink usr/sbin/dropbear usr/bin/dropbearkey \
	etc/libra2-linux/layout.conf etc/libra2-linux-release; do
	[ -e "${staging}/${required}" ] ||
		die "the rootfs is missing ${required}"
done

block_size="${ROOTFS_BLOCK_SIZE}"
size_bytes=$((ROOTFS_SIZE_MIB * 1024 * 1024))
blocks=$((size_bytes / block_size))

echo "==> building ${img_out}: ${ROOTFS_SIZE_MIB} MiB, ${block_size} byte blocks, label ${ROOTFS_LABEL}"
rm -f "${img_out}"

# The feature list is pinned in layout.conf. e2fsprogs 1.47 turns on features
# (orphan_file, metadata_csum_seed) that a 4.1.15 kernel refuses to mount, and
# the stock kernel is what boots this in round 1.
mke2fs -q -t ext4 \
	-b "${block_size}" \
	-i "${ROOTFS_BYTES_PER_INODE}" \
	-m "${ROOTFS_RESERVED_PERCENT}" \
	-L "${ROOTFS_LABEL}" \
	-O "${ROOTFS_EXT4_FEATURES}" \
	-E lazy_itable_init=0,lazy_journal_init=0 \
	-d "${staging}" \
	-F "${img_out}" "${blocks}"

actual="$(stat -c%s "${img_out}")"
[ "${actual}" = "${size_bytes}" ] ||
	die "image is ${actual} bytes, expected ${size_bytes}"

echo "==> filesystem features:"
dumpe2fs -h "${img_out}" 2>/dev/null | sed -n 's/^Filesystem features:/  /p'

sha="$(sha256sum "${img_out}" | cut -d' ' -f1)"
printf '%s  rootfs.ext4\n' "${sha}" >"${img_out}.sha256"

tar --list --verbose --file "${tar_in}" >/out/rootfs-manifest.txt

echo "==> assembling ${inst}"
rm -rf "${inst}"
mkdir -p "${inst}/tools"

install -m 0755 /repo/installer/flash-rootfs.sh "${inst}/flash-rootfs.sh"
install -m 0644 /repo/installer/preflight.sh "${inst}/preflight.sh"
# The Bluetooth firmware harvester. Executable, because stage 1 runs it: it
# takes the two Realtek blobs off the stock rootfs while that partition is
# still readable, and puts them on the card where S47libra2-bluetooth will find
# them after the reflash. Without it in the payload the install still works and
# Bluetooth never does. See docs/apps.md section 9.
install -m 0755 /repo/installer/harvest-bt-firmware.sh "${inst}/harvest-bt-firmware.sh"
# And the Kobo font harvester (round 45). Executable for the same reason and
# run at the same moment: it copies the reading faces this device was sold with
# off the stock rootfs onto the card, where the reader reads them, while that
# partition is still there. Without it in the payload the install still works
# and the reader uses the open faces on the image.
install -m 0755 /repo/installer/harvest-kobo-fonts.sh "${inst}/harvest-kobo-fonts.sh"
install -m 0644 /repo/layout.conf "${inst}/layout.conf"
install -m 0644 /repo/docs/flashing.md "${inst}/FLASHING.md"
install -m 0644 "${img_out}.sha256" "${inst}/rootfs.ext4.sha256"

# Hard link rather than copy: a second 256 MiB is not free.
ln -f "${img_out}" "${inst}/rootfs.ext4"

install -m 0755 "${staging}/bin/busybox" "${inst}/tools/busybox"
install -m 0755 "${staging}/usr/sbin/dropbear" "${inst}/tools/dropbear"
install -m 0755 "${staging}/usr/bin/dropbearkey" "${inst}/tools/dropbearkey"

# --- round 45b: the inflater the font harvest cannot work without ------------
#
# The reading faces on a stock Kobo are not files a font program can open:
# forty of the forty-five are a QTD container with a zlib stream in it, and
# neither the stock busybox nor ours has anything that reads one. So the
# harvest calls this, and this is carried in the payload beside the harvest
# rather than expected on the device.
#
# Cross-compiled here rather than taken out of the rootfs, exactly as
# build-backup-image.sh cross-compiles libra2-input: Buildroot does not build
# it, and the container's own toolchain does, with the flags build-p1-image.sh
# uses for libra2-splash. Static, because it runs beside a partition that is
# about to be overwritten.
qtd_src="/repo/mainline/src/qtd-inflate"
[ -f "${qtd_src}/qtd-inflate.c" ] || die "missing ${qtd_src}/qtd-inflate.c"
command -v arm-linux-gnueabihf-gcc >/dev/null 2>&1 ||
	die "no arm-linux-gnueabihf-gcc in the container - rebuild the docker image"
arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -O2 -static \
	-o "${inst}/tools/qtd-inflate" \
	"${qtd_src}/qtd-inflate.c" "${qtd_src}/puff.c" ||
	die "qtd-inflate would not cross-compile"
chmod 0755 "${inst}/tools/qtd-inflate"
echo "==> qtd-inflate cross-compiled ($(stat -c%s "${inst}/tools/qtd-inflate") bytes, static)"

# The installer stages these into tmpfs and runs them after everything else has
# been stopped, so a dynamic binary would be useless. Check rather than assume.
for t in busybox dropbear dropbearkey qtd-inflate; do
	desc="$(file -b "${inst}/tools/${t}")"
	case "${desc}" in
	*ARM*statically\ linked*) : ;;
	*) die "installer tool ${t} is not a static ARM binary: ${desc}" ;;
	esac
done

{
	echo "libra2-linux installer payload"
	echo "version:  $(sed -n 's/^LIBRA2_LINUX_VERSION="\(.*\)"$/\1/p' "${staging}/etc/libra2-linux-release")"
	echo "built:    $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "image:    rootfs.ext4, ${ROOTFS_SIZE_MIB} MiB, sha256 ${sha}"
	echo
	cat "${staging}/etc/libra2-linux/modules-provenance"
} >"${inst}/MANIFEST.txt"

echo "==> ${img_out} ready (${ROOTFS_SIZE_MIB} MiB, sha256 ${sha})"
echo "==> installer payload in ${inst}"

#!/usr/bin/env bash
#
# mkrootfs.sh - build out/rootfs.ext4 and the out/installer/ payload.
#
# This is the round-1 primary deliverable. The device is never opened, so the
# only thing we replace is the rootfs partition, in place, over SSH.
#
# Round 1 boots the STOCK kernel, which means the rootfs has to carry the stock
# kernel's own /lib/modules or nothing will load - including the USB gadget
# driver that is the entire debug lifeline. --modules-from grafts them in from
# the Phase 0 backup image.
#
# usage:
#   ./mkrootfs.sh --modules-from /path/to/kobo-backup.img
#   ./mkrootfs.sh --modules-from /path/to/modules-dir
#   ./mkrootfs.sh --modules-from /path/to/modules.tar.gz
#   ./mkrootfs.sh                      (no modules: builds, but refuses to be
#                                       called flashable - see MANIFEST.txt)
#
# Options:
#   --kernel-release R   graft the modules as /lib/modules/R. Normally detected
#                        from the vermagic of the modules themselves, which is
#                        the only thing that works on a stock Libra 2, where
#                        every /lib/modules directory is empty.
#   --rootfs-part N      read partition N of the backup instead of the one the
#                        hwconfig block points at.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

modules_from=""
rootfs_part=""
kernel_release=""
skip_buildroot=0
reconfigure=0

while [ $# -gt 0 ]; do
	case "$1" in
	--modules-from)
		shift
		[ $# -gt 0 ] || die "--modules-from needs a path"
		modules_from="$1"
		;;
	--rootfs-part)
		shift
		[ $# -gt 0 ] || die "--rootfs-part needs a partition number"
		rootfs_part="$1"
		;;
	--kernel-release)
		shift
		[ $# -gt 0 ] || die "--kernel-release needs a release string"
		kernel_release="$1"
		;;
	--skip-buildroot) skip_buildroot=1 ;;
	--reconfigure) reconfigure=1 ;;
	-h | --help)
		sed -n '2,20p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

version="$(tr -d '\n' <"${here}/VERSION")"

# Invalidate the previous build's artefacts up front, before anything that can
# fail. A failed module graft used to leave out/rootfs.ext4 and a complete
# out/installer/ payload from an earlier run sitting there, still checksummed,
# still carrying a MANIFEST that claimed a graft that this run did not do. The
# run exited non-zero, but what it left behind looked flashable. Nothing that
# looks flashable may outlive a failed build.
invalidate_artefacts() {
	local removed=0
	for a in "${here}/out/rootfs.ext4" "${here}/out/rootfs.ext4.sha256" \
		"${here}/out/rootfs-manifest.txt" "${here}/out/installer"; do
		if [ -e "${a}" ]; then
			rm -rf "${a}"
			removed=1
		fi
	done
	[ "${removed}" -eq 0 ] ||
		log "cleared the previous build's rootfs image and installer payload"
}
invalidate_artefacts

# ---------------------------------------------------------------------------
# Get the stock kernel modules into /build/stock-modules inside the container
# ---------------------------------------------------------------------------
modules_dir=""

prepare_modules() {
	local src="$1" abs dir base

	[ -e "${src}" ] || die "--modules-from path does not exist: ${src}"
	abs="$(cd -- "$(dirname -- "${src}")" && pwd)/$(basename -- "${src}")"
	dir="$(dirname -- "${abs}")"
	base="$(basename -- "${abs}")"

	if [ -d "${abs}" ]; then
		log "grafting kernel modules from directory ${abs}"
		# The script below runs inside the container; its variables are
		# expanded there, not here, so single quotes are the point.
		# shellcheck disable=SC2016
		in_container --root --mount "${abs}:/modules-src:ro" -- \
			bash -euc '
				rm -rf /build/stock-modules
				mkdir -p /build/stock-modules
				cp -a /modules-src/. /build/stock-modules/
				n=$(find /build/stock-modules -name "*.ko" | wc -l)
				[ "$n" -gt 0 ] || { echo "error: no .ko files under the given directory - an empty /lib/modules version directory is not a graft" >&2; exit 1; }
				echo "==> $n modules staged"
			'
		modules_dir=/build/stock-modules
		return
	fi

	case "${base}" in
	*.tar | *.tar.gz | *.tgz | *.tar.bz2 | *.tar.xz)
		log "grafting kernel modules from tarball ${abs}"
		# shellcheck disable=SC2016
		in_container --root --mount "${dir}:/modules-src:ro" \
			--env "MODTAR=/modules-src/${base}" -- \
			bash -euc '
				rm -rf /build/stock-modules
				mkdir -p /build/stock-modules
				tar --extract --file "$MODTAR" --directory /build/stock-modules
				n=$(find /build/stock-modules -name "*.ko" | wc -l)
				[ "$n" -gt 0 ] || { echo "error: no .ko files in the tarball - an empty /lib/modules version directory is not a graft" >&2; exit 1; }
				echo "==> $n modules staged"
			'
		modules_dir=/build/stock-modules
		return
		;;
	esac

	log "grafting kernel modules from backup image ${abs}"
	log "the image is opened read-only and is never written to"
	local -a extract_args=(--root --mount "${dir}:/modules-src:ro")
	[ -n "${kernel_release}" ] &&
		extract_args+=(--env "LIBRA2_KERNEL_RELEASE=${kernel_release}")
	in_container "${extract_args[@]}" -- \
		/repo/scripts/in-container/extract-modules.sh \
		"/modules-src/${base}" /build/stock-modules ${rootfs_part:+"${rootfs_part}"}
	modules_dir=/build/stock-modules
}

if [ -n "${modules_from}" ]; then
	prepare_modules "${modules_from}"
else
	warn "no --modules-from given"
	warn "the image will have an empty /lib/modules, so USB gadget ethernet will not"
	warn "come up on the stock kernel. Fine for testing the build, not for flashing."
fi

# ---------------------------------------------------------------------------
# Buildroot, then the image
# ---------------------------------------------------------------------------
if [ "${skip_buildroot}" -eq 0 ]; then
	args=(--env "LIBRA2_VERSION=${version}")
	[ -n "${modules_dir}" ] && args+=(--env "LIBRA2_MODULES_DIR=${modules_dir}")
	[ "${reconfigure}" -eq 1 ] && args+=(--env "LIBRA2_RECONFIGURE=1")
	in_container "${args[@]}" -- /repo/scripts/in-container/build-rootfs.sh
else
	log "skipping Buildroot (--skip-buildroot); reusing out/rootfs.tar"
	[ -f "${here}/out/rootfs.tar" ] || die "out/rootfs.tar does not exist"
fi

in_container --root -- /repo/scripts/in-container/make-rootfs-image.sh

log "done:"
log "  out/rootfs.ext4        the image"
log "  out/installer/         copy this whole directory to the device"

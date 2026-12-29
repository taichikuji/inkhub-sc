#!/usr/bin/env bash
#
# build.sh - one entry point for every build step. Everything runs in Docker,
# nothing is compiled on the Mac.
#
#   ./build.sh                 docker image, then rootfs, then U-Boot and kernel
#   ./build.sh docker          build the build container
#   ./build.sh rootfs          Buildroot rootfs + out/rootfs.ext4 + out/installer
#   ./build.sh uboot           Kobo's U-Boot          (secondary, see README)
#   ./build.sh kernel          Kobo's 4.1.15 kernel   (secondary, see README)
#   ./build.sh image           out/libra2-linux.img   (secondary, see README)
#   ./build.sh shell           an interactive shell in the build container
#   ./build.sh clean           delete out/ and the Docker build volumes
#
# Round 1 replaces only the rootfs, in place, over SSH. The U-Boot and kernel
# builds are here because we need the boot chain understood and buildable for
# round 2, not because anything they produce is flashed now.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

version="$(tr -d '\n' <"${here}/VERSION")"

build_docker() {
	require_docker
	log "building the ${DOCKER_IMAGE} image (Buildroot and image tools)"
	docker build --tag "${DOCKER_IMAGE}" "${here}/docker"
	log "building the ${VENDOR_DOCKER_IMAGE} image (period compiler for Kobo's trees)"
	docker build --file "${here}/docker/Dockerfile.vendor" \
		--tag "${VENDOR_DOCKER_IMAGE}" "${here}/docker"
}

need_sources() {
	[ -f "${here}/vendor/dl/kernel.tar.bz2" ] ||
		die "vendor sources are missing. Run ./fetch-sources.sh first."
}

build_rootfs() {
	need_sources
	log "building the rootfs"
	"${here}/mkrootfs.sh" "$@"
}

build_uboot() {
	need_sources
	log "building U-Boot (secondary deliverable)"
	in_container --image "${VENDOR_DOCKER_IMAGE}" -- \
		/repo/scripts/in-container/build-uboot.sh
}

build_kernel() {
	need_sources
	log "building the vendor kernel (secondary deliverable)"
	in_container --image "${VENDOR_DOCKER_IMAGE}" -- \
		/repo/scripts/in-container/build-kernel.sh
}

build_image() {
	log "assembling the whole-card image (secondary deliverable)"
	"${here}/mkimage.sh" "$@"
}

open_shell() {
	in_container --tty --root -- bash
}

do_clean() {
	require_docker
	log "removing out/"
	rm -rf "${here}/out"
	if docker volume inspect "${BUILD_VOLUME}" >/dev/null 2>&1; then
		log "removing docker volume ${BUILD_VOLUME}"
		docker volume rm "${BUILD_VOLUME}" >/dev/null
	fi
	log "kept ${VENDOR_VOLUME} (unpacked sources) and ${DL_VOLUME} (download cache)"
	log "remove those with: docker volume rm ${VENDOR_VOLUME} ${DL_VOLUME}"
}

target="${1:-all}"
case "${target}" in
--modules-from | --reconfigure | --skip-buildroot)
	# ./build.sh --modules-from X is the common case; treat it as "all".
	target=all
	;;
*)
	[ $# -gt 0 ] && shift
	;;
esac

case "${target}" in
docker) build_docker ;;
rootfs) build_rootfs "$@" ;;
uboot) build_uboot ;;
kernel) build_kernel ;;
image) build_image "$@" ;;
shell) open_shell ;;
clean) do_clean ;;
all)
	if ! container_image_exists "${DOCKER_IMAGE}" ||
		! container_image_exists "${VENDOR_DOCKER_IMAGE}"; then
		build_docker
	fi
	build_rootfs "$@"
	build_uboot
	build_kernel
	log "libra2-linux ${version} built"
	log "  out/rootfs.ext4    the round-1 deliverable"
	log "  out/installer/     copy this to the device, then read docs/flashing.md"
	log "  out/uboot/         secondary, not flashed in round 1"
	log "  out/kernel/        secondary, not flashed in round 1"
	;;
-h | --help)
	sed -n '2,18p' "${BASH_SOURCE[0]}"
	;;
*) die "unknown target: ${target} (try --help)" ;;
esac

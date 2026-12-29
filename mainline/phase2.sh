#!/usr/bin/env bash
#
# mainline/phase2.sh - build the round 2c phase 2 preparation package.
#
# Phase 2 is the first time anything experimental is written to the device.
# This script produces everything that write needs, and the evidence that it is
# safe to make, WITHOUT touching a device. Fable executes on hardware; this
# side only ever writes files under out/phase2/.
#
# Usage:
#   ./mainline/phase2.sh                 bench, then build the payload
#   ./mainline/phase2.sh bench           run the boot command under qemu
#   ./mainline/phase2.sh build           assemble out/phase2/
#   ./mainline/phase2.sh build --from IMG
#                                        take the E Ink waveform out of IMG
#                                        (a whole-card backup image)
#   ./mainline/phase2.sh clean           discard the bench build tree
#   ./mainline/phase2.sh wifi-test       assemble out/phase2/wifi-test/, the
#                                        RAM-bootable WiFi test image for a
#                                        SECOND, working device. Reads the
#                                        package build above; writes no device.
#   ./mainline/phase2.sh live            assemble out/phase2/live/, the live
#                                        image: the WHOLE system RAM-booted
#                                        over fastboot, try-before-you-install,
#                                        writing no device. Reads the package
#                                        build above AND /build/p1-staging, so
#                                        ./mainline/mkp1.sh has to have run.
#   ./mainline/phase2.sh finish          assemble out/phase2/finish/, the
#                                        finisher: the last step of a browser
#                                        install, RAM-booted after the three
#                                        fastboot writes. It reads all three
#                                        back and writes the one sector no
#                                        fastboot target covers. Built per
#                                        release, because it carries that
#                                        release's own hashes.
#   ./mainline/phase2.sh backup          assemble out/phase2/backup/, the
#                                        backup pass: the FIRST step of a
#                                        browser install, RAM-booted before
#                                        anything is written. The device
#                                        copies its own boot region, its stock
#                                        system and its recovery partition
#                                        onto its own books partition and
#                                        takes the two Bluetooth blobs off the
#                                        stock system. Not built per release:
#                                        it carries no release's hashes.
#
# What lands in out/phase2/:
#   new-env.bin            the 8 KiB U-Boot environment block to write
#   ENV-DIFF.md            old against new, variable by variable
#   libra2-linux/          the directory to copy onto the FAT partition
#   modules-7.1.10.tar.gz  the mainline module set for the rootfs
#   bench/                 the qemu transcript and what it proves
#   wifi-test/             the RAM-boot WiFi test image and its runbook
#   live/                  the live image, the whole system from RAM, and the
#                          runbook written for the device's owner
#   finish/                the finisher, the last step of a browser install
#   backup/                the backup pass, the first step of one
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

target="${1:-all}"
case "${target}" in
bench | build | clean | wifi-test | live | finish | backup | all) shift 2>/dev/null || true ;;
-h | --help)
	sed -n '2,57p' "${BASH_SOURCE[0]}"
	exit 0
	;;
--*) target=all ;;
*) die "unknown target: ${target} (try --help)" ;;
esac

from_image=""
while [ $# -gt 0 ]; do
	case "$1" in
	--from)
		shift
		[ $# -gt 0 ] || die "--from needs a path to a whole-card backup image"
		from_image="$1"
		;;
	-h | --help)
		sed -n '2,57p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

require_docker
for img in "${DOCKER_IMAGE}" "${VENDOR_DOCKER_IMAGE}"; do
	container_image_exists "${img}" || die "docker image ${img} is missing. Run ./build.sh docker first."
done

run_bench() {
	log "bench: running the phase 2 boot command under qemu"
	in_container --image "${VENDOR_DOCKER_IMAGE}" -- \
		/repo/scripts/in-container/bench-bootcmd.sh
}

run_build() {
	log "building the phase 2 payload"
	if [ -n "${from_image}" ]; then
		[ -f "${from_image}" ] || die "no such image: ${from_image}"
		# The image stays outside the repo, so it is mounted explicitly and
		# read-only. Nothing in this round writes to a backup.
		local abs
		abs="$(cd -- "$(dirname -- "${from_image}")" && pwd)/$(basename -- "${from_image}")"
		in_container --root --mount "${abs}:/backup.img:ro" \
			--env "PHASE2_BACKUP=/backup.img" -- \
			/repo/scripts/in-container/build-phase2.sh
	else
		in_container --root -- /repo/scripts/in-container/build-phase2.sh
	fi
}

run_wifi_test() {
	log "building the wifi test image for the second, working device"
	in_container --root -- /repo/scripts/in-container/build-wifi-test.sh
}

# the live image. --root because the p1 staging tree in the build volume is
# root-owned, and this reads it whole; it still writes nothing outside
# out/phase2/live.
run_live() {
	log "building the live image: the whole system, RAM-bootable, zero writes"
	in_container --root -- /repo/scripts/in-container/build-live-image.sh
}

# the finisher. It needs no root: everything root-owned in the payload comes
# from tools/mkcpio.py's spec file rather than from this filesystem, the same
# way the wifi test image is built. FINISH_SOURCE_* let a release point it at
# that release's own artefacts; unset, it takes the ones out/ already holds.
run_finish() {
	log "building the finisher: the last step of a browser install"
	finish_env=()
	for var in FINISH_SOURCE_ROOTFS FINISH_SOURCE_KERNEL FINISH_SOURCE_DTB; do
		if [ -n "${!var:-}" ]; then
			finish_env+=(--env "${var}=${!var}")
		fi
	done
	in_container "${finish_env[@]+"${finish_env[@]}"}" -- \
		/repo/scripts/in-container/build-finish-image.sh
}

# the backup pass. It needs no root, for the same reason the finisher does not:
# everything root-owned in the payload comes from tools/mkcpio.py's spec file
# rather than from this filesystem. It carries no release's hashes, so unlike
# the finisher there is nothing to point it at and nothing it can be stale
# against.
run_backup() {
	log "building the backup pass: the first step of a browser install"
	in_container -- /repo/scripts/in-container/build-backup-image.sh
}

case "${target}" in
bench) run_bench ;;
build) run_build ;;
wifi-test) run_wifi_test ;;
live) run_live ;;
finish) run_finish ;;
backup) run_backup ;;
clean)
	require_docker
	log "removing the bench build tree from the ${BUILD_VOLUME} volume"
	docker run --rm --volume "${BUILD_VOLUME}:/build" --env LIBRA2_AS_ROOT=1 \
		"${DOCKER_IMAGE}" sh -c 'rm -rf /build/bench-src /build/uboot-bench'
	log "removing out/phase2"
	rm -rf "${here}/out/phase2"
	;;
all)
	run_bench
	run_build
	;;
esac

log "phase 2 preparation in out/phase2/"
log "  NOTHING HAS BEEN WRITTEN TO THE DEVICE. Fable executes; read"
log "  out/phase2/bench/transcript.txt and docs/kernel-boot-experiments.md first."

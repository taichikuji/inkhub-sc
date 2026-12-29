#!/usr/bin/env bash
#
# mainline/mkp1.sh - build out/p1-mainline.ext4, the round 5a' p1 rootfs.
#
# The a' standalone-boot route (docs/standalone-boot.md sections 1.6 and 5)
# writes three payloads: the dieted zImage to the KERNEL slot, the wrapped
# DTB to the DTB slot, and THIS image to partition 1. It is the round-1
# rootfs pipeline extended, not a new one: out/rootfs.tar (Buildroot:
# busybox init + dropbear + fbink + the libra2 init scripts) plus the
# mainline kernel's modules, the section-16 firmware set, and the
# mainline overlay (display bring-up at boot). Round 14f: the autosuspend
# stub is gone and the real S45libra2-power is re-staged from the repo, so
# this image starts libra2-powerd and sleeps on its own (DEVIATIONS 376).
# Round 5c-1 adds the launcher stack: the version re-read from VERSION,
# the static libra2-input helper, /apps from mainline/apps, and the
# inittab respawn that makes boot end in the menu (docs/apps.md).
#
# Inputs it expects to exist already:
#   out/rootfs.tar          ./build.sh rootfs
#   out/mainline/modules/   ./mainline/build.sh
#   the firmware staging    see build-p1-image.sh (P1_FW_DIR, default
#                           out/phase2/initramfs-build/fw)
#
# Usage:
#   ./mainline/mkp1.sh                   build out/p1-mainline.ext4
#   ./mainline/mkp1.sh --release         omit development SSH access
#   ./mainline/mkp1.sh --fw-dir DIR      take regulatory.db and its .p7s from
#                                        DIR instead of the default
#   P1_BUILD_NUMBER=N P1_COMMIT=HASH ./mainline/mkp1.sh --release
#                                      source-only export: recorded identity
#
# --from is GONE, and round 11a is why. Its one job was to pull E Ink's
# epdc.fw out of a whole-card backup so the build could bake it into p1. The
# image no longer carries a waveform at all: it is E Ink's, this project may
# not hand it out, and every Libra 2 already holds its own in a raw slot at
# sector 14336, so /usr/sbin/libra2-waveform reads it off the device at boot
# in front of the EPDC module load. DEVIATIONS 321, and the argument is in
# mainline/rootfs/etc/libra2-linux/waveform.conf.
#
# NOTHING here touches a device. The image lands in out/ and stays there;
# flashing is the field session's, behind Gate 0.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

fw_dir=""
release_build=0

while [ $# -gt 0 ]; do
	case "$1" in
	--release) release_build=1 ;;
	--from)
		die "--from is gone. Its only job was to take E Ink's epdc.fw out of a
backup and bake it into the image; the image carries no waveform now and reads
this panel's own off the device at boot (DEVIATIONS 321)."
		;;
	--fw-dir)
		shift
		[ $# -gt 0 ] || die "--fw-dir needs a directory"
		fw_dir="$1"
		;;
	-h | --help)
		sed -n '2,36p' "${BASH_SOURCE[0]}" # the header block, ending at "Gate 0"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

# Resolve identity before Docker or image assembly. Source exports omit .git;
# both explicit values must be supplied rather than inventing a build identity.
# Git checkouts retain their commit count and short hash, with -dirty for
# tracked changes. The container writes these beside VERSION and the date.
if [ -n "${P1_BUILD_NUMBER+x}${P1_COMMIT+x}" ]; then
	[ -n "${P1_BUILD_NUMBER:-}" ] && [ -n "${P1_COMMIT:-}" ] ||
		die "set both P1_BUILD_NUMBER and P1_COMMIT for an explicit build identity"
	build_number="${P1_BUILD_NUMBER}"
	commit="${P1_COMMIT}"
else
	[ -e "${here}/.git" ] ||
		die "source-only builds require P1_BUILD_NUMBER and P1_COMMIT from the source release record"
	build_number="$(git -C "${here}" rev-list --count HEAD 2>/dev/null)" ||
		die "could not count commits; refusing to build an unnumbered image"
	commit="$(git -C "${here}" rev-parse --short HEAD 2>/dev/null)" ||
		die "could not read the source commit; refusing to build an unidentified image"
	source_status="$(git -C "${here}" status --porcelain --untracked-files=no 2>/dev/null)" ||
		die "could not read source status; refusing to claim a clean build identity"
	if [ -n "${source_status}" ]; then
		commit="${commit}-dirty"
	fi
fi
[[ "${build_number}" =~ ^[1-9][0-9]*$ ]] ||
	die "P1_BUILD_NUMBER must be a positive decimal integer without leading zeros"
[[ "${commit}" =~ ^[0-9a-f]{7,64}(-dirty)?$ ]] ||
	die "P1_COMMIT must be 7 to 64 lowercase hexadecimal characters, optionally followed by -dirty"

require_docker
container_image_exists "${DOCKER_IMAGE}" ||
	die "docker image ${DOCKER_IMAGE} is missing. Run ./build.sh docker first."

[ -f "${here}/out/rootfs.tar" ] ||
	die "out/rootfs.tar is missing. Run ./build.sh rootfs first."
[ -d "${here}/out/mainline/modules" ] ||
	die "out/mainline/modules is missing. Run ./mainline/build.sh first."

args=(--root)
args+=(--env "P1_RELEASE_BUILD=${release_build}")
if [ -n "${fw_dir}" ]; then
	[ -d "${fw_dir}" ] || die "no such directory: ${fw_dir}"
	absfw="$(cd -- "${fw_dir}" && pwd)"
	args+=(--mount "${absfw}:/fw-stage:ro" --env "P1_FW_DIR=/fw-stage")
fi

# Round 5c-2: KOReader rides only when its payload cache exists (out/ is
# mounted at /out either way; the builder does the merge-or-skip). Round 25:
# where it rides changed. It is no longer inside this image at all - the build
# packs it into out/koreader.img, an ext4 image for the CARD, and
# libra2-update, the finisher and libra2-appmount are what get it there and
# mount it (docs/apps.md section 2). Said here too so the Mac's operator learns
# it before the container run.
if [ -d "${here}/out/dl/koreader/app-tree" ]; then
	log "KOReader payload cache found: the build will make out/koreader.img for the card"
else
	log "no KOReader payload cache (out/dl/koreader/app-tree): the app will be"
	log "  SKIPPED and no out/koreader.img made. To include it:"
	log "  scripts/fetch-koreader.sh (needs network), then re-run this build."
fi

# Round 6d: the out-of-tree rtl8723ds rides the same way. Present, it is
# grafted in beside rtw88_8723ds; absent, the image is built without it. Said
# here too so the Mac's operator learns it before the container run.
if [ -f "${here}/out/rtl8723ds/rtl8723ds.ko" ]; then
	log "rtl8723ds found: the image will carry BOTH radio drivers"
else
	log "no out/rtl8723ds/rtl8723ds.ko: the image will carry rtw88_8723ds only."
	log "  To include path (b): ./mainline/build-rtl8723ds.sh (needs network),"
	log "  then re-run this build."
fi

args+=(--env "P1_BUILD_NUMBER=${build_number}" --env "P1_COMMIT=${commit}")
log "version $(tr -d '\n' <"${here}/VERSION") build ${build_number} (${commit})"

log "building the mainline p1 image"
in_container "${args[@]}" -- /repo/scripts/in-container/build-p1-image.sh

log "done:"
log "  out/p1-mainline.ext4     the a' p1 payload (NOT flashed by anything here)"
log "  out/p1-manifest.txt      what is inside, and where every input came from"
if [ -f "${here}/out/koreader.img" ]; then
	log "  out/koreader.img         KOReader, for the CARD and not for p1: it belongs"
	log "                           at libra2-linux/apps/koreader.img on the FAT"
	log "                           partition, and libra2-update, the finisher and"
	log "                           libra2-appmount are what put it there and mount it"
fi
log "the write set, order and restores are docs/standalone-boot.md section 5"

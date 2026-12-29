#!/usr/bin/env bash
#
# mkimage.sh - assemble a whole-card image.
#
# SECONDARY deliverable. Round 1 never opens the device, so nothing this
# produces is written to hardware; it exists for a future card-swap path, and
# because assembling the raw layout is what makes docs/boot-chain.md testable
# rather than merely asserted.
#
#   ./mkimage.sh --donor /path/to/kobo-backup.img   flashable layout
#   ./mkimage.sh                                    out/libra2-linux-nodonor.img
#
# Without a donor the raw front region is zeroed, which means no device serial
# number and no hwconfig block. U-Boot reads the hwconfig block to decide the
# panel, the PMIC and which partition to pass as root=, and the kernel falls
# back to an uninitialised struct without it (arch/arm/mach-imx/common.c:342).
# That image is a build test and nothing more, which is why it gets a different
# filename.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

donor=""
dtb=""

while [ $# -gt 0 ]; do
	case "$1" in
	--donor)
		shift
		[ $# -gt 0 ] || die "--donor needs a path to a backup image"
		donor="$1"
		;;
	--dtb)
		shift
		[ $# -gt 0 ] || die "--dtb needs a device tree filename"
		dtb="$1"
		;;
	-h | --help)
		sed -n '2,20p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

# Built as a list rather than being expanded inline: an empty array expanded
# under "set -u" is an error on bash 3.2, which is what macOS ships.
args=(--root)
if [ -n "${dtb}" ]; then
	args+=(--env "LIBRA2_DTB=/out/kernel/${dtb}")
fi

if [ -n "${donor}" ]; then
	[ -f "${donor}" ] || die "donor image not found: ${donor}"
	abs="$(cd -- "$(dirname -- "${donor}")" && pwd)/$(basename -- "${donor}")"
	log "using donor ${abs} (opened read-only)"
	args+=(
		--mount "$(dirname -- "${abs}"):/donor-src:ro"
		--env "LIBRA2_DONOR=/donor-src/$(basename -- "${abs}")"
	)
else
	warn "no --donor given"
	warn "the raw front region will be zeroed: no serial number, no hwconfig block"
	warn "the result is a build test, not something to write to a card"
fi

in_container "${args[@]}" -- /repo/scripts/in-container/make-card-image.sh

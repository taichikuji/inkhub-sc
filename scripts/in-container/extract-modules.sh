#!/usr/bin/env bash
#
# Runs INSIDE the build container, as root.
#
# Pulls the stock kernel's modules out of a Kobo backup image, without mounting
# anything and without a loop device: the MBR is read directly, dd carves out
# the rootfs partition, and debugfs copies trees out of the ext filesystem
# read-only. The backup image is opened read-only and is never written to.
#
# Kobo does NOT keep modules in /lib/modules. On the Libra 2 that directory
# holds one empty directory per kernel it has ever run, and the real modules
# live at /drivers/mx6sll-ntx/{usb/gadget,wifi,misc}. An earlier version of
# this script looked only at /lib/modules, found four empty directories, and
# reported "no modules" against a perfectly good backup. Both layouts are
# handled now, and finding nothing is a hard failure rather than a warning.
#
# Output is a rootfs overlay fragment, rooted at /:
#   <output-dir>/drivers/...              the stock tree at its stock path
#   <output-dir>/lib/modules/<release>/   the same .ko files where depmod looks
#
# usage: extract-modules.sh <backup.img> <output-dir> [partition-number]
# env:   LIBRA2_KERNEL_RELEASE   override the detected kernel release
set -euo pipefail

img="${1:?usage: extract-modules.sh <backup.img> <output-dir> [partition]}"
outdir="${2:?usage: extract-modules.sh <backup.img> <output-dir> [partition]}"
want_part="${3:-}"

die() {
	printf 'extract-modules: error: %s\n' "$*" >&2
	exit 1
}

say() { printf 'extract-modules: %s\n' "$*" >&2; }

[ -r "${img}" ] || die "cannot read ${img}"

work="$(mktemp -d /build/extract-modules.XXXXXX)"
trap 'rm -rf "${work}"' EXIT

# shellcheck source=/dev/null
. /repo/layout.conf
# shellcheck source=/dev/null
. /repo/installer/preflight.sh

# --- which partition holds the rootfs ---------------------------------------
if [ -z "${want_part}" ]; then
	hwoff="$((HWCONFIG_OFFSET))"
	pf_hwconfig_magic_ok "${img}" "${hwoff}" ||
		die "no NTX hwconfig block at offset ${HWCONFIG_OFFSET} in ${img}; pass the partition number explicitly"
	syspart="$(pf_hwconfig_field "${img}" "${hwoff}" "${HWCONFIG_OFF_SYSPARTTYPE}")"
	want_part="$(pf_role_partition "${syspart}" rootfs)"
	[ -n "${want_part}" ] ||
		die "hwconfig bSysPartType=${syspart} describes a layout with no rootfs partition"
	say "hwconfig bSysPartType=${syspart} puts the rootfs on partition ${want_part}"
fi

read -r start_sector size_sectors <<<"$(python3 - "${img}" "${want_part}" <<'PY'
import struct, sys
path, want = sys.argv[1], int(sys.argv[2])
if not 1 <= want <= 4:
    sys.exit("only primary partitions 1-4 are supported, got %d" % want)
with open(path, "rb") as f:
    f.seek(0x1BE + 16 * (want - 1))
    entry = f.read(16)
    f.seek(510)
    sig = f.read(2)
if sig != b"\x55\xaa":
    sys.exit("no MBR signature in %s" % path)
start, count = struct.unpack_from("<II", entry, 8)
if count == 0:
    sys.exit("partition %d is empty" % want)
print(start, count)
PY
)"

say "partition ${want_part} starts at sector ${start_sector}, ${size_sectors} sectors"

part="${work}/rootfs.part"
avail_sectors=$(( $(stat -c%s "${img}") / 512 ))
[ $((start_sector + size_sectors)) -le "${avail_sectors}" ] ||
	die "the image is only ${avail_sectors} sectors, shorter than partition ${want_part} (needs $((start_sector + size_sectors)))"
dd if="${img}" of="${part}" bs=512 skip="${start_sector}" count="${size_sectors}" status=none

[ "$(pf_fs_type "${part}")" = "ext" ] ||
	die "partition ${want_part} does not hold an ext filesystem"

# --- pull both candidate trees out ------------------------------------------
# debugfs fails when the path is absent, which is expected for one of these.
mkdir -p "${work}/dump"
have_drivers=0
have_libmodules=0

if debugfs -R "rdump /drivers ${work}/dump" "${part}" >/dev/null 2>&1 &&
	[ -d "${work}/dump/drivers" ]; then
	have_drivers=1
	say "found /drivers in the image"
fi
if debugfs -R "rdump /lib/modules ${work}/dump" "${part}" >/dev/null 2>&1 &&
	[ -d "${work}/dump/modules" ]; then
	have_libmodules=1
	say "found /lib/modules in the image"
fi

[ "${have_drivers}" -eq 1 ] || [ "${have_libmodules}" -eq 1 ] ||
	die "the image has neither /drivers nor /lib/modules - is this really a Kobo rootfs?"

# vermagic_of FILE - the kernel release a module was built for, or empty.
vermagic_of() {
	strings "$1" 2>/dev/null | sed -n 's/^vermagic=\([^ ]*\).*/\1/p' | head -n 1
}

# The SoC-specific subtree. Kobo names it after the SoC; everything else under
# /drivers on this device is left over from a 2.6.35 kernel for older hardware
# and must not be offered to depmod.
soc_dir=""
if [ "${have_drivers}" -eq 1 ]; then
	for d in "${work}/dump/drivers"/*; do
		[ -d "${d}" ] || continue
		case "$(basename "${d}")" in
		freescale) continue ;;
		esac
		if find "${d}" -name '*.ko' | grep -q .; then
			soc_dir="${d}"
			break
		fi
	done
	[ -n "${soc_dir}" ] ||
		say "no subtree under /drivers holds modules"
fi

# --- which kernel release ---------------------------------------------------
release=""
release_source=""

if [ -n "${LIBRA2_KERNEL_RELEASE:-}" ]; then
	release="${LIBRA2_KERNEL_RELEASE}"
	release_source="the --kernel-release override"
fi

# The modules themselves say which kernel they were built for. That beats any
# directory name, and it is the only thing that works when every directory
# under /lib/modules is empty, which is the case on a stock Libra 2.
if [ -z "${release}" ] && [ -n "${soc_dir}" ]; then
	mapfile -t magics < <(
		find "${soc_dir}" -name '*.ko' -print0 |
			xargs -0 -I{} sh -c 'strings "{}" 2>/dev/null | sed -n "s/^vermagic=\([^ ]*\).*/\1/p" | head -n 1' |
			sort -u
	)
	if [ "${#magics[@]}" -gt 1 ]; then
		die "the modules under $(basename "${soc_dir}") disagree about their kernel release: ${magics[*]}
Pass --kernel-release to say which one to graft."
	elif [ "${#magics[@]}" -eq 1 ] && [ -n "${magics[0]}" ]; then
		release="${magics[0]}"
		release_source="the vermagic of the modules themselves"
	fi
fi

# Fall back to a populated /lib/modules, for images that really do use it.
if [ -z "${release}" ] && [ "${have_libmodules}" -eq 1 ]; then
	for d in "${work}/dump/modules"/*; do
		[ -d "${d}" ] || continue
		if find "${d}" -name '*.ko' | grep -q .; then
			release="$(basename "${d}")"
			release_source="a populated /lib/modules directory"
			break
		fi
	done
fi

[ -n "${release}" ] || die "could not work out which kernel release these modules are for.
/lib/modules holds $(find "${work}/dump/modules" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | wc -l | tr -d ' ') directory(ies), all empty, and no module carried a vermagic.
Pass --kernel-release <release> explicitly (the device reports it as \"uname -r\")."

say "kernel release ${release}, from ${release_source}"

# --- assemble the overlay ---------------------------------------------------
rm -rf "${outdir}"
mkdir -p "${outdir}/lib/modules/${release}"

if [ "${have_drivers}" -eq 1 ]; then
	cp -a "${work}/dump/drivers" "${outdir}/drivers"
	say "grafting /drivers at its stock path"
fi

# Populate /lib/modules/<release> so busybox depmod and modprobe can work.
# Only modules built for this release go in: a module with a different vermagic
# is for another kernel entirely (this device carries 2.6.35 leftovers), and
# one with no vermagic at all cannot be ruled out, so it is kept.
copied=0
skipped=0
copy_ko_into_libmodules() {
	src_root="$1"
	find "${src_root}" -name '*.ko' -print0 | while IFS= read -r -d '' ko; do
		vm="$(vermagic_of "${ko}")"
		if [ -n "${vm}" ] && [ "${vm}" != "${release}" ]; then
			printf 'skip %s\n' "${ko}"
			continue
		fi
		rel="${ko#"${src_root}"/}"
		install -D -m 0644 "${ko}" "${outdir}/lib/modules/${release}/${rel}"
		printf 'copy %s\n' "${rel}"
	done
}

if [ -n "${soc_dir}" ]; then
	result="$(copy_ko_into_libmodules "${soc_dir}")"
elif [ "${have_libmodules}" -eq 1 ]; then
	result="$(copy_ko_into_libmodules "${work}/dump/modules/${release}")"
else
	result=""
fi
copied="$(printf '%s\n' "${result}" | grep -c '^copy ' || true)"
skipped="$(printf '%s\n' "${result}" | grep -c '^skip ' || true)"

total="$(find "${outdir}" -name '*.ko' | wc -l | tr -d ' ')"
[ "${total}" -gt 0 ] ||
	die "no kernel modules were found in the image.
Checked /drivers (present: ${have_drivers}) and /lib/modules (present: ${have_libmodules}).
An empty /lib/modules version directory is not a graft; refusing to build a rootfs that cannot load a single module."

[ "${copied}" -gt 0 ] ||
	die "found modules under /drivers but none built for kernel release ${release}, so /lib/modules/${release} would be empty.
Pass --kernel-release to name the release you actually want."

say "${copied} module(s) into /lib/modules/${release}${skipped:+, ${skipped} skipped as built for another kernel}"
say "${total} .ko file(s) in the overlay in total"

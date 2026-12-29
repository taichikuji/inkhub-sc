#!/bin/sh
#
# arm-experiment.sh - arm or disarm the one-shot experimental-kernel flag.
#
# This is the ONLY thing in round 2c that writes to the device, and it writes
# 512 bytes to one sector that nothing reads except the boot command we put
# there. It is not run in phase 1 at all; it exists so that phase 2 has a tool
# that checks what it is about to overwrite instead of a dd command in a
# document.
#
# What the flag is, and why sector 1552:
#
#   The fastboot partition table reserves 510 sectors from 1536 for "bootenv"
#   (ntx_comm.c:2067-2068). U-Boot's environment is the first 16 of them. The
#   remaining 494 sectors are unused, and all 252,928 of those bytes read zero
#   on this device. Sector 1552 is the first of them. It is ahead of the first
#   partition, so no filesystem can reach it, and nothing in the boot chain
#   reads it except the bootcmd installed by phase 2.
#
#   Armed, the sector begins with the four bytes 32 52 42 4c, which U-Boot's
#   "itest.l *addr" reads as the little endian word 0x4c425232. The bootcmd
#   clears those four bytes and writes the sector back BEFORE it tries to boot
#   anything, so an experiment that hangs costs exactly one boot.
#
# Usage:
#   arm-experiment.sh status  [--disk DEV]
#   arm-experiment.sh arm     [--disk DEV] --i-have-a-verified-backup
#   arm-experiment.sh disarm  [--disk DEV] --i-have-a-verified-backup
#
#   --disk DEV   the whole card. Default /dev/mmcblk0. A partition is refused.
#   --sector N   override the flag sector (default 1552). For tests.
#   --i-have-a-verified-backup
#                required for any write, exactly as the rootfs installer
#                requires it.
#
# Refusals, all of them before anything is written:
#   - the target is not a block device or a regular file (a loop-mounted image
#     is how the tests drive this)
#   - the target looks like a partition rather than a whole disk
#   - the sector does not currently read as all zeros, or as our own token
#   - byte 0xC0000 does not hold a U-Boot environment whose CRC checks out
#     (this is the "am I looking at the right card" check: it proves the disk
#     is an NTX device with an intact environment, and it is the same block the
#     phase 2 environment write targets)
#   - the write does not read back byte for byte
#
# POSIX sh, both-busybox clean, no bashisms.
set -eu

me="arm-experiment.sh"

DEFAULT_DISK=/dev/mmcblk0
DEFAULT_SECTOR=1552
ENV_OFFSET=786432
ENV_SIZE=8192

# The armed token, as bytes on the card, low byte first. Octal escapes because
# busybox printf has no \xNN. 0x32 0x52 0x42 0x4c is 0x4c425232 read as a
# little endian word, which is what "itest.l" compares against.
TOKEN_OCTAL='\062\122\102\114'
TOKEN_HEX=3252424c

die() {
	printf '%s: error: %s\n' "${me}" "$*" >&2
	exit 1
}

usage() { sed -n '3,50p' "$0" | sed 's/^#\{1,\} \{0,1\}//'; }

cmd="${1:-}"
[ -n "${cmd}" ] || {
	usage
	exit 1
}
shift

case "${cmd}" in
-h | --help | help)
	usage
	exit 0
	;;
status | arm | disarm) : ;;
*) die "unknown command: ${cmd} (try --help)" ;;
esac

disk="${DEFAULT_DISK}"
sector="${DEFAULT_SECTOR}"
confirmed=0

while [ $# -gt 0 ]; do
	case "$1" in
	--disk)
		shift
		[ $# -gt 0 ] || die "--disk needs a device"
		disk="$1"
		;;
	--sector)
		shift
		[ $# -gt 0 ] || die "--sector needs a number"
		sector="$1"
		;;
	--i-have-a-verified-backup) confirmed=1 ;;
	-h | --help)
		usage
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

case "${sector}" in *[!0-9]* | '') die "--sector must be a decimal number, got '${sector}'" ;; esac

# ---------------------------------------------------------------------------
# what we are looking at
# ---------------------------------------------------------------------------

# A partition, not the whole card, is the classic way to destroy the wrong
# thing. The flag lives ahead of every partition, so a partition node can never
# be the right target. This is checked BEFORE the device is opened, so that a
# partition that does exist gets this message rather than a later one.
case "${disk}" in
*mmcblk*p[0-9] | *mmcblk*p[0-9][0-9] | /dev/sd[a-z][0-9]* | /dev/nvme*p[0-9]*)
	die "${disk} looks like a partition. The flag sector is ahead of the
partition table and can only be reached through the whole disk, which on this
device is ${DEFAULT_DISK}."
	;;
esac

[ -e "${disk}" ] || die "no such device: ${disk}"
if [ ! -b "${disk}" ] && [ ! -f "${disk}" ]; then
	die "${disk} is neither a block device nor a regular file"
fi

byte=$((sector * 512))

# read_hex OFFSET COUNT - COUNT bytes at byte OFFSET as lowercase hex.
read_hex() {
	dd if="${disk}" bs=1 skip="$1" count="$2" 2>/dev/null |
		od -An -tx1 -v | tr -d ' \n'
}

# The environment block is the "is this the right card" check. It is also the
# block phase 2's other write targets, so if this fails, nothing about phase 2
# should proceed.
check_env() {
	envcrc="$(read_hex "${ENV_OFFSET}" 4)"
	[ -n "${envcrc}" ] || die "could not read the U-Boot environment at byte ${ENV_OFFSET} of ${disk}"
	if [ "${envcrc}" = "00000000" ] || [ "${envcrc}" = "ffffffff" ]; then
		die "no U-Boot environment at byte ${ENV_OFFSET} of ${disk} (CRC reads ${envcrc}).
This does not look like a Kobo card. Refusing to touch it."
	fi
	# If tools/ubootenv.sh is beside us, actually verify the CRC rather than
	# just looking for a non-empty one.
	verifier="$(dirname "$0")/ubootenv.sh"
	if [ -x "${verifier}" ]; then
		"${verifier}" verify --from "${disk}" --offset "${ENV_OFFSET}" --size "${ENV_SIZE}" >/dev/null 2>&1 ||
			die "the U-Boot environment at byte ${ENV_OFFSET} of ${disk} does not pass its CRC.
Refusing to touch a card whose boot environment is already damaged."
	fi
}

current="$(read_hex "${byte}" 4)"
rest_nonzero="$(dd if="${disk}" bs=1 skip=$((byte + 4)) count=508 2>/dev/null |
	tr -d '\000' | wc -c | tr -d ' ')"

state=unknown
case "${current}" in
00000000) state=disarmed ;;
3252424c) state=armed ;;
esac

describe() {
	printf '%s: %s sector %s (byte %s)\n' "${me}" "${disk}" "${sector}" "${byte}"
	printf '  first four bytes: %s\n' "${current}"
	printf '  rest of sector:   %s non-zero byte(s)\n' "${rest_nonzero}"
	case "${state}" in
	armed) printf '  state:            ARMED (the next boot will try the experiment, once)\n' ;;
	disarmed) printf '  state:            disarmed\n' ;;
	*) printf '  state:            UNRECOGNISED, this is not our flag sector\n' ;;
	esac
}

if [ "${cmd}" = "status" ]; then
	describe
	[ "${state}" != "unknown" ]
	exit $?
fi

# ---------------------------------------------------------------------------
# writing
# ---------------------------------------------------------------------------

[ "${confirmed}" -eq 1 ] ||
	die "${cmd} writes to ${disk}. Re-run with --i-have-a-verified-backup once
there is a backup you have actually restored from, or at least verified."

if [ "${state}" = "unknown" ]; then
	die "sector ${sector} of ${disk} holds something that is neither zeros nor
our token (first four bytes: ${current}). Refusing to overwrite it. If this
really is the right card, work out what wrote there before going further."
fi
if [ "${rest_nonzero}" != "0" ]; then
	die "sector ${sector} of ${disk} has ${rest_nonzero} non-zero byte(s) after the
first four. Refusing to overwrite it."
fi

check_env

tmp="$(mktemp "${TMPDIR:-/tmp}/armexp.XXXXXX")" || die "could not make a temporary file"
# shellcheck disable=SC2064
trap "rm -f '${tmp}' '${tmp}.rb'" EXIT INT TERM

# Build the whole 512 byte sector, so the write is one aligned block.
if [ "${cmd}" = "arm" ]; then
	# shellcheck disable=SC2059
	printf "${TOKEN_OCTAL}" >"${tmp}"
	want="${TOKEN_HEX}"
else
	: >"${tmp}"
	want="00000000"
fi
pad=$((512 - $(wc -c <"${tmp}" | tr -d ' ')))
dd if=/dev/zero bs=1 count="${pad}" 2>/dev/null >>"${tmp}"

[ "$(wc -c <"${tmp}" | tr -d ' ')" = "512" ] ||
	die "internal error: built a $(wc -c <"${tmp}") byte sector"

printf '%s: %s sector %s of %s\n' "${me}" "${cmd}" "${sector}" "${disk}"
# notrunc matters: without it, dd truncates the output at the end of the
# write. On a block device that is a no-op, but pointed at an image file it
# would discard everything after the flag sector, which is most of the card.
dd if="${tmp}" of="${disk}" bs=512 seek="${sector}" count=1 conv=fsync,notrunc 2>/dev/null ||
	die "the write failed"
sync

# Read it back off the device rather than trusting the write.
dd if="${disk}" of="${tmp}.rb" bs=512 skip="${sector}" count=1 2>/dev/null ||
	die "could not read the sector back"
if ! cmp -s "${tmp}" "${tmp}.rb"; then
	die "the sector did not read back as written. The card may be failing.
Do NOT reboot into an experiment until this is understood."
fi

current="$(read_hex "${byte}" 4)"
[ "${current}" = "${want}" ] ||
	die "read back ${current}, wanted ${want}"

printf '%s: verified: sector %s now reads %s\n' "${me}" "${sector}" "${current}"
if [ "${cmd}" = "arm" ]; then
	printf '%s: the NEXT boot will try the experimental kernel, once, and clear\n' "${me}"
	printf '%s: this flag before it does. A boot after that is the stock one.\n' "${me}"
fi

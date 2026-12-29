#!/bin/sh
#
# installer/preflight.sh - everything flash-rootfs.sh checks BEFORE it writes,
# and nothing that writes.
#
# Sourced, not executed. Split out from flash-rootfs.sh so the decisions can be
# tested on a synthetic disk image with no hardware: every function here either
# reads a path you hand it or decides on values you hand it. Nothing reaches
# out to the running system on its own.
#
# POSIX sh. This has to run under the stock Kobo busybox as well as under ours.

# ---------------------------------------------------------------------------
# Reading facts off a disk, an image file, or a partition
# ---------------------------------------------------------------------------

# pf_read_bytes PATH OFFSET COUNT
# Print COUNT bytes from OFFSET as space separated decimal values.
pf_read_bytes() {
	dd if="$1" bs=1 skip="$2" count="$3" 2>/dev/null |
		od -An -tu1 | tr -s ' \n' ' ' | sed -e 's/^ //' -e 's/ $//'
}

# pf_read_string PATH OFFSET COUNT
# Print COUNT bytes from OFFSET, with anything unprintable stripped.
pf_read_string() {
	# ' -~' is the printable ASCII range spelled literally: Kobo's busybox
	# 1.31 tr silently emits nothing for the [:print:] class.
	dd if="$1" bs=1 skip="$2" count="$3" 2>/dev/null | tr -cd ' -~'
}

# pf_byte_at PATH OFFSET - print one byte as a decimal number.
pf_byte_at() {
	pf_read_bytes "$1" "$2" 1 | tr -d ' '
}

# pf_size_bytes PATH - size of a block device or a regular file.
pf_size_bytes() {
	if [ -b "$1" ] && command -v blockdev >/dev/null 2>&1; then
		blockdev --getsize64 "$1" 2>/dev/null && return 0
	fi
	if [ -f "$1" ]; then
		wc -c <"$1" | tr -d ' '
		return 0
	fi
	# Last resort for a block device with no blockdev applet: seek to the end.
	dd if="$1" bs=1M 2>/dev/null | wc -c | tr -d ' '
}

# pf_fs_type PATH [OFFSET] - identify the filesystem at OFFSET (default 0).
# Prints one of: ext, fat, unknown. Deliberately does not shell out to blkid,
# which the stock Kobo busybox may not have.
pf_fs_type() {
	path="$1"
	base="${2:-0}"

	# ext2/3/4 superblock magic 0xEF53, little endian, at superblock offset
	# 0x38, superblock itself at 0x400.
	magic="$(pf_read_bytes "${path}" "$((base + 1080))" 2)"
	if [ "${magic}" = "83 239" ]; then
		echo ext
		return 0
	fi

	# FAT12/16 put the type string at 0x36, FAT32 at 0x52.
	fat16="$(pf_read_string "${path}" "$((base + 54))" 8)"
	fat32="$(pf_read_string "${path}" "$((base + 82))" 8)"
	case "${fat16}${fat32}" in
	*FAT*) echo fat && return 0 ;;
	esac

	echo unknown
}

# pf_hwconfig_field PATH BASE_OFFSET FIELD_OFFSET
# One byte out of the NTX hwconfig block.
pf_hwconfig_field() {
	pf_byte_at "$1" "$(($2 + $3))"
}

# pf_hwconfig_magic_ok PATH BASE_OFFSET
# True when the NTX hwconfig magic "HW CONFIG " is where it should be.
pf_hwconfig_magic_ok() {
	got="$(pf_read_string "$1" "$2" 10)"
	[ "${got}" = "HW CONFIG " ]
}

# pf_hwconfig_version PATH BASE_OFFSET - the "vX.Y" string after the magic.
pf_hwconfig_version() {
	pf_read_string "$1" "$(($2 + 10))" 4
}

# pf_port_listening PORT - true when something is already listening on PORT.
#
# Reads /proc/net/tcp directly rather than shelling out to netstat or ss, which
# the stock Kobo busybox may not have. Column 2 is "<hex addr>:<hex port>" and
# column 4 is the socket state, 0A being TCP_LISTEN. The stock kernel has
# CONFIG_IPV6 unset so /proc/net/tcp6 will usually be absent; it is checked
# anyway for our own kernel, which may have it.
pf_port_listening() {
	hexport="$(printf '%04X' "$1" 2>/dev/null)" || return 1
	for f in /proc/net/tcp /proc/net/tcp6; do
		[ -r "${f}" ] || continue
		if awk -v p=":${hexport}" '
			NR > 1 && $4 == "0A" && index($2, p) == length($2) - length(p) + 1 { found = 1 }
			END { exit !found }
		' "${f}"; then
			return 0
		fi
	done
	return 1
}

# ---------------------------------------------------------------------------
# Partition roles, derived rather than assumed
# ---------------------------------------------------------------------------

# pf_role_partition SYSPARTTYPE ROLE
# Which partition number holds ROLE (rootfs|recoveryfs|vfat) for a given
# hwconfig.bSysPartType. Empty output means "this layout has no such thing".
#
# Transcribed from ntx_parse_syspart_type(), Kobo U-Boot
# board/freescale/common/ntx_comm.c:1913-2034. This is the table U-Boot itself
# uses to build root= on the kernel command line, so it is the only honest
# source for which partition is safe to overwrite.
pf_role_partition() {
	case "$2" in
	rootfs)
		case "$1" in
		0 | 2 | 4 | 5) echo 1 ;;
		1 | 3 | 6 | 14) echo 2 ;;
		12) echo 3 ;;
		*) echo "" ;;
		esac
		;;
	recoveryfs)
		case "$1" in
		1) echo 1 ;;
		2 | 12) echo 2 ;;
		5 | 6) echo 3 ;;
		7 | 9) echo 4 ;;
		*) echo "" ;;
		esac
		;;
	vfat)
		case "$1" in
		3 | 6 | 7 | 9 | 12) echo 1 ;;
		0 | 5) echo 2 ;;
		1 | 2 | 14) echo 3 ;;
		8 | 11) echo 4 ;;
		*) echo "" ;;
		esac
		;;
	*)
		echo ""
		;;
	esac
}

# pf_partition_number DISK DEVICE - DEVICE's partition number within DISK.
# Empty when DEVICE is not a partition of DISK.
#
# This takes the disk rather than guessing from the name alone, because the
# name alone is ambiguous: "/dev/loop0" parses just as well as partition 0 of
# "/dev/loo" as it does as a whole disk. Both naming conventions are covered:
# mmcblk0 + p1, and sda + 1.
pf_partition_number() {
	disk="$1"
	dev="$2"
	case "${dev}" in
	"${disk}p"[0-9]*) echo "${dev#"${disk}"p}" ;;
	"${disk}"[0-9]*) echo "${dev#"${disk}"}" ;;
	*) echo "" ;;
	esac
}

# ---------------------------------------------------------------------------
# The decisions
#
# Each returns 0 to allow and non-zero to refuse, and prints the reason. They
# take facts as arguments so the test suite can drive them directly.
# ---------------------------------------------------------------------------

pf_fail() {
	printf 'REFUSE: %s\n' "$*"
	return 1
}

pf_pass() {
	printf 'ok: %s\n' "$*"
	return 0
}

# pf_check_is_partition DISK TARGET
pf_check_is_partition() {
	disk="$1"
	target="$2"

	[ "${target}" != "${disk}" ] ||
		pf_fail "${target} is the whole disk - refusing to write a whole disk" || return 1

	num="$(pf_partition_number "${disk}" "${target}")"
	[ -n "${num}" ] ||
		pf_fail "${target} is not a partition of ${disk} - refusing to write a whole disk or an unrelated device" || return 1

	pf_pass "${target} is partition ${num} of ${disk}"
}

# pf_check_role DISK TARGET SYSPARTTYPE
# The heart of it: the target must be the partition the bootloader itself calls
# the rootfs, and must not be the recovery filesystem or the user FAT.
pf_check_role() {
	disk="$1"
	target="$2"
	syspart="$3"
	num="$(pf_partition_number "${disk}" "${target}")"

	rootfs="$(pf_role_partition "${syspart}" rootfs)"
	recovery="$(pf_role_partition "${syspart}" recoveryfs)"
	vfat="$(pf_role_partition "${syspart}" vfat)"

	[ -n "${rootfs}" ] ||
		pf_fail "hwconfig bSysPartType=${syspart} describes a layout with no rootfs partition - this is not a device libra2-linux understands" || return 1

	if [ -n "${recovery}" ] && [ "${num}" = "${recovery}" ]; then
		pf_fail "${target} is the RECOVERY filesystem for bSysPartType=${syspart} - that is the only way back"
		return 1
	fi
	if [ -n "${vfat}" ] && [ "${num}" = "${vfat}" ]; then
		pf_fail "${target} is the user FAT partition for bSysPartType=${syspart}"
		return 1
	fi
	if [ "${num}" != "${rootfs}" ]; then
		pf_fail "${target} is partition ${num}, but bSysPartType=${syspart} puts the rootfs on partition ${rootfs}"
		return 1
	fi

	pf_pass "partition ${num} is the rootfs for bSysPartType=${syspart} (recovery is p${recovery:-none}, FAT is p${vfat:-none})"
}

# pf_check_not_reserved TARGET RECOVERY_PART LOG_PART
# A second, independent guard using the configured node names, so a wrong
# hwconfig read cannot on its own let the recovery partition through.
pf_check_not_reserved() {
	target="$1"
	recovery="$2"
	log="$3"

	[ "${target}" != "${recovery}" ] ||
		pf_fail "${target} is RECOVERY_PART in layout.conf" || return 1
	[ "${target}" != "${log}" ] ||
		pf_fail "${target} is LOG_PART in layout.conf" || return 1

	pf_pass "${target} is neither the configured recovery partition nor the log partition"
}

# pf_check_size IMAGE_BYTES PART_BYTES
pf_check_size() {
	img="$1"
	part="$2"

	[ "${img}" -gt 0 ] 2>/dev/null ||
		pf_fail "image size is not a positive number: ${img}" || return 1
	[ "${part}" -gt 0 ] 2>/dev/null ||
		pf_fail "could not determine the target partition size" || return 1
	[ "${img}" -le "${part}" ] ||
		pf_fail "image is ${img} bytes but the target partition is only ${part} bytes" || return 1

	pf_pass "image ${img} bytes fits the ${part} byte partition ($((part - img)) bytes spare)"
}

# pf_check_target_fstype FSTYPE
# The target should currently hold an ext filesystem. A FAT there means the
# partition numbering is not what we think it is.
pf_check_target_fstype() {
	case "$1" in
	ext) pf_pass "target currently holds an ext2/3/4 filesystem, consistent with a rootfs" ;;
	fat) pf_fail "target currently holds a FAT filesystem - that is the user partition, not the rootfs" ;;
	*) pf_fail "target holds no filesystem this installer recognises (${1}) - refusing rather than guessing" ;;
	esac
}

# pf_check_image_type FSTYPE
pf_check_image_type() {
	case "$1" in
	ext) pf_pass "image is an ext filesystem" ;;
	*) pf_fail "the image is not an ext filesystem (${1})" ;;
	esac
}

# pf_check_checksum EXPECTED ACTUAL
pf_check_checksum() {
	[ -n "$1" ] ||
		pf_fail "no expected checksum was supplied" || return 1
	[ "$1" = "$2" ] ||
		pf_fail "image checksum mismatch: expected $1, got $2" || return 1
	pf_pass "image checksum matches ($1)"
}

# pf_check_backup_flag FLAG
pf_check_backup_flag() {
	[ "$1" = "1" ] ||
		pf_fail "--i-have-a-verified-backup was not given. Take a full dd backup of the whole card, verify it twice, and only then come back." || return 1
	pf_pass "caller asserts a verified backup exists"
}

# pf_check_rescue_port PORT IN_USE
# The rescue SSH daemon is the only shell that survives the userspace kill, so
# it silently failing to bind is exactly the kind of thing to catch before the
# write rather than after.
pf_check_rescue_port() {
	[ "$2" != "1" ] ||
		pf_fail "something is already listening on port $1, so the rescue SSH daemon would not bind.
KOReader's own dropbear runs from the FAT partition and survives the userspace
kill, so it is the usual culprit. Pass --rescue-port with a free port, or
--no-rescue-ssh to go without the rescue shell." || return 1
	pf_pass "port $1 is free for the rescue SSH daemon"
}

# pf_check_hwconfig_magic OK VERSION
pf_check_hwconfig_magic() {
	[ "$1" = "1" ] ||
		pf_fail "no NTX hwconfig block found - this does not look like an NTX device, or the offset is wrong" || return 1
	pf_pass "hwconfig block found, version ${2}"
}

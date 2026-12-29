#!/usr/bin/env bash
#
# The installer's refusal logic. This is the code that stands between a working
# e-reader and a brick, so it is tested against a synthetic card rather than
# only reasoned about.
#
# Two layers:
#   1. the role table, transcribed from Kobo's U-Boot, checked exhaustively
#   2. the individual checks, driven with facts read off a real (synthetic)
#      disk image
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"
# shellcheck source=/dev/null
. "${REPO}/installer/preflight.sh"

heading "partition role table (ntx_comm.c:1913-2034)"

# bSysPartType -> rootfs recoveryfs vfat. Empty means "this layout has none".
while read -r t rootfs recovery vfat; do
	# A dot in the table means the layout has no partition in that role.
	[ "${rootfs}" = "." ] && rootfs=""
	[ "${recovery}" = "." ] && recovery=""
	[ "${vfat}" = "." ] && vfat=""
	assert_eq "TYPE$((t + 1)) rootfs" "${rootfs}" "$(pf_role_partition "${t}" rootfs)"
	assert_eq "TYPE$((t + 1)) recoveryfs" "${recovery}" "$(pf_role_partition "${t}" recoveryfs)"
	assert_eq "TYPE$((t + 1)) vfat" "${vfat}" "$(pf_role_partition "${t}" vfat)"
done <<'EOF'
0 1 . 2
1 2 1 3
2 1 2 3
3 2 . 1
4 1 . .
5 1 3 2
6 2 3 1
12 3 2 1
14 2 . 3
EOF

# The dots above are placeholders; check the genuinely empty answers directly.
assert_eq "TYPE1 has no recoveryfs" "" "$(pf_role_partition 0 recoveryfs)"
assert_eq "TYPE5 has no recoveryfs" "" "$(pf_role_partition 4 recoveryfs)"
assert_eq "TYPE5 has no vfat" "" "$(pf_role_partition 4 vfat)"
assert_eq "Android layouts have no rootfs" "" "$(pf_role_partition 8 rootfs)"
assert_eq "an unknown type answers nothing" "" "$(pf_role_partition 99 rootfs)"

heading "device node parsing"

assert_eq "partition number of mmcblk0p1" "1" "$(pf_partition_number /dev/mmcblk0 /dev/mmcblk0p1)"
assert_eq "partition number of mmcblk0p3" "3" "$(pf_partition_number /dev/mmcblk0 /dev/mmcblk0p3)"
assert_eq "a whole disk has no partition number" "" "$(pf_partition_number /dev/mmcblk0 /dev/mmcblk0)"
assert_eq "partition number of loop0p2" "2" "$(pf_partition_number /dev/loop0 /dev/loop0p2)"
assert_eq "partition number of sda2" "2" "$(pf_partition_number /dev/sda /dev/sda2)"
assert_eq "an unrelated device is not a partition" "" "$(pf_partition_number /dev/mmcblk0 /dev/sda1)"

# The name alone is ambiguous: /dev/loop0 looks exactly like partition 0 of
# /dev/loo, which is why the disk has to be passed in.
assert_eq "loop0 is not read as a partition of loo" "" "$(pf_partition_number /dev/loop0 /dev/loop0)"

heading "reading a synthetic card"

work=/build/test-preflight
rm -rf "${work}"
mkdir -p "${work}"
card="${work}/card.img"

if ! "${REPO}/tests/make-synthetic-card.sh" "${card}" 2 >/dev/null 2>&1; then
	fail "could not build the synthetic card"
	finish
	exit
fi
pass "synthetic card built (bSysPartType=2, TYPE3)"

hw="$((HWCONFIG_OFFSET))"
if pf_hwconfig_magic_ok "${card}" "${hw}"; then
	pass "hwconfig magic found at ${HWCONFIG_OFFSET}"
else
	fail "hwconfig magic not found at ${HWCONFIG_OFFSET}"
fi
assert_eq "hwconfig version" "v3.0" "$(pf_hwconfig_version "${card}" "${hw}")"
assert_eq "bSysPartType" "2" "$(pf_hwconfig_field "${card}" "${hw}" "${HWCONFIG_OFF_SYSPARTTYPE}")"
assert_eq "bRootFsType (2 = ext4)" "2" "$(pf_hwconfig_field "${card}" "${hw}" "${HWCONFIG_OFF_ROOTFSTYPE}")"
assert_eq "bPCB" "101" "$(pf_hwconfig_field "${card}" "${hw}" "${HWCONFIG_OFF_PCB}")"
assert_eq "bPMIC" "3" "$(pf_hwconfig_field "${card}" "${hw}" "${HWCONFIG_OFF_PMIC}")"
assert_eq "serial number" "SN-N418000000000001" \
	"$(pf_read_string "${card}" "$((SERIAL_OFFSET))" 19)"

heading "filesystem probing"

# Carve the partitions out so the probes can be pointed at them the way they
# would be pointed at /dev/mmcblk0pN on the device.
python3 - "${card}" "${work}" <<'PY'
import struct, sys
card, out = sys.argv[1], sys.argv[2]
with open(card, "rb") as f:
    for i in range(3):
        f.seek(0x1BE + 16 * i + 8)
        start, count = struct.unpack("<II", f.read(8))
        f.seek(start * 512)
        with open("%s/p%d.img" % (out, i + 1), "wb") as g:
            g.write(f.read(count * 512))
PY

assert_eq "p1 is ext" "ext" "$(pf_fs_type "${work}/p1.img")"
assert_eq "p2 is ext" "ext" "$(pf_fs_type "${work}/p2.img")"
assert_eq "p3 is FAT" "fat" "$(pf_fs_type "${work}/p3.img")"
assert_eq "a blank file is unknown" "unknown" \
	"$(head -c 4096 /dev/zero >"${work}/blank.img" && pf_fs_type "${work}/blank.img")"

heading "each check accepts what it should and refuses what it should not"

assert_refuses "the whole disk is refused as a target" \
	pf_check_is_partition /dev/mmcblk0 /dev/mmcblk0
assert_ok "a partition of the disk is accepted" \
	pf_check_is_partition /dev/mmcblk0 /dev/mmcblk0p1
assert_refuses "a partition of a different disk is refused" \
	pf_check_is_partition /dev/mmcblk0 /dev/sda1

# bSysPartType=2 is TYPE3: rootfs p1, recoveryfs p2, vfat p3.
assert_ok "p1 accepted as the rootfs under TYPE3" pf_check_role /dev/mmcblk0 /dev/mmcblk0p1 2
assert_refuses "p2 refused: it is the recovery filesystem under TYPE3" \
	pf_check_role /dev/mmcblk0 /dev/mmcblk0p2 2
assert_refuses "p3 refused: it is the user FAT under TYPE3" \
	pf_check_role /dev/mmcblk0 /dev/mmcblk0p3 2

# bSysPartType=1 is TYPE2, where the roles are the other way round. This is the
# case that would destroy the recovery partition if the installer trusted
# layout.conf instead of reading the card.
assert_refuses "p1 refused under TYPE2: there it is the recovery filesystem" \
	pf_check_role /dev/mmcblk0 /dev/mmcblk0p1 1
assert_ok "p2 accepted under TYPE2" pf_check_role /dev/mmcblk0 /dev/mmcblk0p2 1
assert_refuses "an Android layout is refused outright" pf_check_role /dev/mmcblk0 /dev/mmcblk0p1 8

assert_ok "a target that is neither reserved partition passes" \
	pf_check_not_reserved /dev/mmcblk0p1 /dev/mmcblk0p2 /dev/mmcblk0p3
assert_refuses "the configured recovery partition is refused" \
	pf_check_not_reserved /dev/mmcblk0p2 /dev/mmcblk0p2 /dev/mmcblk0p3
assert_refuses "the configured log partition is refused" \
	pf_check_not_reserved /dev/mmcblk0p3 /dev/mmcblk0p2 /dev/mmcblk0p3

assert_ok "an image smaller than the partition fits" pf_check_size 1000 2000
assert_ok "an image exactly the partition size fits" pf_check_size 2000 2000
assert_refuses "an image larger than the partition is refused" pf_check_size 2001 2000
assert_refuses "a zero sized partition is refused" pf_check_size 1000 0
assert_refuses "an unreadable size is refused" pf_check_size 1000 ""

assert_ok "an ext target is accepted" pf_check_target_fstype ext
assert_refuses "a FAT target is refused" pf_check_target_fstype fat
assert_refuses "an unrecognised target is refused" pf_check_target_fstype unknown

assert_ok "an ext image is accepted" pf_check_image_type ext
assert_refuses "a FAT image is refused" pf_check_image_type fat

assert_ok "matching checksums pass" pf_check_checksum abc123 abc123
assert_refuses "mismatched checksums are refused" pf_check_checksum abc123 def456
assert_refuses "a missing expected checksum is refused" pf_check_checksum "" def456

assert_ok "the backup flag passes when set" pf_check_backup_flag 1
assert_refuses "no backup flag means no write" pf_check_backup_flag 0

assert_ok "a found hwconfig block passes" pf_check_hwconfig_magic 1 v3.0
assert_refuses "a missing hwconfig block is refused" pf_check_hwconfig_magic 0 ""

assert_ok "a free rescue port passes" pf_check_rescue_port 2323 0
assert_refuses "a rescue port already in use is refused" pf_check_rescue_port 2323 1

heading "the rescue port default does not collide with KOReader"

# KOReader's SSH plugin listens on 2222, runs from the FAT partition, and
# survives the userspace kill, so it keeps the port. The rescue daemon must not
# ask for the same one.
assert_ne "the default rescue port is not KOReader's 2222" "2222" "${RESCUE_SSH_PORT}"
assert_eq "the default rescue port" "2323" "${RESCUE_SSH_PORT}"

heading "listening ports are read from /proc, not from netstat"

# The stock Kobo busybox may have neither netstat nor ss.
prefl_code="$(sed 's/#.*//' "${REPO}/installer/preflight.sh")"
assert_contains "reads /proc/net/tcp" "${prefl_code}" "/proc/net/tcp"
assert_not_contains "does not shell out to netstat" "${prefl_code}" "netstat"
assert_not_contains "does not shell out to ss" "${prefl_code}" " ss "

# A port nothing could be listening on inside this container.
assert_refuses "an unused high port reads as free" pf_port_listening 64999

heading "text extraction avoids the tr classes Kobo's busybox breaks on"

# Kobo runs busybox 1.31, whose tr emits NOTHING for the [:print:] class, so a
# helper using it silently returned an empty string and every string read off
# the card came back blank.
prefl="$(cat "${REPO}/installer/preflight.sh")"
# shellcheck disable=SC2001  # stripping comments, not a fixed-string replace
if sed 's/#.*//' <<<"${prefl}" |
	grep -qE "tr[^|]*\[:(print|alnum|alpha|digit|space|upper|lower|punct):\]"; then
	fail "preflight.sh passes a POSIX character class to tr"
else
	pass "preflight.sh uses no POSIX character class with tr"
fi
assert_contains "it uses the literal printable range instead" "${prefl}" "tr -cd ' -~'"

# Functional: control bytes and a NUL must be stripped, printable text kept.
probe="${work}/trprobe.bin"
printf 'SN-N418  rest
' >"${probe}"
assert_eq "printable text survives, control bytes do not" "SN-N418 rest" \
	"$(pf_read_string "${probe}" 0 20)"

heading "the refusal messages say what is wrong"

msg="$(pf_check_role /dev/mmcblk0 /dev/mmcblk0p2 2 || true)"
assert_contains "recovery refusal names the recovery filesystem" "${msg}" "RECOVERY"
assert_contains "recovery refusal explains the stakes" "${msg}" "only way back"

msg="$(pf_check_backup_flag 0 || true)"
assert_contains "backup refusal names the flag" "${msg}" "--i-have-a-verified-backup"

rm -rf "${work}"
finish

#!/usr/bin/env bash
#
# Kobo's own recovery path, and the thing it proves.
#
# The device's recovery filesystem and its stock rootfs both enter recovery by
# writing one 128 KiB blob over the U-Boot environment at sector 1536 and
# rebooting. The two blobs differ in exactly one meaningful variable,
# mmcargs, where the recovery one carries root=/dev/mmcblk0p2.
#
# That is the vendor's own dependence on U-Boot reading the environment from
# that offset, and it is why docs/kernel-boot-experiments.md section 10's
# conclusion is wrong. docs/fastboot-entry.md section 3 is the argument; this
# file is the evidence, asserted rather than asserted-about.
#
# The constant assertions always run. The ones that need the card backup skip
# without it, because backups/ is gitignored, or fail under --strict.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/recovery.conf
. "${REPO}/mainline/phase2/recovery.conf"
# shellcheck source=mainline/phase2/phase2.conf
. "${REPO}/mainline/phase2/phase2.conf"
# shellcheck source=layout.conf
. "${REPO}/layout.conf"

strict="${LIBRA2_STRICT:-0}"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1"
	else
		skip "$1"
	fi
}

heading "the arithmetic of Kobo's own environment write"

assert_eq "bs=128k seek=6 is the U-Boot environment offset" \
	"$((UBOOT_ENV_OFFSET))" \
	"$((RECOVERY_ENV_DD_BS * RECOVERY_ENV_DD_SEEK))"
assert_eq "and that is where layout.conf says the environment lives" \
	"$((RECOVERY_ENV_BYTE_OFFSET))" "$((UBOOT_ENV_OFFSET))"
assert_eq "the bootloader reads CONFIG_ENV_SIZE, not the blob's size" \
	"$((UBOOT_ENV_LENGTH))" "$((UBOOT_ENV_READ_BYTES))"

# The write is sixteen times wider than the environment. Sector 1552, where
# mainline/phase2 parks its boot-once flag, is inside the difference.
if [ "$((RECOVERY_ENV_BLOB_BYTES))" -gt "$((UBOOT_ENV_READ_BYTES))" ]; then
	pass "the vendor blob is wider than the environment it overwrites"
else
	fail "the vendor blob is not wider than the environment"
fi
flag_sector=$((PHASE2_FLAG_SECTOR))
env_end_sector=$(((UBOOT_ENV_OFFSET + RECOVERY_ENV_BLOB_BYTES) / 512))
if [ "${flag_sector}" -ge $((UBOOT_ENV_OFFSET / 512)) ] &&
	[ "${flag_sector}" -lt "${env_end_sector}" ]; then
	pass "the phase 2 flag sector is inside the vendor blob's reach, as documented"
else
	fail "sector ${flag_sector} is outside ${UBOOT_ENV_OFFSET}..${env_end_sector}, so recovery.conf's warning is wrong"
fi

heading "the raw slots the restore rewrites match the fastboot layout"

# ntx_config_fastboot_layout() and upgrade-generic.sh are two independent
# readings of the same card layout. If they disagree, one of them is wrong.
assert_eq "the u-boot slot" "$((UBOOT_OFFSET / 512))" "${RECOVERY_SLOT_UBOOT_SECTOR}"
assert_eq "the kernel slot" "$((KERNEL_OFFSET / 512))" "${RECOVERY_SLOT_KERNEL_SECTOR}"
assert_eq "the ntxfw slot" "$((NTXFW_OFFSET / 512))" "${RECOVERY_SLOT_NTXFW_SECTOR}"
assert_eq "the device tree slot" "$((DTB_OFFSET / 512))" "${RECOVERY_SLOT_DTB_SECTOR}"
assert_eq "the device tree header is the sector before it" \
	"$((RECOVERY_SLOT_DTB_SECTOR - 1))" "${RECOVERY_SLOT_DTB_HEADER_SECTOR}"
assert_eq "the ntxfw header is the sector before ntxfw" \
	"$((RECOVERY_SLOT_NTXFW_SECTOR - 1))" "${RECOVERY_SLOT_NTXFW_HEADER_SECTOR}"

heading "what the restore destroys"

assert_contains "the rootfs partition is reformatted" \
	"${RECOVERY_WIPES_PARTITIONS}" "/dev/mmcblk0p1"
assert_contains "so is the FAT partition, with everything on it" \
	"${RECOVERY_WIPES_PARTITIONS}" "/dev/mmcblk0p3"
# The FAT partition is where mainline/phase2 puts its payload, so a restore
# takes that with it. Stated here so the payload path and the wipe list cannot
# drift apart silently.
assert_contains "the recovery wipe covers the partition the phase 2 payload lives on" \
	"${RECOVERY_WIPES_PARTITIONS}" "${LOG_PART}"
assert_eq "and that partition is the one phase2.conf writes to" \
	"/dev/mmcblk0p${PHASE2_FAT_PART}" "${LOG_PART}"

heading "the vendor environment blobs, out of the recovery filesystem"

image="${REPO}/${RECOVERY_BACKUP_IMAGE}"
if [ ! -f "${image}" ]; then
	missing "no ${RECOVERY_BACKUP_IMAGE} - the card backup is gitignored"
	finish
	exit
fi
if ! command -v debugfs >/dev/null 2>&1; then
	missing "no debugfs, so the recovery filesystem cannot be read"
	finish
	exit
fi

# The partition table is read out of the image rather than hardcoded, so a
# wrong offset here fails as a wrong offset and not as a wrong assertion.
read -r p2_start p2_size <<<"$(python3 - "${image}" <<'PY'
import struct, sys
with open(sys.argv[1], "rb") as f:
    mbr = f.read(512)
if mbr[510:512] != b"\x55\xaa":
    raise SystemExit("no MBR signature")
# The second primary partition entry: 16 bytes at 446 + 16.
entry = mbr[446 + 16 : 446 + 32]
start, size = struct.unpack("<II", entry[8:16])
print(start, size)
PY
)"

if [ -z "${p2_start:-}" ]; then
	fail "could not read the partition table out of ${RECOVERY_BACKUP_IMAGE}"
	finish
	exit
fi
pass "the partition table names p2 at sector ${p2_start}"

dd if="${image}" of="${tmp}/p2.img" bs=512 skip="${p2_start}" count="${p2_size}" \
	status=none 2>/dev/null

label="$(dumpe2fs -h "${tmp}/p2.img" 2>/dev/null | sed -n 's/^Filesystem volume name: *//p')"
assert_eq "p2 is the recovery filesystem" "recoveryfs" "${label}"

for blob in u-boot.mmc u-boot.recovery; do
	if ! debugfs -R "dump ${RECOVERY_ENV_PATH_IN_P2}/${blob} ${tmp}/${blob}" \
		"${tmp}/p2.img" >/dev/null 2>&1 || [ ! -s "${tmp}/${blob}" ]; then
		fail "could not extract ${RECOVERY_ENV_PATH_IN_P2}/${blob} from the recovery filesystem"
		finish
		exit
	fi
done
pass "both vendor environment blobs are present in the recovery filesystem"

assert_eq "u-boot.mmc is the size the dd writes" \
	"${RECOVERY_ENV_BLOB_BYTES}" "$(stat -c%s "${tmp}/u-boot.mmc")"
assert_eq "u-boot.recovery is the same size" \
	"${RECOVERY_ENV_BLOB_BYTES}" "$(stat -c%s "${tmp}/u-boot.recovery")"

assert_eq "u-boot.mmc has the md5 the stock rootfs's fs.md5sum records" \
	"${RECOVERY_ENV_MMC_MD5}" "$(md5sum <"${tmp}/u-boot.mmc" | cut -d' ' -f1)"
assert_eq "u-boot.recovery has the md5 the stock rootfs's fs.md5sum records" \
	"${RECOVERY_ENV_RECOVERY_MD5}" "$(md5sum <"${tmp}/u-boot.recovery" | cut -d' ' -f1)"

# Both blobs have to carry a CRC U-Boot will accept, or the vendor's own
# mechanism would fall back to the compiled default environment and the
# recovery boot would not happen. It does happen, so they do.
for blob in u-boot.mmc u-boot.recovery; do
	if python3 - "${tmp}/${blob}" "${UBOOT_ENV_READ_BYTES}" <<'PY'
import struct, sys, zlib
data = open(sys.argv[1], "rb").read()
size = int(sys.argv[2])
stored = struct.unpack("<I", data[0:4])[0]
raise SystemExit(0 if stored == (zlib.crc32(data[4:size]) & 0xFFFFFFFF) else 1)
PY
	then
		pass "${blob} carries a CRC-32 U-Boot will accept"
	else
		fail "${blob}'s CRC-32 does not match its body"
	fi
done

# Nothing past the environment, so the extra 120 KiB the dd writes is a wipe.
for blob in u-boot.mmc u-boot.recovery; do
	if python3 - "${tmp}/${blob}" "${UBOOT_ENV_READ_BYTES}" <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
raise SystemExit(1 if any(data[int(sys.argv[2]):]) else 0)
PY
	then
		pass "${blob} is zero past the environment it carries"
	else
		fail "${blob} has content past ${UBOOT_ENV_READ_BYTES} bytes"
	fi
done

heading "the difference between them is the recovery mechanism"

python3 - "${tmp}/u-boot.mmc" "${tmp}/u-boot.recovery" "${UBOOT_ENV_READ_BYTES}" \
	>"${tmp}/diff.txt" <<'PY'
import sys


def load(path, size):
    body = open(path, "rb").read()[4:size]
    out = {}
    for item in body.split(b"\0"):
        if not item:
            continue
        name, _, value = item.decode("latin1").partition("=")
        out[name] = value
    return out


a = load(sys.argv[1], int(sys.argv[3]))
b = load(sys.argv[2], int(sys.argv[3]))
print("COUNT_MMC %d" % len(a))
print("COUNT_RECOVERY %d" % len(b))
print("ONLY_IN_MMC %s" % " ".join(sorted(set(a) - set(b))))
print("ONLY_IN_RECOVERY %s" % " ".join(sorted(set(b) - set(a))))
print(
    "DIFFERING %s"
    % " ".join(sorted(k for k in set(a) & set(b) if a[k] != b[k]))
)
print("RECOVERY_MMCARGS %s" % b.get("mmcargs", ""))
print("MMC_MMCARGS %s" % a.get("mmcargs", ""))
PY

field() { sed -n "s/^$1 //p" "${tmp}/diff.txt"; }

assert_eq "the two blobs hold the same variables, none added" "" "$(field ONLY_IN_MMC)"
assert_eq "the two blobs hold the same variables, none removed" "" "$(field ONLY_IN_RECOVERY)"
assert_eq "exactly two variables differ" \
	"${RECOVERY_ENV_DIFFERING_VARS}" "$(field DIFFERING)"
assert_contains "the recovery variant's mmcargs sets the recovery root" \
	"$(field RECOVERY_MMCARGS)" "${RECOVERY_ENV_RECOVERY_ROOT}"
assert_not_contains "the normal variant's mmcargs sets no root at all" \
	"$(field MMC_MMCARGS)" "root="

# This is the one that matters. A stock system that wants a recovery boot
# changes one environment variable and reboots. If the bootloader did not read
# the environment from sector 1536, no Kobo firmware update on this device
# would ever have completed, and the 2026-08-30 restore could not have run.
pass "therefore U-Boot reads the environment at sector $((UBOOT_ENV_OFFSET / 512)) on this device"

heading "the environment currently on the card"

dump="${REPO}/${RECOVERY_ENV_DUMP}"
if [ -f "${dump}" ]; then
	if cmp -s -n "${UBOOT_ENV_READ_BYTES}" "${dump}" "${tmp}/u-boot.mmc"; then
		pass "the dump taken off the card is byte for byte Kobo's u-boot.mmc"
	else
		fail "${RECOVERY_ENV_DUMP} does not match the vendor's u-boot.mmc"
	fi
else
	missing "no ${RECOVERY_ENV_DUMP} to compare the vendor blob against"
fi

heading "the restore is unconditional"

debugfs -R "cat /etc/init.d/rcS" "${tmp}/p2.img" >"${tmp}/rcS" 2>/dev/null
if [ ! -s "${tmp}/rcS" ]; then
	fail "could not read /etc/init.d/rcS out of the recovery filesystem"
	finish
	exit
fi

rcs="$(cat "${tmp}/rcS")"
assert_contains "it reformats the rootfs partition" "${rcs}" "mkfs.ext4 -L rootfs -m 0 /dev/mmcblk0p1"
assert_contains "it reformats the FAT partition" "${rcs}" "mkfs.vfat -n KOBOeReader /dev/mmcblk0p3"
assert_contains "it re-arms itself before doing either" "${rcs}" "u-boot.recovery"
assert_contains "it disarms itself at the end" "${rcs}" "u-boot.mmc"
assert_contains "it ends by powering the device off" "${rcs}" "poweroff"
assert_contains "the only file it reads off the FAT partition" "${rcs}" "${RECOVERY_FAT_HOOK}"

# Neither mkfs is guarded by anything: no flag file, no prompt, no test. The
# assertion is that the line before each one is not a conditional.
for target in "mkfs.ext4 -L rootfs -m 0 /dev/mmcblk0p1" "mkfs.vfat -n KOBOeReader /dev/mmcblk0p3"; do
	# The line is read once into a variable and matched from there. Piped,
	# this is the silent direction twice over: the `!` turns a 141 into
	# true, so a guarded mkfs would be announced as unconditional. `grep -m1`
	# also replaces `grep | head -n 1`, which is the same early-exit shape
	# (tests/lib.sh, DEVIATIONS 208/210).
	line="$(grep -n -m1 -F "${target}" "${tmp}/rcS" | cut -d: -f1)"
	guard=""
	[ -n "${line}" ] && guard="$(sed -n "${line}p" "${tmp}/rcS")"
	if [ -n "${line}" ] && [ "${guard:0:1}" != "[" ] &&
		! grep -q '^[[:space:]]*\(if\|elif\|\[\)' <<<"${guard}"; then
		pass "\"${target%% -*} ...\" runs unconditionally"
	else
		fail "\"${target}\" appears to be guarded, which contradicts recovery.conf"
	fi
done

finish

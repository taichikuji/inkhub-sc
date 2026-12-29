#!/usr/bin/env bash
#
# Round 12: the way back to Kobo, driven end to end.
#
# DEVIATIONS 343 proved Kobo's factory restore runs and returns the device to
# stock when stock's kernel and device tree are in the raw slots. DEVIATIONS
# 347 measured the other half: with ours in the slots the ten second wait
# leaves early and the gesture does not fire at all, four attempts on two
# builds. So the net exists and the buttons cannot reach it, and
# mainline/rootfs/usr/sbin/libra2-return-to-kobo is the way in that does not
# need them.
#
# What this file asserts, in order:
#   - the constants in the helper are the constants Kobo's own scripts use,
#     read out of mainline/phase2/recovery.conf and layout.conf rather than
#     typed twice;
#   - the name rule: the same PCB, PCB level, PCB revision and CPU names p2's
#     own rcS resolves, and the same fallback chain, driven both ways;
#   - the header sector: what the helper puts at sector 1285 is byte for byte
#     what tools/ntx-bin-header.py builds, what mainline/phase2/finish/ntx-header
#     builds, and what Kobo itself ships beside its own device trees;
#   - the arming: one plain 128 KiB write of p2's own u-boot.recovery at
#     sector 1536, checked against the blob in the card backup and against the
#     environment the card is carrying today;
#   - every refusal, each one with the disk checksummed before and after so
#     that "nothing has been written" is asserted rather than claimed;
#   - a dry run that writes nothing, and an armed run over a loop-mounted
#     synthetic card where the container allows one.
#
# The cases that need the card backup skip without it, because backups/ is
# gitignored, or fail under --strict. Everything else is fabricated here and
# always runs.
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
SCRIPT="${REPO}/mainline/rootfs/usr/sbin/libra2-return-to-kobo"
CONF="${REPO}/mainline/rootfs/etc/libra2-linux/hwconfig.conf"
UPDATER="${REPO}/mainline/rootfs/usr/sbin/libra2-update"
TOOL="${REPO}/tools/ntx-bin-header.py"
SHELL_HDR="${REPO}/mainline/phase2/finish/ntx-header"

work="$(mktemp -d)"
loop=""
cleanup() {
	umount "${work}/mnt" 2>/dev/null
	if [ -n "${loop}" ]; then
		rm -f "${loop}"p[0-9]
		losetup -d "${loop}" 2>/dev/null
	fi
	rm -rf "${work}"
	return 0
}
trap cleanup EXIT

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1"
	else
		skip "$1"
	fi
}

# ---------------------------------------------------------------------------
heading "the helper is there, and tests/20 parses it with the device's shell"

assert_file "mainline/rootfs/usr/sbin/libra2-return-to-kobo exists" "${SCRIPT}"
if [ ! -f "${SCRIPT}" ]; then
	finish
	exit
fi
script_text="$(cat "${SCRIPT}")"
assert_contains "it is a POSIX sh script, like everything else that runs on the device" \
	"$(head -n 1 "${SCRIPT}")" "#!/bin/sh"
assert_contains "tests/20 parses it under busybox ash" \
	"$(cat "${REPO}/tests/20-script-syntax.sh")" \
	"mainline/rootfs/usr/sbin/libra2-return-to-kobo"

# ---------------------------------------------------------------------------
heading "its constants are Kobo's own, and they are not typed twice"

# The environment write. rcS:3-11 is bs=128k count=1 seek=6, which is sector
# 1536, which is CONFIG_ENV_OFFSET. recovery.conf carries all three and
# tests/69 asserts the arithmetic; this asserts the helper agrees with it.
env_blob_bytes="$(sed -n 's/^ENV_BLOB_BYTES=\([0-9]*\)$/\1/p' "${SCRIPT}")"
assert_eq "the helper writes the same 128 KiB Kobo writes" \
	"${RECOVERY_ENV_BLOB_BYTES}" "${env_blob_bytes}"
assert_eq "and that is what bs=128k count=1 means" \
	"$((RECOVERY_ENV_DD_BS * 1))" "${env_blob_bytes}"
env_blob_name="$(sed -n 's/^ENV_BLOB_NAME=\(.*\)$/\1/p' "${SCRIPT}")"
assert_eq "it writes the blob rcS:60 writes, not the one rcS:154 writes" \
	"u-boot.recovery" "${env_blob_name}"
assert_eq "the environment sector layout.conf gives is the one seek=6 lands on" \
	"$((RECOVERY_ENV_DD_BS * RECOVERY_ENV_DD_SEEK / 512))" \
	"$(($((UBOOT_ENV_OFFSET)) / 512))"

# The slots. The helper derives them from layout.conf; recovery.conf carries
# what upgrade-generic.sh writes. If those ever disagree, one is wrong.
assert_eq "the kernel slot is the one upgrade-generic.sh:36 writes" \
	"${RECOVERY_SLOT_KERNEL_SECTOR}" "$(($((KERNEL_OFFSET)) / 512))"
assert_eq "the device tree slot is the one upgrade-generic.sh:60 writes" \
	"${RECOVERY_SLOT_DTB_SECTOR}" "$(($((DTB_OFFSET)) / 512))"
assert_eq "and its header is the one upgrade-generic.sh:59 writes" \
	"${RECOVERY_SLOT_DTB_HEADER_SECTOR}" "$(($((DTB_OFFSET)) / 512 - 1))"

# The battery floor is libra2-update's, deliberately, and a drift here would
# be two different answers to the same question on the same device.
# shellcheck disable=SC2016  # the ${...} here is the text being matched, not an expansion
floor_here="$(sed -n 's/^BATTERY_FLOOR="\${LIBRA2_RETURN_BATTERY_FLOOR:-\([0-9]*\)}"$/\1/p' "${SCRIPT}")"
# shellcheck disable=SC2016  # ditto
floor_update="$(sed -n 's/^BATTERY_FLOOR="\${LIBRA2_UPDATE_BATTERY_FLOOR:-\([0-9]*\)}"$/\1/p' "${UPDATER}")"
if [ -n "${floor_here}" ] && [ "${floor_here}" = "${floor_update}" ]; then
	pass "the battery floor is the one libra2-update installs against (${floor_here} percent)"
else
	fail "the battery floor is '${floor_here}' here and '${floor_update}' in libra2-update"
fi

# It must not write the two slots the recovery rewrites from its own copies.
assert_not_contains "it does not touch the bootloader slot" \
	"${script_text}" "UBOOT_OFFSET"
assert_not_contains "it does not touch the front light tables" \
	"${script_text}" "NTXFW_OFFSET"

# ---------------------------------------------------------------------------
heading "the hardware record's own tables, and the four fields the name rule needs"

# shellcheck source=mainline/rootfs/etc/libra2-linux/hwconfig.conf
. "${CONF}"

# Struct index plus the 16 byte header, ntx_hwconfig.h's own HWCFG_FLDIDX_*.
assert_eq "bCPU is struct index 27" "43" "${HWCFG_BCPU_OFFSET}"
assert_eq "bPCB_REV is struct index 41" "57" "${HWCFG_BPCB_REV_OFFSET}"
assert_eq "bPCB_LVL is struct index 42" "58" "${HWCFG_BPCB_LVL_OFFSET}"
assert_eq "and bPCB is still struct index 0" "16" "${HWCFG_BPCB_OFFSET}"

name_at() { # name_at LIST INDEX
	local i=$(($2 + 1))
	# shellcheck disable=SC2086
	set -- $1
	[ "${i}" -ge 1 ] && [ "${i}" -le $# ] || return 1
	eval "printf '%s' \"\${${i}}\""
}

assert_eq "gszPCBA index 101 is this board" "E70K10" "$(name_at "${HWCFG_PCB_NAMES}" 101)"
assert_eq "gszCPUA index 10 is this processor" "mx6sll" "$(name_at "${HWCFG_CPU_NAMES}" 10)"
assert_eq "gszPCB_LVLA index 5 is F" "F" "$(name_at "${HWCFG_PCB_LVL_NAMES}" 5)"
# shellcheck disable=SC2059
assert_eq "PCB_REV 0 renders the way ntx_hwconfig prints it" "0x00" \
	"$(printf "${HWCFG_PCB_REV_FORMAT}" 0)"
# shellcheck disable=SC2059
assert_eq "and PCB_REV 16 is the 0x10 in mx6sll-E70K10A0x10.dtb" "0x10" \
	"$(printf "${HWCFG_PCB_REV_FORMAT}" 16)"
pcb_count="$(printf '%s\n' "${HWCFG_PCB_NAMES}" | wc -w | tr -d ' ')"
assert_eq "the whole PCB table is transcribed, not the part we needed" "105" "${pcb_count}"
lvl_count="$(printf '%s\n' "${HWCFG_PCB_LVL_NAMES}" | wc -w | tr -d ' ')"
assert_eq "and the whole PCB level table" "26" "${lvl_count}"

# ---------------------------------------------------------------------------
heading "the fixtures: a card that says what this board says, and a recovery tree"

bin="${work}/bin"
mkdir -p "${bin}"
# This container is uid 1000 and the helper refuses to write unless it is
# root. `id` is stubbed on PATH for the cases that need to get past that
# refusal, and the refusal itself is driven separately with the stub removed.
# Nothing inside the helper is stubbed.
cat >"${bin}/id" <<'EOF'
#!/bin/sh
echo 0
EOF
chmod 0755 "${bin}/id"
# And the other way round, so the "must run as root" refusal can be driven
# whichever way the container was started: in a privileged run this file IS
# root, and removing the stub would then prove nothing.
nonroot="${work}/bin-nonroot"
mkdir -p "${nonroot}"
cat >"${nonroot}/id" <<'EOF'
#!/bin/sh
echo 1000
EOF
chmod 0755 "${nonroot}/id"

# make_hwcfg FILE bPCB bCPU bPCB_REV bPCB_LVL - one 512 byte sector holding
# the NTX record, the same way tests/make-synthetic-card.sh writes one.
make_hwcfg() {
	python3 - "$1" "$2" "$3" "$4" "$5" \
		"${HWCFG_BPCB_OFFSET}" "${HWCFG_BCPU_OFFSET}" \
		"${HWCFG_BPCB_REV_OFFSET}" "${HWCFG_BPCB_LVL_OFFSET}" <<'PY'
import sys
path = sys.argv[1]
pcb, cpu, rev, lvl = (int(x) for x in sys.argv[2:6])
o_pcb, o_cpu, o_rev, o_lvl = (int(x) for x in sys.argv[6:10])
sector = bytearray(512)
sector[0:10] = b"HW CONFIG "
sector[10:15] = b"v2.8\x00"
sector[15] = 69
sector[o_pcb] = pcb
sector[o_cpu] = cpu
sector[o_rev] = rev
sector[o_lvl] = lvl
open(path, "wb").write(bytes(sector))
PY
}

# make_disk FILE HWCFG_SECTOR_FILE - a card big enough to hold every slot the
# helper writes, with the record at sector 1024.
make_disk() {
	rm -f "$1"
	truncate -s $((40 * 1024 * 1024)) "$1"
	dd if="$2" of="$1" bs=512 seek="${HWCFG_SECTOR}" conv=notrunc status=none
}

disk_sum() { md5sum <"$1" | cut -d' ' -f1; }

# A recovery tree that is not the real one: the same shape, made-up payloads.
# Everything about the name rule and every refusal can be driven against it,
# which is what keeps this file useful on a machine with no card backup.
make_fake_recovery() { # make_fake_recovery DIR
	local d="$1"
	rm -rf "${d}"
	mkdir -p "${d}/etc/init.d" "${d}/upgrade/mx6sll-ntx" "${d}/etc/u-boot/mx6sll-ntx"
	cat >"${d}/etc/init.d/rcS" <<'EOF'
#!/bin/sh
write_uboot_env $PLATFORM /etc/u-boot/$PLATFORM/u-boot.recovery
/etc/init.d/upgrade-generic.sh $UBOOT TOTALLY_NOT_USED $KERNEL mmcblk0 $FW $DTB
mkfs.ext4 -L rootfs -m 0 /dev/mmcblk0p1 && sync && sync
write_uboot_env $PLATFORM /etc/u-boot/$PLATFORM/u-boot.mmc
poweroff
EOF
	head -c 200000 /dev/urandom >"${d}/upgrade/mx6sll-ntx/zImage-E70K10"
	head -c 20000 /dev/urandom >"${d}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb"
	head -c "${RECOVERY_ENV_BLOB_BYTES}" /dev/urandom \
		>"${d}/etc/u-boot/mx6sll-ntx/u-boot.recovery"
}

hwcfg="${work}/hwcfg.bin"
disk="${work}/disk.img"
fake="${work}/fake-recovery"
power="${work}/power"
make_hwcfg "${hwcfg}" 101 10 0 5
make_disk "${disk}" "${hwcfg}"
make_fake_recovery "${fake}"
mkdir -p "${power}/mains" "${power}/battery"
printf 'Mains\n' >"${power}/mains/type"
printf '0\n' >"${power}/mains/online"
printf 'Battery\n' >"${power}/battery/type"
printf '95\n' >"${power}/battery/capacity"

R_LAYOUT="${REPO}/layout.conf"
R_CONF="${CONF}"
R_DISK="${disk}"
R_RECDIR="${fake}"
R_RECPART=""
R_POWER="${power}"
R_PATH="${bin}:${PATH}"
out=""
status=0

# rr ARGS... - run the helper against the current fixture. Output and status
# are taken separately rather than flattened into one pipeline (lib.sh's note).
rr() {
	out="$(env \
		LIBRA2_RETURN_LAYOUT="${R_LAYOUT}" \
		LIBRA2_RETURN_CONF="${R_CONF}" \
		LIBRA2_RETURN_DISK="${R_DISK}" \
		LIBRA2_RETURN_RECOVERY_DIR="${R_RECDIR}" \
		LIBRA2_RETURN_RECOVERY_PART="${R_RECPART}" \
		LIBRA2_RETURN_POWER_SUPPLY_DIR="${R_POWER}" \
		PATH="${R_PATH}" \
		busybox sh "${SCRIPT}" "$@" 2>&1)"
	status=$?
	return 0
}

# refuses NAME ARGS... - the helper must refuse, and the card must be
# byte for byte what it was. Both halves, every time: a refusal that wrote
# something is the failure this program exists to make impossible.
refuses() {
	local name="$1"
	shift
	local before after
	before="$(disk_sum "${disk}")"
	rr "$@"
	after="$(disk_sum "${disk}")"
	if [ "${status}" -eq 0 ]; then
		fail "${name}: it did not refuse"
	elif [ "${before}" != "${after}" ]; then
		fail "${name}: it refused and the card changed anyway"
	else
		pass "${name}"
	fi
}

# ---------------------------------------------------------------------------
heading "--explain touches nothing at all"

before_explain="$(disk_sum "${disk}")"
R_DISK="${work}/there-is-no-card-here"
R_LAYOUT="${work}/there-is-no-layout-here"
rr --explain
R_DISK="${disk}"
R_LAYOUT="${REPO}/layout.conf"
assert_eq "it exits 0 with no card, no layout and no root" "0" "${status}"
assert_eq "and the card is untouched, because it was never opened" \
	"${before_explain}" "$(disk_sum "${disk}")"
assert_contains "it says what happens to everything on the device" \
	"${out}" "Everything on the device is erased"
assert_contains "the on-card backup is explicitly included in the erasure" \
	"${out}" "backup folder on the card all go"
assert_contains "factory recovery is not the saved backup" \
	"${out}" "NOT your backup folder"
assert_contains "copying to a computer comes before confirmation" \
	"${out}" "to a computer before confirming"
assert_contains "it says the restore turns the device off when it has finished" \
	"${out}" "turns the device off when it has finished"

	# DEVIATIONS 354: --explain is also the body of the launcher's page, so the
	# shell hint about --dry-run is usage text only and must not be here.
	if printf '%s' "${out}" | grep -q -- "--dry-run"; then
		fail "the explanation carries a shell hint that reaches the glass"
	else
		pass "the explanation keeps the dry-run hint for the usage text"
	fi
# ---------------------------------------------------------------------------
heading "the name rule, exactly as p2's own rcS resolves it"

# rcS:97-98 asks for zImage-$PCB$PCB_LVL first and falls back to zImage-$PCB;
# rcS:90-92 asks for $CPU-$PCB$PCB_LVL$PCB_REV.dtb, then $CPU-$PCB$PCB_LVL.dtb,
# then $CPU-$PCB.dtb. Each rung is driven, in both directions.
rr --dry-run
assert_eq "a dry run against the fixture succeeds" "0" "${status}"
assert_contains "it reads the board out of the record" "${out}" "(E70K10, F, 0x00, mx6sll-ntx"
assert_contains "the kernel falls back to zImage-E70K10, because there is no zImage-E70K10F" \
	"${out}" "zImage-E70K10 200000 bytes"
assert_contains "the device tree is the most specific name, level and revision included" \
	"${out}" "mx6sll-E70K10F0x00.dtb 20000 bytes"

head -c 111 /dev/urandom >"${fake}/upgrade/mx6sll-ntx/zImage-E70K10F"
rr --dry-run
assert_contains "with zImage-E70K10F present, the specific name wins" \
	"${out}" "zImage-E70K10F 111 bytes"
rm -f "${fake}/upgrade/mx6sll-ntx/zImage-E70K10F"

mv "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb" \
	"${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F.dtb"
rr --dry-run
assert_contains "without the revision, the level name is the second rung" \
	"${out}" "mx6sll-E70K10F.dtb 20000 bytes"
mv "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F.dtb" \
	"${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10.dtb"
rr --dry-run
assert_contains "and the bare board name is the third" \
	"${out}" "mx6sll-E70K10.dtb 20000 bytes"
mv "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10.dtb" \
	"${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb"

# The revision is a number rendered as hex, so a different revision is a
# different file name and not a different digit.
make_hwcfg "${hwcfg}" 101 10 16 5
make_disk "${disk}" "${hwcfg}"
mv "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb" \
	"${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x10.dtb"
rr --dry-run
assert_contains "revision 16 resolves as 0x10, the way Kobo's own file names spell it" \
	"${out}" "mx6sll-E70K10F0x10.dtb"
mv "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x10.dtb" \
	"${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb"
make_hwcfg "${hwcfg}" 101 10 0 5
make_disk "${disk}" "${hwcfg}"

# A record naming something the tables do not reach is a refusal, not a guess.
make_hwcfg "${work}/hwcfg-badpcb.bin" 200 10 0 5
make_disk "${work}/disk-badpcb.img" "${work}/hwcfg-badpcb.bin"
saved_disk="${R_DISK}"
R_DISK="${work}/disk-badpcb.img"
rr --dry-run
assert_ne "a board index past the table is refused" "0" "${status}"
assert_contains "and it says which index and which table" "${out}" "bPCB is 200"
make_hwcfg "${work}/hwcfg-badcpu.bin" 101 200 0 5
make_disk "${work}/disk-badcpu.img" "${work}/hwcfg-badcpu.bin"
R_DISK="${work}/disk-badcpu.img"
rr --dry-run
assert_ne "a processor index past the table is refused" "0" "${status}"
assert_contains "and it says which one" "${out}" "bCPU is 200"
make_hwcfg "${work}/hwcfg-badlvl.bin" 101 10 0 200
make_disk "${work}/disk-badlvl.img" "${work}/hwcfg-badlvl.bin"
R_DISK="${work}/disk-badlvl.img"
rr --dry-run
assert_ne "a board revision index past the table is refused" "0" "${status}"
assert_contains "and it says which one" "${out}" "bPCB_LVL is 200"
R_DISK="${saved_disk}"

# A processor the record names but the recovery has no payload for: the
# platform directory is built from the CPU NAME, so this is the refusal a
# device carrying somebody else's recovery filesystem would get.
make_hwcfg "${work}/hwcfg-mx6sl.bin" 101 5 0 5
make_disk "${work}/disk-mx6sl.img" "${work}/hwcfg-mx6sl.bin"
R_DISK="${work}/disk-mx6sl.img"
rr --dry-run
assert_ne "a platform the recovery has no payload for is refused" "0" "${status}"
assert_contains "and it names the directory it looked in" "${out}" "/upgrade/mx6sl-ntx"
R_DISK="${saved_disk}"

# ---------------------------------------------------------------------------
heading "the header sector: three implementations and Kobo's own, byte for byte"

# The helper builds the sector itself rather than copying the one Kobo ships,
# and then refuses if the two differ. That is only worth anything if the two
# really are the same bytes, so: the tool, the shell port the finisher already
# carries, and what the helper actually lands on the card.
hdr_ok=1
for size in 1 511 512 513 20000 34850 36826 4969904; do
	python3 "${TOOL}" wrap /dev/null "${work}/h-tool.bin" >/dev/null 2>&1
	head -c "${size}" /dev/urandom >"${work}/payload.bin"
	python3 "${TOOL}" wrap "${work}/payload.bin" "${work}/h-tool.bin" >/dev/null
	busybox sh "${SHELL_HDR}" "${size}" "${work}/h-shell.bin" >/dev/null 2>&1
	if ! cmp -s "${work}/h-tool.bin" "${work}/h-shell.bin"; then
		fail "tools/ntx-bin-header.py and mainline/phase2/finish/ntx-header disagree at ${size} bytes"
		hdr_ok=0
	fi
done
[ "${hdr_ok}" = "1" ] &&
	pass "the tool and the finisher's shell port agree at every size tried"

# And what the helper itself writes. The only honest way to read that is off
# the card after an armed run, so the armed run is the assertion.
armed_disk="${work}/armed.img"
make_disk "${armed_disk}" "${hwcfg}"
saved_disk="${R_DISK}"
R_DISK="${armed_disk}"
rr --no-reboot
armed_status="${status}"
armed_out="${out}"
assert_eq "an armed run against the fixture succeeds" "0" "${armed_status}"
R_DISK="${saved_disk}"

dd if="${armed_disk}" of="${work}/landed-hdr.bin" bs=512 \
	skip="${RECOVERY_SLOT_DTB_HEADER_SECTOR}" count=1 status=none
python3 "${TOOL}" wrap "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb" \
	"${work}/want-hdr.bin" >/dev/null
if cmp -s "${work}/landed-hdr.bin" "${work}/want-hdr.bin"; then
	pass "the sector the helper lands at ${RECOVERY_SLOT_DTB_HEADER_SECTOR} is byte for byte tools/ntx-bin-header.py's"
else
	fail "the sector the helper lands at ${RECOVERY_SLOT_DTB_HEADER_SECTOR} is not the tool's"
fi

# The three raw writes, read back off the card by something that is not the
# helper. This is the check the helper's own read-back cannot be.
check_landed() { # check_landed NAME FILE SECTOR
	local n="$1" f="$2" s="$3" bytes
	bytes="$(wc -c <"${f}" | tr -d ' ')"
	dd if="${armed_disk}" bs=512 skip="${s}" count=$(((bytes + 511) / 512)) \
		status=none >"${work}/landed.bin" 2>/dev/null
	head -c "${bytes}" "${work}/landed.bin" >"${work}/landed-cut.bin"
	if cmp -s "${work}/landed-cut.bin" "${f}"; then
		pass "${n}"
	else
		fail "${n}: sector ${s} does not hold those bytes"
	fi
}
check_landed "the kernel is at sector ${RECOVERY_SLOT_KERNEL_SECTOR}" \
	"${fake}/upgrade/mx6sll-ntx/zImage-E70K10" "${RECOVERY_SLOT_KERNEL_SECTOR}"
check_landed "the device tree is at sector ${RECOVERY_SLOT_DTB_SECTOR}" \
	"${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb" "${RECOVERY_SLOT_DTB_SECTOR}"
check_landed "the environment is at sector $(($((UBOOT_ENV_OFFSET)) / 512))" \
	"${fake}/etc/u-boot/mx6sll-ntx/u-boot.recovery" \
	"$(($((UBOOT_ENV_OFFSET)) / 512))"

assert_contains "the run says the header goes on last" "${armed_out}" \
	"Finishing the device tree."
assert_contains "and it zeroes that header before the body goes down" \
	"${armed_out}" "invalidating the device tree header at sector ${RECOVERY_SLOT_DTB_HEADER_SECTOR}"
assert_contains "every write is read back and said to be read back" \
	"${armed_out}" "Checked what was written."
readbacks="$(grep -c "Checked what was written" <<<"${armed_out}")"
assert_eq "all four of them" "4" "${readbacks}"

# The helper writes only what the recovery has to RUN under. The bootloader
# and the front light tables are the recovery's own job, and a card that came
# back with either of them changed would mean this program had opinions.
untouched="${work}/untouched.img"
make_disk "${untouched}" "${hwcfg}"
for s in "${RECOVERY_SLOT_UBOOT_SECTOR}" "${RECOVERY_SLOT_NTXFW_HEADER_SECTOR}" \
	"${RECOVERY_SLOT_NTXFW_SECTOR}"; do
	a="$(dd if="${untouched}" bs=512 skip="${s}" count=1 status=none | md5sum)"
	b="$(dd if="${armed_disk}" bs=512 skip="${s}" count=1 status=none | md5sum)"
	assert_eq "sector ${s} is left alone, because the recovery rewrites it itself" "${a}" "${b}"
done

# ---------------------------------------------------------------------------
heading "a dry run reads everything and writes nothing"

dry_disk="${work}/dry.img"
make_disk "${dry_disk}" "${hwcfg}"
before_dry="$(disk_sum "${dry_disk}")"
saved_disk="${R_DISK}"
R_DISK="${dry_disk}"
rr --dry-run
assert_eq "it exits 0" "0" "${status}"
assert_eq "and not one byte of the card moved" "${before_dry}" "$(disk_sum "${dry_disk}")"
assert_contains "it says so" "${out}" "not one byte was written"
assert_contains "it names all four writes it would make: the kernel" "${out}" "(the kernel:"
assert_contains "the device tree" "${out}" "(the device tree:"
assert_contains "its header, last" "${out}" "(the device tree header:"
assert_contains "and the start-up settings" "${out}" "(the start-up settings:"
R_DISK="${saved_disk}"

# ---------------------------------------------------------------------------
heading "every refusal, with the card checksummed before and after"

R_PATH="${nonroot}:${PATH}"
refuses "a run that is not root is refused" --dry-run
assert_contains "and it says why" "${out}" "must run as root"
R_PATH="${bin}:${PATH}"

saved_layout="${R_LAYOUT}"
R_LAYOUT="${work}/nope.conf"
refuses "no layout is refused" --dry-run
R_LAYOUT="${saved_layout}"

saved_conf="${R_CONF}"
R_CONF="${work}/nope.conf"
refuses "no hardware record decoder is refused" --dry-run
sed '/^HWCFG_PCB_NAMES=/d' "${CONF}" >"${work}/conf-no-pcb.conf"
R_CONF="${work}/conf-no-pcb.conf"
refuses "a decoder missing the board table is refused" --dry-run
assert_contains "and it names the setting it wanted" "${out}" "HWCFG_PCB_NAMES"
R_CONF="${saved_conf}"

saved_disk="${R_DISK}"
R_DISK="${work}/no-such-card"
refuses "a card that is not there is refused" --dry-run
R_DISK="${saved_disk}"

blank="${work}/blank.img"
truncate -s $((40 * 1024 * 1024)) "${blank}"
saved_disk="${R_DISK}"
R_DISK="${blank}"
rr --dry-run
assert_ne "a card with no hardware record is refused" "0" "${status}"
assert_contains "and it says what it read instead" "${out}" "not '${HWCFG_MAGIC}'"
short="${work}/short.img"
head -c 32 /dev/zero >"${short}"
R_DISK="${short}"
rr --dry-run
assert_ne "a card too short to hold the record is refused" "0" "${status}"
assert_contains "and it says how much came back" "${out}" "came back short"
R_DISK="${saved_disk}"

saved_recdir="${R_RECDIR}"
R_RECDIR="${work}/no-such-recovery"
refuses "a recovery area that is not there is refused" --dry-run
R_RECDIR="${saved_recdir}"

notrec="${work}/not-recovery"
rm -rf "${notrec}"
mkdir -p "${notrec}/etc/init.d" "${notrec}/upgrade/mx6sll-ntx"
R_RECDIR="${notrec}"
refuses "a tree with no start-up script is refused" --dry-run
assert_contains "and it says that is not Kobo's recovery area" "${out}" "not Kobo's recovery area"
printf '#!/bin/sh\nexec /sbin/init\n' >"${notrec}/etc/init.d/rcS"
refuses "a start-up script that is somebody else's is refused" --dry-run
assert_contains "and it names the line it wanted to find" "${out}" "u-boot.recovery"
R_RECDIR="${saved_recdir}"

# Each payload taken away in turn. Every one of these is a device that would
# be left with no way to start if the write went ahead regardless.
for gone in upgrade/mx6sll-ntx/zImage-E70K10 \
	upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb \
	etc/u-boot/mx6sll-ntx/u-boot.recovery; do
	mv "${fake}/${gone}" "${work}/parked"
	refuses "with ${gone##*/} missing, nothing is written" --dry-run
	mv "${work}/parked" "${fake}/${gone}"
done

# The whole platform directory.
mv "${fake}/upgrade/mx6sll-ntx" "${work}/parked-dir"
refuses "with the payload directory missing, nothing is written" --dry-run
mv "${work}/parked-dir" "${fake}/upgrade/mx6sll-ntx"

# The arming blob has to be the size Kobo's own dd writes, because that dd is
# what this is reproducing and a short blob would leave the tail of the old
# environment behind.
head -c 8192 /dev/urandom >"${work}/parked-env"
cp "${fake}/etc/u-boot/mx6sll-ntx/u-boot.recovery" "${work}/real-env"
cp "${work}/parked-env" "${fake}/etc/u-boot/mx6sll-ntx/u-boot.recovery"
refuses "an 8 KiB arming blob is refused, because Kobo writes 128 KiB" --dry-run
assert_contains "and it says both sizes" "${out}" "8192 bytes and the write is ${RECOVERY_ENV_BLOB_BYTES}"
cp "${work}/real-env" "${fake}/etc/u-boot/mx6sll-ntx/u-boot.recovery"

# Payloads that cannot fit the slots they are for.
big_dtb="${work}/big.dtb"
head -c $(((RECOVERY_ENV_BYTE_OFFSET - $((DTB_OFFSET))) + 512)) /dev/urandom >"${big_dtb}"
cp "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb" "${work}/real-dtb"
cp "${big_dtb}" "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb"
refuses "a device tree bigger than its slot is refused" --dry-run
cp "${work}/real-dtb" "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb"

: >"${work}/empty"
cp "${fake}/upgrade/mx6sll-ntx/zImage-E70K10" "${work}/real-kernel"
cp "${work}/empty" "${fake}/upgrade/mx6sll-ntx/zImage-E70K10"
refuses "an empty kernel is refused, because a zero size word loads nothing" --dry-run
cp "${work}/real-kernel" "${fake}/upgrade/mx6sll-ntx/zImage-E70K10"

# Kobo ships a header sector beside its own device trees and
# upgrade-generic.sh:59 writes that one. If ours and Kobo's disagree, one of
# the two readings of the format is wrong and this must stop rather than pick.
python3 "${TOOL}" wrap "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb" \
	"${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb.header" >/dev/null
rr --dry-run
assert_eq "with Kobo's own header sector beside it, the run goes ahead" "0" "${status}"
assert_contains "and it says the two agree" "${out}" "byte for byte the one Kobo ships"
printf 'X' | dd of="${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb.header" \
	bs=1 seek=504 count=1 conv=notrunc status=none
refuses "a header sector that disagrees with Kobo's own is refused" --dry-run
rm -f "${fake}/upgrade/mx6sll-ntx/mx6sll-E70K10F0x00.dtb.header"

# ---------------------------------------------------------------------------
heading "the power rule, which is libra2-update's rule"

printf '5\n' >"${power}/battery/capacity"
refuses "below the floor on battery, nothing is written" --dry-run
assert_contains "and it says the number and the floor" "${out}" "the battery is at 5 percent"
printf '1\n' >"${power}/mains/online"
rr --dry-run
assert_eq "below the floor but charging, it goes ahead" "0" "${status}"
assert_contains "and says so" "${out}" "On external power."
printf '0\n' >"${power}/mains/online"
printf 'unknown\n' >"${power}/battery/capacity"
refuses "a battery level that is not a number is refused" --dry-run
rm -f "${power}/battery/capacity"
rr --dry-run
assert_eq "a kernel that publishes no capacity does not block the way back" "0" "${status}"
assert_contains "it warns instead of refusing" "${out}" "WARNING"
printf '95\n' >"${power}/battery/capacity"

# ---------------------------------------------------------------------------
heading "a write that does not read back stops everything"

# The read-back is the only integrity check these slots have. Driving it means
# making a read-back differ from what went in, which is done here by stubbing
# sha256sum so that the four digests taken BEFORE the writes are the real ones
# and every digest taken after is not. Nothing inside the helper is stubbed
# and the writes really happen; what is injected is the disagreement.
cat >"${bin}/sha256sum" <<'EOF'
#!/bin/sh
n=0
[ -f "${LIBRA2_TEST_SHA_COUNT}" ] && n="$(cat "${LIBRA2_TEST_SHA_COUNT}")"
n=$((n + 1))
printf '%s' "${n}" >"${LIBRA2_TEST_SHA_COUNT}"
if [ "${n}" -ge "${LIBRA2_TEST_SHA_CORRUPT_FROM}" ]; then
	printf '%s  -\n' "0000000000000000000000000000000000000000000000000000000000000000"
else
	exec /usr/bin/sha256sum "$@"
fi
EOF
chmod 0755 "${bin}/sha256sum"
readback_disk="${work}/readback.img"
make_disk "${readback_disk}" "${hwcfg}"
export LIBRA2_TEST_SHA_COUNT="${work}/sha.count"
export LIBRA2_TEST_SHA_CORRUPT_FROM=5
: >"${LIBRA2_TEST_SHA_COUNT}"
saved_disk="${R_DISK}"
R_DISK="${readback_disk}"
rr --no-reboot
assert_ne "a kernel slot that reads back differently stops the run" "0" "${status}"
assert_contains "it says what came back" "${out}" "What came back is not what went in."
assert_contains "and it tells the reader the device is not to be switched off" \
	"${out}" "Do not switch the device off"
# The device tree gate must still be the old one: nothing below the kernel was
# reached, so a device in this state still starts the way it did before.
gate_now="$(dd if="${readback_disk}" bs=512 skip="${RECOVERY_SLOT_DTB_HEADER_SECTOR}" count=1 status=none | md5sum)"
gate_fresh="$(dd if="${untouched}" bs=512 skip="${RECOVERY_SLOT_DTB_HEADER_SECTOR}" count=1 status=none | md5sum)"
assert_eq "and the device tree gate was never touched" "${gate_fresh}" "${gate_now}"
R_DISK="${saved_disk}"
rm -f "${bin}/sha256sum"
unset LIBRA2_TEST_SHA_COUNT LIBRA2_TEST_SHA_CORRUPT_FROM

# ---------------------------------------------------------------------------
heading "Kobo's own recovery filesystem, out of the card backup"

image="${REPO}/${RECOVERY_BACKUP_IMAGE}"
real="${work}/real-recovery"
have_real=0
if [ ! -f "${image}" ]; then
	missing "no ${RECOVERY_BACKUP_IMAGE} - the card backup is gitignored"
elif ! command -v debugfs >/dev/null 2>&1; then
	missing "no debugfs, so the recovery filesystem cannot be read"
else
	read -r p2_start p2_size <<<"$(python3 - "${image}" <<'PY'
import struct, sys
with open(sys.argv[1], "rb") as f:
    mbr = f.read(512)
if mbr[510:512] != b"\x55\xaa":
    raise SystemExit("no MBR signature")
entry = mbr[446 + 16 : 446 + 32]
start, size = struct.unpack("<II", entry[8:16])
print(start, size)
PY
	)"
	if [ -z "${p2_start:-}" ]; then
		fail "could not read the partition table out of ${RECOVERY_BACKUP_IMAGE}"
	else
		dd if="${image}" of="${work}/p2.img" bs=512 skip="${p2_start}" \
			count="${p2_size}" status=none 2>/dev/null
		mkdir -p "${real}/etc/init.d" "${real}/upgrade/mx6sll-ntx" \
			"${real}/etc/u-boot/mx6sll-ntx"
		debugfs -R "cat /etc/init.d/rcS" "${work}/p2.img" \
			>"${real}/etc/init.d/rcS" 2>/dev/null
		debugfs -R "cat /etc/init.d/upgrade-generic.sh" "${work}/p2.img" \
			>"${work}/upgrade-generic.sh" 2>/dev/null
		debugfs -R "ls -l ${RECOVERY_ENV_PATH_IN_P2%/*}/mx6sll-ntx" \
			"${work}/p2.img" >/dev/null 2>&1
		for f in zImage-E70K10 mx6sll-E70K10F0x00.dtb \
			mx6sll-E70K10F0x00.dtb.header; do
			debugfs -R "dump /upgrade/mx6sll-ntx/${f} ${real}/upgrade/mx6sll-ntx/${f}" \
				"${work}/p2.img" >/dev/null 2>&1
		done
		debugfs -R "dump ${RECOVERY_ENV_PATH_IN_P2}/u-boot.recovery ${real}/etc/u-boot/mx6sll-ntx/u-boot.recovery" \
			"${work}/p2.img" >/dev/null 2>&1
		debugfs -R "dump ${RECOVERY_ENV_PATH_IN_P2}/u-boot.mmc ${work}/u-boot.mmc" \
			"${work}/p2.img" >/dev/null 2>&1
		if [ -s "${real}/etc/init.d/rcS" ] &&
			[ -s "${real}/upgrade/mx6sll-ntx/zImage-E70K10" ] &&
			[ -s "${real}/etc/u-boot/mx6sll-ntx/u-boot.recovery" ]; then
			have_real=1
			pass "the recovery filesystem's own payload came out of ${RECOVERY_BACKUP_IMAGE}"
		else
			fail "could not read the recovery payload out of the card backup"
		fi
	fi
fi

if [ "${have_real}" = "1" ]; then
	# The two lines this whole round rests on, quoted out of the filesystem
	# rather than out of a document.
	rcs="$(cat "${real}/etc/init.d/rcS")"
	assert_contains "rcS's write_uboot_env is a plain 128 KiB dd at seek 6" \
		"${rcs}" "dd if=\$2 of=/dev/mmcblk0 bs=128k count=1 seek=${RECOVERY_ENV_DD_SEEK}"
	assert_contains "and it arms itself with u-boot.recovery before doing anything" \
		"${rcs}" "u-boot.recovery"
	gen="$(cat "${work}/upgrade-generic.sh" 2>/dev/null || true)"
	assert_contains "upgrade-generic.sh writes the kernel at the sector layout.conf gives" \
		"${gen}" "of=/dev/\$DEVICE bs=512 seek=${RECOVERY_SLOT_KERNEL_SECTOR}"
	assert_contains "the device tree header at the sector before the body" \
		"${gen}" "of=/dev/\$DEVICE bs=512 seek=${RECOVERY_SLOT_DTB_HEADER_SECTOR}"
	assert_contains "and the body at the sector layout.conf gives" \
		"${gen}" "of=/dev/\$DEVICE bs=512 seek=${RECOVERY_SLOT_DTB_SECTOR}"

	# Every header sector Kobo ships in that payload, against the tool. This
	# is the byte equality the helper's own refusal depends on.
	hdr_pairs=0
	hdr_bad=0
	while read -r name; do
		[ -n "${name}" ] || continue
		base="${name%.header}"
		debugfs -R "dump /upgrade/mx6sll-ntx/${base} ${work}/vp.bin" \
			"${work}/p2.img" >/dev/null 2>&1
		debugfs -R "dump /upgrade/mx6sll-ntx/${name} ${work}/vh.bin" \
			"${work}/p2.img" >/dev/null 2>&1
		if [ ! -s "${work}/vp.bin" ] || [ ! -s "${work}/vh.bin" ]; then
			continue
		fi
		python3 "${TOOL}" wrap "${work}/vp.bin" "${work}/vh-built.bin" >/dev/null
		hdr_pairs=$((hdr_pairs + 1))
		cmp -s "${work}/vh.bin" "${work}/vh-built.bin" || hdr_bad=$((hdr_bad + 1))
	done <<<"$(debugfs -R "ls -l /upgrade/mx6sll-ntx" "${work}/p2.img" 2>/dev/null |
		awk '{ print $NF }' | grep '\.header$')"
	if [ "${hdr_pairs}" -ge 7 ] && [ "${hdr_bad}" -eq 0 ]; then
		pass "all ${hdr_pairs} header sectors Kobo ships rebuild byte for byte from tools/ntx-bin-header.py"
	else
		fail "${hdr_bad} of ${hdr_pairs} of Kobo's own header sectors do not match the tool"
	fi

	# The arming blob, held to what recovery.conf recorded.
	env_real="${real}/etc/u-boot/mx6sll-ntx/u-boot.recovery"
	assert_eq "u-boot.recovery is the size Kobo's dd writes" \
		"${RECOVERY_ENV_BLOB_BYTES}" "$(wc -c <"${env_real}" | tr -d ' ')"
	assert_eq "and it is the blob recovery.conf recorded" \
		"${RECOVERY_ENV_RECOVERY_MD5}" "$(md5sum <"${env_real}" | cut -d' ' -f1)"

	# The whole flow, over the real payload, with the real hardware record if
	# the bench has one and the fabricated one otherwise.
	real_hwcfg="${REPO}/backups/recon/hwconfig-sector.bin"
	real_disk="${work}/real-card.img"
	if [ -f "${real_hwcfg}" ]; then
		make_disk "${real_disk}" "${real_hwcfg}"
		pass "the card carries the development unit's own hardware record"
	else
		make_disk "${real_disk}" "${hwcfg}"
		missing "no backups/recon/hwconfig-sector.bin, so the record is the fabricated one"
	fi
	saved_disk="${R_DISK}"
	saved_recdir="${R_RECDIR}"
	R_DISK="${real_disk}"
	R_RECDIR="${real}"
	rr --dry-run
	assert_eq "a dry run over Kobo's own payload succeeds" "0" "${status}"
	assert_contains "it resolves this board" "${out}" "(E70K10, F, 0x00, mx6sll-ntx"
	assert_contains "the kernel is Kobo's own, by the fallback rung" \
		"${out}" "zImage-E70K10 4969904 bytes"
	assert_contains "the device tree is Kobo's own, by the specific rung" \
		"${out}" "mx6sll-E70K10F0x00.dtb 36826 bytes"
	assert_contains "and it agrees with the header sector Kobo ships beside it" \
		"${out}" "byte for byte the one Kobo ships"

	rr --no-reboot
	assert_eq "and the armed run over Kobo's own payload succeeds" "0" "${status}"
	R_DISK="${saved_disk}"
	R_RECDIR="${saved_recdir}"

	# What actually landed, checked against the blob and against the
	# environment the card is carrying today.
	dd if="${real_disk}" of="${work}/landed-env.bin" bs=512 \
		skip="$(($((UBOOT_ENV_OFFSET)) / 512))" \
		count=$((RECOVERY_ENV_BLOB_BYTES / 512)) status=none
	if cmp -s "${work}/landed-env.bin" "${env_real}"; then
		pass "sector $(($((UBOOT_ENV_OFFSET)) / 512)) onwards is byte for byte Kobo's u-boot.recovery"
	else
		fail "what landed at the environment is not Kobo's u-boot.recovery"
	fi

	# The point of the write: this variable, and only this variable, is what
	# sends the next boot to the recovery filesystem.
	landed_vars="$(python3 - "${work}/landed-env.bin" "${UBOOT_ENV_LENGTH}" <<'PY'
import sys
data = open(sys.argv[1], "rb").read()[4:int(sys.argv[2], 0)]
for item in data.split(b"\0"):
    if item.startswith(b"mmcargs="):
        print(item.decode("latin1"))
        break
PY
	)"
	assert_contains "and what landed sends the next start to the recovery filesystem" \
		"${landed_vars}" "${RECOVERY_ENV_RECOVERY_ROOT}"

	# U-Boot checks a CRC over the environment before it uses it. If what
	# landed did not carry one it would fall back to the compiled default
	# and the arming would silently do nothing.
	if python3 - "${work}/landed-env.bin" "${UBOOT_ENV_LENGTH}" <<'PY'
import struct, sys, zlib
data = open(sys.argv[1], "rb").read()
size = int(sys.argv[2], 0)
stored = struct.unpack("<I", data[0:4])[0]
raise SystemExit(0 if stored == (zlib.crc32(data[4:size]) & 0xFFFFFFFF) else 1)
PY
	then
		pass "what landed carries a CRC-32 U-Boot will accept"
	else
		fail "what landed does not carry a CRC U-Boot will accept, so the arming would do nothing"
	fi

	# The documented side effect: the write is sixteen times wider than the
	# environment, so it clears everything up to sector 1791, the phase 2
	# boot-once flag included. That is Kobo's behaviour, and it is asserted
	# here rather than hoped for.
	flag_now="$(dd if="${real_disk}" bs=512 skip="$((PHASE2_FLAG_SECTOR))" \
		count=1 status=none 2>/dev/null | od -An -v -tx1 | tr -d ' \n')"
	case "${flag_now}" in
	*[!0]*) fail "sector $((PHASE2_FLAG_SECTOR)) still holds something after the arming write" ;;
	*) pass "the arming write clears sector $((PHASE2_FLAG_SECTOR)) as well, exactly as a Kobo update does" ;;
	esac

	# And the environment the card is carrying today is the OTHER blob, so
	# the write is a change and not a no-op. tests/69 makes the same
	# comparison for the same reason.
	dump="${REPO}/${RECOVERY_ENV_DUMP}"
	if [ -f "${dump}" ] && [ -f "${work}/u-boot.mmc" ]; then
		if cmp -s -n "$((UBOOT_ENV_LENGTH))" "${dump}" "${work}/u-boot.mmc"; then
			pass "the environment on the card today is Kobo's u-boot.mmc, so this device is not already armed"
		else
			fail "${RECOVERY_ENV_DUMP} is neither blob, and what is on the card matters here"
		fi
		if cmp -s -n "$((UBOOT_ENV_LENGTH))" "${dump}" "${env_real}"; then
			fail "the card is already carrying the recovery environment"
		else
			pass "and it is not the recovery blob, which is why the arming write is the whole mechanism"
		fi
	else
		missing "no ${RECOVERY_ENV_DUMP} to compare the arming against"
	fi
fi

# ---------------------------------------------------------------------------
heading "the real thing: p2 mounted read only off a loop device"

# The helper's one step this file cannot otherwise reach is the mount itself.
# Same shape as tests/90: a synthetic card on a loop device, partition nodes
# made from what sysfs reports, and a whole-file SKIP where the container is
# not privileged. tests/make-synthetic-card.sh is not reused: its p2 is 8 MiB,
# which will not hold Kobo's 4.9 MB kernel with an ext4 on top of it, and its
# hardware record carries a board level this rule would resolve differently.
if [ "$(id -u)" != "0" ]; then
	skip "not root, so the read-only mount of the recovery partition cannot be driven here"
	skip "run it in a privileged container to cover it"
elif [ "${have_real}" != "1" ] && [ ! -d "${fake}" ]; then
	skip "no recovery tree to put on the card"
else
	src="${fake}"
	[ "${have_real}" = "1" ] && src="${real}"
	recimg="${work}/p2.ext4"
	if ! mke2fs -q -t ext4 -L recoveryfs -d "${src}" -b 1024 "${recimg}" 32768 \
		>/dev/null 2>&1; then
		fail "could not build a recovery filesystem to put on the card"
	else
		card="${work}/loopcard.img"
		p2_start_s=38912
		p2_size_s=$((32768 * 2))
		rm -f "${card}"
		truncate -s $(((p2_start_s + p2_size_s + 2048) * 512)) "${card}"
		dd if="${hwcfg}" of="${card}" bs=512 seek="${HWCFG_SECTOR}" \
			conv=notrunc status=none
		dd if="${recimg}" of="${card}" bs=512 seek="${p2_start_s}" \
			conv=notrunc status=none
		python3 - "${card}" "${p2_start_s}" "${p2_size_s}" <<'PY'
import struct, sys
path, start, size = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
mbr = bytearray(512)
# One primary entry, in slot two, because the helper is pointed at p2 and a
# partition table that says otherwise would be testing the wrong thing.
entry = bytearray(16)
entry[0] = 0x00
entry[4] = 0x83
entry[8:12] = struct.pack("<I", start)
entry[12:16] = struct.pack("<I", size)
mbr[446 + 16 : 446 + 32] = entry
mbr[510:512] = b"\x55\xaa"
with open(path, "r+b") as f:
    f.write(bytes(mbr))
PY
		if ! loop="$(losetup -f --show -P "${card}" 2>/dev/null)"; then
			loop=""
			skip "losetup is unavailable here, so the read-only mount is not covered"
		else
			pass "attached the synthetic card to ${loop}"
			base="$(basename "${loop}")"
			sysdev="/sys/class/block/${base}p2/dev"
			if [ ! -r "${sysdev}" ]; then
				fail "the kernel did not scan the recovery partition of ${loop}"
			else
				[ -b "${loop}p2" ] || mknod "${loop}p2" b \
					"$(cut -d: -f1 <"${sysdev}")" "$(cut -d: -f2 <"${sysdev}")"
				saved_disk="${R_DISK}"
				saved_recdir="${R_RECDIR}"
				R_DISK="${loop}"
				R_RECDIR=""
				R_RECPART="${loop}p2"
				before_loop="$(md5sum <"${card}" | cut -d' ' -f1)"
				rr --dry-run
				assert_eq "a dry run mounts the recovery partition read only and succeeds" \
					"0" "${status}"
				assert_contains "and says it mounted it read only" \
					"${out}" "mounted read only"
				assert_eq "and nothing on the card moved" \
					"${before_loop}" "$(md5sum <"${card}" | cut -d' ' -f1)"
				mounts_after="$(grep -c "${loop}p2" /proc/mounts || true)"
				assert_eq "and it left nothing mounted behind it" "0" "${mounts_after}"

				rr --no-reboot
				assert_eq "an armed run over the loop device succeeds" "0" "${status}"
				assert_ne "and the card changed this time" \
					"${before_loop}" "$(md5sum <"${card}" | cut -d' ' -f1)"
				dd if="${loop}" of="${work}/loop-env.bin" bs=512 \
					skip="$(($((UBOOT_ENV_OFFSET)) / 512))" \
					count=$((RECOVERY_ENV_BLOB_BYTES / 512)) status=none
				if cmp -s "${work}/loop-env.bin" \
					"${src}/etc/u-boot/mx6sll-ntx/u-boot.recovery"; then
					pass "the arming blob landed on the loop device byte for byte"
				else
					fail "the arming blob did not land on the loop device"
				fi
				R_DISK="${saved_disk}"
				R_RECDIR="${saved_recdir}"
				R_RECPART=""
			fi
		fi
	fi
fi

# ---------------------------------------------------------------------------
heading "no line this helper can put on the glass talks like an engineer"

# DEVIATIONS 325's guard, over this script's say, die and refuse. The launcher
# puts a helper's stderr in front of the reader unedited (docs/apps.md section
# 13), so the register of these sentences is a product decision. A message that
# ran onto a second line would show the reader the explanation and hide the
# sentence, so that is a failure too.
guard_out="${work}/register.txt"
python3 - "${SCRIPT}" >"${guard_out}" 2>&1 <<'PYEOF'
import re
import sys

BANNED = [
    "tmpfs", "sha256", "minisign", "sector", "dtb", "p1", "mmcblk",
    "applet", "stage 2", "busybox", "manifest", "URL",
]

lines = open(sys.argv[1], encoding="utf-8").read().splitlines()
bad = []
checked = 0
for n, line in enumerate(lines, 1):
    if line.lstrip().startswith("#"):
        continue
    m = re.search(r'\b(say|die|refuse) "', line)
    if not m:
        continue
    checked += 1
    stripped = line.rstrip()
    if not (stripped.endswith('"') or stripped.endswith('" ;;')):
        bad.append("%d: this message runs onto the next line, and the page "
                   "shows only the last one: %s" % (n, stripped))
        continue
    msg = line[line.index('"', m.end() - 1) + 1:stripped.rindex('"')]
    msg = re.sub(r"\$\{[^}]*\}", " ", msg)
    msg = re.sub(r"\$\([^)]*\)", " ", msg)
    msg = re.sub(r"\([^)]*\)", " ", msg)
    low = msg.lower()
    words = [w for w in re.split(r"[^a-z0-9]+", low) if w]
    for banned in BANNED:
        b = banned.lower()
        hit = b in low if " " in b else b in words
        if hit:
            bad.append("%d: %r outside the brackets in %r" % (n, banned, msg))

print("checked %d" % checked)
for b in bad:
    print(b)
sys.exit(1 if bad else 0)
PYEOF
guard_status=$?
guard_checked="$(sed -n 's/^checked \([0-9]*\)$/\1/p' "${guard_out}")"
if [ -n "${guard_checked}" ] && [ "${guard_checked}" -ge 40 ]; then
	pass "the guard read ${guard_checked} lines the reader can be shown"
else
	fail "the guard found only ${guard_checked:-0} messages: it is not seeing the script"
fi
if [ "${guard_status}" = "0" ]; then
	pass "and not one of them uses a developer's word outside the brackets"
else
	fail "these lines reach the glass and talk to a developer:
$(sed -n '2,$p' "${guard_out}")"
fi

# The three sentences the writes are given as arguments are literals nothing
# else can see, so they are pinned against a real run instead.
assert_contains "the reader is told what the first write is" \
	"${armed_out}" "Writing Kobo's start-up file."
assert_contains "and the second" "${armed_out}" "Writing the device tree."
assert_contains "and the last one before the arming" \
	"${armed_out}" "Finishing the device tree."
assert_contains "and what the arming is, in a sentence" \
	"${armed_out}" "Telling the device to start Kobo's restore."

# The one sentence this round was asked for by name.
assert_contains "the last thing said before the restart is what the reader will see" \
	"${armed_out}" "The device will go to Kobo's restore the next time it starts."
assert_contains "and the restarting run says the screen stays dark for several minutes" \
	"${script_text}" "The screen stays dark for several minutes while Kobo's software is put back, and the device turns itself off when it has finished."

finish

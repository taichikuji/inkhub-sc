#!/usr/bin/env bash
#
# out/phase2/backup/: the backup pass, the first step of a browser install.
#
# This is modelled on tests/82-finish-image.sh, which asserts the same class of
# claim about the payload at the other end of the same install, and it differs
# in what the claim is. The finisher writes one sector and its safety is that
# the sector is the only one. THIS PAYLOAD WRITES 700 MB, and its safety is
# that every byte of it goes into files inside one folder on the FAT
# partition:
#
#   1. no script in it writes to a device node, by three separate checks;
#   2. the copy is exact, proved by driving the whole thing against a card
#      this file builds and comparing every region byte for byte, and by
#      running md5sum -c over the checksum file it left behind;
#   3. it refuses, and writes nothing at all, on a card it does not recognise,
#      on a card with no room, and on a boot that is not a RAM boot;
#   4. the Bluetooth pair it harvests is picked up by the installed system,
#      which is the whole reason a browser install can keep Bluetooth;
#   5. no line that reaches the glass talks like an engineer, and none of them
#      carries the product's name;
#   6. the image stays below the line the payloads that have booted respect.
#
# Nothing here touches a device. The bench proof is the owner's: RAM-boot the
# backup pass on the development unit and read what it wrote.
#
# Two kinds of assertion, in this order:
#   1. the payload's sources and its behaviour, driven, which run whether or
#      not the image has been built;
#   2. the built payload, read out of the artefacts. These skip without a
#      build (./mainline/phase2.sh backup), or fail under --strict.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/fastboot.conf
. "${REPO}/mainline/phase2/fastboot.conf"
# shellcheck source=mainline/phase2/backup.conf
. "${REPO}/mainline/phase2/backup.conf"
# shellcheck source=layout.conf
. "${REPO}/layout.conf"

payload="${REPO}/mainline/phase2/backup"
gate_payload="${REPO}/mainline/phase2/wifi-test"
shipped="${REPO}/mainline/rootfs"
harvest="${REPO}/installer/harvest-bt-firmware.sh"
release_sh="${REPO}/tools/release.sh"
profile="${REPO}/web/installer/devices/kobo-libra2.json"
out="${OUT}/phase2/backup"
img="${out}/${BACKUP_IMAGE_FILE}"
initramfs="${out}/${BACKUP_INITRAMFS_FILE}"
mkcpio="${REPO}/tools/mkcpio.py"
strict="${LIBRA2_STRICT:-0}"

work="${TMPDIR:-/tmp}/libra2-backup-test"
rm -rf "${work}"
mkdir -p "${work}"
trap 'rm -rf "${work}"' EXIT

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1"
	else
		skip "$1"
	fi
}

size_of() { wc -c <"$1" | tr -d ' '; }

# Header field offsets, from struct andr_img_hdr in the vendor tree's
# include/android_image.h, the same names tests/68 reads them by.
OFF_MAGIC=0
OFF_KERNEL_ADDR=12
OFF_RAMDISK_ADDR=20
OFF_SECOND_ADDR=28
OFF_TAGS_ADDR=32
OFF_PAGE_SIZE=36
OFF_NAME=48
OFF_CMDLINE=64

# ---------------------------------------------------------------------------
heading "the payload's own sources"

for f in "${payload}/init" "${payload}/libra2-backup" "${payload}/ram-boot-gate"; do
	assert_file "$(basename "${f}") is in the tree" "${f}"
	if [ -x "${f}" ]; then
		pass "$(basename "${f}") is executable"
	else
		fail "$(basename "${f}") is not executable"
	fi
done
assert_file "the runbook template is in the tree" "${payload}/RUNBOOK.md"
assert_file "the constants are in the tree" "${REPO}/mainline/phase2/backup.conf"
assert_file "the builder is in the tree" "${REPO}/scripts/in-container/build-backup-image.sh"

# Two things this payload must NOT have its own copy of. There is one board
# gate in this project and one Bluetooth harvest, and a second implementation
# of either is a second thing to get wrong on somebody else's hardware.
if [ -f "${payload}/hwcfg-gate" ]; then
	fail "there is a second hwcfg-gate in ${payload}: this payload must use the wifi test payload's gate, not a fork of it"
else
	pass "the backup pass has no board gate of its own to drift from the wifi test's"
fi
if [ -f "${payload}/harvest-bt-firmware.sh" ]; then
	fail "there is a second Bluetooth harvest in ${payload}: this payload must run the installer's own, not a fork of it"
else
	pass "and no Bluetooth harvest of its own to drift from the installer's"
fi
assert_file "the shared board gate exists" "${gate_payload}/hwcfg-gate"
assert_file "the shared harvest exists" "${harvest}"

# The two gates come first, in that order, asserted against /init's own text.
init_ram="$(grep -n 'BACKUP_RAM_GATE' "${payload}/init" | grep -v '^[0-9]*:#' | tail -1 | cut -d: -f1)"
init_gate="$(grep -n 'BACKUP_HWCFG_GATE' "${payload}/init" | grep -v '^[0-9]*:#' | tail -1 | cut -d: -f1)"
init_first="$(grep -n '^[^#]*\(S05libra2-usbgadget\|S30libra2-usbnet\|S50dropbear\|S20libra2-display\|libra2-backup$\)' "${payload}/init" | head -1 | cut -d: -f1)"
if [ -n "${init_ram}" ] && [ -n "${init_gate}" ] && [ "${init_ram}" -lt "${init_gate}" ]; then
	pass "/init runs the RAM-boot gate before the board gate"
else
	fail "/init does not run the RAM-boot gate first, and everything after it assumes a root filesystem in RAM"
fi
if [ -n "${init_gate}" ] && [ -n "${init_first}" ] && [ "${init_gate}" -lt "${init_first}" ]; then
	pass "and both gates before it starts anything"
else
	fail "/init starts something before it runs the gates"
fi

init_s05="$(grep -n '^[^#]*S05libra2-usbgadget' "${payload}/init" | head -1 | cut -d: -f1)"
init_s30="$(grep -n '^[^#]*S30libra2-usbnet' "${payload}/init" | head -1 | cut -d: -f1)"
if [ -n "${init_s05}" ] && [ -n "${init_s30}" ] && [ "${init_s05}" -lt "${init_s30}" ]; then
	pass "and it builds the gadget before it configures the network on it"
else
	fail "/init configures the network before the gadget that provides it exists"
fi

# The gadget is the network and no drive. A payload copying a card has no
# business offering a computer a way to write to that card.
gadget_conf="${REPO}/mainline/phase2/gadget.conf"
if grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}" 2>/dev/null; then
	pass "the drop-in empties USB_GADGET_STORAGE_FUNCTION, so no drive is offered"
else
	fail "${gadget_conf} does not empty USB_GADGET_STORAGE_FUNCTION: this payload would offer a computer a drive onto the card it is copying"
fi

# IT MUST NEVER REBOOT, and here that is not only the house rule. There is no
# way into fastboot from a running kernel on this device (docs/fastboot-entry.md
# section 2.7), so the reader's own power cycle is the install's only door.
#
# ROUND 18c: a POWER OFF is the opposite of a reboot and is now part of the
# ending - the reader holds the button, the chip reports its mid push and the
# copier answers it with the card unmounted rather than letting the rail cut
# mid-write. It is checked in its own right under the write list below: one
# call, in the copier, on the last line of the file.
reboots="$(grep -nE '(^|[;&|[:space:]])(reboot|halt)([[:space:]]|$)' \
	"${payload}/init" "${payload}/libra2-backup" "${payload}/ram-boot-gate" |
	grep -vE ':[0-9]+:[[:space:]]*#' | grep -v 'power-cycle' || true)"
if [ -z "${reboots}" ]; then
	pass "nothing in this payload restarts the device"
else
	fail "this payload restarts the device: ${reboots}"
fi

if grep -q 'usr/share/libra2-linux/os-name' "${payload}/libra2-backup"; then
	pass "the copier reads the product name out of the one file that holds it"
else
	fail "the copier does not read the product name from os-name, so a rename would go stale"
fi

# ---------------------------------------------------------------------------
heading "backup.conf is plain KEY=VALUE and says what it copies"

assert_ok "backup.conf parses as sh" busybox sh -n "${REPO}/mainline/phase2/backup.conf"
for v in BACKUP_IMAGE_NAME BACKUP_IMAGE_FILE BACKUP_INITRAMFS_FILE \
	BACKUP_HWCFG_GATE BACKUP_HWCFG_CONF BACKUP_RAM_GATE \
	BACKUP_EXPECT_SYSPARTTYPE BACKUP_EXPECT_P1_START BACKUP_EXPECT_P1_SECTORS \
	BACKUP_EXPECT_P2_START BACKUP_EXPECT_P2_SECTORS BACKUP_EXPECT_P3_START \
	BACKUP_P3_TYPES BACKUP_SUBDIR BACKUP_HEAD_FILE BACKUP_P1_FILE \
	BACKUP_P2_FILE BACKUP_SUMS_FILE BACKUP_README_FILE \
	BACKUP_FIRMWARE_HARVEST BACKUP_FREE_KIB_REQUIRED BACKUP_ROOTFS_MOUNT \
	BACKUP_MOUNT_OPTIONS BACKUP_REPORT BACKUP_REPORT_SUFFIX \
	BACKUP_DRAW_ROW_FIRST BACKUP_DRAW_ROW_STEP BACKUP_FB_WAIT_SECONDS \
	BACKUP_RAMDISK_ADDR BACKUP_CEILING BACKUP_RAMDISK_COMPRESSION \
	BACKUP_CMDLINE; do
	if [ -n "${!v:-}" ]; then
		pass "backup.conf defines ${v}=${!v}"
	else
		fail "backup.conf does not define ${v}"
	fi
done

assert_eq "the ceiling is the address U-Boot is linked for" \
	"$((FASTBOOT_UBOOT_TEXT_BASE))" "$((BACKUP_CEILING))"
assert_eq "the ramdisk goes where the one flown RAM-boot payload put its own" \
	"$((0x84000000))" "$((BACKUP_RAMDISK_ADDR))"
assert_not_contains "the command line names no root=, because an initramfs boot never looks at one" \
	"${BACKUP_CMDLINE}" "root="

# THE GEOMETRY. The card is the authority at run time; these are the
# cross-check, and they are what docs/boot-chain.md section 7 measured on the
# development unit and the field re-read on 2026-08-31.
assert_eq "p1 starts at the measured sector" "49152" "${BACKUP_EXPECT_P1_START}"
assert_eq "p1 is the measured length" "524289" "${BACKUP_EXPECT_P1_SECTORS}"
assert_eq "p2 starts at the measured sector" "573441" "${BACKUP_EXPECT_P2_START}"
assert_eq "p2 is the measured length" "786433" "${BACKUP_EXPECT_P2_SECTORS}"
assert_eq "p3 starts at the measured sector" "1359874" "${BACKUP_EXPECT_P3_START}"
boot_chain="${REPO}/docs/boot-chain.md"
if [ -f "${boot_chain}" ]; then
	for n in "${BACKUP_EXPECT_P1_START}" "${BACKUP_EXPECT_P1_SECTORS}" \
		"${BACKUP_EXPECT_P2_START}" "${BACKUP_EXPECT_P3_START}"; do
		if grep -q "${n}" "${boot_chain}"; then
			pass "docs/boot-chain.md still says ${n}"
		else
			fail "backup.conf expects ${n} and docs/boot-chain.md does not mention it"
		fi
	done
fi

# The head region is everything in front of p1, and the arithmetic that makes
# it 24 MiB is the only place the three sizes come from.
head_mib=$((BACKUP_EXPECT_P1_START / 2048))
p1_mib=$((BACKUP_EXPECT_P1_SECTORS / 2048))
p2_mib=$((BACKUP_EXPECT_P2_SECTORS / 2048))
assert_eq "the head region is 24 MiB" "24" "${head_mib}"
assert_eq "the system is 256 MiB" "256" "${p1_mib}"
assert_eq "the recovery is 384 MiB" "384" "${p2_mib}"

# FAT32 holds no file over 4 GiB, and the largest of the three is p2. Asserted
# rather than assumed, because a device with a bigger recovery partition would
# be a copy that stops at 4 GiB with no explanation.
p2_bytes=$((BACKUP_EXPECT_P2_SECTORS * 512))
if [ "${p2_bytes}" -lt $((4 * 1024 * 1024 * 1024)) ]; then
	pass "the largest file the payload writes is ${p2_bytes} bytes, inside the FAT32 limit"
else
	fail "the largest file the payload writes is ${p2_bytes} bytes, which FAT32 cannot hold"
fi

# The room it insists on is more than what it writes. A payload that filled a
# reader's card and then stopped would be worse than one that never started.
total_kib=$(((BACKUP_EXPECT_P1_START + BACKUP_EXPECT_P1_SECTORS + BACKUP_EXPECT_P2_SECTORS) / 2))
if [ "${BACKUP_FREE_KIB_REQUIRED}" -gt "${total_kib}" ]; then
	pass "it asks for ${BACKUP_FREE_KIB_REQUIRED} KiB free and writes ${total_kib} KiB"
else
	fail "it asks for ${BACKUP_FREE_KIB_REQUIRED} KiB free and writes ${total_kib} KiB, which is more"
fi

# ---------------------------------------------------------------------------
heading "driven: the RAM-boot gate, against both measured command lines"

gate="${payload}/ram-boot-gate"

# The fastboot RAM boot's own command line, read off the wire on 2026-08-30
# and recorded in docs/kernel-boot-experiments.md section 15. No root=.
printf 'console=ttymxc0,115200 rootwait rw no_console_suspend androidboot.serialno=0b31c9d75d5d5d60 hwcfg_p=0x9ffffe00 hwcfg_sz=110 mem=509M boot_port=1\n' \
	>"${work}/cmdline-ram.txt"
# The stock card boot's, out of backups/recon/dmesg.txt. root= and all.
printf 'console=ttymxc0,115200 rootwait rw no_console_suspend hwcfg_p=0x9ffffe00 mem=509M boot_port=1 rootfstype=ext4 root=/dev/mmcblk0p1 quiet\n' \
	>"${work}/cmdline-card.txt"
printf 'rootfs / rootfs rw 0 0\nproc /proc proc rw 0 0\n' >"${work}/mounts-ram.txt"
printf '/dev/root / ext4 rw,relatime 0 0\n' >"${work}/mounts-card.txt"

if busybox sh "${gate}" --cmdline "${work}/cmdline-ram.txt" \
	--mounts "${work}/mounts-ram.txt" >"${work}/gate.out" 2>&1; then
	pass "on the measured fastboot command line, with rootfs on /, the gate passes"
else
	fail "the gate refused the boot this payload is written for: $(cat "${work}/gate.out")"
fi

busybox sh "${gate}" --cmdline "${work}/cmdline-card.txt" \
	--mounts "${work}/mounts-ram.txt" >"${work}/gate.out" 2>&1
if [ "$?" = "1" ]; then
	pass "on the stock card boot's command line, it refuses"
else
	fail "the gate passed a command line that names a root filesystem"
fi
assert_contains "and says which word decided it" "$(cat "${work}/gate.out")" \
	"root=/dev/mmcblk0p1"

busybox sh "${gate}" --cmdline "${work}/cmdline-ram.txt" \
	--mounts "${work}/mounts-card.txt" >"${work}/gate.out" 2>&1
if [ "$?" = "1" ]; then
	pass "with a device node mounted on /, it refuses whatever the command line said"
else
	fail "the gate passed a session whose root filesystem is on the card"
fi

busybox sh "${gate}" --cmdline "${work}/absent.txt" \
	--mounts "${work}/mounts-ram.txt" >"${work}/gate.out" 2>&1
if [ "$?" = "2" ]; then
	pass "and an unreadable command line is 'could not read', not 'passed'"
else
	fail "the gate answered something other than 2 on a file it could not read"
fi

# ---------------------------------------------------------------------------
heading "the write list, checked against the scripts that run"

backup_src="$(cat "${payload}/libra2-backup")"
scripts=("${payload}/libra2-backup" "${payload}/init" "${payload}/ram-boot-gate")

hits="$(grep -nE 'mkfs|mkswap|swapon|swapoff' "${scripts[@]}" || true)"
if [ -z "${hits}" ]; then
	pass "nothing in this payload makes a filesystem or touches swap"
else
	fail "a script this payload runs makes a filesystem or touches swap: ${hits}"
fi

# THE ONE THAT MATTERS. Every dd that writes goes to a named temporary file,
# and there is no write to a device node anywhere.
# shellcheck disable=SC2016  # the patterns are literal text, not expansions
allowed='of="\$\{rp_mbr\}"|of="\$\{cs_tmp\}"'
hits="$(grep -n 'of=' "${scripts[@]}" | grep -vE "${allowed}" || true)"
if [ -z "${hits}" ]; then
	pass "every dd that writes goes to a named temporary file"
else
	fail "a dd in this payload writes somewhere else: ${hits}"
fi
# shellcheck disable=SC2016  # the assignments as written
for assign in 'rp_mbr="${work}/' 'cs_tmp="${work}/'; do
	assert_contains "and ${assign}...} is a file under /tmp" "${backup_src}" "${assign}"
done
hits="$(grep -n 'of=/dev/\|of="/dev/' "${scripts[@]}" || true)"
if [ -z "${hits}" ]; then
	pass "and no dd anywhere names a device node as its output"
else
	fail "a dd writes to a device node: ${hits}"
fi

hits="$(grep -nE '>>?[[:space:]]*"?/dev/(mmcblk|sd)' "${scripts[@]}" || true)"
if [ -z "${hits}" ]; then
	pass "nothing redirects output into a storage device node"
else
	fail "a script redirects into a storage device node: ${hits}"
fi

# tee is how the copy is written, so it gets a check of its own.
# shellcheck disable=SC2016  # the call as written
tees="$(grep -n 'tee ' "${scripts[@]}" | grep -v 'tee "${cp_dest}"' || true)"
if [ -z "${tees}" ]; then
	pass "the only tee in this payload is the one that writes the copy"
else
	fail "there is another tee in this payload: ${tees}"
fi

# Every redirection in the copier goes to the folder it made, the report, a
# temporary file, the one /proc knob it uses, or the one sysfs knob round 18c
# added: the frontlight, raised before the page that asks the reader to hold
# the power button, because on E Ink nothing goes dark and the light going out
# is the only cue this hardware gives. It is not storage and it leaves nothing
# behind.
bad="$(grep -nE '(^|[^0-9])>>?[[:space:]]*"' "${payload}/libra2-backup" |
	grep -vE '>>?"\$\{(BACKUP_REPORT|folder|hf_dir|work)\}' |
	grep -vE '>>?"\$\{FRONTLIGHT_COOL_NODE\}"' |
	grep -vE '^[0-9]+:[[:space:]]*#' || true)"
if [ -z "${bad}" ]; then
	pass "every redirection goes to the backup folder, the log, a temporary file or the frontlight"
else
	fail "a redirection goes somewhere unlisted: ${bad}"
fi

# THE FRONTLIGHT IS THE COOL CHANNEL, AND IT IS NAMED IN TWO PLACES, so the
# two are held to each other here. S20libra2-display addresses the channel by
# name and never by enumeration order, at length and for a stated reason; this
# payload cannot source an init script, so it writes the same name down and
# this is what stops the two drifting into a payload that raises the warm
# channel and tells the reader to watch the light.
s20="${shipped}/etc/init.d/S20libra2-display"
s20_cool="$(sed -n 's/^FRONTLIGHT_COOL=\(.*\)$/\1/p' "${s20}" | head -1)"
if [ -n "${s20_cool}" ]; then
	assert_contains "the copier raises the same cool channel the display bring-up names (${s20_cool})" \
		"${backup_src}" "FRONTLIGHT_COOL_NODE=/sys/class/backlight/${s20_cool}/brightness"
else
	fail "S20libra2-display no longer names FRONTLIGHT_COOL, so nothing holds the copier's node to it"
fi
assert_contains "and it raises it before the page that asks for the hold" \
	"${backup_src}" 'frontlight_up'

# The one power off, and there is exactly one. Nothing else in this payload
# may bring the device down: the copier is the only script that knows the card
# is unmounted and the whole run is on it.
offs="$(grep -nE '(^|[;&|[:space:]])poweroff([[:space:]]|$)' "${scripts[@]}" |
	grep -vE ':[0-9]+:[[:space:]]*#' || true)"
stray="$(printf '%s\n' "${offs}" | grep -v '^$' | grep -v '/libra2-backup:' || true)"
if [ -z "${stray}" ]; then
	pass "the copier is the only script in this payload that powers the device off"
else
	fail "another script powers the device off: ${stray}"
fi
off_calls="$(grep -cE '^poweroff -f$' "${payload}/libra2-backup" || true)"
if [ "${off_calls}" = "1" ]; then
	pass "and it does it once, with poweroff -f, because PID 1 here is /init and not busybox init"
else
	fail "the copier has ${off_calls} 'poweroff -f' calls and there may be exactly one"
fi
if [ "$(tail -n 1 "${payload}/libra2-backup")" = "poweroff -f" ]; then
	pass "and it is the last line in the file: nothing runs after the power off"
else
	fail "the last line of libra2-backup is not 'poweroff -f'"
fi
reboots="$(grep -nE '(^|[;&|[:space:]])(reboot|halt)([[:space:]]|$)' "${scripts[@]}" |
	grep -vE ':[0-9]+:[[:space:]]*#' | grep -v 'power-cycle' || true)"
if [ -z "${reboots}" ]; then
	pass "and nothing in this payload restarts the device, which is still the rule"
else
	fail "a script in this payload restarts the device: ${reboots}"
fi

# The two mounts, and the system one is READ ONLY: it is the partition the
# install is about to overwrite and this payload only reads two files off it.
# shellcheck disable=SC2016  # the mounts as written, matched literally
for verb in 'mount -t vfat -o "${BACKUP_MOUNT_OPTIONS}" "${LOG_PART}"' \
	'mount -t ext4 -o ro "${part1}"'; do
	assert_contains "the copier's mounts are the two backup.conf names" \
		"${backup_src}" "${verb}"
done
bad="$(grep -n 'mount -t ext4' "${payload}/libra2-backup" | grep -v '\-o ro' || true)"
if [ -z "${bad}" ]; then
	pass "and the system partition is never mounted writable"
else
	fail "the system partition is mounted writable somewhere: ${bad}"
fi
umounts="$(grep -c 'umount' "${payload}/libra2-backup" || true)"
if [ "${umounts}" -ge 2 ]; then
	pass "and both mounts are unmounted again"
else
	fail "the copier mounts two card partitions and unmounts ${umounts}"
fi

hits="$(grep -nE '(^|[;&|[:space:]])mount[[:space:]]' "${payload}/init" |
	grep -E 'mmcblk|LOG_PART|part1' | grep -vE ':[0-9]+:[[:space:]]*#' || true)"
if [ -z "${hits}" ]; then
	pass "/init mounts no card partition at all"
else
	fail "/init mounts a card partition: ${hits}"
fi

# ---------------------------------------------------------------------------
heading "only fbink flags somebody has watched work on hardware"

VERIFIED_FLAGS="cmyb"
# shellcheck disable=SC2001  # a regex sed handles it
calls="$(sed 's/#.*//' "${payload}/libra2-backup" |
	grep -oE '\bfbink [^|;&"]*' | sed 's/[[:space:]]*$//')"

# ROUND 18c: ONE CALL THAT IS NOT A DRAW, AND IT IS HELD TO A DIFFERENT RULE.
#
# The policy this section enforces exists because FBInk parses every short
# option it was ever built to have and fails LATER, inside the handler, at run
# time: an unverified drawing flag is a blank panel that says nothing about
# why. -e is not a drawing flag. It prints FBInk's own state on stdout, writes
# no pixels, and is how the payload asks how wide a row is instead of guessing
# and folding sentences to the wrong width. A failed -e costs the payload
# nothing: it says so and folds at its own floor.
#
# So it is allowed, and it is fenced: exactly one such call, it is the
# geometry read, and every other fbink call in the payload is a draw whose
# flags are in the verified set.
queries=""
draws=""
while IFS= read -r fbink_call; do
	[ -n "${fbink_call}" ] || continue
	case "${fbink_call}" in
	'fbink -e' | 'fbink -e '*) queries="${queries}${fbink_call}|" ;;
	*) draws="${draws}${fbink_call}|" ;;
	esac
done <<EOF
${calls}
EOF
query_count="$(printf '%s' "${queries}" | tr -cd '|' | wc -c | tr -d ' ')"
if [ "${query_count}" = "1" ]; then
	pass "the copier asks fbink for its own geometry exactly once, and that call draws nothing"
else
	fail "the copier makes ${query_count} non-drawing fbink calls and there may be exactly one: the geometry read that tells it how wide a row is"
fi
assert_contains "and the answer is read for the number fbink's own line breaker uses" \
	"${backup_src}" 'MAXCOLS='

calls="$(printf '%s' "${draws}" | tr '|' '\n')"
if [ -z "${calls}" ]; then
	fail "the copier draws nothing at all, so the reader is told nothing on the glass"
else
	flags="$(printf '%s\n' "${calls}" | grep -oE ' -[a-zA-Z]+' | tr -d ' -' | tr -d '\n')"
	bad=""
	i=0
	while [ "${i}" -lt "${#flags}" ]; do
		f="${flags:${i}:1}"
		case "${VERIFIED_FLAGS}" in
		*"${f}"*) ;;
		*) bad="${bad}${f}" ;;
		esac
		i=$((i + 1))
	done
	if [ -z "${bad}" ]; then
		pass "every fbink flag the copier uses is in the verified set (${flags})"
	else
		fail "the copier uses fbink flags nobody has watched work: -${bad}"
	fi
fi

# ---------------------------------------------------------------------------
heading "the sentences are folded at words before fbink sees them"

# WHY THIS SECTION EXISTS. Build 300 ran the whole pass on the dev unit and
# every long sentence on the glass was broken mid-word: "memory ca / rd.",
# "copied and chec / ked.", "screen goes dar / k.", "an / d keep holding".
# fbink breaks a string that does not fit BY CHARACTER, so the payload folds
# its own sentences at spaces first and draws each folded row itself.
#
# THE COLUMN COUNT IS 51 AND IT IS NOT A GUESS. It is fbink's own arithmetic
# for a centred draw (fbink.c, "available_cols"): MAXCOLS, which is
# viewWidth / FONTW = 1264 / 24 = 52 on this panel, less the one column a
# centred draw keeps as left padding. 51 is exactly where the photograph
# breaks, on all four of the sentences long enough to prove it. The payload
# reads the same number off fbink -e at run time rather than carrying it.
GLASS_COLUMNS=51
# And the page is 35 rows: 1680 px on the panel's long side over a 48 px cell.
GLASS_ROWS=35

for fn in glass_measure glass_fold; do
	assert_contains "the copier carries ${fn}" "${backup_src}" "${fn}() {"
done
# shellcheck disable=SC2016  # the call as written, matched literally
assert_contains "and every sentence the reader is shown goes through the fold" \
	"${backup_src}" 'glass_text="$(glass_fold "$*")"'
# shellcheck disable=SC2016  # likewise
assert_contains "and each folded row is a draw of its own, a row further down" \
	"${backup_src}" 'fbink -b -m -y "${draw_row}" "${glass_line}"'
# shellcheck disable=SC2016  # the call as written, matched literally
assert_contains "and the width comes off fbink rather than out of this file" \
	"${backup_src}" 'gm_state="$(fbink -e'
# shellcheck disable=SC2016  # the arithmetic as written
assert_contains "and the centred draw's own padding is taken off it" \
	"${backup_src}" 'gm_cols=$((gm_cols - 1))'

# THE TWO PAYLOADS CARRY THE SAME FOLD, byte for byte, and this is what keeps
# the copy honest. There is no library on either payload, they are built into
# separate images out of separate directories, and a shell function copied is
# allowed here on exactly the terms this payload's own stream_slot already
# states. What is not allowed is the two drifting.
finish_payload="${REPO}/mainline/phase2/finish/libra2-finish"
for fn in glass_measure glass_fold; do
	sed -n "/^${fn}() {$/,/^}$/p" "${payload}/libra2-backup" >"${work}/${fn}.backup"
	sed -n "/^${fn}() {$/,/^}$/p" "${finish_payload}" >"${work}/${fn}.finish"
	if [ ! -s "${work}/${fn}.backup" ] || [ ! -s "${work}/${fn}.finish" ]; then
		fail "${fn} could not be read out of both payloads"
	elif cmp -s "${work}/${fn}.backup" "${work}/${fn}.finish"; then
		pass "${fn} is the same in both payloads, line for line"
	else
		fail "${fn} has drifted between the backup pass and the finisher:
$(diff "${work}/${fn}.backup" "${work}/${fn}.finish" | head -20)"
	fi
done

# The fold itself, driven. The function is lifted out of the payload and run
# under the shell the device runs it under, at the width the device measured.
fold_sh="${work}/fold.sh"
# shellcheck disable=SC2016  # the harness is written for the shell it runs in
{
	echo '#!/bin/sh'
	echo 'set -u'
	echo 'glass_cols="$1"'
	sed -n '/^glass_fold() {$/,/^}$/p' "${payload}/libra2-backup"
	echo 'glass_fold "$2"'
} >"${fold_sh}"
if grep -q 'gf_row=""' "${fold_sh}"; then
	pass "the fold was lifted out of the payload itself, not written again here"
else
	fail "glass_fold could not be read out of ${payload}/libra2-backup"
fi

fold() { busybox sh "${fold_sh}" "$1" "$2"; }

# The four sentences the photograph broke, plus the two the ending added.
folded_bad=""
for sentence in \
	"Making a copy of this device onto its own memory card." \
	"The part that starts this device is copied and checked. (24 MiB in 4 s)" \
	"Kobo's own restore copy is copied and checked. (384 MiB in 69 s)" \
	"This device has already been changed once, so there was nothing to save for Bluetooth." \
	"Then hold the top page button, press power once, and keep holding that button for ten seconds." \
	"Now hold the power button until this page says Powered off." \
	"Unplug the cable, wait a few seconds, and plug it back in." \
	"Then hold the TOP page button, press power once briefly, and keep holding the top button for fifteen seconds." \
	"Then go back to the page on your computer."; do
	rows="$(fold "${GLASS_COLUMNS}" "${sentence}")"
	while IFS= read -r row; do
		[ -n "${row}" ] || continue
		if [ "${#row}" -gt "${GLASS_COLUMNS}" ]; then
			folded_bad="${folded_bad}
  ${#row} characters on one row: ${row}"
		fi
	done <<EOF
${rows}
EOF
	# Rejoined with single spaces it has to be the sentence again. That is
	# both halves of the claim at once: no word was broken where it could
	# have wrapped, and no word was dropped on the way.
	rejoined="$(printf '%s' "${rows}" | tr '\n' ' ')"
	rejoined="${rejoined% }"
	if [ "${rejoined}" != "${sentence}" ]; then
		folded_bad="${folded_bad}
  a word was broken or lost: ${rejoined}"
	fi
done
if [ -z "${folded_bad}" ]; then
	pass "every sentence the photograph broke folds to whole words inside ${GLASS_COLUMNS} columns"
else
	fail "the fold is not folding at words:${folded_bad}"
fi

# A word longer than the row is the one case where breaking it is the honest
# answer, and it may still not be lost.
long_word="AAAAAAAAAABBBBBBBBBBCCCCCCCCCCDDDDDDDDDDEEEEEEEEEEFFFFFFFFFF"
rows="$(fold "${GLASS_COLUMNS}" "${long_word}")"
joined="$(printf '%s' "${rows}" | tr -d '\n')"
too_wide=0
while IFS= read -r row; do
	[ -n "${row}" ] || continue
	[ "${#row}" -le "${GLASS_COLUMNS}" ] || too_wide=1
done <<EOF
${rows}
EOF
if [ "${joined}" = "${long_word}" ] && [ "${too_wide}" = "0" ]; then
	pass "and a ${#long_word}-character word is broken across rows rather than lost"
else
	fail "a word longer than a row came back as '${joined}'"
fi

# THE ROWS THIS PAGE BUDGETS, COUNTED. Folding buys whole words at the price
# of rows, so the longest run this payload can print has to be counted against
# the panel rather than hoped about. The run below is the success path with
# the longest of the Bluetooth sentences in it, in the order it is printed.
draw_row="${BACKUP_DRAW_ROW_FIRST}"
draw_row=$((draw_row + BACKUP_DRAW_ROW_STEP)) # the banner, and the row of air after it
run_rows=0
for sentence in \
	"Making a copy of this device onto its own memory card." \
	"This takes a few minutes. Do not unplug the cable." \
	"The part that starts this device is copied and checked. (24 MiB in 4 s)" \
	"The Kobo system is copied and checked. (256 MiB in 47 s)" \
	"Kobo's own restore copy is copied and checked. (384 MiB in 69 s)" \
	"This device has already been changed once, so there was nothing to save for Bluetooth." \
	"Backup complete." \
	"It is on this device, in the folder named backup." \
	"Now hold the power button until this page says Powered off."; do
	n="$(fold "${GLASS_COLUMNS}" "${sentence}" | grep -c . || true)"
	run_rows=$((run_rows + n))
	draw_row=$((draw_row + n + BACKUP_DRAW_ROW_STEP - 1))
done
last_row=$((draw_row - BACKUP_DRAW_ROW_STEP))
if [ "${last_row}" -lt "${GLASS_ROWS}" ]; then
	pass "the longest page is ${run_rows} folded rows and ends on row ${last_row} of ${GLASS_ROWS}"
else
	fail "the longest page ends on row ${last_row} and the panel has ${GLASS_ROWS}: fbink would wrap it back to the top"
fi

# ---------------------------------------------------------------------------
heading "the words a reader gets"

assert_contains "the verdict is the one the round asked for" \
	"${backup_src}" 'line "Backup complete."'
assert_contains "and it says where the copy is" \
	"${backup_src}" 'line "It is on this device, in the folder named backup."'
# ROUND 18c: THE ENDING, IN THE ORDER THE READER MEETS IT.
#
# Nothing on an E Ink panel goes dark, so the old sentence described something
# this hardware never does. The hold ends in a page that says Powered off
# because that is what stock writes on the glass, and a reader who has just
# handed their device to a web page is owed the same confirmation.
#
# THE FOUR LINES OF THAT PAGE ARE A BENCH RESULT AND NOT A PREFERENCE. On the
# dev unit, build 300, 2026-09-03: holding the TOP button through the
# charger's automatic restart boots the installed system, not the bootloader;
# the sequence with the cable out does not reach fastboot at all; and the way
# that works, watched working in 51 s, is power off, unplug, wait, plug back
# in, hold the top button, press power once BRIEFLY and keep holding for
# fifteen seconds. Briefly, because the bootloader keeps fastboot open for
# thirty seconds only while the power key is not held.
assert_contains "the hold has a page to wait for" \
	"${backup_src}" 'line "Now hold the power button until this page says Powered off."'
assert_contains "and the page the reader waits for is drawn" \
	"${backup_src}" 'line "Powered off."'
assert_contains "and the cable goes out and back in, which is the only way back into fastboot" \
	"${backup_src}" 'line "Unplug the cable, wait a few seconds, and plug it back in."'
assert_contains "and the button sequence, with the brief press and the fifteen seconds" \
	"${backup_src}" 'line "Then hold the TOP page button, press power once briefly, and keep holding the top button for fifteen seconds."'
assert_contains "and where to go afterwards" \
	"${backup_src}" 'line "Then go back to the page on your computer."'
# The sentence is gone from every line the reader is shown. The prose above
# it explains why it went, so the check is against the lines and not against
# the file.
shown="$(grep -n 'line "' "${payload}/libra2-backup" | grep -v ':[0-9]*:[[:space:]]*#' || true)"
assert_not_contains "and nothing tells a reader to watch an E Ink screen go dark" \
	"${shown}" 'the screen goes dark'
assert_contains "a card with no room is refused in words a reader can act on" \
	"${backup_src}" 'line "There is not enough room on this device to keep a copy."'
assert_contains "and a card laid out some other way as well" \
	"${backup_src}" 'line "This device does not lay its storage out the way this installer expects."'

# The product's name may not be in any of it: it is read at run time out of
# the one file that holds it, which tests/36 enforces repository wide.
name_file="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"
if [ -f "${name_file}" ]; then
	product="$(tr -d '\r\n' <"${name_file}")"
	strays="$(grep -rl --fixed-strings "${product}" "${payload}" \
		"${REPO}/scripts/in-container/build-backup-image.sh" \
		"${REPO}/mainline/phase2/backup.conf" 2>/dev/null || true)"
	if [ -z "${strays}" ]; then
		pass "the product's name is written down nowhere in this payload"
	else
		fail "the product's name is in ${strays}, so a rename would go stale"
	fi
fi

# ---------------------------------------------------------------------------
heading "no line this payload can put on the glass talks like an engineer"

# The round 7e guard, the same word list tests/79 holds the updater to and
# tests/82 holds the finisher to. The register question is identical: these
# sentences are read by somebody who has just handed their reader to a web
# page and has not yet agreed to anything being written.
guard_out="${work}/register.txt"
python3 - "${payload}/libra2-backup" "${payload}/init" >"${guard_out}" 2>&1 <<'PYEOF'
import re
import sys

BANNED = [
    "tmpfs", "sha256", "minisign", "sector", "dtb", "p1", "mmcblk",
    "applet", "stage 2", "busybox", "manifest", "URL", "initramfs",
    "partition", "md5",
]

bad = []
checked = 0
for path in sys.argv[1:]:
    lines = open(path, encoding="utf-8").read().splitlines()
    for n, raw in enumerate(lines, 1):
        if raw.lstrip().startswith("#"):
            continue
        m = re.search(r'\bline "', raw)
        if not m:
            continue
        checked += 1
        stripped = raw.rstrip()
        if not (stripped.endswith('"') or stripped.endswith('" ;;')):
            bad.append("%s:%d: this line runs onto the next one: %s"
                       % (path, n, stripped))
            continue
        msg = raw[raw.index('"', m.end() - 1) + 1:stripped.rindex('"')]
        # A variable name is not a word the reader sees, and neither is a
        # command substitution. The brackets are where the detail belongs.
        msg = re.sub(r"\$\{[^}]*\}", " ", msg)
        msg = re.sub(r"\$\([^)]*\)", " ", msg)
        msg = re.sub(r"\([^)]*\)", " ", msg)
        low = msg.lower()
        words = [w for w in re.split(r"[^a-z0-9]+", low) if w]
        for banned in BANNED:
            b = banned.lower()
            hit = b in low if " " in b else b in words
            if hit:
                bad.append("%s:%d: %r outside the brackets in %r"
                           % (path, n, banned, msg))

print("checked %d" % checked)
for b in bad:
    print(b)
sys.exit(1 if bad else 0)
PYEOF
guard_status=$?
guard_checked="$(sed -n 's/^checked \([0-9]*\)$/\1/p' "${guard_out}")"
if [ -n "${guard_checked}" ] && [ "${guard_checked}" -ge 15 ]; then
	pass "the guard read ${guard_checked} lines the reader can be shown"
else
	fail "the guard found only ${guard_checked:-0} of them: it is not seeing the payload"
fi
if [ "${guard_status}" = "0" ]; then
	pass "and not one of them uses a developer's word outside the brackets"
else
	fail "these lines reach the glass and talk to a developer:
$(sed -n '2,$p' "${guard_out}")"
fi

# ---------------------------------------------------------------------------
heading "driven: the whole copy, against a card this file builds"

# THE POINT OF THIS SECTION. "It copies the device" is not a claim that can be
# asserted about as text: a region read one sector short, a length taken from
# the wrong end, a tail dropped because it is not a whole mebibyte. So the
# copier is DRIVEN, in its bench mode, against a synthetic card. No device, no
# block device, no loop.
#
# The geometry is small and deliberately awkward: p1 is a whole mebibyte plus
# one sector, which exercises both halves of the reader, and p2 is half a
# mebibyte, which exercises the sector path alone. A copier that quietly
# rounded to a mebibyte would pass on a 256 MiB partition and fail here.

card="${work}/card.img"
part1="${work}/p1.img"
part2="${work}/p2.img"
dest="${work}/dest"
mkdir -p "${dest}"

BP1_START=2048
BP1_SECTORS=2049
BP2_START=4097
BP2_SECTORS=1025
BP3_START=5122

python3 - "${card}" "${part1}" "${part2}" <<PYEOF
import struct, random, sys

card, p1, p2 = sys.argv[1], sys.argv[2], sys.argv[3]
buf = bytearray(${BP1_START} * 512)
buf[512:512 + 19] = b"SN-N418000000000001"
off = 1024 * 512
buf[off:off + 10] = b"HW CONFIG "
buf[off + ${HWCONFIG_OFF_SYSPARTTYPE}] = ${BACKUP_EXPECT_SYSPARTTYPE}
random.seed(7)
buf[2 * 512:2 * 512 + 8192] = bytes(random.getrandbits(8) for _ in range(8192))


def entry(at, ptype, start, count):
    buf[at + 4] = ptype
    buf[at + 8:at + 12] = struct.pack("<I", start)
    buf[at + 12:at + 16] = struct.pack("<I", count)


entry(446, 0x83, ${BP1_START}, ${BP1_SECTORS})
entry(462, 0x83, ${BP2_START}, ${BP2_SECTORS})
entry(478, 0x0c, ${BP3_START}, 4096)
buf[510:512] = b"\x55\xaa"
open(card, "wb").write(bytes(buf))
random.seed(11)
open(p1, "wb").write(bytes(random.getrandbits(8) for _ in range(${BP1_SECTORS} * 512)))
random.seed(13)
open(p2, "wb").write(bytes(random.getrandbits(8) for _ in range(${BP2_SECTORS} * 512)))
PYEOF

cp "${card}" "${work}/card-pristine.img"
cp "${part1}" "${work}/p1-pristine.img"
cp "${part2}" "${work}/p2-pristine.img"

# The conf the payload reads, with this card's geometry in it and the report
# in the work directory. Everything else is the shipped file, so a constant
# that moved moves here too.
bench_conf="${work}/backup.conf"
sed -e "s|^BACKUP_EXPECT_P1_START=.*|BACKUP_EXPECT_P1_START=${BP1_START}|" \
	-e "s|^BACKUP_EXPECT_P1_SECTORS=.*|BACKUP_EXPECT_P1_SECTORS=${BP1_SECTORS}|" \
	-e "s|^BACKUP_EXPECT_P2_START=.*|BACKUP_EXPECT_P2_START=${BP2_START}|" \
	-e "s|^BACKUP_EXPECT_P2_SECTORS=.*|BACKUP_EXPECT_P2_SECTORS=${BP2_SECTORS}|" \
	-e "s|^BACKUP_EXPECT_P3_START=.*|BACKUP_EXPECT_P3_START=${BP3_START}|" \
	-e "s|^BACKUP_REPORT=.*|BACKUP_REPORT=${work}/report.txt|" \
	-e "s|^BACKUP_FREE_KIB_REQUIRED=.*|BACKUP_FREE_KIB_REQUIRED=1024|" \
	-e "s|^BACKUP_FIRMWARE_HARVEST=.*|BACKUP_FIRMWARE_HARVEST=${harvest}|" \
	"${REPO}/mainline/phase2/backup.conf" >"${bench_conf}"

run_backup() { # extra args
	busybox sh "${payload}/libra2-backup" --bench \
		--disk "${card}" --part1 "${part1}" --part2 "${part2}" \
		--dest "${dest}" --conf "${bench_conf}" --layout "${REPO}/layout.conf" \
		"$@" >"${work}/run.out" 2>"${work}/run.err"
}

mkdir -p "${work}/return-dest"
if run_backup --return-after-backup --dest "${work}/return-dest"; then
	pass "the single-session backup returns after verification"
else
	fail "the single-session backup refused: $(tail -n 5 "${work}/run.err")"
fi
return_out="$(cat "${work}/run.out")"
assert_contains "the return path keeps the cable connected" "${return_out}" \
	"Keep the cable connected. Returning to the installer."
if printf '%s' "${return_out}" | grep -q 'Now hold the power\|Unplug the cable'; then
	fail "the return path still asks for a power cycle"
else
	pass "the return path does not ask for a power cycle"
fi

if run_backup; then
	pass "against a card laid out the way it expects, the copier reports success"
else
	fail "the copier refused a card it was told to expect: $(tail -n 5 "${work}/run.err")"
fi
run_out="$(cat "${work}/run.out")"
assert_contains "and it says the head region is copied" "${run_out}" \
	"The part that starts this device is copied and checked."
assert_contains "and the system" "${run_out}" "The Kobo system is copied and checked."
assert_contains "and the recovery" "${run_out}" "Kobo's own restore copy is copied and checked."
assert_contains "and it ends with the sentence a reader acts on" "${run_out}" \
	"Backup complete."

folder="$(find "${dest}" -type d -name '*-SN-*' | head -1)"
if [ -n "${folder}" ]; then
	pass "the folder is named for the date and the device's own serial ($(basename "${folder}"))"
else
	fail "no folder named for a date and a serial was made under ${dest}"
fi

if [ -n "${folder}" ]; then
	# THE COPY ITSELF, byte for byte, which is the whole claim.
	head_expect="${work}/head-expect.img"
	dd if="${work}/card-pristine.img" of="${head_expect}" bs=512 \
		count="${BP1_START}" 2>/dev/null
	for pair in "${BACKUP_HEAD_FILE}:${head_expect}" \
		"${BACKUP_P1_FILE}:${work}/p1-pristine.img" \
		"${BACKUP_P2_FILE}:${work}/p2-pristine.img"; do
		name="${pair%%:*}"
		want="${pair##*:}"
		if cmp -s "${folder}/${name}" "${want}"; then
			pass "${name} is byte for byte what was on the card"
		else
			fail "${name} is not what was on the card"
		fi
	done

	assert_file "there is a checksum list beside them" "${folder}/${BACKUP_SUMS_FILE}"
	assert_file "and a note in plain words" "${folder}/${BACKUP_README_FILE}"
	if (cd "${folder}" && md5sum -c "${BACKUP_SUMS_FILE}" >/dev/null 2>&1); then
		pass "and md5sum -c reads the list and passes, which is what a reader will run"
	else
		fail "md5sum -c does not pass over the list the payload wrote"
	fi
	readme="$(cat "${folder}/${BACKUP_README_FILE}" 2>/dev/null || true)"
	assert_contains "the note says the copy is not needed to go back to Kobo" \
		"${readme}" "YOU DO NOT NEED ANY OF THIS TO GO BACK TO KOBO"
	assert_contains "and that it is still on the card it is a copy of" \
		"${readme}" "Copy this folder onto a computer as well"
	log_copy="$(find "${folder}" -name '*'"${BACKUP_REPORT_SUFFIX}" | head -1)"
	if [ -n "${log_copy}" ]; then
		pass "and a copy of the whole log is in the folder"
	else
		fail "no copy of the log was left in the folder"
	fi
fi

# NOTHING IT READ WAS WRITTEN. The three sources are compared with the copies
# this file kept before the run.
for pair in "${card}:${work}/card-pristine.img" \
	"${part1}:${work}/p1-pristine.img" \
	"${part2}:${work}/p2-pristine.img"; do
	live="${pair%%:*}"
	before="${pair##*:}"
	if cmp -s "${live}" "${before}"; then
		pass "$(basename "${live}") was not written to"
	else
		fail "$(basename "${live}") was modified by a payload that only reads it"
	fi
done

# A second run does not overwrite the first. A reader who runs the pass twice
# gets two folders, not one folder with half of each.
run_backup || true
folders="$(find "${dest}" -type d -name '*-SN-*' | wc -l | tr -d ' ')"
if [ "${folders}" = "2" ]; then
	pass "a second pass is put beside the first, not over it"
else
	fail "a second pass produced ${folders} folders where there should be two"
fi

# ---------------------------------------------------------------------------
heading "driven: the refusals, and each one writes nothing"

refusal_case() { # NAME SENTENCE
	rm -rf "${dest}"
	mkdir -p "${dest}"
	if run_backup; then
		fail "$1: the copier carried on"
	else
		pass "$1: it refuses"
	fi
	assert_contains "$1: and says so in words a reader can act on" \
		"$(cat "${work}/run.out")" "$2"
	left="$(find "${dest}" -type f | wc -l | tr -d ' ')"
	if [ "${left}" = "0" ]; then
		pass "$1: and wrote nothing at all"
	else
		fail "$1: it left ${left} files behind"
	fi
}

# A partition table that is not this device's.
python3 - "${card}" <<'PYEOF'
import struct, sys
data = bytearray(open(sys.argv[1], "rb").read())
data[446 + 8:446 + 12] = struct.pack("<I", 40960)
open(sys.argv[1], "wb").write(bytes(data))
PYEOF
refusal_case "a table this payload does not know" \
	"This device does not lay its storage out the way this installer expects."
cp "${work}/card-pristine.img" "${card}"

# The byte layout.conf's own header warns about: get it backwards and the
# recovery filesystem is what a restore would overwrite the system with.
python3 - "${card}" "${HWCONFIG_OFF_SYSPARTTYPE}" <<'PYEOF'
import sys
data = bytearray(open(sys.argv[1], "rb").read())
data[1024 * 512 + int(sys.argv[2])] = 1
open(sys.argv[1], "wb").write(bytes(data))
PYEOF
refusal_case "a device that labels its partitions the other way round" \
	"This device does not lay its storage out the way this installer expects."
cp "${work}/card-pristine.img" "${card}"

# No room. The number in the conf is raised past what any real filesystem
# under the test has free, which is the same refusal a full card produces.
sed -i "s|^BACKUP_FREE_KIB_REQUIRED=.*|BACKUP_FREE_KIB_REQUIRED=999999999999|" \
	"${bench_conf}"
refusal_case "a card with no room on it" \
	"There is not enough room on this device to keep a copy."
sed -i "s|^BACKUP_FREE_KIB_REQUIRED=.*|BACKUP_FREE_KIB_REQUIRED=1024|" \
	"${bench_conf}"

# A partition that ends before the table says it does. This is the failure a
# reader must not be told is a good backup.
rm -rf "${dest}"
mkdir -p "${dest}"
cp "${part1}" "${work}/p1-keep.img"
dd if="${work}/p1-keep.img" of="${part1}" bs=512 count=8 2>/dev/null
if run_backup; then
	fail "a partition shorter than the table says was copied and called complete"
else
	pass "a partition that ends early is refused"
fi
assert_contains "and it says the copy could not be saved rather than that it is done" \
	"$(cat "${work}/run.out")" "The Kobo system could not be saved."
assert_not_contains "and never says the backup is complete" \
	"$(cat "${work}/run.out")" "Backup complete."
cp "${work}/p1-keep.img" "${part1}"

# ---------------------------------------------------------------------------
heading "driven: the Bluetooth pair, and what happens when it cannot be taken"

rm -rf "${dest}"
mkdir -p "${dest}" "${work}/sys-kobo${BT_STOCK_FIRMWARE_DIR}" \
	"${work}/sys-ours/usr/share/libra2-linux"
printf 'a name\n' >"${work}/sys-ours/usr/share/libra2-linux/os-name"
dd if=/dev/urandom of="${work}/sys-kobo${BT_STOCK_FIRMWARE_DIR}/${BT_STOCK_FIRMWARE_FW}" \
	bs=1024 count=4 2>/dev/null
dd if=/dev/urandom of="${work}/sys-kobo${BT_STOCK_FIRMWARE_DIR}/${BT_STOCK_FIRMWARE_CONFIG}" \
	bs=33 count=1 2>/dev/null

# A blob nobody has looked at is refused by the harvest, and the backup itself
# still completes: the copy is the job, and the firmware is the bonus.
run_backup --system-root "${work}/sys-kobo" || true
out_text="$(cat "${work}/run.out")"
assert_contains "an unexamined firmware version is refused" "${out_text}" \
	"The two files Bluetooth needs could not be saved."
assert_contains "and the backup still completes" "${out_text}" "Backup complete."
assert_contains "and the refusal names the hash, in the log" \
	"$(cat "${work}/report.txt")" "which is not on the known-good list"

rm -rf "${dest}"
mkdir -p "${dest}"
run_backup --system-root "${work}/sys-ours" || true
assert_contains "a system that is already ours is said plainly, not treated as an error" \
	"$(cat "${work}/run.out")" \
	"This device has already been changed once, so there was nothing to save for Bluetooth."

# ---------------------------------------------------------------------------
heading "and the installed system picks that pair up"

s47="${shipped}/etc/init.d/S47libra2-bluetooth"
assert_file "S47libra2-bluetooth is in the tree" "${s47}"
s47_src="$(cat "${s47}")"

# The path is composed out of layout.conf on both sides, and the two sides
# have to compose the same one.
want_dir="${LOG_MOUNTPOINT}/${LOG_SUBDIR}/${BT_FIRMWARE_SUBDIR}/${BT_FIRMWARE_DIR##*/}"
# shellcheck disable=SC2016  # the line as S47 writes it, matched literally
assert_contains "S47 composes the directory the backup pass writes to" \
	"${s47_src}" 'BACKUP_FW_DIR="${LOG_MOUNTPOINT}/${LOG_SUBDIR}/${BT_FIRMWARE_SUBDIR}/${BT_FIRMWARE_DIR##*/}"'
assert_eq "which is ${want_dir}" "/mnt/onboard/libra2-linux/firmware/rtl_bt" "${want_dir}"
# The checksum file's name is the one thing written down twice.
assert_contains "and it looks for the checksum file backup.conf names" \
	"${s47_src}" "BACKUP_FW_SUMS=\"\${BACKUP_FW_DIR}/${BACKUP_SUMS_FILE}\""
assert_contains "it runs the pickup before it reads the switch" \
	"${s47_src}" "install_backup_firmware || true"

# Driven, in all four states, with the function lifted out of the script and
# pointed at a directory this file builds. A copy that happened on a bad
# checksum would be an unexamined blob in a radio's firmware loader.
drive="${work}/s47-drive.sh"
fwsrc="${work}/card/${LOG_SUBDIR}/${BT_FIRMWARE_SUBDIR}/rtl_bt"
fwdst="${work}/lib/firmware/rtl_bt"
mkdir -p "${fwsrc}" "${fwdst}"
dd if=/dev/urandom of="${fwsrc}/${BT_FIRMWARE_FW}" bs=1024 count=4 2>/dev/null
dd if=/dev/urandom of="${fwsrc}/${BT_FIRMWARE_CONFIG}" bs=33 count=1 2>/dev/null
(cd "${fwsrc}" && md5sum "${BT_FIRMWARE_FW}" "${BT_FIRMWARE_CONFIG}" \
	>"${BACKUP_SUMS_FILE}")

{
	echo "BT_FIRMWARE_DIR=${fwdst}"
	echo "BT_FIRMWARE_FW=${BT_FIRMWARE_FW}"
	echo "BT_FIRMWARE_CONFIG=${BT_FIRMWARE_CONFIG}"
	echo "BACKUP_FW_DIR=${fwsrc}"
	echo "BACKUP_FW_SUMS=${fwsrc}/${BACKUP_SUMS_FILE}"
	cat <<'STUB'
say() { printf 'S47: %s\n' "$*"; return 0; }
STUB
	sed -n '/^install_backup_firmware() {/,/^}$/p' "${s47}"
	echo 'install_backup_firmware'
} >"${drive}"

if busybox sh "${drive}" >"${work}/s47.out" 2>&1 &&
	cmp -s "${fwsrc}/${BT_FIRMWARE_FW}" "${fwdst}/${BT_FIRMWARE_FW}" &&
	cmp -s "${fwsrc}/${BT_FIRMWARE_CONFIG}" "${fwdst}/${BT_FIRMWARE_CONFIG}"; then
	pass "with the pair and a matching checksum on the card, both files are installed"
else
	fail "the pickup did not install the pair: $(cat "${work}/s47.out")"
fi
assert_contains "and it says so once, in the log" "$(cat "${work}/s47.out")" \
	"installed the pair the backup pass harvested"

# Already there wins, and says nothing: this runs on every boot.
if busybox sh "${drive}" >"${work}/s47.out" 2>&1 && [ ! -s "${work}/s47.out" ]; then
	pass "on the next boot it copies nothing and says nothing"
else
	fail "the pickup is not quiet once the files are in place: $(cat "${work}/s47.out")"
fi

rm -f "${fwdst}"/*
printf 'x' >>"${fwsrc}/${BT_FIRMWARE_FW}"
if busybox sh "${drive}" >"${work}/s47.out" 2>&1; then
	fail "a file that does not match its checksum was installed anyway"
else
	pass "a file that does not match its checksum is refused"
fi
left="$(find "${fwdst}" -type f | wc -l | tr -d ' ')"
if [ "${left}" = "0" ]; then
	pass "and nothing was copied into the firmware directory"
else
	fail "${left} files were copied despite the mismatch"
fi

rm -f "${fwsrc}/${BACKUP_SUMS_FILE}"
if busybox sh "${drive}" >"${work}/s47.out" 2>&1; then
	fail "the pair was installed with no checksum file at all"
else
	pass "and with no checksum file, nothing is installed"
fi
assert_contains "and it says why" "$(cat "${work}/s47.out")" \
	"an unchecked firmware blob is not installed here"

# ---------------------------------------------------------------------------
heading "driven: the ending, on a stub of the key the reader's hold arrives on"

# WHAT THIS DRIVES. The pass now ends the way stock Kobo does: the reader
# unplugs the cable and holds the power button, the PMIC classifies the hold
# as its MID PUSH about four seconds in and reports KEY_POWER2 (356), and the
# payload answers it with a page that says Powered off and a clean power off
# with the card unmounted. None of that can be asserted about as text, so the
# key is stubbed and the whole ending is run.
#
# The stub answers keywait at once, which is a reader who was already holding
# the button. It also records what it was asked, because "waits for the mid
# push" and "waits for whatever key it was given" are different claims.
stubs="${work}/stubs"
mkdir -p "${stubs}"
stub_log="${work}/stub.log"
: >"${stub_log}"
cat >"${stubs}/libra2-input" <<'STUBEOF'
#!/bin/sh
case "$1" in
find)
	printf 'find %s\n' "$2" >>"${LIBRA2_STUB_LOG}"
	printf '%s\n' "/dev/input/event-stub"
	;;
keywait)
	printf 'keywait %s %s\n' "$2" "$3" >>"${LIBRA2_STUB_LOG}"
	printf 'key %s press\n' "$3"
	;;
esac
exit 0
STUBEOF
chmod +x "${stubs}/libra2-input"

rm -rf "${dest}"
mkdir -p "${dest}"
if LIBRA2_STUB_LOG="${stub_log}" PATH="${stubs}:${PATH}" run_backup; then
	pass "with the key answered, the pass runs to its end and stops"
else
	fail "the pass did not finish with the key stubbed: $(tail -n 5 "${work}/run.err")"
fi
ending="$(cat "${work}/run.out")"
transcript="$(cat "${work}/run.err")"

assert_contains "it looked for the power key by capability, not by node number" \
	"$(cat "${stub_log}")" "find powerkey"
assert_contains "and it waited on the chip's mid push, key 356" \
	"$(cat "${stub_log}")" "keywait /dev/input/event-stub 356"

# The order is the claim: the page that says Powered off is drawn AFTER the
# key, not printed alongside the sentence that asks for the hold. The report
# is one transcript in the order the payload wrote it, so reading it back in
# order is reading the order the reader met.
order="$(grep -n 'this page says Powered off\|the chip reported its mid push\|^Powered off\.$\|^Unplug the cable, wait a few seconds' "${work}/report.txt" |
	cut -d: -f1 | tr '\n' ' ')"
# shellcheck disable=SC2086  # the split into four line numbers is the point
set -- ${order}
if [ "$#" -eq 4 ] && [ "$1" -lt "$2" ] && [ "$2" -lt "$3" ] && [ "$3" -lt "$4" ]; then
	pass "the hold is asked for, then the key arrives, then the Powered off page is drawn"
else
	fail "the ending is out of order (lines ${order:-none}): the Powered off page has to come after the key"
fi
assert_contains "and the last page starts over rather than adding to the first" \
	"${backup_src}" 'new_page
line "Powered off."'
assert_contains "the last page carries the cable out and back in" \
	"${ending}" "Unplug the cable, wait a few seconds, and plug it back in."
assert_contains "and the button sequence, with the brief press and the fifteen seconds" \
	"${ending}" "Then hold the TOP page button, press power once briefly, and keep holding the top button for fifteen seconds."

# And the power off is the last act. A bench may not power the machine running
# the tests off, so what is driven here is that the payload gets to the point
# of doing it and does nothing afterwards; the three source checks above hold
# the call itself to being the last line of the file, once, and the copier's.
assert_contains "the run ends at the power off" \
	"${transcript}" "the next and last thing that runs is 'poweroff -f'"
tail_says="$(printf '%s\n' "${transcript}" | grep '^libra2-backup: ' | tail -n 1)"
assert_contains "and nothing this payload does comes after it" \
	"${tail_says}" "poweroff -f"

# Without the helper there is no key to wait on, and the payload may not
# promise a page it cannot draw. It says the light instead, puts the whole
# sequence on the last page, and powers nothing off.
rm -rf "${dest}"
mkdir -p "${dest}"
if run_backup; then
	pass "with no way to hear the key, the pass still finishes"
else
	fail "the pass failed without the input helper: $(tail -n 5 "${work}/run.err")"
fi
noninput="$(cat "${work}/run.out")"
assert_contains "and it says the light rather than a page it cannot draw" \
	"${noninput}" "Now hold the power button until the light goes out."
assert_not_contains "and promises no Powered off page" \
	"${noninput}" "this page says Powered off"
assert_contains "and the button sequence is still on the glass" \
	"${noninput}" "Then hold the TOP page button, press power once briefly, and keep holding the top button for fifteen seconds."
assert_not_contains "and nothing was powered off" \
	"$(cat "${work}/run.err")" "the next and last thing that runs"

# ---------------------------------------------------------------------------
heading "the release and the page know the asset by name"

release_src="$(cat "${release_sh}" 2>/dev/null || true)"
assert_contains "tools/release.sh stages the backup image" \
	"${release_src}" "phase2/backup/${BACKUP_IMAGE_FILE}"
assert_contains "and names it in the web asset list" \
	"${release_src}" "backup\\tfastboot-backup.img"

if [ -f "${profile}" ]; then
	profile_src="$(cat "${profile}")"
	assert_contains "the device profile names the asset" \
		"${profile_src}" "\"asset\": \"${BACKUP_IMAGE_FILE}\""
	# Round 18b gave the pass its own action rather than making it an optional
	# extra of the install (DEVIATIONS 380). It is a separate RAM boot with a
	# separate button sequence in front of it, the install neither sends it nor
	# waits for it, and an install plan that carried it would make the page say
	# a release checks its own writing when it does no such thing.
	if python3 -c "
import json, sys
p = json.load(open('${profile}'))
a = p['artefacts']['backup']
assert a['key'] == 'backup', a['key']
assert a['asset'] == '${BACKUP_IMAGE_FILE}', a['asset']
assert a['required'] == ['backup'], a['required']
assert 'optional' not in a, a.get('optional')
b = p['actions']['backup']
assert b['artefact'] == 'backup', b['artefact']
assert b['via'] == 'fastboot-boot', b['via']
" >/dev/null 2>&1; then
		pass "and carries it as its own action, required for that and for nothing else"
	else
		fail "the profile's backup artefact is not the shape the page reads"
	fi
fi

# ---------------------------------------------------------------------------
heading "the built payload"

if [ ! -f "${img}" ]; then
	missing "no ${img}: run ./mainline/phase2.sh backup"
	finish
	exit
fi

imgsize="$(size_of "${img}")"
initramfs_size="$(size_of "${initramfs}")"
end_of_download=$(( $((FASTBOOT_LOAD_ADDR)) + imgsize ))
ramdisk_end=$(( $((BACKUP_RAMDISK_ADDR)) + initramfs_size ))

# It has to be an Android boot image this bootloader's do_boota() would take,
# checked the way tests/68 checks the phase 2 one.
assert_eq "the magic is ANDROID!" "ANDROID!" "$(str_at "${img}" "${OFF_MAGIC}" 8)"
assert_eq "the page size in the header" "$((FASTBOOT_PAGE_SIZE))" \
	"$(le32_at "${img}" "${OFF_PAGE_SIZE}")"
assert_eq "the kernel load address" "$((FASTBOOT_KERNEL_ADDR))" \
	"$(le32_at "${img}" "${OFF_KERNEL_ADDR}")"
assert_eq "the ramdisk load address is the flown one" "$((BACKUP_RAMDISK_ADDR))" \
	"$(le32_at "${img}" "${OFF_RAMDISK_ADDR}")"
assert_eq "the second-stage load address" "$((FASTBOOT_SECOND_ADDR))" \
	"$(le32_at "${img}" "${OFF_SECOND_ADDR}")"
assert_eq "the tags address" "$((FASTBOOT_TAGS_ADDR))" \
	"$(le32_at "${img}" "${OFF_TAGS_ADDR}")"
assert_eq "the image names itself" "${BACKUP_IMAGE_NAME}" \
	"$(str_at "${img}" "${OFF_NAME}" 16)"
assert_eq "and carries the command line backup.conf states" "${BACKUP_CMDLINE}" \
	"$(str_at "${img}" "${OFF_CMDLINE}" 512)"

# THE LINE, three times over, the same three assertions round 8a-2 asked of
# Live and tests/82 asks of the finisher.
if [ "${end_of_download}" -le "$((BACKUP_CEILING))" ]; then
	pass "the downloaded image ends $(printf '0x%08X' "${end_of_download}"), below the line"
else
	fail "the downloaded image ends $(printf '0x%08X' "${end_of_download}"), past ${BACKUP_CEILING}"
fi
if [ "${ramdisk_end}" -le "$((BACKUP_CEILING))" ]; then
	pass "the resident ramdisk ends $(printf '0x%08X' "${ramdisk_end}"), below the line"
else
	fail "the resident ramdisk ends $(printf '0x%08X' "${ramdisk_end}"), past ${BACKUP_CEILING}"
fi
if [ "${end_of_download}" -le "$((FASTBOOT_KERNEL_ADDR))" ]; then
	pass "and it ends below the address its own kernel is copied to, which is what binds"
else
	fail "the download reaches past ${FASTBOOT_KERNEL_ADDR}, where its own kernel goes"
fi
if [ "${imgsize}" -le "$((FASTBOOT_BUF_SIZE))" ]; then
	pass "and cb_download() will take it"
else
	fail "the image is larger than the download buffer"
fi

# What is in it, read out of the archive rather than out of the build log. The
# TOOLS are the point of this list: a payload that copies 700 MB and cannot
# check it would be a backup nobody had verified, discovered on the glass.
if [ -f "${initramfs}" ] && [ -f "${mkcpio}" ]; then
	python3 "${mkcpio}" list "${initramfs}" >"${work}/listing.txt" 2>/dev/null
	awk '{print $5}' "${work}/listing.txt" >"${work}/names.txt"
	for path in init sbin/ram-boot-gate sbin/hwcfg-gate sbin/libra2-backup \
		"${BACKUP_FIRMWARE_HARVEST#/}" \
		etc/libra2-linux/backup.conf etc/libra2-linux/layout.conf \
		etc/libra2-linux/wifi-test.conf etc/libra2-linux/gadget.conf \
		etc/init.d/S05libra2-usbgadget etc/init.d/S20libra2-display \
		etc/init.d/S30libra2-usbnet etc/init.d/S50dropbear \
		usr/sbin/libra2-waveform usr/sbin/libra2-vcom usr/bin/fbink \
		usr/bin/libra2-input sbin/poweroff \
		bin/dd bin/df bin/mount bin/umount bin/sync bin/date \
		usr/bin/md5sum usr/bin/sha256sum usr/bin/od usr/bin/tee \
		usr/bin/awk usr/bin/cut; do
		if grep -qx "${path}" "${work}/names.txt"; then
			pass "the image carries ${path}"
		else
			fail "the image has no ${path}"
		fi
	done

	# DEVIATIONS 316 and 321: no image this project publishes carries E Ink's
	# waveform, and this one is published beside the release.
	if grep -qx 'lib/firmware/imx/epdc/epdc.fw' "${work}/names.txt"; then
		fail "the image carries E Ink's waveform, which is not ours to hand out"
	else
		pass "and no E Ink waveform: it reads the device's own off its slot at boot"
	fi

	# Not a fork of anything.
	for pair in "sbin/hwcfg-gate:${gate_payload}/hwcfg-gate" \
		"${BACKUP_FIRMWARE_HARVEST#/}:${harvest}" \
		"etc/init.d/S20libra2-display:${shipped}/etc/init.d/S20libra2-display" \
		"etc/init.d/S05libra2-usbgadget:${shipped}/etc/init.d/S05libra2-usbgadget" \
		"etc/libra2-linux/gadget.conf:${gadget_conf}" \
		"usr/sbin/libra2-vcom:${shipped}/usr/sbin/libra2-vcom" \
		"usr/sbin/libra2-waveform:${shipped}/usr/sbin/libra2-waveform"; do
		inside="${pair%%:*}"
		src_file="${pair##*:}"
		python3 "${mkcpio}" cat "${initramfs}" "${inside}" \
			>"${work}/from-image.bin" 2>/dev/null
		if cmp -s "${src_file}" "${work}/from-image.bin"; then
			pass "${inside} in the image is the shipped file"
		else
			fail "${inside} in the image is not ${src_file}"
		fi
	done

	# And the copier in the image is the copier in the tree, fold and all.
	# The fold is the whole of round 18c and it is the kind of change that
	# passes every source assertion in this file while the image beside it
	# still carries yesterday's payload.
	python3 "${mkcpio}" cat "${initramfs}" sbin/libra2-backup \
		>"${work}/from-image.bin" 2>/dev/null
	if cmp -s "${payload}/libra2-backup" "${work}/from-image.bin"; then
		pass "sbin/libra2-backup in the image is the copier in the tree"
	else
		fail "sbin/libra2-backup in the image is not ${payload}/libra2-backup"
	fi
	if grep -q '^glass_fold() {$' "${work}/from-image.bin"; then
		pass "and the copy in the image folds its own sentences before fbink sees them"
	else
		fail "the copier in the image has no glass_fold: it would break words mid-word on the glass"
	fi
fi

# The runbook the build wrote, with no placeholder left in it.
runbook="${out}/RUNBOOK.md"
if [ -f "${runbook}" ]; then
	left="$(grep -oE '@[A-Z][A-Z0-9_]*@' "${runbook}" | sort -u | tr '\n' ' ')"
	if [ -z "${left}" ]; then
		pass "the built runbook has no placeholder left in it"
	else
		fail "the built runbook still says ${left}"
	fi
	assert_contains "and it tells the reader why the button sequence happens twice" \
		"$(cat "${runbook}")" "Why the button sequence happens twice"
else
	missing "no ${runbook} beside the image"
fi

finish

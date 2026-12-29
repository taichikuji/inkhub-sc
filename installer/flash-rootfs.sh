#!/bin/sh
#
# flash-rootfs.sh - replace the Kobo rootfs partition in place, from a root
# shell on the device itself.
#
# This is the destructive step of round 1. The device is never opened, so this
# script is the only thing standing between a working e-reader and a brick.
# Everything it does is gated on a check that has already passed, and every
# check refuses rather than guesses.
#
# What it does, in order:
#   1. verifies the image against its checksum
#   2. reads the NTX hwconfig block off the card and DERIVES which partition is
#      the rootfs, which is the recovery filesystem and which is the user FAT,
#      rather than trusting layout.conf
#   3. refuses unless the target is the derived rootfs and is neither the
#      recovery partition nor the FAT partition
#   4. takes the Bluetooth firmware off the stock rootfs while it is still
#      there, and puts it on the FAT partition, which this never writes over
#   5. stages busybox, dropbear, an applet link for every command stage 2 runs,
#      and the image into tmpfs, then re-executes there, so nothing it needs
#      lives on the partition it is about to overwrite
#   6. re-checks, from stage 2 and before anything is stopped, that every one of
#      those commands really does resolve inside the staging directory
#   7. starts a rescue SSH daemon from tmpfs on a second port
#   8. stops whatever is holding the target filesystem open and remounts it
#      read-only, refusing to write if that fails
#   9. dd, sync, read back and compare checksums
#  10. reboots without touching a filesystem on the way out: sysrq if this
#      kernel has it, otherwise reboot(2) from the staged busybox. Nobody has
#      yet watched that work on this device, so docs/flashing.md makes the
#      manual power cycle a step of the procedure rather than a fallback.
#
# It never writes to the whole disk, never writes to the recovery partition,
# never writes to the raw front region (U-Boot, serial number, hwconfig,
# kernel, waveform), and never reformats the FAT partition.
#
# POSIX sh: stage 1 runs under the stock Kobo busybox.
set -eu

self="$0"
# Deliberately not "dirname": stage 2 re-executes this file, and every external
# command it runs has to come out of the staging directory. Working the
# directory out with parameter expansion runs nothing at all.
case "${self}" in
*/*) here="${self%/*}" ;;
*) here="." ;;
esac
[ -n "${here}" ] || here="/"
here="$(cd "${here}" && pwd)"

STAGE_DIR=/tmp/libra2-install
IMAGE="${here}/rootfs.ext4"
LAYOUT="${here}/layout.conf"
PREFLIGHT="${here}/preflight.sh"
TARGET=""
BACKUP_OK=0
PREFLIGHT_ONLY=0
DO_REBOOT=1
ASSUME_YES=0
DRY_RUN=0
STAGE2=0
FORCE_WRITE_RW=0
NO_RESCUE_SSH=0
NO_BT_FIRMWARE=0
NO_KOBO_FONTS=0
RESCUE_PORT_OVERRIDE=""
HARVEST="${here}/harvest-bt-firmware.sh"
FONT_HARVEST="${here}/harvest-kobo-fonts.sh"

# Every command stage 2 can run, as busybox applet names. Stage 1 gives each of
# them an applet link in ${STAGE_DIR}/bin pointing at the staged static busybox,
# and stage 2 runs with PATH set to that directory and nothing else. Nothing it
# runs, before or after the dd, can then come off the partition it overwrites.
#
# On the second field flash the write itself completed and the script then died
# on "tr: not found", "wc: not found", "cut: not found" and
# "sha256sum: not found": it had resolved them through a PATH pointing at p1,
# which no longer held a filesystem it could read. It never verified the write
# and never rebooted, and the device had no working SSH auth left to log back
# in with.
#
# Some of these (echo, printf, test, [, kill, pwd, true) are builtins under
# busybox ash and would never be looked up on PATH. They are staged anyway, so
# the list is simply "every command word in stage 2's code" and needs no
# judgement about which builtins a given shell provides.
# tests/25-installer-self-contained.sh checks that mechanically.
STAGE2_APPLETS="[ awk cat cut date dd echo grep kill killall mount od printf pwd reboot sed sha256sum sleep sync tail test tr true umount wc"

# Used only behind a "command -v" guard, so stage 2 works without them. A
# busybox that lacks one is named out loud while stopping is still free, rather
# than discovered after the write.
STAGE2_APPLETS_OPTIONAL="blockdev fuser"

usage() {
	cat <<'EOF'
usage: flash-rootfs.sh [options]

  --i-have-a-verified-backup   required before anything is written. Assert that
                               you have a full dd image of the whole card and
                               have verified it twice.
  --target DEV                 partition to overwrite. Defaults to
                               TARGET_ROOTFS_PART from layout.conf.
  --image PATH                 rootfs image. Defaults to rootfs.ext4 next to
                               this script.
  --preflight-only             run every check and report, write nothing.
  --dry-run                    stage and stop userspace but do not dd or reboot.
  --no-reboot                  write, verify, then stop without rebooting.
  --no-rescue-ssh              do not start the rescue dropbear.
  --no-bt-firmware             skip the Bluetooth firmware harvest. The
                               harvest reads the stock rootfs and writes two
                               files to the FAT partition; it writes nothing
                               to the partition being replaced and cannot
                               affect the flash.
  --no-kobo-fonts              skip the Kobo font harvest. The harvest copies
                               the reading faces this device came with off the
                               stock rootfs onto the FAT partition, where the
                               reader reads them. Same shape as the one above:
                               it writes nothing to the partition being
                               replaced and cannot affect the flash.
  --rescue-port N              port for the rescue dropbear. Default comes from
                               layout.conf. It must be free: KOReader's own
                               dropbear runs from the FAT partition and survives
                               the userspace kill, so it keeps whatever port it
                               is on.
  --force-write-rw             write even if the target could not be remounted
                               read-only. DANGEROUS: the kernel may write cached
                               blocks over the new image. Last resort only.
  --yes                        skip the interactive confirmation.
  -h, --help                   this text.

Recovery if it goes wrong: Kobo's factory restore rebuilds the rootfs from the
recovery partition, which this script never touches. Confirm how to trigger it
on your device BEFORE running this.
EOF
}

log() {
	printf '%s flash-rootfs: %s\n' "$(date -u '+%H:%M:%S')" "$*"
}

die() {
	printf '\nflash-rootfs: ERROR: %s\n' "$*" >&2
	exit 1
}

while [ $# -gt 0 ]; do
	case "$1" in
	--i-have-a-verified-backup) BACKUP_OK=1 ;;
	--target)
		shift
		[ $# -gt 0 ] || die "--target needs a device"
		TARGET="$1"
		;;
	--image)
		shift
		[ $# -gt 0 ] || die "--image needs a path"
		IMAGE="$1"
		;;
	--stage-dir)
		shift
		[ $# -gt 0 ] || die "--stage-dir needs a path"
		STAGE_DIR="$1"
		;;
	--preflight-only) PREFLIGHT_ONLY=1 ;;
	--dry-run) DRY_RUN=1 ;;
	--no-reboot) DO_REBOOT=0 ;;
	--no-rescue-ssh) NO_RESCUE_SSH=1 ;;
	--no-bt-firmware) NO_BT_FIRMWARE=1 ;;
	--no-kobo-fonts) NO_KOBO_FONTS=1 ;;
	--rescue-port)
		shift
		[ $# -gt 0 ] || die "--rescue-port needs a port number"
		RESCUE_PORT_OVERRIDE="$1"
		;;
	--force-write-rw) FORCE_WRITE_RW=1 ;;
	--yes) ASSUME_YES=1 ;;
	--stage2) STAGE2=1 ;;
	-h | --help)
		usage
		exit 0
		;;
	*) die "unknown argument: $1 (try --help)" ;;
	esac
	shift
done

# The handover. From here on, stage 2 looks for commands in one directory: the
# tmpfs one stage 1 filled. The inherited PATH points at the partition about to
# be overwritten, so it is not narrowed, it is replaced.
if [ "${STAGE2}" = "1" ]; then
	PATH="${STAGE_DIR}/bin"
	export PATH
fi

[ -f "${LAYOUT}" ] || die "layout.conf is missing next to this script (${LAYOUT})"
[ -f "${PREFLIGHT}" ] || die "preflight.sh is missing next to this script (${PREFLIGHT})"

# shellcheck source=/dev/null
. "${LAYOUT}"
# shellcheck source=../installer/preflight.sh
. "${PREFLIGHT}"

[ -n "${TARGET}" ] || TARGET="${TARGET_ROOTFS_PART}"
[ -z "${RESCUE_PORT_OVERRIDE}" ] || RESCUE_SSH_PORT="${RESCUE_PORT_OVERRIDE}"
SHAFILE="${IMAGE}.sha256"

# ---------------------------------------------------------------------------
# Stage 1: check everything, then move into tmpfs
# ---------------------------------------------------------------------------

sha256_of() {
	if command -v sha256sum >/dev/null 2>&1; then
		sha256sum "$1" | cut -d' ' -f1
	else
		die "no sha256sum on this device - cannot verify the image"
	fi
}

# mount_point_of DEV - where DEV is mounted, empty if it is not.
mount_point_of() {
	awk -v d="$1" '$1 == d { print $2; exit }' /proc/mounts
}

gather_and_check() {
	failures=0
	check() {
		if "$@"; then
			:
		else
			failures=$((failures + 1))
		fi
	}

	log "target        ${TARGET}"
	log "image         ${IMAGE}"
	log "whole disk    ${TARGET_DISK}"
	echo

	[ -r "${IMAGE}" ] || die "image not readable: ${IMAGE}"
	[ -r "${TARGET_DISK}" ] || die "cannot read ${TARGET_DISK} - are you root?"
	[ -e "${TARGET}" ] || die "target does not exist: ${TARGET}"

	image_bytes="$(pf_size_bytes "${IMAGE}")"
	part_bytes="$(pf_size_bytes "${TARGET}")"

	expected_sha=""
	if [ -r "${SHAFILE}" ]; then
		expected_sha="$(cut -d' ' -f1 <"${SHAFILE}")"
	fi
	actual_sha="$(sha256_of "${IMAGE}")"

	hwcfg_off="$((HWCONFIG_OFFSET))"
	if pf_hwconfig_magic_ok "${TARGET_DISK}" "${hwcfg_off}"; then
		hwcfg_ok=1
	else
		hwcfg_ok=0
	fi
	hwcfg_ver="$(pf_hwconfig_version "${TARGET_DISK}" "${hwcfg_off}")"
	syspart="$(pf_hwconfig_field "${TARGET_DISK}" "${hwcfg_off}" "${HWCONFIG_OFF_SYSPARTTYPE}")"
	rootfstype="$(pf_hwconfig_field "${TARGET_DISK}" "${hwcfg_off}" "${HWCONFIG_OFF_ROOTFSTYPE}")"
	pcb="$(pf_hwconfig_field "${TARGET_DISK}" "${hwcfg_off}" "${HWCONFIG_OFF_PCB}")"
	pmic="$(pf_hwconfig_field "${TARGET_DISK}" "${hwcfg_off}" "${HWCONFIG_OFF_PMIC}")"
	dispres="$(pf_hwconfig_field "${TARGET_DISK}" "${hwcfg_off}" "${HWCONFIG_OFF_DISPLAYRES}")"

	log "hwconfig: bPCB=${pcb:-?} bPMIC=${pmic:-?} bSysPartType=${syspart:-?} bRootFsType=${rootfstype:-?} bDisplayResolution=${dispres:-?}"
	echo

	check pf_check_backup_flag "${BACKUP_OK}"
	check pf_check_checksum "${expected_sha}" "${actual_sha}"
	check pf_check_image_type "$(pf_fs_type "${IMAGE}")"
	check pf_check_is_partition "${TARGET_DISK}" "${TARGET}"
	check pf_check_not_reserved "${TARGET}" "${RECOVERY_PART}" "${LOG_PART}"
	check pf_check_hwconfig_magic "${hwcfg_ok}" "${hwcfg_ver}"
	if [ "${hwcfg_ok}" = "1" ]; then
		check pf_check_role "${TARGET_DISK}" "${TARGET}" "${syspart}"
	fi
	check pf_check_size "${image_bytes}" "${part_bytes}"
	check pf_check_target_fstype "$(pf_fs_type "${TARGET}")"
	if [ "${NO_RESCUE_SSH}" = "1" ]; then
		log "ok: rescue SSH disabled, not checking the port"
	else
		if pf_port_listening "${RESCUE_SSH_PORT}"; then
			in_use=1
		else
			in_use=0
		fi
		check pf_check_rescue_port "${RESCUE_SSH_PORT}" "${in_use}"
	fi

	echo
	if [ "${failures}" -gt 0 ]; then
		log "${failures} check(s) refused. Nothing has been written."
		return 1
	fi
	log "all checks passed"
	return 0
}

is_tmpfs() {
	awk -v p="$1" '$2 == p && ($3 == "tmpfs" || $3 == "ramfs") { found=1 } END { exit !found }' /proc/mounts
}

# has_applet LIST NAME - true when the staged busybox carries applet NAME.
has_applet() {
	printf '%s\n' "$1" | grep -qxF -- "$2"
}

# link_stage2_applets - give ${STAGE_DIR}/bin one entry per command stage 2 can
# run, each an applet link to the staged static busybox.
#
# The applet names are checked against the busybox that is actually staged
# rather than assumed: a symlink named sha256sum pointing at a busybox with no
# sha256sum applet is a command that exists until the moment it is needed, which
# is the failure mode this whole file exists to avoid. Nothing has been written
# at this point, so a refusal here costs nothing.
link_stage2_applets() {
	list="$("${STAGE_DIR}/bin/busybox" --list 2>/dev/null || true)"
	[ -n "${list}" ] || die "the staged busybox does not answer --list, so there is no way to prove it carries the applets stage 2 needs.
Nothing has been written and the system you are typing on is untouched. Check
${here}/tools/busybox is the one ./mkrootfs.sh built."

	linked=0
	missing=""
	# The applet lists are deliberate word splits.
	# shellcheck disable=SC2086
	for a in ${STAGE2_APPLETS}; do
		if has_applet "${list}" "${a}"; then
			ln -sf busybox "${STAGE_DIR}/bin/${a}" ||
				die "could not create the applet link ${STAGE_DIR}/bin/${a}"
			linked=$((linked + 1))
		else
			missing="${missing} ${a}"
		fi
	done
	[ -z "${missing}" ] || die "the staged busybox has no applet for:${missing}
Stage 2 runs with PATH=${STAGE_DIR}/bin and nothing else, because everything on
the old PATH is on the partition it overwrites. It cannot borrow these. Rebuild
the installer payload with ./mkrootfs.sh."

	absent=""
	# shellcheck disable=SC2086
	for a in ${STAGE2_APPLETS_OPTIONAL}; do
		if has_applet "${list}" "${a}"; then
			ln -sf busybox "${STAGE_DIR}/bin/${a}" ||
				die "could not create the applet link ${STAGE_DIR}/bin/${a}"
			linked=$((linked + 1))
		else
			absent="${absent} ${a}"
		fi
	done
	[ -z "${absent}" ] ||
		log "WARNING the staged busybox has no applet for:${absent} - stage 2 will skip the steps that use them"

	log "linked ${linked} busybox applets into ${STAGE_DIR}/bin"
}

stage() {
	# Everything we need has to live in RAM. If the staging directory is not
	# already on a tmpfs, give it one; refuse if we cannot, because running the
	# installer off the partition it is overwriting is exactly the failure this
	# whole design exists to avoid.
	#
	# An earlier run that refused after staging leaves that tmpfs mounted, and
	# "rm -rf" on a mount point fails with EBUSY, which under "set -e" would end
	# the second run with an error about the wrong thing. Re-running the
	# installer has to work: clear the contents and keep the mount.
	if is_tmpfs "${STAGE_DIR}"; then
		log "${STAGE_DIR} is already on a tmpfs from an earlier run, clearing it"
		rm -rf "${STAGE_DIR:?}"/* 2>/dev/null || true
	else
		rm -rf "${STAGE_DIR}"
		mkdir -p "${STAGE_DIR}"
		need_kb=$(((image_bytes / 1024) + 65536))
		mount -t tmpfs -o "size=${need_kb}k" libra2stage "${STAGE_DIR}" ||
			die "could not mount a tmpfs on ${STAGE_DIR}"
		log "mounted ${need_kb}k tmpfs on ${STAGE_DIR}"
	fi

	mkdir -p "${STAGE_DIR}/bin" "${STAGE_DIR}/etc"

	cp "${self}" "${STAGE_DIR}/flash-rootfs.sh"
	cp "${PREFLIGHT}" "${STAGE_DIR}/preflight.sh"
	cp "${LAYOUT}" "${STAGE_DIR}/layout.conf"
	cp "${IMAGE}" "${STAGE_DIR}/rootfs.ext4"
	if [ -r "${SHAFILE}" ]; then
		cp "${SHAFILE}" "${STAGE_DIR}/rootfs.ext4.sha256"
	fi
	chmod 0755 "${STAGE_DIR}/flash-rootfs.sh"

	for t in busybox dropbear dropbearkey; do
		if [ -x "${here}/tools/${t}" ]; then
			cp "${here}/tools/${t}" "${STAGE_DIR}/bin/${t}"
			chmod 0755 "${STAGE_DIR}/bin/${t}"
		fi
	done
	[ -x "${STAGE_DIR}/bin/busybox" ] ||
		die "no static busybox at ${here}/tools/busybox - run ./mkrootfs.sh to build the installer payload"

	link_stage2_applets

	# Verify the staged copy rather than assuming cp was honest.
	staged_sha="$(sha256_of "${STAGE_DIR}/rootfs.ext4")"
	[ "${staged_sha}" = "${actual_sha}" ] ||
		die "the staged image does not match the source image (${staged_sha} vs ${actual_sha})"

	staged_tools=""
	for t in "${STAGE_DIR}"/bin/*; do
		[ -e "${t}" ] || continue
		staged_tools="${staged_tools}$(basename "${t}") "
	done
	log "staged $(pf_size_bytes "${STAGE_DIR}/rootfs.ext4") bytes of image and ${staged_tools}into ${STAGE_DIR}"
}

# harvest_bt_firmware - take the two Realtek Bluetooth blobs off the stock
# rootfs and put them on the FAT partition, before the rootfs is replaced.
#
# This is the ONE thing that has to happen while the old partition is still
# there. rtl_bt/rtl8723ds_fw.bin and rtl8723ds_config.bin are proprietary and
# absent from linux-firmware, so libra2-linux ships neither; what it can do is
# keep the copy this device was sold with. Once p1 is overwritten that copy is
# gone for good, short of a factory restore.
#
# It reads the stock rootfs and writes to the FAT partition, which this script
# never touches otherwise and never reformats. Nothing here can affect the
# flash, and NOTHING here may stop it: a refused hash or an unmounted card
# costs Bluetooth, and a device that cannot pair a keyboard is a working
# device. Every path returns success.
#
# Stage 1 on purpose. Stage 2 runs with PATH pointing at one tmpfs directory
# because everything else is on the partition being overwritten; the harvest
# has no business in that world and no reason to be there, since at this point
# nothing has been stopped and nothing has been written.
harvest_bt_firmware() {
	if [ "${NO_BT_FIRMWARE}" = "1" ]; then
		log "skipping the Bluetooth firmware harvest (--no-bt-firmware)"
		return 0
	fi
	if [ ! -x "${HARVEST}" ]; then
		log "WARNING no harvest-bt-firmware.sh beside this script (${HARVEST})"
		log "  the install is unaffected; Bluetooth will not work until the two"
		log "  Realtek blobs are put on the card by hand"
		return 0
	fi

	src="$(mount_point_of "${TARGET}")"
	if [ -z "${src}" ]; then
		log "WARNING ${TARGET} is not mounted, so the Bluetooth firmware on it"
		log "  cannot be read. The install is unaffected."
		return 0
	fi

	card="$(mount_point_of "${LOG_PART}")"
	if [ -z "${card}" ]; then
		log "WARNING ${LOG_PART} is not mounted, so there is nowhere durable to"
		log "  put the Bluetooth firmware. The install is unaffected."
		return 0
	fi

	dest="${card}/${LOG_SUBDIR}/${BT_CONF_SUBDIR}/${BT_FIRMWARE_SUBDIR}"
	if "${HARVEST}" --layout "${LAYOUT}" --from-root "${src}" --to "${dest}"; then
		log "Bluetooth firmware harvested into ${dest}"
	else
		log "WARNING the Bluetooth firmware harvest refused. The install is"
		log "  unaffected; report the hash it printed rather than working around it."
	fi
	return 0
}

# harvest_kobo_fonts - copy the reading faces this device came with off the
# stock rootfs and put them on the FAT partition, before the rootfs is
# replaced (round 45).
#
# The same one moment harvest_bt_firmware exists for, and the same rules. The
# faces are Microsoft's, Monotype's and Kobo's; this project ships none of them
# and ships open substitutes instead. What it can do is keep the copy this
# device was sold with, whose licence the owner holds on this device, by moving
# it from one partition to another. Once p1 is overwritten that copy is gone
# for good, short of a factory restore.
#
# It reads the stock rootfs and writes to the FAT partition, which this script
# never touches otherwise and never reformats. NOTHING HERE MAY STOP THE FLASH:
# a missing folder or an unmounted card costs the owner their own faces and
# nothing else, and the reader has six open faces on the image. Every path
# returns success.
harvest_kobo_fonts() {
	if [ "${NO_KOBO_FONTS}" = "1" ]; then
		log "skipping the Kobo font harvest (--no-kobo-fonts)"
		return 0
	fi
	if [ ! -x "${FONT_HARVEST}" ]; then
		log "WARNING no harvest-kobo-fonts.sh beside this script (${FONT_HARVEST})"
		log "  the install is unaffected; the reader will use the open faces on"
		log "  the image, and fonts can be dropped on the card at any time"
		return 0
	fi

	src="$(mount_point_of "${TARGET}")"
	if [ -z "${src}" ]; then
		log "WARNING ${TARGET} is not mounted, so the fonts on it cannot be"
		log "  read. The install is unaffected."
		return 0
	fi

	card="$(mount_point_of "${LOG_PART}")"
	if [ -z "${card}" ]; then
		log "WARNING ${LOG_PART} is not mounted, so there is nowhere to put the"
		log "  fonts. The install is unaffected."
		return 0
	fi

	dest="${card}/${KOBO_FONTS_SUBDIR}/${KOBO_FONTS_DIR}"
	if "${FONT_HARVEST}" --layout "${LAYOUT}" --from-root "${src}" --to "${dest}"; then
		log "Kobo fonts harvested into ${dest}"
	else
		log "WARNING the Kobo font harvest took nothing. The install is"
		log "  unaffected; the reader uses the open faces on the image."
	fi
	return 0
}

confirm() {
	[ "${ASSUME_YES}" = "1" ] && return 0
	printf '\nAbout to overwrite %s with %s.\n' "${TARGET}" "${IMAGE}"
	printf 'This destroys the current Kobo rootfs. Type YES to continue: '
	read -r answer
	[ "${answer}" = "YES" ] || die "not confirmed"
}

# ---------------------------------------------------------------------------
# Stage 2: runs from tmpfs, does the destructive work
# ---------------------------------------------------------------------------

RESCUE_PID=""

# assert_self_contained - refuse unless every command stage 2 can run lives in
# ${STAGE_DIR}.
#
# Called first thing in stage 2, before userspace is stopped and long before
# anything is written, because this is the last point at which stopping is free:
# the old rootfs is still intact and the SSH session still works. Every earlier
# version of this script trusted PATH here and lost a device to it.
assert_self_contained() {
	[ "${PATH}" = "${STAGE_DIR}/bin" ] ||
		die "stage 2 PATH is '${PATH}', not '${STAGE_DIR}/bin' - refusing to run with a PATH that reaches the partition being overwritten"
	[ -x "${STAGE_DIR}/bin/busybox" ] ||
		die "no busybox at ${STAGE_DIR}/bin/busybox - stage 2 has nothing to run"

	missing=""
	outside=""
	# The applet list is a deliberate word split.
	# shellcheck disable=SC2086
	for a in ${STAGE2_APPLETS}; do
		if [ ! -x "${STAGE_DIR}/bin/${a}" ]; then
			missing="${missing} ${a}"
			continue
		fi
		found="$(command -v "${a}" 2>/dev/null || true)"
		case "${found}" in
		"${STAGE_DIR}"/*) : ;;
		/*) outside="${outside} ${a}(${found})" ;;
		*) : ;; # a shell builtin, which runs no file at all
		esac
	done

	[ -z "${missing}" ] || die "stage 2 is not self-contained. Nothing is staged for:${missing}
Every one of those would be looked up on the rootfs this is about to overwrite.
Nothing has been written. Re-run the installer from a payload built by the
matching ./mkrootfs.sh."
	[ -z "${outside}" ] || die "stage 2 would run these from outside ${STAGE_DIR}:${outside}
Nothing has been written."

	log "self-contained: every command stage 2 runs comes from ${STAGE_DIR}/bin"
}

start_rescue_ssh() {
	if [ "${NO_RESCUE_SSH}" = "1" ]; then
		log "rescue SSH disabled"
		return 0
	fi
	if [ ! -x "${STAGE_DIR}/bin/dropbear" ] || [ ! -x "${STAGE_DIR}/bin/dropbearkey" ]; then
		log "no staged dropbear/dropbearkey, skipping the rescue SSH daemon"
		return 0
	fi

	key="${STAGE_DIR}/etc/rescue_host_key"
	if ! "${STAGE_DIR}/bin/dropbearkey" -t rsa -f "${key}" >/dev/null 2>&1; then
		log "dropbearkey failed, no rescue SSH"
		return 0
	fi
	"${STAGE_DIR}/bin/dropbear" -r "${key}" -p "${RESCUE_SSH_PORT}" -E \
		>"${STAGE_DIR}/rescue-ssh.log" 2>&1 &
	RESCUE_PID=$!

	# Check it actually bound. KOReader's own dropbear runs from the FAT
	# partition, survives the userspace kill, and holds whatever port it is on;
	# when the rescue daemon picked the same port it silently never came up and
	# the lifeline was not there when it was wanted.
	sleep 1
	if pf_port_listening "${RESCUE_SSH_PORT}" && kill -0 "${RESCUE_PID}" 2>/dev/null; then
		log "rescue SSH listening on port ${RESCUE_SSH_PORT} (pid ${RESCUE_PID})"
	else
		RESCUE_PID=""
		log "WARNING the rescue SSH daemon did not come up on port ${RESCUE_SSH_PORT}"
		log "  $(tail -n 1 "${STAGE_DIR}/rescue-ssh.log" 2>/dev/null)"
	fi
}

stop_rescue_ssh() {
	[ -n "${RESCUE_PID}" ] || return 0
	kill "${RESCUE_PID}" 2>/dev/null || true
	log "stopped the rescue SSH daemon"
}

# Names worth stopping on a stock Kobo before touching the rootfs. Deliberately
# excludes wpa_supplicant and the DHCP client: the session running this script
# arrives over WiFi and there is no reason to cut it before we have to.
KOBO_DAEMONS="nickel hindenburg sickel adobehost on-animator.sh fmon dbus-daemon udevd luajit reader.lua koreader"

stop_userspace() {
	mp="$1"

	log "stopping processes holding ${mp}"
	for name in ${KOBO_DAEMONS}; do
		if killall "${name}" 2>/dev/null; then
			log "  TERM ${name}"
		fi
	done
	sleep 2
	for name in ${KOBO_DAEMONS}; do
		killall -9 "${name}" 2>/dev/null || true
	done

	if command -v fuser >/dev/null 2>&1; then
		holders="$(fuser -m "${mp}" 2>/dev/null | tr -s ' ' '\n' | grep -E '^[0-9]+$' || true)"
		for pid in ${holders}; do
			[ "${pid}" = "$$" ] && continue
			[ "${pid}" = "1" ] && continue
			if kill -9 "${pid}" 2>/dev/null; then
				log "  KILL pid ${pid}"
			fi
		done
	fi
	sync
}

make_target_readonly() {
	mp="$1"
	sync
	if mount -o remount,ro "${mp}" 2>/dev/null; then
		log "remounted ${mp} read-only"
		return 0
	fi
	log "first remount read-only failed, stopping userspace"
	stop_userspace "${mp}"
	if mount -o remount,ro "${mp}" 2>/dev/null; then
		log "remounted ${mp} read-only"
		return 0
	fi
	return 1
}

write_image() {
	log "writing ${STAGE_DIR}/rootfs.ext4 to ${TARGET}"
	dd if="${STAGE_DIR}/rootfs.ext4" of="${TARGET}" bs=1048576 conv=fsync ||
		die "dd failed - the target partition is now in an unknown state. Do NOT reboot into it; use Kobo factory restore."
	sync
	if command -v blockdev >/dev/null 2>&1; then
		blockdev --flushbufs "${TARGET}" 2>/dev/null || true
	fi
	log "written"
}

verify_written() {
	want="${staged_sha}"
	bytes="$(pf_size_bytes "${STAGE_DIR}/rootfs.ext4")"

	# mkrootfs.sh always produces a whole number of mebibytes, which keeps the
	# read-back a single fast dd rather than a byte-at-a-time one.
	[ $((bytes % 1048576)) -eq 0 ] ||
		die "image is ${bytes} bytes, not a whole number of MiB - cannot read back reliably"

	got="$(dd if="${TARGET}" bs=1048576 count=$((bytes / 1048576)) 2>/dev/null |
		sha256sum | cut -d' ' -f1)"
	if [ "${got}" = "${want}" ]; then
		log "read back ${bytes} bytes from ${TARGET}, checksum matches"
		return 0
	fi
	die "read back does not match: wrote ${want}, read ${got}. Do NOT reboot; use Kobo factory restore."
}

reboot_now() {
	log "rebooting"
	sync
	sleep 1

	# sysrq first: it reboots without going near a filesystem. The stock Libra
	# 2 kernel has CONFIG_MAGIC_SYSRQ unset - verified from the device's own
	# /proc/config.gz - so on that kernel the file does not exist and this does
	# nothing. Kept because our own round-2 kernel does enable it.
	if [ -e /proc/sysrq-trigger ]; then
		echo 1 >/proc/sys/kernel/sysrq 2>/dev/null || true
		echo b >/proc/sysrq-trigger 2>/dev/null || true
		sleep 3
		log "sysrq did not take"
	else
		log "no /proc/sysrq-trigger (CONFIG_MAGIC_SYSRQ unset), using reboot(2)"
	fi

	# The STAGED busybox, by absolute path, through the applet link stage 1
	# made. Anything found on the inherited PATH lives on the partition we have
	# just overwritten, so /sbin/reboot is no longer a real binary - which is
	# how a device once sat there unrebooted after a successful write and had to
	# be power-cycled by hand.
	if [ -x "${STAGE_DIR}/bin/reboot" ]; then
		log "calling reboot(2) via ${STAGE_DIR}/bin/reboot"
		"${STAGE_DIR}/bin/reboot" -f
		sleep 5
	else
		log "no staged reboot applet at ${STAGE_DIR}/bin/reboot"
	fi

	log "AUTOMATIC REBOOT FAILED. The image is written and verified."
	log "Power-cycle by hand: hold the power button for about 20 seconds."
}

stage2_main() {
	case "${self}" in
	"${STAGE_DIR}"/*) : ;;
	*) die "stage 2 is not running from ${STAGE_DIR} - refusing" ;;
	esac

	log "stage 2 running from ${self}"
	assert_self_contained
	staged_sha="$(sha256_of "${STAGE_DIR}/rootfs.ext4")"

	start_rescue_ssh

	mp="$(mount_point_of "${TARGET}")"
	if [ -n "${mp}" ]; then
		log "${TARGET} is mounted at ${mp}"
		if ! make_target_readonly "${mp}"; then
			if [ "${FORCE_WRITE_RW}" = "1" ]; then
				log "WARNING could not remount ${mp} read-only, continuing because --force-write-rw was given"
			else
				die "could not remount ${mp} read-only. Writing now risks the kernel flushing cached blocks over the new image. Re-run with --force-write-rw only if you accept that."
			fi
		fi
	else
		log "${TARGET} is not mounted, nothing to stop"
	fi

	if [ "${DRY_RUN}" = "1" ]; then
		log "dry run: not writing, not rebooting"
		stop_rescue_ssh
		return 0
	fi

	write_image
	verify_written

	if [ "${DO_REBOOT}" = "1" ]; then
		reboot_now
	else
		log "not rebooting (--no-reboot). The running system is now inconsistent with its own rootfs; reboot before doing anything else."
		stop_rescue_ssh
	fi
}

# ---------------------------------------------------------------------------

if [ "${STAGE2}" = "1" ]; then
	stage2_main
	exit 0
fi

[ "$(id -u)" = "0" ] || die "must run as root"

if ! gather_and_check; then
	exit 1
fi

if [ "${PREFLIGHT_ONLY}" = "1" ]; then
	log "preflight only, nothing written"
	exit 0
fi

confirm
harvest_bt_firmware
harvest_kobo_fonts
stage

extra=""
if [ "${DRY_RUN}" = "1" ]; then extra="${extra} --dry-run"; fi
if [ "${DO_REBOOT}" = "0" ]; then extra="${extra} --no-reboot"; fi
if [ "${NO_RESCUE_SSH}" = "1" ]; then extra="${extra} --no-rescue-ssh"; fi
extra="${extra} --rescue-port ${RESCUE_SSH_PORT}"
if [ "${FORCE_WRITE_RW}" = "1" ]; then extra="${extra} --force-write-rw"; fi

log "handing over to stage 2 in ${STAGE_DIR}"
# extra is a deliberate word-split of flags we just built.
# shellcheck disable=SC2086
exec "${STAGE_DIR}/bin/busybox" sh "${STAGE_DIR}/flash-rootfs.sh" \
	--stage2 \
	--stage-dir "${STAGE_DIR}" \
	--target "${TARGET}" \
	--image "${STAGE_DIR}/rootfs.ext4" \
	--i-have-a-verified-backup \
	${extra} \
	--yes

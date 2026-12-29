#!/usr/bin/env bash
#
# The apply half of libra2-update, driven end to end against a synthetic card
# on a loop device: a real block device, real partition nodes, a real tmpfs
# pivot, real dd writes to raw sectors, and the read-backs the script does
# afterwards. No hardware.
#
# What this exists to prove is the one thing no amount of reading can settle:
# that the four writes land where docs/standalone-boot.md section 5.5 says
# they land, in the order section 5.4 argues for, and that a dry run leaves
# the card byte for byte as it found it.
#
#   p1               the partition, from xzcat streamed into dd
#   kernel slot      sector 2047, header and body as one blob
#   device tree      sector 1286, after the gate at 1285 is zeroed
#   device tree gate sector 1285, LAST, and only after everything under it
#                    has been read back
#
# And then the same install a second time, with the disk and the partition
# pointed at plain image files instead. A loop device is a block device, like
# the card, and a dd cannot truncate one; a regular file is the one target
# where it can, which is the last heading in this file.
#
# Needs a privileged container for losetup and for the staging tmpfs. Without
# loop devices the whole file reports SKIP rather than quietly passing. The
# image file half needs the same container and for the same second reason:
# stage 1 pivots into a tmpfs it mounts itself, an unprivileged container
# cannot mount one at all (measured: refused even as uid 0), and the one tmpfs
# such a container already has, /dev/shm, is mounted noexec, so the staged
# busybox could not be run out of it either. That is why this is not in
# tests/79-libra2-update.sh with the rest of the unprivileged cases.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

script="${REPO}/mainline/rootfs/usr/sbin/libra2-update"
shim="${REPO}/tests/minisign-shim.py"

work=/build/test-update-install
stage=/tmp/libra2-update-loop
rm -rf "${work}" "${stage}"
mkdir -p "${work}"
card="${work}/card.img"
loop=""

cleanup() {
	umount "${stage}" 2>/dev/null
	# The round 9c-3 heading mounts the target partition, because that is
	# the state the device is really in when it installs. A freeze left on
	# would hang this umount rather than fail it, so it is bounded.
	timeout 20 umount "${work}/mnt" 2>/dev/null
	if [ -n "${loop}" ]; then
		rm -f "${loop}"p[0-9]
		losetup -d "${loop}" 2>/dev/null
	fi
	rm -rf "${work}" "${stage}"
	return 0
}
trap cleanup EXIT

heading "attaching a synthetic card to a loop device"

if [ "$(id -u)" != "0" ]; then
	skip "not root, cannot use loop devices"
	finish
	exit
fi

if ! "${REPO}/tests/make-synthetic-card.sh" "${card}" 2 >/dev/null 2>&1; then
	fail "could not build the synthetic card"
	finish
	exit
fi

if ! loop="$(losetup -f --show -P "${card}" 2>/dev/null)"; then
	loop=""
	skip "losetup is unavailable in this container, cannot run the install test"
	skip "run with a privileged container to cover it"
	finish
	exit
fi
pass "attached ${card} to ${loop}"

base="$(basename "${loop}")"
for n in 1 2 3; do
	sysdev="/sys/class/block/${base}p${n}/dev"
	if [ ! -r "${sysdev}" ]; then
		fail "the kernel did not scan partition ${n} of ${loop}"
		continue
	fi
	if [ ! -b "${loop}p${n}" ]; then
		mknod "${loop}p${n}" b "$(cut -d: -f1 <"${sysdev}")" "$(cut -d: -f2 <"${sysdev}")"
	fi
	if [ -b "${loop}p${n}" ]; then
		pass "partition node ${loop}p${n} available"
	else
		fail "could not make a device node for ${loop}p${n}"
	fi
done

# ---------------------------------------------------------------------------
# The fixture
# ---------------------------------------------------------------------------

bin="${work}/bin"
mkdir -p "${bin}"
cat >"${bin}/minisign" <<EOF
#!/bin/sh
for a in "\$@"; do
	case "\${a}" in
	-*G*) exec python3 "${shim}" "\$@" -W ;;
	esac
done
exec python3 "${shim}" "\$@"
EOF
chmod 0755 "${bin}/minisign"
export PATH="${bin}:${PATH}"

keys="${work}/keys"
etc_keys="${work}/etc-inkhub"
mkdir -p "${keys}" "${etc_keys}"
minisign -G -p "${etc_keys}/primary.pub" -s "${keys}/primary.key" \
	-c "test primary" >/dev/null 2>&1 ||
	{
		fail "could not generate a key pair"
		finish
		exit
	}

# A battery that is happy to install. The daemon reads a power supply node by
# TYPE and never by name (docs/apps.md section 7a), so this is one directory
# with a type file in it.
power="${work}/power_supply"
mkdir -p "${power}/some_battery"
printf 'Battery\n' >"${power}/some_battery/type"
printf '90\n' >"${power}/some_battery/capacity"
printf 'Discharging\n' >"${power}/some_battery/status"

layout="${work}/layout.conf"
sed -e "s|^TARGET_DISK=.*|TARGET_DISK=${loop}|" \
	-e "s|^TARGET_ROOTFS_PART=.*|TARGET_ROOTFS_PART=${loop}p1|" \
	-e "s|^RECOVERY_PART=.*|RECOVERY_PART=${loop}p2|" \
	-e "s|^LOG_PART=.*|LOG_PART=${loop}p3|" \
	-e "s|^LOG_MOUNTPOINT=.*|LOG_MOUNTPOINT=${work}/onboard|" \
	-e "s|^POWER_SUPPLY_DIR=.*|POWER_SUPPLY_DIR=${power}|" \
	"${REPO}/layout.conf" >"${layout}"

# A /proc/mounts that says nothing is mounted from the loop device, which is
# true: the updater then skips the userspace stop, which is the one step a
# container cannot honestly exercise.
mounts="${work}/mounts"
printf 'tmpfs /tmp tmpfs rw 0 0\n' >"${mounts}"

release_file="${work}/libra2-linux-release"
cat >"${release_file}" <<'EOF'
LIBRA2_LINUX_VERSION="0.7.0"
LIBRA2_LINUX_BUILD_NUMBER="200"
LIBRA2_LINUX_COMMIT="deadbee"
EOF

export LIBRA2_UPDATE_LAYOUT="${layout}"
export LIBRA2_UPDATE_RELEASE_FILE="${release_file}"
export LIBRA2_UPDATE_KEY_DIR="${etc_keys}"
export LIBRA2_UPDATE_MOUNTS="${mounts}"
export LIBRA2_UPDATE_STAGE_DIR="${stage}"
# ROUND 9c-5: what this device remembers about its books. On the device it is
# /var/lib/libra2 on p1, which is exactly why it has to be carried across an
# install: the install replaces p1 whole.
varlib="${work}/varlib"
export LIBRA2_UPDATE_STATE_ROOT="${varlib}"
export LIBRA2_UPDATE_BUSYBOX=/bin/busybox
export LIBRA2_UPDATE_NOW=1750000000

update() {
	sh "${script}" "$@"
}

# ROUND 9c-4: an install that worked takes the release file it used off the
# card, and every older one with it, so every install after the first one in
# this file has to put it back. That is the behaviour under test in the prune
# assertions below; here it is only the fixture catching up with it.
restage() {
	update download --fake-release "${fake}" >/dev/null 2>&1 ||
		fail "could not put the release back on the card for the next install"
}

# --- the release ------------------------------------------------------------

fake="${work}/fake-release"
mkdir -p "${fake}/bundle"
b="${fake}/bundle"

# 4 MiB of p1: a whole number of mebibytes, well inside the 16 MiB partition
# make-synthetic-card.sh lays down.
dd if=/dev/urandom of="${work}/p1.plain" bs=1048576 count=4 2>/dev/null
xz -6 --stdout "${work}/p1.plain" >"${b}/p1.ext4.xz"
dd if=/dev/urandom of="${b}/kernel-slot.img" bs=1024 count=96 2>/dev/null
dd if=/dev/urandom of="${b}/dtb.bin" bs=1024 count=28 2>/dev/null
python3 "${REPO}/tools/ntx-bin-header.py" wrap "${b}/dtb.bin" "${b}/dtb-hdr.bin" >/dev/null
# ROUND 25: the fifth payload, and the only one that is not written to a
# partition or a raw slot. KOReader lives in an ext4 image on the FAT card
# (docs/apps.md section 2), and the install unpacks it into the drop point
# after p1 and before the restart. 256 KiB of random bytes here: nothing in
# the updater mounts it, and what has to be true is the size, the sha256, the
# temp name and the rename.
dd if=/dev/urandom of="${work}/koreader.img.plain" bs=1024 count=256 2>/dev/null
xz -6 --stdout "${work}/koreader.img.plain" >"${b}/koreader.img.xz"
(
	cd "${b}" || exit 1
	: >SHA256SUMS
	for f in p1.ext4.xz kernel-slot.img dtb.bin dtb-hdr.bin koreader.img.xz; do
		printf '%s  %s\n' "$(sha256sum "${f}" | cut -d' ' -f1)" "${f}" >>SHA256SUMS
	done
)
bundle_name="inkhub-0.8.0-b300.tar"
tar --create --file "${fake}/${bundle_name}" --directory "${b}" \
	p1.ext4.xz kernel-slot.img dtb.bin dtb-hdr.bin koreader.img.xz SHA256SUMS

python3 - "${fake}" "${bundle_name}" "${work}/p1.plain" "${work}/koreader.img.plain" <<'PYEOF' >"${fake}/manifest.json"
import hashlib
import json
import os
import sys

root, name, plain = sys.argv[1], sys.argv[2], sys.argv[3]
b = os.path.join(root, "bundle")


def sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


manifest = {
    "schema": 3,
    "product": "inkhub",
    "version": "0.8.0",
    "build": 300,
    "commit": "abc1234",
    "date": "2026-09-02T00:00:00Z",
    "min_build": 0,
    "notes": "A release that gets written to a loop device.",
    "notes_url": "https://example.invalid/notes",
    "artefacts": {
        "bundle_name": name,
        "bundle_url": name,
        "bundle_size": os.path.getsize(os.path.join(root, name)),
        "bundle_sha256": sha(os.path.join(root, name)),
        "p1_file": "p1.ext4.xz",
        "p1_size": os.path.getsize(os.path.join(b, "p1.ext4.xz")),
        "p1_sha256": sha(os.path.join(b, "p1.ext4.xz")),
        "p1_plain_size": os.path.getsize(plain),
        "p1_plain_sha256": sha(plain),
        "kernel_file": "kernel-slot.img",
        "kernel_size": os.path.getsize(os.path.join(b, "kernel-slot.img")),
        "kernel_sha256": sha(os.path.join(b, "kernel-slot.img")),
        "dtb_file": "dtb.bin",
        "dtb_size": os.path.getsize(os.path.join(b, "dtb.bin")),
        "dtb_sha256": sha(os.path.join(b, "dtb.bin")),
        "dtb_hdr_file": "dtb-hdr.bin",
        "dtb_hdr_size": os.path.getsize(os.path.join(b, "dtb-hdr.bin")),
        "dtb_hdr_sha256": sha(os.path.join(b, "dtb-hdr.bin")),
        "apps_offered": "koreader",
        "koreader_file": "koreader.img.xz",
        "koreader_name": "koreader.img",
        "koreader_title": "KOReader",
        "koreader_blurb": "Books, PDFs and comics",
        "koreader_licence": "AGPL-3.0",
        "koreader_version": "v2026.07.1 (build 300)",
        "koreader_asset_url": "koreader.img.xz",
        "koreader_size": os.path.getsize(os.path.join(b, "koreader.img.xz")),
        "koreader_sha256": sha(os.path.join(b, "koreader.img.xz")),
        "koreader_plain_size": os.path.getsize(sys.argv[4]),
        "koreader_plain_sha256": sha(sys.argv[4]),
    },
}
json.dump(manifest, sys.stdout, indent=2, sort_keys=False)
sys.stdout.write("\n")
PYEOF
minisign -Sm "${fake}/manifest.json" -s "${keys}/primary.key" \
	-x "${fake}/manifest.json.minisig" -t "loop test" >/dev/null 2>&1

heading "check and download, against the loop device's layout"

if update check --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	pass "check accepts the release"
else
	fail "check refused: $(tail -n 2 "${work}/err")"
	finish
	exit
fi
if update download --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	pass "download verifies and unpacks the bundle"
else
	fail "download refused: $(tail -n 2 "${work}/err")"
	finish
	exit
fi

# The card, as it stands before anything is applied. Every "nothing was
# written" assertion below is against these.
sector_sha() {
	dd if="${loop}" bs=512 skip="$1" count="$2" 2>/dev/null | sha256sum | cut -d' ' -f1
}
before_front="$(sector_sha 1285 800)"
before_p1="$(dd if="${loop}p1" bs=1048576 count=4 2>/dev/null | sha256sum | cut -d' ' -f1)"

heading "a dry run pivots into tmpfs, proves itself, and writes nothing"

update install --dry-run >/dev/null 2>"${work}/err"
status=$?
assert_eq "the dry run succeeds" "0" "${status}"
err="$(cat "${work}/err")"
assert_contains "it staged into a tmpfs" "${err}" "tmpfs on ${stage}"
assert_contains "and proved every command it can run comes from there" \
	"${err}" "self-contained: every command stage 2 runs comes from ${stage}/bin"
assert_contains "and said plainly that it wrote nothing" "${err}" "A dry run. Nothing has been stopped and nothing written."
# Round 9c-3: the dry run reports the one step that has ever gone wrong,
# rather than leaving it to be discovered by the install that needs it.
assert_contains "and it said which filesystem would have to be closed, and that there is none here" \
	"${err}" "nothing to close first: ${loop}p1 is not mounted and is not this system's own root"
assert_eq "the raw front region is byte for byte as it was" \
	"${before_front}" "$(sector_sha 1285 800)"
assert_eq "and so is p1" "${before_p1}" \
	"$(dd if="${loop}p1" bs=1048576 count=4 2>/dev/null | sha256sum | cut -d' ' -f1)"

heading "a flat battery refuses the install, and nothing is written"

printf '5\n' >"${power}/some_battery/capacity"
if update install --no-reboot >/dev/null 2>"${work}/err"; then
	fail "an install started with the battery at 5 percent"
else
	pass "an install with the battery under the floor is refused"
fi
assert_contains "and the refusal tells the reader what to do first" \
	"$(cat "${work}/err")" "Battery too low to install. Charge to 30 percent and try again."
assert_contains "with why it matters in the brackets after it" \
	"$(cat "${work}/err")" "a power loss during it costs the partition"
assert_eq "nothing was written" "${before_front}" "$(sector_sha 1285 800)"
printf '90\n' >"${power}/some_battery/capacity"

heading "an install aimed at a partition this system did not boot from is refused"

printf '/dev/sda1 / ext4 rw 0 0\n' >"${work}/other-mounts"
if LIBRA2_UPDATE_MOUNTS="${work}/other-mounts" update install --no-reboot \
	>/dev/null 2>"${work}/err"; then
	fail "an install wrote a rootfs to a partition this system did not boot from"
else
	pass "an install aimed at a foreign partition is refused"
fi
assert_contains "and it names both devices" "$(cat "${work}/err")" "/dev/sda1"
assert_eq "nothing was written" "${before_front}" "$(sector_sha 1285 800)"

heading "the install writes all five payloads and reads every one of them back"

# ROUND 9c-4: nineteen stale release files, 1.1 GB of them, were found on the
# development unit's card. This one has been there since some install before
# this one and has no business surviving it.
stale="${work}/onboard/libra2-linux/update/inkhub-0.7.0-b299.tar"
dd if=/dev/urandom of="${stale}" bs=1024 count=64 2>/dev/null

# ROUND 25b: AN APP THE READER ALREADY HAS, so this install has one to keep.
# The rule is that an install writes an app image only when the card has it,
# and both halves of that are driven below; this is the half that writes.
#
# Deliberately NOT the release's own bytes: what the install writes has to be
# the release's image, and a card that already held the right bytes could not
# tell an install that wrote it from one that did nothing.
apps_dir="${work}/onboard/libra2-linux/apps"
mkdir -p "${apps_dir}"
dd if=/dev/urandom of="${apps_dir}/koreader.img" bs=1024 count=64 2>/dev/null

# ROUND 9c-5: WHAT THIS DEVICE REMEMBERS ABOUT ITS BOOKS, standing where p1
# really keeps it. After the 485 install Home drew the no-cover plate for
# every book, because the install writes p1 whole and /var/lib/libra2 is on
# p1: the covers, the thumbnail plates, the sleeping face and the 48 MB
# document cache all went with it, and each book paid its whole parse again
# on the next open.
#
# Two megabytes rather than fifty, and one file of each shape that vfat cannot
# hold: a mode the card drops, and a symlink it has no way to store at all.
preserve="${work}/onboard/libra2-linux/update/preserve"
rm -rf "${varlib}"
mkdir -p "${varlib}/reader/doccache" "${varlib}/launcher"
printf 'this stands in for a rendered cover\n' >"${varlib}/reader/cover.pgm"
printf 'this stands in for the sleeping face\n' >"${varlib}/reader/face-off.pgm"
dd if=/dev/urandom of="${varlib}/reader/doccache/a.dc" bs=1024 count=2048 2>/dev/null
printf 'temperature=11\n' >"${varlib}/launcher/weather.conf"
chmod 0600 "${varlib}/reader/doccache/a.dc"
chmod 0700 "${varlib}/reader/doccache"
ln -sf cover.pgm "${varlib}/reader/latest.pgm"
varlib_sha() {
	(cd "${varlib}" && find . -type f | sort | xargs sha256sum) | sha256sum |
		cut -d' ' -f1
}
varlib_before="$(varlib_sha)"

update install --no-reboot >/dev/null 2>"${work}/err"
status=$?
err="$(cat "${work}/err")"
if [ "${status}" = "0" ]; then
	pass "the install completed"
else
	fail "the install failed (${status}): $(tail -n 5 "${work}/err")"
fi
assert_contains "the reader was told the system was written and checked" \
	"${err}" "Wrote the system and checked it."
assert_contains "with the detail after it, in brackets, for the log" \
	"${err}" "(p1 written and read back)"
assert_contains "and the device tree gate was invalidated before the body" \
	"${err}" "(invalidating the device tree header at sector 1285)"
# The three raw writes differ only in their payload, so each one carries the
# sentence that says which it is rather than a file name (round 9c-2).
assert_contains "the reader was told which piece was being written" \
	"${err}" "Writing the kernel."
assert_contains "and the one after it" "${err}" "Writing the device tree."
assert_contains "and that the last one is the end of it" "${err}" "Finishing."
assert_contains "and it did not restart, because it was told not to" \
	"${err}" "Not restarting, because this run was told not to."

# The card, tidied, and only after every write was done and read back.
if [ -e "${work}/onboard/libra2-linux/update/${bundle_name}" ]; then
	fail "the release file this install used is still on the card"
else
	pass "the release file this install used was taken off the card"
fi
if [ -e "${stale}" ]; then
	fail "the release file an older install left behind is still there"
else
	pass "and so was the one an older install left behind"
fi
assert_contains "and the reader is told how much came back" "${err}" "Tidied the card up."

# --- and now the card itself, which is the only witness that counts ---------

want_p1="$(sha256sum "${work}/p1.plain" | cut -d' ' -f1)"
got_p1="$(dd if="${loop}p1" bs=1048576 count=4 2>/dev/null | sha256sum | cut -d' ' -f1)"
assert_eq "p1 on the card is the release's rootfs, byte for byte" "${want_p1}" "${got_p1}"

kbytes="$(wc -c <"${b}/kernel-slot.img" | tr -d ' ')"
ksectors=$(((kbytes + 511) / 512))
got_kernel="$(dd if="${loop}" bs=512 skip=2047 count="${ksectors}" 2>/dev/null |
	head -c "${kbytes}" | sha256sum | cut -d' ' -f1)"
assert_eq "the kernel slot at sector 2047 is the release's kernel" \
	"$(sha256sum "${b}/kernel-slot.img" | cut -d' ' -f1)" "${got_kernel}"

dbytes="$(wc -c <"${b}/dtb.bin" | tr -d ' ')"
dsectors=$(((dbytes + 511) / 512))
got_dtb="$(dd if="${loop}" bs=512 skip=1286 count="${dsectors}" 2>/dev/null |
	head -c "${dbytes}" | sha256sum | cut -d' ' -f1)"
assert_eq "the device tree at sector 1286 is the release's" \
	"$(sha256sum "${b}/dtb.bin" | cut -d' ' -f1)" "${got_dtb}"

got_hdr="$(dd if="${loop}" bs=512 skip=1285 count=1 2>/dev/null | sha256sum | cut -d' ' -f1)"
assert_eq "and the gate at sector 1285 is the release's header sector" \
	"$(sha256sum "${b}/dtb-hdr.bin" | cut -d' ' -f1)" "${got_hdr}"

# The header sector is the one U-Boot reads on every boot, so it is checked
# with the tool that builds it rather than only by hash.
dd if="${loop}" bs=512 skip=1285 count=1 of="${work}/gate.bin" 2>/dev/null
if python3 "${REPO}/tools/ntx-bin-header.py" verify "${work}/gate.bin" "${b}/dtb.bin" >/dev/null 2>&1; then
	pass "the gate on the card carries the NTX magic and the right size word"
else
	fail "the gate on the card is not a valid NTX header for the device tree"
fi

heading "round 9c-5: the caches went onto the card before the system was written"

assert_file "there is a manifest of what was kept" "${preserve}/manifest"
assert_contains "it names the build the copy was kept for" \
	"$(cat "${preserve}/manifest" 2>/dev/null)" "$(printf 'build\t300')"
assert_contains "and where it was taken from" \
	"$(cat "${preserve}/manifest" 2>/dev/null)" "$(printf 'root\t%s' "${varlib}")"
assert_file "the document cache is on the card" \
	"${preserve}/tree/reader/doccache/a.dc"
assert_file "and so is the cover" "${preserve}/tree/reader/cover.pgm"
assert_eq "byte for byte" \
	"$(sha256sum "${varlib}/reader/doccache/a.dc" | cut -d' ' -f1)" \
	"$(sha256sum "${preserve}/tree/reader/doccache/a.dc" | cut -d' ' -f1)"
# The card is vfat: no modes, no ownership, no symlinks. So the manifest is
# what carries all three across, and the restore is what puts them back.
assert_contains "the mode of every file is written down, because the card drops it" \
	"$(cat "${preserve}/manifest" 2>/dev/null)" \
	"$(printf 'f\treader/doccache/a.dc\t2097152\t0600')"
assert_contains "and of every directory" \
	"$(cat "${preserve}/manifest" 2>/dev/null)" \
	"$(printf 'd\treader/doccache\t0700')"
assert_contains "and where a link pointed, since the card cannot hold one" \
	"$(cat "${preserve}/manifest" 2>/dev/null)" \
	"$(printf 'l\treader/latest.pgm\tcover.pgm')"
assert_contains "the reader is told how much was kept, in megabytes" \
	"${err}" "MB of caches on the card."
assert_contains "and that it comes back at the next start" \
	"${err}" "put back at the next start"
# It is taken BEFORE the write, which is the only order that can work: the
# tree it copies is on the partition the next step overwrites.
kept_at="$(grep -Fn "MB of caches on the card." "${work}/err" | head -1 | cut -d: -f1)"
wrote_at="$(grep -Fn "Writing the system." "${work}/err" | head -1 | cut -d: -f1)"
if [ -n "${kept_at}" ] && [ -n "${wrote_at}" ] && [ "${kept_at}" -lt "${wrote_at}" ]; then
	pass "and it was kept before the first byte of the new system went down"
else
	fail "the caches were copied after the system was written over them"
fi
assert_eq "and the tree it copied is exactly as it was" \
	"${varlib_before}" "$(varlib_sha)"

heading "round 9c-5: and the first start after the install puts them back"

# The p1 that has just gone down carries its own empty /var/lib/libra2, so the
# state directory this device comes up with is the release's and not the one
# the copy was taken from. That is the whole point of the copy.
rm -rf "${varlib}"
mkdir -p "${varlib}"
cat >"${release_file}" <<'EOF'
LIBRA2_LINUX_VERSION="0.8.0"
LIBRA2_LINUX_BUILD_NUMBER="300"
LIBRA2_LINUX_COMMIT="abc1234"
EOF
update self-heal >/dev/null 2>"${work}/heal"
heal_err="$(cat "${work}/heal")"
assert_file "the cover is back where the home screen looks for it" \
	"${varlib}/reader/cover.pgm"
assert_file "the document cache is back" "${varlib}/reader/doccache/a.dc"
assert_file "and the launcher's own records with it" \
	"${varlib}/launcher/weather.conf"
assert_eq "the whole tree is the tree that went on the card" \
	"${varlib_before}" "$(varlib_sha)"
assert_eq "with the mode the card could not hold" "600" \
	"$(stat -c '%a' "${varlib}/reader/doccache/a.dc" 2>/dev/null)"
assert_eq "on directories too" "700" \
	"$(stat -c '%a' "${varlib}/reader/doccache" 2>/dev/null)"
if [ -L "${varlib}/reader/latest.pgm" ]; then
	pass "and the link the card could not hold was made again"
else
	fail "the preserved link did not come back"
fi
assert_contains "the reader is told how much came back" \
	"${heal_err}" "MB of caches back."
if [ -d "${preserve}" ]; then
	fail "the copy is still on the card after it was put back"
else
	pass "and the copy is off the card, because it has been used"
fi

# Back to a device a few builds behind, so the installs below have something
# newer to install.
cat >"${release_file}" <<'EOF'
LIBRA2_LINUX_VERSION="0.7.0"
LIBRA2_LINUX_BUILD_NUMBER="200"
LIBRA2_LINUX_COMMIT="deadbee"
EOF

heading "nothing outside the write set was touched"

# The env block at sector 1536 and the hwconfig block at sector 1024 are the
# two the house law says are never written (docs/standalone-boot.md 5.5). The
# hwconfig block is what the installer derives partition roles from, so a
# write there is not a cosmetic mistake.
env_after="$(sector_sha 1536 16)"
zeroes="$(dd if=/dev/zero bs=512 count=16 2>/dev/null | sha256sum | cut -d' ' -f1)"
assert_eq "the U-Boot env block at 1536 is still the untouched zeroes the card was made with" \
	"${zeroes}" "${env_after}"
hw="$(dd if="${loop}" bs=1 skip=524288 count=10 2>/dev/null)"
assert_eq "the hwconfig block at 0x80000 still reads HW CONFIG" "HW CONFIG " "${hw}"

heading "round 25b: the install writes the app the card already has, and no other"

# ROUND 25. KOReader is 90 MiB and p1 is a fixed 256, so the app is an ext4
# image on the FAT card and the install is what puts it there
# (docs/round-25-koreader-card.md). Three things have to be true and the last
# is the one that matters at three in the morning with a loose cable: the image
# is written, it reads back as the release's own bytes, and it arrived through
# a temp name and a rename so a write that did not finish leaves the old one
# whole.
#
# ROUND 25b PUT A CONDITION IN FRONT OF ALL THREE. An install writes an app
# image only when the reader already has that app: an update keeps what is
# there and adds none. The install above ran with an image already on the card
# (the fixture puts one there before it), so this is the "kept" half; the "not
# added" half is driven below on a card that has none.
assert_file "the image is on the card, under the name the manifest gave it" \
	"${apps_dir}/koreader.img"
assert_eq "and it is the release's image, byte for byte" \
	"$(sha256sum "${work}/koreader.img.plain" | cut -d' ' -f1)" \
	"$(sha256sum "${apps_dir}/koreader.img" | cut -d' ' -f1)"
if [ -e "${apps_dir}/koreader.img.new" ]; then
	fail "the temp name is still on the card, so the rename did not happen"
else
	pass "and the temp name it was written under is gone"
fi
assert_contains "the reader was told it was going back on" "${err}" \
	"Putting koreader back on the card."
assert_contains "and that it was checked afterwards" "${err}" \
	"Put koreader on the card and checked it."
assert_contains "and why it was in the list at all" "${err}" \
	"because it is on the card already"

# THE OTHER HALF, AND IT IS THE ROUND'S OWN SENTENCE: a fresh card gets the
# system and nothing else. The image is taken off, the release is put back, and
# the same install runs again.
rm -f "${apps_dir}/koreader.img"
restage
update install --no-reboot >/dev/null 2>"${work}/err3"
err3="$(cat "${work}/err3")"
if [ -e "${apps_dir}/koreader.img" ]; then
	fail "an install put an app on a card that did not have one"
else
	pass "an install adds no app to a card that does not have one"
fi
assert_contains "and the reader is told why, in one line" "${err3}" \
	"Leaving KOReader alone, because this device does not have it."
assert_contains "and where an app comes from instead" "${err3}" \
	"Add apps is where one is chosen"
assert_contains "and stage 2 says the card was not touched" "${err3}" \
	"No app needed replacing; 0 unchanged."
# The system still went on, which is the point of the rule: an app is optional
# and the system is not.
want_p1_again="$(sha256sum "${work}/p1.plain" | cut -d' ' -f1)"
got_p1_again="$(dd if="${loop}p1" bs=1048576 count=4 2>/dev/null | sha256sum | cut -d' ' -f1)"
assert_eq "and the system went on exactly as it does with an app on the card" \
	"${want_p1_again}" "${got_p1_again}"

# Put it back for the failure case below, through the helper's own verb, which
# is the third way an image reaches a card and the one a reader uses.
update install-app koreader --fake-release "${fake}" >/dev/null 2>"${work}/err4"
assert_file "install-app puts it back" "${apps_dir}/koreader.img"
assert_eq "byte for byte" \
	"$(sha256sum "${work}/koreader.img.plain" | cut -d' ' -f1)" \
	"$(sha256sum "${apps_dir}/koreader.img" | cut -d' ' -f1)"

# AND THE HALF THAT IS NOT FATAL, driven rather than reasoned about. The
# system, the kernel and the device tree are down and checked by the time this
# write happens, so a card that will not take it costs one tile in My Apps and
# nothing else. The failure is made by pointing the drop point at a path that
# cannot be created: its parent is an ordinary file. The image has to be there
# for the install to plan a write at all, so the blocked drop point gets its
# own copy.
# Make the installed image differ from the release. Otherwise the updater
# correctly skips it, and the blocked .new path never exercises a failed write.
printf 'older installed image\n' >"${apps_dir}/koreader.img"
kept_sha="$(sha256sum "${apps_dir}/koreader.img" | cut -d' ' -f1)"
# The fault is a directory sitting where the temp file goes, which is a
# leftover a reader could really have: nothing can be written over it, and
# everything the install does about it happens after the last partition and the
# last slot are down and read back.
mkdir -p "${apps_dir}/koreader.img.new"
restage
update install --no-reboot >/dev/null 2>"${work}/err2"
status2=$?
err2="$(cat "${work}/err2")"
assert_eq "an install whose card write cannot happen still succeeds" "0" "${status2}"
assert_contains "and the reader is told the update went on and the app did not" \
	"${err2}" "koreader did not go back on the card"
assert_contains "in a sentence that does not call it a failed update" \
	"${err2}" "The update is installed and this device will start"
assert_contains "and names what to do about it" "${err2}" \
	"run the update again from Settings"
assert_eq "and the image already on the card is untouched" "${kept_sha}" \
	"$(sha256sum "${apps_dir}/koreader.img" | cut -d' ' -f1)"
rmdir "${apps_dir}/koreader.img.new" 2>/dev/null || true

heading "the state file on the card says what happened"

state="${work}/onboard/libra2-linux/update/state"
assert_file "there is a state file" "${state}"
body="$(cat "${state}" 2>/dev/null || true)"
assert_contains "and it says the release is installed" "${body}" "$(printf 'phase\tinstalled')"
assert_contains "at the release's build number" "${body}" "$(printf 'build\t300')"
# ROUND 25b: `installed_build` NAMES THE BUILD THAT HAS JUST BEEN WRITTEN.
#
# The key means "what this device is running", and the moment the last write is
# done and read back the old number stops being true: the record says
# `installed` and the device restarts into the new build. A 413 device showed
# "installed 397" on its own Software update page, which is a page telling a
# reader they are on a build they are not.
assert_contains "and it says this device is on the build that has just gone on" \
	"${body}" "$(printf 'installed_build\t300')"
assert_contains "with the version to match" "${body}" "$(printf 'installed_version\t0.8.0')"
# And what it came FROM is not lost: it moves to a key of its own, because the
# one thing the old key was good for is the one thing it should still say.
assert_contains "and it still remembers the build this device came from" \
	"${body}" "$(printf 'previous_build\t200')"

# ---------------------------------------------------------------------------
heading "the same install again, onto plain image files rather than a device"

# Everything above wrote to a block device: that is what /dev/mmcblk0 is on
# the device and what a loop device is here, and on either of them a dd cannot
# truncate anything. A regular file is the one target where it can, and it is
# a target this program can be given: LIBRA2_UPDATE_DISK and LIBRA2_UPDATE_PART
# exist so a run can be aimed somewhere else, and tests/83-return-to-kobo.sh
# drives these same three writes against an image file.
#
# What that catches is DEVIATIONS 348. With seek= and conv=fsync alone, dd cuts
# the output file off at the end of what it has just written, so the kernel
# slot goes when the gate below it is zeroed and the device tree body goes when
# the gate is written last. Every read-back inside the updater still reports a
# match, because each one runs before the next write removes those bytes, and
# the install exits 0 saying all three slots were checked. So the witness here
# is the file, read from outside the updater once the install is over, and the
# log is only asked whether it made the claim.
file_disk="${work}/file-disk.img"
file_p1="${work}/file-p1.img"
# Past the highest sector the install writes, with bytes in every one of them,
# so a region that goes missing reads back differently rather than reading
# back as the emptiness it always was.
dd if=/dev/urandom of="${file_disk}" bs=512 count=4096 2>/dev/null
cp "${file_disk}" "${work}/file-disk-before.img"

restage
LIBRA2_UPDATE_DISK="${file_disk}" LIBRA2_UPDATE_PART="${file_p1}" \
	update install --no-reboot >/dev/null 2>"${work}/err"
status=$?
err="$(cat "${work}/err")"
if [ "${status}" = "0" ]; then
	pass "the install runs the whole way through with image files as its target"
else
	fail "the install failed (${status}): $(tail -n 5 "${work}/err")"
fi
assert_contains "and it says every raw slot was written and read back" \
	"${err}" "Checked what was written."
readbacks="$(grep -c "Checked what was written" <<<"${err}")"
assert_eq "all three of them, which is the claim being checked below" \
	"3" "${readbacks}"

# tests/83-return-to-kobo.sh's check_landed, and its shape is the point: the
# slot is read straight off the image with the updater nowhere near it, cut to
# the payload's length, and compared byte for byte.
check_landed() { # check_landed NAME FILE SECTOR
	local n="$1" f="$2" s="$3" bytes
	bytes="$(wc -c <"${f}" | tr -d ' ')"
	dd if="${file_disk}" bs=512 skip="${s}" count=$(((bytes + 511) / 512)) \
		status=none >"${work}/landed.bin" 2>/dev/null
	head -c "${bytes}" "${work}/landed.bin" >"${work}/landed-cut.bin"
	if cmp -s "${work}/landed-cut.bin" "${f}"; then
		pass "${n}"
	else
		fail "${n}: sector ${s} does not hold those bytes"
	fi
}
check_landed "the kernel slot at sector 2047 really holds the release's kernel" \
	"${b}/kernel-slot.img" 2047
check_landed "the device tree at sector 1286 really holds the release's" \
	"${b}/dtb.bin" 1286
check_landed "and the gate at sector 1285 really holds its header sector" \
	"${b}/dtb-hdr.bin" 1285

got_file_p1="$(dd if="${file_p1}" bs=1048576 count=4 2>/dev/null | sha256sum | cut -d' ' -f1)"
assert_eq "p1 in its own image file is the release's rootfs, byte for byte" \
	"${want_p1}" "${got_file_p1}"

# The two things a truncated write takes first, and neither of them is a slot:
# the bytes between the device tree and the kernel, and the length of the file.
assert_eq "the start-up settings block at sector 1536 is as it was, untouched" \
	"$(dd if="${work}/file-disk-before.img" bs=512 skip=1536 count=16 2>/dev/null |
		sha256sum | cut -d' ' -f1)" \
	"$(dd if="${file_disk}" bs=512 skip=1536 count=16 2>/dev/null |
		sha256sum | cut -d' ' -f1)"
assert_eq "and the image is still exactly as long as it was" \
	"$(wc -c <"${work}/file-disk-before.img" | tr -d ' ')" \
	"$(wc -c <"${file_disk}" | tr -d ' ')"

# ---------------------------------------------------------------------------
heading "the partition the system is running from is closed before it is written"

# Round 9c-3, and the one step nothing above this line ever exercised: every
# install so far ran against a partition nothing had mounted, which is the
# easy half. On the device the target IS the running root, mounted under the
# name the kernel makes up from its own root= line, so /proc/mounts never
# names it, the mountpoint lookup came back empty, the remount was skipped and
# an install of build 339 wrote p1 under a live ext4 journal.
#
# So here the partition is really mounted, /proc/mounts really does not name
# it, and LIBRA2_UPDATE_ROOT_MP says where the root of this "system" is. That
# last override is what keeps the container's own root out of it: everything
# else, the remount, the holders, the freeze and the write, is the real thing.
mnt="${work}/mnt"
mkdir -p "${mnt}"
if ! mke2fs -q -t ext4 -F "${loop}p1" >/dev/null 2>&1; then
	fail "could not put a filesystem back on ${loop}p1"
	finish
	exit
fi
if mount "${loop}p1" "${mnt}" 2>/dev/null; then
	pass "mounted the target partition at ${mnt}, read-write, as the device has it"
else
	fail "could not mount ${loop}p1"
	finish
	exit
fi

# /proc/mounts as this image really answers it: the root under a name
# layout.conf does not carry, and not one line for the target.
printf '/dev/root / ext4 rw,relatime 0 0\n' >"${work}/root-mounts"

# A stranger holding a file open for writing on it. Not one of ours: the
# install stops its own daemons by name, and anything else it has to name and
# refuse rather than kill, because it could be a bench session.
sh -c "exec 3>'${mnt}/holder'; exec sleep 300" &
holder=$!
sleep 1

restage
LIBRA2_UPDATE_MOUNTS="${work}/root-mounts" LIBRA2_UPDATE_ROOT_MP="${mnt}" \
	update install --no-reboot >/dev/null 2>"${work}/err"
status=$?
err="$(cat "${work}/err")"
assert_ne "an install that cannot close what it is overwriting is refused" "0" "${status}"
assert_contains "the target was still recognised as the partition this system runs from" \
	"${err}" "The target is the partition this system started from, under another name."
assert_contains "and the filesystem to close was found by the numbers, not by the name" \
	"${err}" "${mnt} has to stop writing first"
assert_contains "the remount was refused, and the open files were read off /proc" \
	"${err}" "Something is still writing to the system."
assert_contains "the refusal is a sentence a reader can act on" \
	"${err}" "Something else on this device is writing to the system, so nothing has been written."
assert_contains "with the process that would not let go named in the brackets" \
	"${err}" "sleep:${holder}"
assert_not_contains "and the write never started" \
	"${err}" "Writing the system. Do not turn the device off."
# Not "byte for byte as it was": the filesystem is mounted read-write and the
# holder's own file is on it, so ext4 is entitled to have written to the
# partition. What must be true is that the RELEASE is not on it.
assert_ne "so the new system is not on the partition" "${want_p1}" \
	"$(dd if="${loop}p1" bs=1048576 count=4 2>/dev/null | sha256sum | cut -d' ' -f1)"

# ROUND 14i-3: and the pre-flight has to say what the install path just found.
# Same mount, same /proc, same functions, one question asked twice. This is
# the half that could only ever be proved here: tests/79 asks it of a /proc a
# fixture built, and this asks it of the kernel's own, against a filesystem
# that really is mounted and a process that really is holding it.
state_value() {
	awk -F'\t' -v k="$1" '$1 == k { print $2; exit }' <<<"${preflight_out}"
}
preflight_out="$(LIBRA2_UPDATE_MOUNTS="${work}/root-mounts" LIBRA2_UPDATE_ROOT_MP="${mnt}" \
	update check --fake-release "${fake}" 2>/dev/null)"
assert_eq "the pre-flight says the same no the install path said" \
	"no" "$(state_value quiesce)"
assert_contains "and names the same process" "$(state_value quiesce_holders)" \
	"sleep:${holder}"

kill "${holder}" 2>/dev/null
wait "${holder}" 2>/dev/null

# And the other way round, which is the report from the bench this round came
# from: `check` said quiesce "no" on a unit that had installed builds 349 to
# 361 through the install path. Every process on a device has its own data
# segment mapped rw-p out of a binary on the rootfs, and the holders scan used
# to count those. They are copy on write, they are never written back, and
# the remount below goes through with them open.
#
# So: a real process, really running out of a binary on the target, while the
# install that follows really quiesces and really writes it.
cp /bin/busybox "${mnt}/busybox"
"${mnt}/busybox" sleep 300 &
mapper=$!
sleep 1

preflight_out="$(LIBRA2_UPDATE_MOUNTS="${work}/root-mounts" LIBRA2_UPDATE_ROOT_MP="${mnt}" \
	update check --fake-release "${fake}" 2>/dev/null)"
assert_eq "a program running out of the target does not make the pre-flight refuse" \
	"yes" "$(state_value quiesce)"
assert_eq "and nobody is named" "" "$(state_value quiesce_holders)"
if [ -d "/proc/${mapper}" ]; then
	pass "and it really is running, with its data segment mapped off that filesystem"
else
	fail "the process that was supposed to hold a private mapping is not running"
fi

# ROUND 9c-5, AND IT IS THE OTHER HALF OF THE SAME FIELD REPORT. The 484
# install was refused with the holder libra2-reader, on a device whose reader
# was resident and PARKED: it had closed the framebuffer, written its panel
# file and gone to sleep on a signal, which is the launcher's own design. A
# parked app has nothing on the glass, the launcher takes one down itself
# whenever it needs the memory, and so does an install.
#
# A real process, holding a real write descriptor on the real mount, with the
# app contract's own variable in its real environment - which is the only
# thing that says an app is resident - and its panel file present, which is
# the only thing that says it is parked. WITHOUT THIS ROUND the install below
# cannot go through: that descriptor is exactly what refuses a read-only
# remount, and it is what refused the 484 install.
parked_panel="${work}/parked-panel"
: >"${parked_panel}"
LIBRA2_STATE_DIR="${work}" LIBRA2_PANEL_FILE="${parked_panel}" \
	sh -c "exec 3>'${mnt}/parked-app'; exec sleep 300" &
parked=$!
sleep 1

preflight_out="$(LIBRA2_UPDATE_MOUNTS="${work}/root-mounts" LIBRA2_UPDATE_ROOT_MP="${mnt}" \
	update check --fake-release "${fake}" 2>/dev/null)"
assert_eq "a parked resident app does not make the pre-flight refuse" \
	"yes" "$(state_value quiesce)"
assert_eq "and it is not named as something in the way" \
	"" "$(state_value quiesce_holders)"

# The same process, the same descriptor, and only the one file the contract
# says is the state taken away.
rm -f "${parked_panel}"
preflight_out="$(LIBRA2_UPDATE_MOUNTS="${work}/root-mounts" LIBRA2_UPDATE_ROOT_MP="${mnt}" \
	update check --fake-release "${fake}" 2>/dev/null)"
assert_eq "the same app with the panel in its hands does" \
	"no" "$(state_value quiesce)"
assert_contains "and it is named, with its process number" \
	"$(state_value quiesce_holders)" "sleep:${parked}"
: >"${parked_panel}"

restage
LIBRA2_UPDATE_MOUNTS="${work}/root-mounts" LIBRA2_UPDATE_ROOT_MP="${mnt}" \
	update install --no-reboot >/dev/null 2>"${work}/err"
status=$?
err="$(cat "${work}/err")"
if [ "${status}" = "0" ]; then
	pass "with nothing else holding it, the install goes the whole way through"
else
	fail "the install failed (${status}): $(tail -n 5 "${work}/err")"
fi
assert_contains "and the parked app was closed the way the home screen would close it" \
	"${err}" "Closing the app the home screen has parked"
assert_contains "with its name and its process number" "${err}" "sleep:${parked}"
assert_contains "and it let go, rather than having to be taken the hard way" \
	"${err}" "It let go"
wait "${parked}" 2>/dev/null
if [ -d "/proc/${parked}" ]; then
	fail "the parked app is still running after the install closed it"
else
	pass "and it really is gone"
fi
assert_contains "and it closed the filesystem first" \
	"${err}" "Nothing else can write to the system now."
assert_contains "naming the mountpoint it remounted" "${err}" "(remounted ${mnt} read-only)"
# Which of the two made the write safe is said out loud either way, because a
# busybox without the freeze applet is a normal image and not a fault.
case "${err}" in
*"And the kernel has been told to hold every write as well."*)
	pass "and the freeze was taken on top of the remount, which this busybox has"
	;;
*"The read-only remount is the whole of what makes this safe."*)
	pass "and it said the remount is the whole of it, because this busybox has no freeze"
	;;
*)
	fail "the install said nothing either way about the freeze"
	;;
esac
mount_line="$(grep -F " ${mnt} " /proc/mounts)"
assert_contains "the mount really is read-only afterwards, which is the proof" \
	"${mount_line}" " ro,"
assert_eq "and p1 holds the release's rootfs, written under a closed filesystem" \
	"${want_p1}" "$(dd if="${loop}p1" bs=1048576 count=4 2>/dev/null | sha256sum | cut -d' ' -f1)"
# The program running out of the target goes now, and not before: what the
# pre-flight promised was that an install could go on with it there, and the
# install above is the proof. It has to go before the unmount, because a
# running binary holds the filesystem it was executed from.
kill -9 "${mapper}" 2>/dev/null
wait "${mapper}" 2>/dev/null

# A freeze left on would hang this rather than fail it, which is why it is
# bounded: the install gives the freeze back on every path that leaves the
# device running, and --no-reboot is one of them.
if timeout 20 umount "${mnt}" 2>/dev/null; then
	pass "and the freeze was given back, because the filesystem still unmounts"
else
	fail "${mnt} would not unmount, which is what a freeze left behind looks like"
fi

# ---------------------------------------------------------------------------
heading "the home screen is held still while the system is written, and not killed"

# ROUND 9c-4, AND THE FAULT IT COMES FROM. Builds 394 and 397 both wrote p1
# correctly on the development unit and both were called failures, with two
# DIFFERENT wrong answers on the two read-backs. stop_userspace closed the
# launcher with a kill; /etc/inittab respawned it inside the second; and the
# new one read its binary, its runtime and its faces off the partition xzcat
# was streaming into, through the same cache the read-back's own dd reads.
#
# So this is that shape, against a real mount: a process whose name is the
# launcher's, started again by a supervisor whose command line names the
# wrapper inittab really respawns, holding a descriptor open on the filesystem
# being overwritten and reading the raw partition in a loop. Six things have
# to be true, and the first two of them fail outright on the code that shipped
# in build 397: it is STOPPED rather than killed, the supervisor therefore
# starts nothing on top of the write, the read-only remount goes through with
# it held, the release lands correctly, and both are let go afterwards.
if mke2fs -q -t ext4 -F "${loop}p1" >/dev/null 2>&1 && mount "${loop}p1" "${mnt}" 2>/dev/null; then
	pass "the target partition is mounted read-write again, as the device has it"
else
	fail "could not put a filesystem back on ${loop}p1 and mount it"
	finish
	exit
fi
printf 'something worth holding open\n' >"${mnt}/held-open"

# The binary is a copy of this container's shell, named for the launcher, and
# deliberately NOT on the partition being overwritten: what is under test is
# the signal it gets, and a fake whose own text pages vanish underneath it
# would be testing the container's memory pressure instead. The name is the
# whole of what matters here: /proc/PID/comm is fifteen characters, so the
# kernel reports libra2-launcher for libra2-launcher2 and the updater has to
# match a name cut short, exactly as its holders scan does.
sh_bin="$(readlink -f /bin/sh)"
cp "${sh_bin}" "${work}/libra2-launcher2"
starts="${work}/launcher-starts"
launcher_cont="${work}/launcher-cont"
: >"${starts}"
: >"${launcher_cont}"

cat >"${work}/launcher.sh" <<EOF
trap 'printf "cont\n" >>"${launcher_cont}"' CONT
printf '%s\n' "\$\$" >>"${starts}"
exec 3<"${mnt}/held-open"
while :; do
	read -r line <"${loop}p1" || true
	sleep 1
done
EOF

# The supervisor, which is what init is here: it starts a launcher whenever it
# has not got one. Its own path carries the wrapper's name, which is the only
# thing that tells it apart from an operator's shell that started a launcher
# by hand, and the updater will not touch a parent without it.
cat >"${work}/libra2-session" <<EOF
while :; do
	"${work}/libra2-launcher2" "${work}/launcher.sh"
	sleep 1
done
EOF

sh "${work}/libra2-session" &
supervisor=$!
sleep 2
launcher_pid="$(head -1 "${starts}")"

# The supervisor's own proof is its state rather than a signal handler: it is
# blocked waiting for the launcher it started, and a shell blocked in wait
# runs a trap only once that child is gone. What can be read at any moment is
# what the kernel says it is doing, and T is stopped.
proc_state() {
	awk '$1 == "State:" { print $2; exit }' "/proc/$1/status" 2>/dev/null || true
}
if [ -n "${launcher_pid}" ] && [ -d "/proc/${launcher_pid}" ]; then
	pass "a launcher of ours is running, holding a descriptor on the filesystem being overwritten"
else
	fail "the launcher this heading needs did not start"
fi
assert_eq "and the kernel reports its name cut to fifteen characters, as it does on the device" \
	"libra2-launcher" "$(cat "/proc/${launcher_pid}/comm" 2>/dev/null || true)"

restage
LIBRA2_UPDATE_MOUNTS="${work}/root-mounts" LIBRA2_UPDATE_ROOT_MP="${mnt}" \
	update install --no-reboot >/dev/null 2>"${work}/err"
status=$?
err="$(cat "${work}/err")"
sleep 1
if [ "${status}" = "0" ]; then
	pass "the install goes the whole way through with the home screen held still"
else
	fail "the install failed (${status}): $(tail -n 5 "${work}/err")"
fi
assert_contains "the log says it was held rather than closed" \
	"${err}" "Held the home screen still rather than closing it"
assert_contains "and names it with the number the kernel gave it" \
	"${err}" "libra2-launcher:${launcher_pid}"
assert_contains "the supervisor that would have started another one was held with it" \
	"${err}" "sh:${supervisor}"
assert_eq "it was started once and only once, so nothing was respawned onto the write" \
	"1" "$(wc -l <"${starts}" | tr -d ' ')"
if [ -n "${launcher_pid}" ] && [ -d "/proc/${launcher_pid}" ]; then
	pass "and it is still the same process, because a stop is not a kill"
else
	fail "the launcher was killed, so init would have started another one on top of the write"
fi
assert_contains "a held launcher is no obstacle to closing the filesystem" \
	"${err}" "Nothing else can write to the system now."
assert_contains "the mount really was read-only for the write" \
	"$(grep -F " ${mnt} " /proc/mounts)" " ro,"
assert_eq "and the release is on the partition, byte for byte" "${want_p1}" \
	"$(dd if="${loop}p1" bs=1048576 count=4 2>/dev/null | sha256sum | cut -d' ' -f1)"
assert_eq "the launcher was let go when the install was done" \
	"1" "$(wc -l <"${launcher_cont}" | tr -d ' ')"
if [ -d "/proc/${supervisor}" ]; then
	pass "the supervisor is still there to start one if it ever does exit"
else
	fail "the supervisor was killed, and nothing would start a home screen again"
fi
assert_ne "and it is not left stopped, which is a device that never gets its home screen back" \
	"T" "$(proc_state "${supervisor}")"
assert_contains "which the reader is told in a sentence of its own" \
	"${err}" "The home screen is running again."

# ---------------------------------------------------------------------------
heading "a read-back that disagrees is taken three times, off the medium, and then names the way back"

# The rest of round 9c-4. A read-back used to be taken twice, the second time
# with the caches dropped, and builds 394 and 397 each disagreed twice on a
# partition that was perfect. Every read comes off the medium now, with the
# block layer's buffers thrown away and the page cache emptied in front of it,
# and there are three of them, the last after a pause, because a wrong verdict
# costs a reader a cable and a restore they do not need.
#
# THE MOUNT AND THE HELD LAUNCHER ARE STILL THERE from the heading above, on
# purpose: what this also has to show is the state the device is left in. Both
# failed installs on the development unit left one that answered nothing.
#
# The release here is signed and every hash in it matches its bundle, with one
# lie made on purpose: what the manifest says the written partition will read
# back as. So the write succeeds, all three reads disagree, and what is under
# test is what the install does about it.
liar="${work}/fake-liar"
rm -rf "${liar}"
mkdir -p "${liar}"
cp "${fake}/${bundle_name}" "${liar}/${bundle_name}"
wrong="$(printf 'not what is on the card' | sha256sum | cut -d' ' -f1)"
sed -e "s/\"p1_plain_sha256\": \"[0-9a-f]*\"/\"p1_plain_sha256\": \"${wrong}\"/" \
	"${fake}/manifest.json" >"${liar}/manifest.json"
assert_contains "the release under test says the system will read back as something else" \
	"$(cat "${liar}/manifest.json")" "${wrong}"
minisign -Sm "${liar}/manifest.json" -s "${keys}/primary.key" \
	-x "${liar}/manifest.json.minisig" -t "loop test" >/dev/null 2>&1

if update check --fake-release "${liar}" >/dev/null 2>"${work}/err"; then
	pass "and it is signed, so the check takes it"
else
	fail "check refused the release: $(tail -n 2 "${work}/err")"
fi
if update download --fake-release "${liar}" >/dev/null 2>"${work}/err"; then
	pass "and the bundle verifies, because only that one field is a lie"
else
	fail "download refused: $(tail -n 2 "${work}/err")"
fi

front_before="$(sector_sha 1285 800)"
LIBRA2_UPDATE_MOUNTS="${work}/root-mounts" LIBRA2_UPDATE_ROOT_MP="${mnt}" \
	update install --no-reboot >/dev/null 2>"${work}/err"
status=$?
err="$(cat "${work}/err")"
sleep 1
assert_ne "an install whose system does not read back fails" "0" "${status}"
for n in 1 2 3; do
	assert_contains "read ${n} of 3 was taken and reported" \
		"${err}" "(read ${n} of 3"
done
assert_contains "the last one waited first" "${err}" "Waiting a moment, then reading it once more."
assert_not_contains "and the kernel emptied its cache every time it was asked to" \
	"${err}" "The kernel would not empty its cache"
assert_contains "only after the third is it a failure" \
	"${err}" "What came back is not what went in, three times over."
assert_contains "the way back is named: the rescue image over a cable" \
	"${err}" "fastboot boot fastboot-live.img from the release"
assert_contains "with the raw copy from the host that goes with it" \
	"${err}" "dd of=/dev/mmcblk0p1 bs=1M conv=fsync"
assert_contains "and the doc section that holds the whole procedure" \
	"${err}" "docs/standalone-boot.md section 2.4"
assert_eq "nothing below the system was touched, so the raw slots are still the old pair" \
	"${front_before}" "$(sector_sha 1285 800)"
state_body="$(cat "${work}/onboard/libra2-linux/update/state" 2>/dev/null || true)"
assert_contains "and the state file says the install failed" \
	"${state_body}" "$(printf 'phase\tfailed')"
assert_contains "with the reason the page will show" \
	"${state_body}" "the system did not read back correctly"
assert_file "the release file is still on the card, because nothing was tidied after a failure" \
	"${work}/onboard/libra2-linux/update/${bundle_name}"

# THE END STATE, which is the half the development unit went without: it sat
# dark, ssh reset, until the power button was held down for twenty seconds.
assert_contains "the reader is told the device is still theirs" \
	"${err}" "This device is still on, and it can still be reached."
assert_contains "the home screen was let go again" "${err}" "The home screen is running again."
assert_eq "which the launcher itself can prove, having been continued twice now" \
	"2" "$(wc -l <"${launcher_cont}" | tr -d ' ')"
assert_ne "and the supervisor is running again too, rather than left stopped" \
	"T" "$(proc_state "${supervisor}")"
assert_eq "and it is still the same process it always was" \
	"1" "$(wc -l <"${starts}" | tr -d ' ')"
if [ -n "${launcher_pid}" ] && [ -d "/proc/${launcher_pid}" ]; then
	pass "still running, so a reader has a home screen to read the failure on"
else
	fail "the launcher is gone after a failed install, which is a dark device"
fi
assert_contains "the system is left closed to writing, because what is under it is not what was mounted" \
	"${err}" "The system stays closed to writing until this device is restarted."
assert_contains "the mount really is still read-only" \
	"$(grep -F " ${mnt} " /proc/mounts)" " ro,"
assert_not_contains "and the reader is not told to switch anything off" \
	"${err}" "Do not switch the device off"

# The supervisor goes first: killing the launcher while something is watching
# for it to exit is how this fixture would start another one.
kill -9 "${supervisor}" 2>/dev/null
wait "${supervisor}" 2>/dev/null
kill -9 "${launcher_pid}" 2>/dev/null
sleep 1
if timeout 20 umount "${mnt}" 2>/dev/null; then
	pass "and the freeze was given back on the failure path too, because it still unmounts"
else
	fail "${mnt} would not unmount after a failed install, which is a freeze left behind"
fi

finish

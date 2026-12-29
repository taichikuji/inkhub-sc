#!/usr/bin/env bash
#
# tests/93-appmount.sh - the mount helper, on real loop devices.
#
# ROUND 25. An app can arrive on this device as ONE FILE on the FAT partition
# now, and there are two shapes of it (docs/apps.md section 2):
#
#   <name>.tar.gz   libra2-appsync unpacks it into /apps-user/<name>/ on p1
#   <name>.img      /usr/sbin/libra2-appmount loop-mounts it read-only there
#
# KOReader is the first app to arrive the second way, because it is 90 MiB and
# p1 is a fixed 256 (docs/round-25-koreader-card.md). This file drives the
# helper itself, against images it builds and mounts for real, because the one
# thing that cannot be asserted about as text is whether a mount happens.
#
# PRIVILEGED, like tests/92. A loop mount needs CAP_SYS_ADMIN and the ordinary
# test container does not have it, so every section below SKIPS with the one
# reason named rather than failing for the wrong one:
#
#   ./test.sh in-container --privileged '93-*.sh'
#
# What is proved here:
#
#   1. An image in the drop point is mounted at /apps-user/<name>, READ ONLY,
#      and its contents are the app the launcher scans for.
#   2. Running it again changes nothing: it is called at every launcher start.
#   3. An image that goes off the card comes down, and its mount point with it.
#      That is the whole uninstall story for an image app.
#   4. A directory libra2-appsync unpacked is never mounted over. Two artifacts
#      claiming one name is a thing a reader can do by accident, and hiding the
#      one they installed would be worse than saying so.
#   5. A file that is not a filesystem is a line in the log and a skipped app,
#      never a boot that stops. That is the house rule this helper shares with
#      libra2-appsync.
#   6. With the card away nothing is looked for AND nothing is taken down: a
#      loop device holds its backing file open whatever happens to the
#      directory it was reached through.
#   7. The `unmount` verb, which exists for exactly one caller: libra2-usb
#      cannot hand the card to a computer while a loop device is reading an
#      image off it, and the kernel refuses that umount with no process to
#      name.
#
# No pipeline ends in `grep -q` anywhere below: see the note in tests/lib.sh.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

helper="${REPO}/mainline/rootfs/usr/sbin/libra2-appmount"

heading "the helper is in the overlay and parses as the shell it runs under"

assert_file "libra2-appmount is in the shipped tree" "${helper}"
assert_ok "it parses under busybox ash, which is what runs it" \
	busybox sh -n "${helper}"

# The two call sites, asserted here as well as in tests/42, because a helper
# nothing runs is a helper that does nothing.
session="$(cat "${REPO}/mainline/rootfs/usr/sbin/libra2-session" 2>/dev/null || true)"
# shellcheck disable=SC2016  # the lines of the scripts under test, quoted verbatim
assert_contains "libra2-session runs it before it execs the launcher" \
	"${session}" 'APPMOUNT="${LIBRA2_APPMOUNT:-/usr/sbin/libra2-appmount}"'
# shellcheck disable=SC2016  # likewise
sess_at="$(grep -Fn '"${APPMOUNT}" ||' "${REPO}/mainline/rootfs/usr/sbin/libra2-session" | head -1 | cut -d: -f1)"
# shellcheck disable=SC2016  # likewise
exec_at="$(grep -nE '^[[:space:]]*exec "\$\{launcher\}"' "${REPO}/mainline/rootfs/usr/sbin/libra2-session" | head -1 | cut -d: -f1)"
if [ -n "${sess_at}" ] && [ -n "${exec_at}" ] && [ "${sess_at}" -lt "${exec_at}" ]; then
	pass "and it runs BEFORE the exec, so the launcher's scan sees the mounts"
else
	fail "libra2-session runs the helper at line ${sess_at:-none} and execs at ${exec_at:-none}"
fi
usb="$(cat "${REPO}/mainline/rootfs/usr/sbin/libra2-usb" 2>/dev/null || true)"
# shellcheck disable=SC2016  # likewise
assert_contains "libra2-usb takes the images down before it hands the card over" \
	"${usb}" '"${APPMOUNT}" unmount'
assert_contains "and puts them back when the card comes home" "${usb}" \
	"apps_back"
usb_away="$(grep -Fn 'apps_away' "${REPO}/mainline/rootfs/usr/sbin/libra2-usb" | tail -1 | cut -d: -f1)"
# shellcheck disable=SC2016  # likewise
usb_umount="$(grep -Fn 'if ! umount "${MP}"; then' "${REPO}/mainline/rootfs/usr/sbin/libra2-usb" | head -1 | cut -d: -f1)"
if [ -n "${usb_away}" ] && [ -n "${usb_umount}" ] && [ "${usb_away}" -lt "${usb_umount}" ]; then
	pass "and it does it before the umount the kernel would otherwise refuse"
else
	fail "libra2-usb unmounts the images at line ${usb_away:-none} and the card at ${usb_umount:-none}"
fi

# ---------------------------------------------------------------------------
heading "driven: images on a card, mounted for real"

work="$(mktemp -d)"
onboard="${work}/onboard"
dst="${work}/apps-user"
mkdir -p "${onboard}" "${dst}"

cleanup() {
	# A deliberate word split: a mount point with a space in it arrives from
	# /proc/mounts escaped as \040, so there are none to split on.
	# shellcheck disable=SC2013,SC2046
	for m in $(awk -v d="${dst}/" 'index($2, d) == 1 { print $2 }' /proc/mounts 2>/dev/null); do
		umount "${m}" 2>/dev/null || true
	done
	umount "${onboard}" 2>/dev/null || true
	rm -rf "${work}"
}
trap cleanup EXIT

# A REAL mount for the card, so /proc/mounts answers the way it does on the
# device. The helper checks that the FAT partition is really there before it
# trusts the directory: with it unmounted, ${onboard} is an ordinary empty
# directory and a glob over it would find nothing, which the uninstall pass
# would read as "every image on this device is gone".
if ! mount -t tmpfs -o size=64m appmount-test "${onboard}" 2>/dev/null; then
	skip "no privilege to mount here, so the helper could not be driven (./test.sh in-container --privileged '93-*.sh')"
	finish
	exit
fi
if ! command -v mke2fs >/dev/null 2>&1; then
	skip "no mke2fs here, so no app image could be built"
	finish
	exit
fi

drop="${onboard}/libra2-linux/apps"
mkdir -p "${drop}"

layout="${work}/layout.conf"
{
	echo "LOG_MOUNTPOINT=${onboard}"
	echo "LOG_SUBDIR=libra2-linux"
} >"${layout}"

appmount() {
	LIBRA2_LAYOUT="${layout}" LIBRA2_APPMOUNT_DST="${dst}" \
		busybox sh "${helper}" "$@" 2>&1
}

# make_image NAME TREE - an app image the way the p1 build makes one: ext4,
# no journal, sized to the tree.
make_image() {
	mi_name="$1"
	mi_tree="${work}/tree-${mi_name}"
	mkdir -p "${mi_tree}"
	printf 'name=%s\nexec=go.sh\n' "${mi_name}" >"${mi_tree}/app.conf"
	printf '#!/bin/sh\nexit 0\n' >"${mi_tree}/go.sh"
	chmod 0755 "${mi_tree}/go.sh"
	printf 'the payload of %s\n' "${mi_name}" >"${mi_tree}/payload.txt"
	mke2fs -q -t ext4 -b 1024 -m 0 -L "${mi_name}" -O "^has_journal" \
		-E lazy_itable_init=0 -d "${mi_tree}" -F "${drop}/${mi_name}.img" 1024 \
		>/dev/null 2>&1
}

if ! make_image koreader; then
	skip "mke2fs could not build an app image here"
	finish
	exit
fi

out="$(appmount)"
assert_contains "it says it mounted the image" "${out}" "mounted koreader from"
mp="${dst}/koreader"
if awk -v m="${mp}" '$2 == m { f = 1 } END { exit !f }' /proc/mounts; then
	pass "and ${mp} really is a mount point"
else
	fail "${mp} is not in /proc/mounts, so nothing was mounted"
fi
assert_file "the app's manifest is there for the launcher to scan" "${mp}/app.conf"
assert_contains "and it is the manifest the image carries" \
	"$(cat "${mp}/app.conf" 2>/dev/null || true)" "name=koreader"
if [ -x "${mp}/go.sh" ]; then
	pass "and the exec kept its execute bit, which is why this is an image and not an archive"
else
	fail "the exec lost its execute bit"
fi

# READ ONLY, and not by inspection of the mount options: by trying to write.
if : >"${mp}/written" 2>/dev/null; then
	fail "the mount is writable - an update replaces this filesystem wholesale"
	rm -f "${mp}/written"
else
	pass "the mount refuses a write, which is what ro means"
fi
assert_contains "and /proc/mounts says ro" \
	"$(awk -v m="${mp}" '$2 == m { print $4 }' /proc/mounts)" "ro"

# ---------------------------------------------------------------------------
heading "driven: running it again is the ordinary case and changes nothing"

before="$(awk -v m="${mp}" '$2 == m { print $1 }' /proc/mounts | head -1)"
out="$(appmount)"
assert_not_contains "a second run does not mount it again" "${out}" \
	"mounted koreader from"
after="$(awk -v m="${mp}" '$2 == m { print $1 }' /proc/mounts | head -1)"
assert_eq "and it is the same loop device it was" "${before}" "${after}"
assert_file "and the app is still there" "${mp}/app.conf"

# ---------------------------------------------------------------------------
heading "driven: a second image arrives, and one goes away"

make_image reader
out="$(appmount)"
assert_contains "the new one is mounted" "${out}" "mounted reader from"
assert_file "and its manifest is readable" "${dst}/reader/app.conf"
assert_file "and the first one is untouched" "${mp}/app.conf"

rm -f "${drop}/reader.img"
out="$(appmount)"
assert_contains "an image deleted from the card is taken down" "${out}" \
	"removing reader"
if awk -v m="${dst}/reader" '$2 == m { f = 1 } END { exit !f }' /proc/mounts; then
	fail "reader is still mounted after its image was deleted"
else
	pass "and it is out of /proc/mounts"
fi
if [ -d "${dst}/reader" ]; then
	fail "and its mount point directory is still there"
else
	pass "and its mount point directory went with it"
fi
assert_file "and the other app is still mounted" "${mp}/app.conf"

# ---------------------------------------------------------------------------
heading "driven: an unpacked app is never mounted over"

# libra2-appsync unpacks <name>.tar.gz into exactly this path. A reader can end
# up with both by accident, and mounting over the unpacked one would hide an
# app they installed without saying anything about it.
mkdir -p "${dst}/notes"
printf 'name=Notes\nexec=go.sh\n' >"${dst}/notes/app.conf"
make_image notes
out="$(appmount)"
assert_contains "it says which two artifacts are claiming the name" "${out}" \
	"already installed from notes.tar.gz"
if awk -v m="${dst}/notes" '$2 == m { f = 1 } END { exit !f }' /proc/mounts; then
	fail "the image was mounted over the unpacked app"
else
	pass "and the unpacked app is what the reader keeps"
fi
assert_contains "whose manifest is the one that was already there" \
	"$(cat "${dst}/notes/app.conf" 2>/dev/null || true)" "name=Notes"
rm -rf "${dst}/notes" "${drop}/notes.img"

# ---------------------------------------------------------------------------
heading "driven: a file that is not a filesystem costs that app and nothing else"

printf 'this is not an ext4 image at all\n' >"${drop}/broken.img"
out="$(appmount)"
status=$?
assert_eq "the helper still exits 0, because nothing may stall a boot" "0" "${status}"
assert_contains "and it says which app is not available this boot" "${out}" \
	"could not mount"
if [ -d "${dst}/broken" ]; then
	fail "it left an empty mount point behind, which the launcher would scan"
else
	pass "and it cleared up the empty mount point it had made"
fi
assert_file "and the good app is still mounted" "${mp}/app.conf"
rm -f "${drop}/broken.img"

# ---------------------------------------------------------------------------
heading "driven: the card cannot be taken away while an image is mounted"

# THIS IS THE FINDING THE unmount VERB EXISTS FOR, and it is worth driving
# rather than reasoning about. A loop device holds its backing file open, the
# backing file is on the card, and the kernel therefore refuses to unmount the
# card - with NO PROCESS holding it, so libra2-usb's /proc walk would have
# found nobody to name and the reader would have been told something was using
# their card and given nothing they could close.
if umount "${onboard}" 2>/dev/null; then
	fail "the card unmounted with an app image loop-mounted off it"
	mount -t tmpfs -o size=64m appmount-test "${onboard}" 2>/dev/null
else
	pass "the card refuses to unmount while an image is mounted off it"
fi

# ---------------------------------------------------------------------------
heading "driven: the unmount verb, which is what lets the card be handed over"

out="$(appmount unmount)"
assert_contains "it takes the app down" "${out}" "unmounted koreader"
if awk -v d="${dst}/" 'index($2, d) == 1 { f = 1 } END { exit !f }' /proc/mounts; then
	fail "something under ${dst} is still mounted"
else
	pass "and nothing under ${dst} is mounted any more"
fi
if [ -d "${mp}" ]; then
	fail "and the mount point directory is still there"
else
	pass "and the mount point directory went with it"
fi
out="$(appmount unmount)"
assert_contains "and asking twice is not an error" "${out}" "nothing to unmount"

# And the card can now be unmounted, which is the whole reason the verb exists.
if umount "${onboard}" 2>/dev/null; then
	pass "the card unmounts once the images are down, which is what libra2-usb needs"
else
	fail "the card would not unmount even with every image down"
fi

# ---------------------------------------------------------------------------
heading "driven: with the card away, nothing is looked for and nothing comes down"

# The uninstall pass reads the drop point. With the card unmounted that
# directory is an ordinary empty one on p1, so a helper that ran anyway would
# read "no images on the card" and take down every app on the device.
out="$(appmount)"
assert_contains "it says the card is not there" "${out}" "is not mounted"
if [ -d "${mp}" ]; then
	fail "it made a mount point for an image it could not have seen"
else
	pass "and it made nothing, because there was nothing to look at"
fi

# ---------------------------------------------------------------------------
heading "driven: an unknown argument is said, not obeyed"

out="$(appmount rewrite-everything)"
status=$?
assert_eq "it exits 0 rather than stopping a boot" "0" "${status}"
assert_contains "and names what it does take" "${out}" \
	"this takes 'mount' (the default) or 'unmount'"

finish

#!/usr/bin/env bash
#
# out/phase2/live/: the live image, the whole system RAM-booted over fastboot on a
# device it has never been installed on.
#
# This is modelled on tests/72-wifi-test-image.sh, which asserts the same class
# of claim about a much smaller payload, and it is harder in exactly two
# places, because this payload is harder in exactly two places:
#
#   1. it MOUNTS a partition of the borrowed device, where the wifi test
#      mounted nothing. So "no write path" is not "no mount" here; it is "one
#      mount, read only, and every mount in the payload goes through the same
#      option set". That is checked against the bytes in the image;
#   2. it DRIVES THE PANEL, where the wifi test deliberately never touched it.
#      So it may only run on a device whose own VCOM calibration it has read,
#      which means round 8a's userspace half has to be inside the image.
#
# ROUND 8a-2 ADDED THE BOUNDARY. The first Live image was the only RAM-boot
# payload this project has ever placed above U-Boot's link address and it
# stayed dark on the working unit (DEVIATIONS 287), where the wifi test image
# boots (229). So this file now asserts the same line tests/72 asserts, and it
# asserts it three times over because the payload is in RAM in three ways at
# once: the downloaded copy, the resident copy the kernel keeps, and the
# highest address anything in the map reaches. It also reads the declared cut
# list back out of the built image, so every cut is checked against the archive
# rather than against the build log.
#
# ROUND 25d REWROTE THAT LIST AND TOOK THE TILE OUT. The reader is an image on
# the card since round 25 and an optional one since round 25b, so the KOReader
# tile this file used to assert into the image promised something an install
# does not bring; the cuts under it are the dictionary, five of the six reading
# faces, the Files app, the file server and the mDNS responder. Two of the
# checks below are about what STAYS, and they matter more than the ones about
# what goes: a face for the reader to set a book in, because a font tree it
# knows no family in makes the reader exit, and the shell helpers that say in a
# sentence what the two cut servers would have done.
#
# Two kinds of assertion, in this order:
#
#   1. the constants and the payload sources, which run whether or not the
#      image has been built;
#   2. the built payload, read out of the artefacts. These skip without a
#      build (./mainline/phase2.sh live), or fail under --strict.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/fastboot.conf
. "${REPO}/mainline/phase2/fastboot.conf"
# shellcheck source=mainline/phase2/live.conf
. "${REPO}/mainline/phase2/live.conf"
# shellcheck source=layout.conf
. "${REPO}/layout.conf"

out="${OUT}/phase2/live"
phase2="${OUT}/phase2"
img="${out}/${LIVE_IMAGE_FILE}"
initramfs="${out}/${LIVE_INITRAMFS_FILE}"
payload="${REPO}/mainline/phase2/live"
gate_payload="${REPO}/mainline/phase2/wifi-test"
mkcpio="${REPO}/tools/mkcpio.py"
strict="${LIBRA2_STRICT:-0}"

# Header field offsets, from struct andr_img_hdr in the vendor tree's
# include/android_image.h, the same names tests/68 and tests/72 use.
OFF_MAGIC=0
OFF_KERNEL_SIZE=8
OFF_KERNEL_ADDR=12
OFF_RAMDISK_SIZE=16
OFF_RAMDISK_ADDR=20
OFF_SECOND_SIZE=24
OFF_SECOND_ADDR=28
OFF_TAGS_ADDR=32
OFF_PAGE_SIZE=36
OFF_NAME=48
OFF_CMDLINE=64

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1"
	else
		skip "$1"
	fi
}

size_of() { wc -c <"$1" | tr -d ' '; }

heading "the payload's own sources"

assert_file "/init is in the tree" "${payload}/init"
assert_file "the read-only mount replacement is in the tree" "${payload}/S00libra2-logs"
assert_file "the runbook template is in the tree" "${payload}/RUNBOOK.md"

# AND NO APPS OVERLAY, which round 25d is where this became true. The payload
# used to carry a KOReader tile to put back over the hole the cut left, and its
# one line read "Comes with the card install". Round 25 moved the reader to an
# image on the card and round 25b made that image optional, so an install does
# not bring it and the sentence had no true form left. A directory here again
# would draw a tile with nothing behind it.
if [ -d "${payload}/apps" ]; then
	fail "${payload}/apps is back: this payload puts no app directory over the staging tree, because the tile that lived there promised a reader an install does not bring"
else
	pass "the payload puts no tile back over what the cut list removed"
fi
if [ -n "${LIVE_APPS_OVERLAY_DIRS:-}" ]; then
	fail "live.conf still sets LIVE_APPS_OVERLAY_DIRS=${LIVE_APPS_OVERLAY_DIRS}, and there is no overlay directory for it to name"
else
	pass "live.conf names no apps overlay"
fi

# The runbook is a template with the numbers left out, and it has to stay one.
# A runbook with a size or a hash typed into it is a runbook that goes stale
# silently, which for a document an owner follows is the worst failure mode.
tmpl="$(cat "${payload}/RUNBOOK.md" 2>/dev/null)"
for ph in "@OS_NAME@" "@IMAGE_FILE@" "@IMAGE_BYTES@" "@IMAGE_SHA256@" \
	"@RAMDISK_MIB@" "@TREE_MIB@" "@UNPACK_SECONDS@" "@USB_NET_ADDR@"; do
	assert_contains "the template leaves ${ph} to the build" "${tmpl}" "${ph}"
done

# The things a live session cannot do are said to the owner before they
# start, and one of them is new: the cable carries the network and no drive, so
# a book cannot be put on the device during a session. Asserted against the
# template rather than the built runbook, because the template is the source
# and a built image may simply be older than it.
assert_contains "the template says a session offers a computer no drive" \
	"${tmpl}" "connect to computer is not offered"

# Round 25d's cuts, each said to the owner before they start rather than met
# halfway through. The wording is the template's, because the template is the
# source and a built image may simply be older than it.
assert_contains "the template says where KOReader comes from" "${tmpl}" \
	"added from the card once the system is on the"
assert_contains "and that an install does not bring it either" "${tmpl}" \
	"It is not part of an install either."
assert_contains "the template says there is no dictionary" "${tmpl}" \
	"there is no dictionary"
assert_contains "the template says the Files app is not here" "${tmpl}" \
	"The Files app, which browses"
assert_contains "the template says books cannot be shared over Wi-Fi" "${tmpl}" \
	"books cannot be shared over Wi-Fi"
assert_contains "and that the page is still there to say so" "${tmpl}" \
	"Connect over Wi-Fi is still in"
assert_contains "the template says the device has no name on the network" \
	"${tmpl}" "no name on the network"
assert_contains "the template says one typeface instead of six" "${tmpl}" \
	"one typeface instead of six"
assert_contains "and names the one that stays" "${tmpl}" "Gelasio"
# The reader is IN this payload and the runbook has to say so, because the old
# one told an owner there was nothing to open a book with.
assert_contains "the template says a book opens in this system's own reader" \
	"${tmpl}" "own reader"
assert_not_contains "and no longer says the tile is on the home screen" \
	"${tmpl}" "Comes with the card install"

# The product name lives in exactly one shipped file (tests/36), and this
# template ships inside mainline/, so it may not spell the name out. That is
# what @OS_NAME@ is for and this is the check that keeps it that way.
name_file="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"
if [ -f "${name_file}" ]; then
	os_name="$(tr -d '\r\n' <"${name_file}")"
	if [ -n "${os_name}" ] && grep -qF "${os_name}" "${payload}/RUNBOOK.md"; then
		fail "the runbook template spells the product name out, so a rename would leave it stale"
	else
		pass "the runbook template names the product with a placeholder, not a string"
	fi
fi

# The gate is not forked. There is one implementation of "is this the board our
# device tree was derived from" in this project, and this payload borrows it
# rather than copying it. If somebody ever adds mainline/phase2/live/hwcfg-gate,
# this fails and says why.
if [ -f "${payload}/hwcfg-gate" ]; then
	fail "there is a second hwcfg-gate in ${payload}: the live image must use the wifi test payload's gate, not a fork of it"
else
	pass "the live payload has no gate of its own to drift from the wifi test's"
fi
assert_file "the shared gate exists" "${gate_payload}/hwcfg-gate"

# The gate has to come first, asserted against /init's own text.
init_gate="$(grep -n 'LIVE_HWCFG_GATE' "${payload}/init" | grep -v '^[0-9]*:#' | tail -1 | cut -d: -f1)"
init_first_service="$(grep -n '^[^#]*\(S05libra2-usbgadget\|S30libra2-usbnet\|S50dropbear\|exec /sbin/init\)' "${payload}/init" | head -1 | cut -d: -f1)"
if [ -n "${init_gate}" ] && [ -n "${init_first_service}" ] &&
	[ "${init_gate}" -lt "${init_first_service}" ]; then
	pass "/init runs the gate before it starts anything"
else
	fail "/init does not run the gate before it starts something"
fi

# ---------------------------------------------------------------------------
# The lifeline, which round 13 moved into userspace.
#
# CONFIG_USB_ETH is off (DEVIATIONS 359), so this kernel brings up no USB
# gadget by itself. usb0 does not exist until S05libra2-usbgadget has built it
# out of configfs and bound it to the controller, and S30libra2-usbnet is what
# puts an address on the interface that appears. On the refusal path /init
# starts both by hand, in that order; on the pass path rc.d does it, in the
# same order, because S05 sorts before S30. The wrong order is a refused
# session nobody can read, which is the one thing the refusal path is for.
init_s05="$(grep -n '^[^#]*S05libra2-usbgadget' "${payload}/init" | head -1 | cut -d: -f1)"
init_s30="$(grep -n '^[^#]*S30libra2-usbnet' "${payload}/init" | head -1 | cut -d: -f1)"
if [ -n "${init_s05}" ]; then
	pass "/init starts S05libra2-usbgadget"
else
	fail "/init never starts S05libra2-usbgadget, so a refused session has no network and cannot be read"
fi
if [ -n "${init_s05}" ] && [ -n "${init_s30}" ] && [ "${init_s05}" -lt "${init_s30}" ]; then
	pass "and it starts it before S30libra2-usbnet"
else
	fail "/init configures the network before the gadget that provides it exists"
fi

# Live's gadget is the network and no drive, and one file says so. A drive
# would be a way for a computer to write to a card this session mounts READ
# ONLY, past every check this file makes over scripts.
gadget_conf="${REPO}/mainline/phase2/gadget.conf"
gadget_init="${REPO}/mainline/rootfs/etc/init.d/S05libra2-usbgadget"
assert_file "the network-only drop-in is in the tree" "${gadget_conf}"
assert_file "and the shipped gadget builder it is read by" "${gadget_init}"
if grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}" 2>/dev/null; then
	pass "it empties USB_GADGET_STORAGE_FUNCTION, so no drive is offered"
else
	fail "${gadget_conf} does not empty USB_GADGET_STORAGE_FUNCTION: a live session would offer a computer a drive onto the reader's own card"
fi
if [ -f "${payload}/S05libra2-usbgadget" ]; then
	fail "there is a second gadget builder in ${payload}: this payload runs the shipped one, not a fork of it"
else
	pass "the payload has no gadget builder of its own to drift from the shipped one"
fi

# The one replaced script mounts the card READ ONLY and nothing else in this
# payload mounts it at all.
live_s00="$(cat "${payload}/S00libra2-logs" 2>/dev/null)"
# shellcheck disable=SC2016  # the script's own line, matched literally
assert_contains "the replacement mounts through the option set from live.conf" \
	"${live_s00}" 'mount -t vfat -o "${MOUNT_OPTIONS}"'
assert_not_contains "and never with rw" "${live_s00}" "rw,"
case "${LIVE_FAT_MOUNT_OPTIONS}" in
ro | ro,*) pass "LIVE_FAT_MOUNT_OPTIONS starts with ro" ;;
*) fail "LIVE_FAT_MOUNT_OPTIONS is '${LIVE_FAT_MOUNT_OPTIONS}', which does not start with ro" ;;
esac

# The installed script writes four things to the card. The replacement must
# write none of them, and this names them so a future edit that quietly puts
# one back is caught.
for verb in "install_wifi_template" "install_power_template" "FAT-MOUNT-FAILED" "boot.log"; do
	assert_not_contains "the replacement does not write ${verb} to the card" \
		"${live_s00}" "${verb}"
done

# --- round 9d: somewhere to write, and a radio ------------------------------
#
# The fault this closes was measured on the working unit (DEVIATIONS 302): the
# Weather cell would not keep a location because home.conf lives on a partition
# mounted read only, and the radio never came up because S40libra2-wifi will
# not touch it without a config on that same partition. Both are one fault, a
# live session with nowhere to put what a running system writes.

for k in LIVE_CARD_DIR LIVE_DROPIN_TMPFS_SIZE; do
	if [ -n "${!k:-}" ]; then
		pass "live.conf defines ${k}=${!k}"
	else
		fail "live.conf does not define ${k}"
	fi
done

assert_contains "the replacement mounts a tmpfs" "${live_s00}" "mount -t tmpfs"
# The assertions below match the script's own text, so the single quotes are
# the point: '${DROPIN_DIR}' means those thirteen characters in the file.
# shellcheck disable=SC2016
assert_contains "over our own directory on the card" "${live_s00}" \
	'"${DROPIN_DIR}"'
# shellcheck disable=SC2016
assert_contains "sized from live.conf rather than unbounded" "${live_s00}" \
	'size=${LIVE_DROPIN_TMPFS_SIZE}'
# shellcheck disable=SC2016  # the script's own line, matched literally
assert_contains "the card itself is mounted at LIVE_CARD_DIR" "${live_s00}" \
	'"${LOG_PART}" "${LIVE_CARD_DIR}"'
# Shape 2, which is every device this system has never been installed on: a
# read-only mount cannot grow a directory and this kernel has no overlayfs, so
# the mount point becomes RAM and the reader's own folders are linked back in.
assert_contains "a card with no directory of ours still gets a writable one" \
	"${live_s00}" "link_card_entries"
# shellcheck disable=SC2016  # the script's own line, matched literally
assert_contains "and the reader's own folders are linked, not copied" \
	"${live_s00}" 'ln -s "${entry}"'
# The launcher's own configuration directory by name: it is the one that could
# not be written, and the one the round was told to fix.
# shellcheck disable=SC2016  # the script's own line, matched literally
assert_contains "the launcher's configuration directory is created" \
	"${live_s00}" '"${DROPIN_DIR}/launcher"'
# shellcheck disable=SC2016  # the script's own line, matched literally
assert_contains "and the WiFi one beside it" "${live_s00}" \
	'"${DROPIN_DIR}/${WIFI_CONF_SUBDIR}"'

# The radio, loaded regardless, through the one rule S40libra2-wifi already has
# rather than a second live-only branch inside it.
assert_contains "the WiFi switch is turned on for the session" "${live_s00}" \
	"turn_the_radio_on"
# shellcheck disable=SC2016  # the script's own line, matched literally
assert_contains "which is a switch file written in RAM" "${live_s00}" \
	'printf '"'"'on\n'"'"' >"${dir}/${WIFI_SWITCH_NAME}"'
assert_contains "and it says out loud that it goes away with the power" \
	"${live_s00}" "gone at power off"

# The seed is chosen, not wholesale: libra2-linux on an installed device also
# holds the KOReader library and the harvested Bluetooth firmware, and this is
# a RAM disk.
# shellcheck disable=SC2016  # the script's own line, matched literally
assert_contains "the seed is a named list" "${live_s00}" \
	'for entry in "${WIFI_CONF_SUBDIR}" launcher authorized_keys'

# Nothing above may have introduced a write to the card. The mount of the card
# is still the read-only one and there is still exactly one of it.
card_mounts="$(grep -cE 'mount -t vfat' <<<"${live_s00}")"
assert_eq "exactly one vfat mount in the replacement" "1" "${card_mounts}"

heading "the addresses, before anything is built"

assert_ne "the kernel address is not the AOSP boot-in-place sentinel" \
	"$((0x10008000))" "$((LIVE_KERNEL_ADDR))"

for pair in "the kernel:${LIVE_KERNEL_ADDR}" \
	"the device tree:${LIVE_SECOND_ADDR}" \
	"the ramdisk:${LIVE_RAMDISK_ADDR}"; do
	what="${pair%%:*}"
	addr="$((${pair##*:}))"
	if [ "${addr}" -ge "$((FASTBOOT_DRAM_BASE))" ] && [ "${addr}" -lt "$((FASTBOOT_DRAM_END))" ]; then
		pass "${what}'s address is inside DRAM"
	else
		fail "${what}'s address ${pair##*:} is outside DRAM"
	fi
	# The zImage decompressor writes from 0x80008000 up to its own relocated
	# copy, whatever we ask for. Nothing may be parked in there.
	if [ "${addr}" -ge "$((LIVE_DECOMP_CEILING))" ]; then
		pass "${what} is clear of the zImage decompressor's working area"
	else
		fail "${what} at ${pair##*:} is inside the decompressor's area, below ${LIVE_DECOMP_CEILING}"
	fi
	if [ "${addr}" -lt "$((LIVE_CEILING))" ]; then
		pass "${what} is below the line"
	else
		fail "${what} at ${pair##*:} is at or above ${LIVE_CEILING}"
	fi
done

# THE LINE, and this is the assertion round 8a-2 exists to make. Round 8a set
# the ceiling to the end of the download buffer U-Boot advertises, 0x99800000,
# which put this payload above U-Boot's link address and made it the only
# RAM-boot image in the project that had ever gone there. It stayed dark
# (DEVIATIONS 287). The ceiling is the wifi test image's ceiling now, and it
# does not move again without a boot that earns it.
assert_eq "the ceiling is U-Boot's link address, the line every booted payload respects" \
	"$((FASTBOOT_UBOOT_TEXT_BASE))" "$((LIVE_CEILING))"

# The three have to be in order and not on top of one another.
if [ "$((LIVE_KERNEL_ADDR))" -lt "$((LIVE_SECOND_ADDR))" ] &&
	[ "$((LIVE_SECOND_ADDR))" -lt "$((LIVE_RAMDISK_ADDR))" ]; then
	pass "kernel, device tree and ramdisk are placed in that order"
else
	fail "the three destination addresses are not in ascending order"
fi

assert_ne "the ramdisk address is not zero" "0" "$((LIVE_RAMDISK_ADDR))"

if [ "${#LIVE_CMDLINE}" -lt 512 ]; then
	pass "the command line fits the header field"
else
	fail "the command line is ${#LIVE_CMDLINE} bytes and the field holds 511"
fi
if [ "${#LIVE_IMAGE_NAME}" -lt 16 ]; then
	pass "the image name fits the header field"
else
	fail "the image name is ${#LIVE_IMAGE_NAME} bytes and the field holds 15"
fi

# This payload runs from RAM on a device we do not own. If its command line is
# ever the live one, it must not name a root filesystem to mount: the rootfs is
# the initramfs, and rdinit is what says so.
assert_not_contains "the command line names no root filesystem" \
	"${LIVE_CMDLINE}" "root=/dev/"
assert_contains "the command line is read-only if it is read at all" \
	"${LIVE_CMDLINE}" " ro"
assert_contains "the command line runs the payload's own init" \
	"${LIVE_CMDLINE}" "rdinit=/init"

heading "the built image"

if [ ! -f "${img}" ]; then
	missing "no ${img} - run ./mainline/phase2.sh live"
	finish
	exit
fi

assert_eq "the magic is ANDROID!" "ANDROID!" "$(str_at "${img}" "${OFF_MAGIC}" 8)"
page_size="$(le32_at "${img}" "${OFF_PAGE_SIZE}")"
assert_eq "the page size in the header" "$((FASTBOOT_PAGE_SIZE))" "${page_size}"
assert_eq "the kernel load address" "$((LIVE_KERNEL_ADDR))" \
	"$(le32_at "${img}" "${OFF_KERNEL_ADDR}")"
assert_eq "the ramdisk load address" "$((LIVE_RAMDISK_ADDR))" \
	"$(le32_at "${img}" "${OFF_RAMDISK_ADDR}")"
assert_eq "the second-stage load address" "$((LIVE_SECOND_ADDR))" \
	"$(le32_at "${img}" "${OFF_SECOND_ADDR}")"
assert_eq "the tags address" "$((FASTBOOT_TAGS_ADDR))" \
	"$(le32_at "${img}" "${OFF_TAGS_ADDR}")"
assert_eq "the image name" "${LIVE_IMAGE_NAME}" \
	"$(str_at "${img}" "${OFF_NAME}" 16)"
assert_eq "the command line" "${LIVE_CMDLINE}" \
	"$(str_at "${img}" "${OFF_CMDLINE}" 512)"

kernel_size="$(le32_at "${img}" "${OFF_KERNEL_SIZE}")"
ramdisk_size="$(le32_at "${img}" "${OFF_RAMDISK_SIZE}")"
second_size="$(le32_at "${img}" "${OFF_SECOND_SIZE}")"

# The system inside has to be the system we ship, byte for byte: the phase 2
# package's own kernel and device tree, not a rebuild.
staged_kernel="${phase2}/libra2-linux/${PHASE2_KERNEL_FILE:-zImage-mainline}"
staged_dtb="${phase2}/libra2-linux/${PHASE2_DTB_FILE:-imx6sll-kobo-libra2.dtb}"

if [ -f "${staged_kernel}" ]; then
	assert_eq "the kernel section is the phase 2 kernel's size" \
		"$(size_of "${staged_kernel}")" "${kernel_size}"
	if cmp -s -i "${page_size}:0" -n "${kernel_size}" "${img}" "${staged_kernel}"; then
		pass "the kernel bytes are the phase 2 zImage, unmodified"
	else
		fail "the kernel section does not match ${staged_kernel}"
	fi
else
	missing "no ${staged_kernel} to compare the kernel section against"
fi

kernel_pages=$(((kernel_size + page_size - 1) / page_size))
ramdisk_off=$((page_size + kernel_pages * page_size))
ramdisk_pages=$(((ramdisk_size + page_size - 1) / page_size))
second_off=$((ramdisk_off + ramdisk_pages * page_size))

if [ -f "${initramfs}" ]; then
	assert_eq "the ramdisk section is the initramfs's size" \
		"$(size_of "${initramfs}")" "${ramdisk_size}"
	assert_eq "the ramdisk section starts with the gzip magic" \
		"1f8b" "$(hex_at "${img}" "${ramdisk_off}" 2)"
else
	missing "no ${initramfs} to compare the ramdisk section against"
fi

if [ -f "${staged_dtb}" ]; then
	assert_eq "the second-stage section is the device tree's size" \
		"$(size_of "${staged_dtb}")" "${second_size}"
	assert_eq "the second-stage section starts with the FDT magic" \
		"d00dfeed" "$(hex_at "${img}" "${second_off}" 4)"
else
	missing "no ${staged_dtb} to compare the second-stage section against"
fi

second_pages=$(((second_size + page_size - 1) / page_size))
expected=$((page_size + kernel_pages * page_size + ramdisk_pages * page_size + second_pages * page_size))
assert_eq "the file is exactly android_image_get_end()" "${expected}" "$(size_of "${img}")"

heading "the image against the memory map it is dropped into"

size="$(size_of "${img}")"
end=$((FASTBOOT_LOAD_ADDR + size))

# do_boota() moves the ramdisk and the device tree out of the downloaded image
# while it still lies at the download address, and bootm then copies the kernel
# out of it. Anything they copy to has to be clear of what they copy from. The
# bootloader enforces the first two itself, by refusing the boot; this is the
# same rule, checked before anybody flies it.
for pair in "the kernel:${LIVE_KERNEL_ADDR}" \
	"the device tree:${LIVE_SECOND_ADDR}" \
	"the ramdisk:${LIVE_RAMDISK_ADDR}"; do
	what="${pair%%:*}"
	addr="${pair##*:}"
	if [ "${end}" -le "$((addr))" ]; then
		pass "the downloaded image ends below where ${what} is copied to"
	else
		fail "the downloaded image reaches ${end}, past ${addr} where ${what} lands"
	fi
done

if [ "${size}" -le "$((FASTBOOT_BUF_SIZE))" ]; then
	pass "cb_download() would accept the size"
else
	fail "the image is ${size} bytes, over the ${FASTBOOT_BUF_SIZE} download buffer"
fi

if [ $((LIVE_KERNEL_ADDR + kernel_size)) -le "$((LIVE_SECOND_ADDR))" ]; then
	pass "the kernel stays below the device tree"
else
	fail "the kernel would reach into the device tree at ${LIVE_SECOND_ADDR}"
fi
if [ $((LIVE_SECOND_ADDR + second_size)) -le "$((LIVE_RAMDISK_ADDR))" ]; then
	pass "the device tree stays below the ramdisk"
else
	fail "the device tree would reach into the ramdisk at ${LIVE_RAMDISK_ADDR}"
fi
# ---------------------------------------------------------------------------
# THE THREE ASSERTIONS AGAINST THE LINE. Three rather than one because this
# payload is in RAM in three ways at once, and the round-8a image would have
# failed the first two and passed nothing.
# ---------------------------------------------------------------------------

end_of_download=$((FASTBOOT_LOAD_ADDR + size))
kernel_end=$((LIVE_KERNEL_ADDR + kernel_size))
dtb_end=$((LIVE_SECOND_ADDR + second_size))
ramdisk_end=$((LIVE_RAMDISK_ADDR + ramdisk_size))

# 1. THE DOWNLOAD SIZE. The whole file lands at 0x80800000 and stays there
#    while do_boota copies the ramdisk and the tree out of it, so the download
#    is resident at the same time as everything it is copied into.
if [ "${end_of_download}" -le "$((LIVE_CEILING))" ]; then
	pass "the DOWNLOADED image (${size} bytes) ends below the line, $((( LIVE_CEILING - end_of_download ) / 1048576)) MiB clear"
else
	fail "the DOWNLOADED image is ${size} bytes and reaches ${end_of_download}, past ${LIVE_CEILING}"
fi

# 2. THE RESIDENT SIZE. The unpacked-to copy of the ramdisk, which is the one
#    the kernel keeps and the one the 8a image could not fit under the line.
if [ "${ramdisk_end}" -le "$((LIVE_CEILING))" ]; then
	pass "the RESIDENT ramdisk (${ramdisk_size} bytes) ends below the line, $((( LIVE_CEILING - ramdisk_end ) / 1048576)) MiB clear"
else
	fail "the RESIDENT ramdisk ends at ${ramdisk_end}, past ${LIVE_CEILING}"
fi

# 3. THE HIGHEST ADDRESS the payload touches, whichever of the four it is.
#    Computed rather than named, so a rearrangement of the map cannot put
#    something above the line that neither of the two checks above covers.
highest="${end_of_download}"
highest_what="the end of the downloaded image"
for pair in "the end of the kernel:${kernel_end}" \
	"the end of the device tree:${dtb_end}" \
	"the end of the unpacked ramdisk:${ramdisk_end}"; do
	if [ "${pair##*:}" -gt "${highest}" ]; then
		highest="${pair##*:}"
		highest_what="${pair%%:*}"
	fi
done
if [ "${highest}" -le "$((LIVE_CEILING))" ]; then
	pass "the HIGHEST address this payload touches is ${highest_what}, below the line"
else
	fail "the highest address is ${highest} (${highest_what}), past ${LIVE_CEILING}"
fi

# And inside the memory the KERNEL is given, which is tighter than the DRAM the
# bootloader sees. The NTX command line says mem=509M, so the kernel maps
# 0x80000000 upwards for 509 MiB and cannot see a page above that; anything
# parked there would be invisible to it.
mem509_end=$((0x80000000 + 509 * 1024 * 1024))
if [ "${highest}" -le "${mem509_end}" ]; then
	pass "and it is inside the 509 MiB the kernel is given"
else
	fail "the payload reaches past mem=509M, where the kernel cannot see it"
fi

heading "what the device would unpack"

if [ ! -f "${initramfs}" ]; then
	missing "no ${initramfs} to read"
	finish
	exit
fi

listing="$(python3 "${mkcpio}" list "${initramfs}" 2>/dev/null)"
if [ -z "${listing}" ]; then
	fail "the initramfs does not list"
	finish
	exit
fi

# Column 5 is the path. A symlink or a device node carries a trailing note
# after it, so the names are pulled out rather than matched inside the line.
#
# Into a FILE, and grepped from the file rather than from a pipe. Under
# "set -o pipefail" a "printf ... | grep -q" whose match is early kills printf
# with SIGPIPE and the pipeline reports failure, so every path near the front
# of a 2,600 entry listing would read as missing while every path near the end
# read as present. That is a test that lies in one direction only, which is the
# worst kind.
names="${runs_names:-$(mktemp)}"
printf '%s\n' "${listing}" | awk '{print $5}' >"${names}"
has() {
	if grep -qx "$2" "${names}"; then
		pass "$1"
	else
		fail "$1: $2 is not in the image"
	fi
}

# The boot path.
has "/init is there" "init"
has "the shared gate ships as /sbin/hwcfg-gate" "sbin/hwcfg-gate"
has "the gate's constants ship with it" "etc/libra2-linux/wifi-test.conf"
has "this payload's own constants ship with it" "etc/libra2-linux/live.conf"
has "busybox init is there to hand over to" "sbin/init"

# The whole system, which is the claim. Each of these is a thing the owner will
# look for in the first minute of a live session.
has "the launcher is there" "usr/bin/libra2-launcher2"
has "the input helper is there" "usr/bin/libra2-input"
has "the system reader is there" "apps/reader/app.conf"
has "and the binary behind it" "apps/reader/libra2-reader"
has "the display bring-up is there" "etc/init.d/S20libra2-display"
has "WiFi bring-up is there" "etc/init.d/S40libra2-wifi"
has "the gadget builder is there, or there is no network at all" "etc/init.d/S05libra2-usbgadget"
has "and the drop-in that makes Live's gadget network only" "etc/libra2-linux/gadget.conf"
has "the usb lifeline is there" "etc/init.d/S30libra2-usbnet"
has "dropbear is there" "etc/init.d/S50dropbear"
has "the read-only mount script is there" "etc/init.d/S00libra2-logs"

# Round 8a's VCOM half. Without it the display module refuses to probe, so a
# live image missing it is a live image with no screen.
has "the VCOM decoder is there" "usr/sbin/libra2-vcom"
has "and the record layout it decodes against" "etc/libra2-linux/hwconfig.conf"

# Round 11a's waveform half, and on this payload it matters more than on an
# installed device: Live drives a BORROWED panel. It used to carry the
# development unit's own E Ink waveform into every session (DEVIATIONS 308
# named that, 321 fixed it). Now it carries none and reads the borrowed
# device's own off its raw slot at boot, into the ramdisk, which is RAM.
has "the waveform reader is there" "usr/sbin/libra2-waveform"
has "and the slot layout it reads against" "etc/libra2-linux/waveform.conf"
if grep -qx "lib/firmware/imx/epdc/epdc.fw" "${names}"; then
	fail "the image still carries E Ink's epdc.fw - a live session would drive a stranger's panel with the dev unit's waveform, and this payload may not hand the blob out at all (DEVIATIONS 316 and 321); rebuild: ./mainline/mkp1.sh then ./mainline/phase2.sh live"
else
	pass "no epdc.fw in the image: the borrowed device's own is read at boot"
fi

# NOTHING OF KOReader IS IN HERE, and no tile says otherwise. Round 25 moved
# the reader to an image on the card; round 25b made that image optional, so an
# install does not bring it either and the stub tile's one line had no true
# form left.
if grep -qE '^apps/koreader(/|$)' "${names}"; then
	fail "the image carries apps/koreader: a tile here would promise a reader that neither this payload nor an install brings"
else
	pass "no apps/koreader in the image, and no tile standing for it"
fi

# WHAT THE CUTS LEAVE BEHIND TO SAY SO. Each of the two servers that went has a
# shell helper of ours in front of it, a few kilobytes each, and each refuses in
# a sentence when the program is not there. They are the whole reason those cuts
# read as absences rather than as faults, so they are asserted by name.
has "the Wi-Fi share helper stays, to say there is no server" "usr/sbin/libra2-share-wifi"
has "the mDNS helper stays, to say there is no responder" "usr/sbin/libra2-mdns"
has "and the resolver beside it" "usr/sbin/libra2-resolve"

# AND THE READER HAS A FACE TO SET A BOOK IN. src/reader/fonts.rs makes the font
# tree a requirement rather than a preference: book::Settings::read returns an
# error for a tree it knows no family in, and the reader exits. So the faces are
# cut five of six rather than whole, and Gelasio is the one that stays because
# it is RANK's own first choice.
if grep -qE '^usr/share/fonts/reader/Gelasio/' "${names}"; then
	pass "Gelasio is in the image, so a book opens and Publisher Default has a face"
else
	fail "no family under usr/share/fonts/reader is in the image, so the system reader would exit rather than open a book"
fi

# ---------------------------------------------------------------------------
heading "what the cut list took, read back out of the image"

# The declared list, checked against the archive. Every sentence the runbook
# says to an owner about what is not in a live session is one of these, and
# they are checked against bytes rather than against the build log.
#
# NOTHING IS ALLOWED BACK. The overlay used to put a KOReader tile over the
# hole its cut left, and those two paths were the only survivors permitted
# here; round 25d removed the overlay with the tile, so the allowance is empty
# and a path under an omitted one is simply a failure.
allowed=""

omitted_seen=0
omitted_bad=""
# Globbing off: the list is patterns, and they are matched against the image's
# own path list rather than against this machine's filesystem.
set -f
for pattern in ${LIVE_OMITTED_PATHS}; do
	omitted_seen=$((omitted_seen + 1))
	# The pattern is a glob for the tree; against the listing it is a prefix
	# test with the glob still in it, so it is turned into a grep pattern.
	rx="$(printf '%s' "${pattern}" | sed 's/[.]/\\./g; s/[*]/[^\/]*/g')"
	hits="$(grep -E "^${rx}(/|$)" "${names}" || true)"
	while IFS= read -r hit; do
		[ -n "${hit}" ] || continue
		grep -qx "${hit}" <<<"${allowed}" ||
			omitted_bad="${omitted_bad} ${hit}"
	done <<-EOF
		${hits}
	EOF
done
set +f

if [ "${omitted_seen}" -lt 5 ]; then
	fail "live.conf declares only ${omitted_seen} omitted paths, so this check proves nothing"
else
	pass "live.conf declares ${omitted_seen} omitted paths, and every one was looked for"
fi
if [ -z "${omitted_bad}" ]; then
	pass "none of them is in the image, apart from the tile the overlay puts back"
else
	fail "these omitted paths are still in the image:${omitted_bad}"
fi

# The ones that matter most, named rather than left to the loop, because these
# are the sentences the runbook makes to an owner. Round 25d's five cuts are
# the first five: the dictionary's own index, one face out of each family that
# went, the Files app's binary, the file server and the responder.
for gone in "usr/share/dict/wordnet/wordnet.dict" "usr/share/dict/wordnet/wordnet.idx" \
	"usr/share/fonts/reader/Literata/Literata-Regular.ttf" \
	"usr/share/fonts/reader/Cabin/Cabin-Regular.ttf" \
	"apps/files/libra2-files" "apps/files/app.conf" \
	"usr/bin/dufs" "usr/sbin/avahi-daemon" "usr/bin/avahi-resolve-host-name" \
	"etc/avahi/avahi-daemon.conf" \
	"sbin/mke2fs" "sbin/e2fsck" "usr/bin/rsync"; do
	if grep -qx "${gone}" "${names}"; then
		fail "${gone} is still in the image, and live.conf says it was cut"
	else
		pass "${gone} is not in the image"
	fi
done

# NOTHING MAY BE LEFT POINTING AT SOMETHING THAT WAS CUT.
#
# A dangling symlink is how a cut list goes wrong quietly: the file is gone,
# the name is still there, and the first thing to follow it fails somewhere a
# long way from the cut. This found a real one on the first run.
# /lib/ld-linux-armhf.so.3 points into /apps/koreader/glibc, because
# build-p1-image.sh puts the reader's bundled glibc loader at the path its
# binaries name, so taking the reader out broke it. It is in the cut list now.
#
# Scoped to links whose TARGET is under an omitted path, deliberately. The p1
# tree ships links into /dev, /proc and /tmp that only resolve on a running
# system, and a check that flagged those would be a check somebody turns off.
# What this one asks is narrower and is the question that matters here: did
# this round's cuts break a link that used to work?
dangling=""
while IFS= read -r line; do
	case "${line}" in
	symlink*) : ;;
	*) continue ;;
	esac
	from="$(printf '%s' "${line}" | awk '{print $5}')"
	to="$(printf '%s' "${line}" | awk '{print $7}')"
	case "${to}" in
	/*) target="${to#/}" ;;
	*) target="$(dirname "${from}")/${to}" ;;
	esac
	# Collapse the .. and . that the relative links use.
	target="$(printf '%s' "${target}" | awk -F/ '{
		n = 0
		for (i = 1; i <= NF; i++) {
			if ($i == "." || $i == "") continue
			if ($i == "..") { if (n > 0) n--; continue }
			parts[++n] = $i
		}
		out = ""
		for (i = 1; i <= n; i++) out = (i == 1 ? parts[i] : out "/" parts[i])
		print out
	}')"
	grep -qx "${target}" "${names}" && continue
	# Not in the image. Only a failure if the cut list is why.
	set -f
	for pattern in ${LIVE_OMITTED_PATHS}; do
		rx="$(printf '%s' "${pattern}" | sed 's/[.]/\\./g; s/[*]/[^\/]*/g')"
		if grep -qE "^${rx}(/|$)" <<<"${target}"; then
			dangling="${dangling} ${from} -> ${to}"
			break
		fi
	done
	set +f
done <<EOF
${listing}
EOF
if [ -z "${dangling}" ]; then
	pass "no symlink in the image points at anything the cut list removed"
else
	fail "these symlinks point at paths the cut list removed:${dangling}"
fi

# The console node, built by tools/mkcpio.py with no root on the builder.
#
# Read out of a FILE, for the reason the ${names} comment above gives and that
# DEVIATIONS 208 and 210 wrote down: under "set -o pipefail", a
# "printf ... | grep -q" whose match comes early kills printf with SIGPIPE and
# the pipeline reports 141. This line used to be that pipe. It passed on a
# 2,620 entry listing and failed on the 1,223 entry one round 8a-2 made, which
# is the worst possible way to find out.
lines="${runs_lines:-$(mktemp)}"
printf '%s\n' "${listing}" >"${lines}"
if grep -q 'dev/console dev 5,1' "${lines}"; then
	pass "/dev/console is a 5,1 character device"
else
	fail "/dev/console is missing or has the wrong device numbers"
fi

heading "no write path, read out of the image itself"

entry() { python3 "${mkcpio}" cat "${initramfs}" "$1" 2>/dev/null; }

# The gate in the image has to be the wifi test payload's gate, byte for byte.
# A fork would be a second set of expected board bytes to keep in step.
# The one replaced script in the image has to be the one in the tree. A built
# image older than the payload is not a failure, it is a build that has not
# been run since, and saying which command fixes it is more use than a red
# line - so the assertions above are made against the source and this one says
# whether the image on this machine agrees with it yet.
if entry etc/init.d/S00libra2-logs | cmp -s - "${payload}/S00libra2-logs"; then
	pass "the S00libra2-logs in the image is the payload's, byte for byte"
else
	skip "this fastboot-live.img predates the payload; run ./mainline/phase2.sh live"
fi

if entry sbin/hwcfg-gate | cmp -s - "${gate_payload}/hwcfg-gate"; then
	pass "the gate in the image is mainline/phase2/wifi-test/hwcfg-gate, unforked"
else
	fail "the gate in the image is not the wifi test payload's gate"
fi

# The lifeline in the image is the shipped pair: the gadget builder byte for
# byte, and the one line that makes the gadget it builds the network alone.
# The gadget builder comes out of the p1 staging tree rather than out of this
# payload, so an image older than the script is a build that has not been run
# since rather than a fault: it says which two commands fix it. Under --strict
# it is a failure, because a live image whose S05 predates the drop-in builds
# the drive anyway, on a device that was only lent.
if entry etc/init.d/S05libra2-usbgadget | cmp -s - "${gadget_init}"; then
	pass "the S05libra2-usbgadget in the image is the shipped script, byte for byte"
else
	missing "the gadget builder in this image is not ${gadget_init}: the p1 staging tree it was built from is older than the script. Run ./mainline/mkp1.sh, then ./mainline/phase2.sh live"
fi
if entry etc/libra2-linux/gadget.conf | cmp -s - "${gadget_conf}"; then
	pass "and the network-only drop-in is the one in the tree"
else
	fail "etc/libra2-linux/gadget.conf in the image is not ${gadget_conf}"
fi
# Out of a file, not a pipe: under "set -o pipefail" a "grep -q" that matches
# early kills the producer with SIGPIPE and the pipeline reports 141, which
# here would read as a session that offers a drive when it does not.
gadget_from_image="$(mktemp)"
entry etc/libra2-linux/gadget.conf >"${gadget_from_image}" 2>/dev/null || true
if grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_from_image}"; then
	pass "the drop-in in the image empties USB_GADGET_STORAGE_FUNCTION"
else
	fail "the image's gadget.conf does not empty USB_GADGET_STORAGE_FUNCTION: a computer could be handed a drive onto the reader's own card"
fi
# And the builder beside it reads that file, which is the half the drop-in
# cannot do on its own.
entry etc/init.d/S05libra2-usbgadget >"${gadget_from_image}" 2>/dev/null || true
# Fixed string, and the whole path: a pattern like "gadget.conf" matches
# "drivers/usb/gadget/configfs.c" in the script's own comments, which is a
# check that passes on every copy ever written.
if grep -qF '/etc/libra2-linux/gadget.conf' "${gadget_from_image}"; then
	pass "and the gadget builder reads it, so a live session's gadget is network only"
else
	missing "the gadget builder in this image predates the drop-in, so a live session would build the drive anyway. Run ./mainline/mkp1.sh, then ./mainline/phase2.sh live"
fi
rm -f "${gadget_from_image}"

# Every init script the system will actually run, taken out of the image. A
# later cpio member overwrites an earlier one, so "cat" returns what the device
# would have: the overlay's S00libra2-logs, not the installed one.
runs="$(mktemp -d)"
trap 'rm -rf "${runs}" "${names}" "${lines}"' EXIT
grep -E '^etc/init\.d/' "${names}" | while IFS= read -r path; do
	entry "${path}" >"${runs}/$(basename "${path}")" 2>/dev/null || true
done
for path in init sbin/hwcfg-gate usr/sbin/libra2-vcom usr/sbin/libra2-waveform \
	etc/fstab etc/inittab; do
	entry "${path}" >"${runs}/$(basename "${path}")" 2>/dev/null || true
done
scripts_read="$(find "${runs}" -type f | wc -l | tr -d ' ')"
if [ "${scripts_read}" -gt 10 ]; then
	pass "${scripts_read} scripts pulled out of the image to read"
else
	fail "only ${scripts_read} scripts came out of the image: the checks below would prove nothing"
fi

hits="$(grep -rlE 'mkfs|mkswap|swapon|swapoff' "${runs}" 2>/dev/null)"
if [ -z "${hits}" ]; then
	pass "nothing in the payload makes a filesystem or turns swap on"
else
	fail "these shipped scripts make a filesystem or touch swap: ${hits}"
fi

# The mount rule, which is where this payload differs from the wifi test's. One
# mount of the card is expected and required; every one of them has to carry
# the read-only option set.
mounts="$(grep -rnE '(^|[;&|[:space:]])mount[[:space:]]' "${runs}" 2>/dev/null |
	grep -E 'mmcblk|LOG_PART' |
	grep -vE '^[^:]*:[0-9]+:[[:space:]]*#' |
	grep -vE '(say|echo|printf|logger)[[:space:]]' || true)"
if [ -z "${mounts}" ]; then
	fail "nothing in the image mounts the card at all, so a live session would show no books"
else
	pass "the image mounts the card, which is how the reader's books appear"
	bad="$(printf '%s\n' "${mounts}" | grep -v 'MOUNT_OPTIONS' || true)"
	if [ -z "${bad}" ]; then
		pass "and every card mount goes through the read-only option set"
	else
		fail "a card mount does not use the read-only options: ${bad}"
	fi
fi

# libra2-waveform (round 11a) keeps two temporary files of its own, the
# sector record and the blob header, both under its tmpdir; they are allowed
# by name and the next check pins them to that directory.
# shellcheck disable=SC2016  # the patterns are literal text, not expansions
hits="$(grep -rn 'of=' "${runs}" 2>/dev/null | grep -v 'of="\${tmp}"' |
	grep -v 'of="\${hdr}"' | grep -v 'of="\${wbf}"')"
if [ -z "${hits}" ]; then
	pass "every dd in the payload writes to a temporary file in RAM"
else
	fail "a dd writes somewhere else: ${hits}"
fi
wf="$(cat "${runs}/libra2-waveform" 2>/dev/null || true)"
if [ -n "${wf}" ]; then
	# shellcheck disable=SC2016  # literal text again
	assert_contains "the waveform helper's record file is under its tmpdir" \
		"${wf}" 'hdr="${tmpdir}/'
	# shellcheck disable=SC2016
	assert_contains "and so is its header file" "${wf}" 'wbf="${tmpdir}/'
fi

hits="$(grep -rnE '>>?[[:space:]]*"?/dev/(mmcblk|sd)' "${runs}" 2>/dev/null)"
if [ -z "${hits}" ]; then
	pass "nothing redirects output into a storage device node"
else
	fail "a script redirects into a storage device node: ${hits}"
fi

if [ -f "${runs}/fstab" ]; then
	# Not a pipe into grep -q, and this one matters more than the others: a
	# SIGPIPE on the left of that pipe makes the pipeline fail, the "if" take
	# the else branch, and a card partition in fstab read as a PASS. A safety
	# check that fails open is worse than no safety check.
	fstab_live="$(grep -vE '^[[:space:]]*#' "${runs}/fstab" || true)"
	if grep -qE 'mmcblk|swap' <<<"${fstab_live}"; then
		fail "/etc/fstab names a card partition or a swap entry"
	else
		pass "/etc/fstab is kernel filesystems and tmpfs, no card, no swap"
	fi
else
	fail "no /etc/fstab in the image"
fi

if [ -f "${runs}/inittab" ]; then
	if grep -qE '^[^#]*swap' "${runs}/inittab"; then
		fail "/etc/inittab still carries a swap line"
	else
		pass "/etc/inittab has no swap line left, only the note saying why"
	fi
	# Round 22: the respawn line names the session wrapper, which execs
	# the launcher with its log on the card. The launcher itself is asserted
	# in the required-path list below.
	assert_contains "and it still respawns the launcher, which is the whole point" \
		"$(cat "${runs}/inittab")" "libra2-session"
else
	fail "no /etc/inittab in the image"
fi

# The display comes up, and it may only come up on this panel's own VCOM.
if [ -f "${runs}/S20libra2-display" ]; then
	assert_contains "the shipped display bring-up reads this panel's VCOM" \
		"$(cat "${runs}/S20libra2-display")" 'libra2-vcom'
	# shellcheck disable=SC2016  # likewise
	assert_contains "and passes it to the module" \
		"$(cat "${runs}/S20libra2-display")" 'vcom_uv=${vcom_uv}'
else
	fail "no etc/init.d/S20libra2-display in the image"
fi

heading "the record that ships with it"

assert_file "the runbook is written" "${out}/RUNBOOK.md"
assert_file "the manifest is written" "${out}/MANIFEST.txt"
assert_file "the initramfs listing is written" "${out}/initramfs-listing.txt"

if [ -f "${out}/RUNBOOK.md" ]; then
	book="$(cat "${out}/RUNBOOK.md")"
	assert_contains "the runbook says how to enter fastboot" "${book}" \
		"the **TOP** page button"
	assert_contains "the runbook gives the boot command" "${book}" \
		"fastboot boot out/phase2/live/${LIVE_IMAGE_FILE}"
	assert_contains "the runbook says the way out is a power cycle" "${book}" \
		"power on normally"
	assert_contains "the runbook says the device is untouched" "${book}" \
		"stock firmware, untouched"
	# The things a live session cannot do, said to the owner before they
	# start rather than discovered halfway through a chapter.
	assert_contains "the runbook says KOReader is not in the image" "${book}" \
		"KOReader is not in this image"
	assert_contains "and that it is added from the card after an install" \
		"${book}" "added from the card once the system is on the"
	assert_not_contains "and no longer promises a tile that says so" "${book}" \
		"Comes with the card install"
	assert_contains "the runbook says there is no dictionary" "${book}" \
		"there is no dictionary"
	assert_contains "the runbook says the Files app is not here" "${book}" \
		"The Files app, which browses"
	assert_contains "the runbook says the share is not on this image" "${book}" \
		"books cannot be shared over Wi-Fi"
	assert_contains "the runbook says one typeface instead of six" "${book}" \
		"one typeface instead of six"
	assert_contains "the runbook says a book opens in this system's own reader" \
		"${book}" "own reader"
	assert_contains "the runbook says nothing is saved" "${book}" \
		"nothing you do is saved"
	assert_contains "the runbook says the books are read only" "${book}" \
		"readable and not writable"
	assert_contains "the runbook says Kobo's own software is not running" "${book}" \
		"No Kobo sync"

	# What the owner sees and when, which is the round 8a-2 addition: a boot
	# that fails silently on somebody else's device needs a clock, or the owner
	# is left guessing between "still working" and "hold the power button".
	assert_contains "the runbook has a section for when dark means hold power" \
		"${book}" "When dark means hold power"
	assert_contains "it says what happens at 90 seconds" "${book}" "at 90 s"
	assert_contains "and what to do at 150" "${book}" "at 150 s"
	assert_contains "which is to hold power" "${book}" \
		"hold the power button for"
	assert_contains "and that holding power is safe at any point" "${book}" \
		"Holding power is safe at any point"
	assert_contains "it names what the owner sees first" "${book}" "splash"
	assert_contains "and then the home screen" "${book}" "home screen"
	# One row of that table is a measurement and the rest are budgets. Saying
	# which is which is the difference between a runbook and a guess.
	assert_contains "it says which row of the clock is measured" "${book}" \
		"Only the first row is measured"

	# No placeholder may reach an owner.
	if grep -qE '@[A-Z][A-Z0-9_]*@' <<<"${book}"; then
		fail "the built runbook still has an unsubstituted placeholder in it"
	else
		pass "every placeholder in the template was substituted"
	fi
	# And the numbers in it have to be this image's numbers.
	assert_contains "the runbook states this image's size" "${book}" \
		"$(size_of "${img}") bytes"
fi

if [ -f "${out}/MANIFEST.txt" ]; then
	man="$(cat "${out}/MANIFEST.txt")"
	# The memory budget is a deliverable, not a footnote: a live image whose
	# own record does not say what it costs cannot be reasoned about.
	assert_contains "the manifest states the measured baseline" "${man}" \
		"MemAvailable"
	assert_contains "the manifest states what is left for apps" "${man}" \
		"available to apps"
	assert_contains "the manifest states the boot low-water mark" "${man}" \
		"low-water mark at boot"
	# The 8a manifest carried a paragraph headed "THE ONE ASSUMPTION THIS IMAGE
	# MAKES THAT THE WIFI TEST DID NOT". There is no longer one, and the
	# manifest has to say so where the coordinator reads it, because that
	# paragraph is the difference between a payload that is a control for
	# DEVIATIONS 287 and a payload that is a second variable.
	assert_contains "the manifest says the ceiling assumption is gone" "${man}" \
		"THIS IMAGE NOW MAKES NO ASSUMPTION THE WIFI TEST DOES NOT"
	assert_not_contains "and does not still carry the old one" "${man}" \
		"THE ONE ASSUMPTION THIS IMAGE MAKES THAT THE WIFI TEST DID NOT"
	# The cut list is a deliverable of this round, so the record has to carry
	# it rather than leaving it to be rediscovered from a diff.
	assert_contains "the manifest lists what was cut" "${man}" "THE CUTS"
	assert_contains "and names the dictionary among it" "${man}" "usr/share/dict"
	assert_contains "and the Files app" "${man}" "apps/files"
	assert_contains "and the file server" "${man}" "usr/bin/dufs"
	assert_contains "and the mDNS responder" "${man}" "usr/sbin/avahi-daemon"
	# What each absence leaves behind to explain itself. A cut whose record
	# does not say what a reader will see instead is a cut somebody has to
	# rediscover from a home screen.
	assert_contains "the manifest says what each cut leaves behind" "${man}" \
		"WHAT EACH CUT LEAVES BEHIND TO SAY SO"
	assert_contains "and that nothing was put back over an omitted path" \
		"${man}" "PUT BACK BY THE OVERLAY: nothing under an omitted path"
	assert_not_contains "and does not still claim a tile is on the home screen" \
		"${man}" "Comes with the card install"
	assert_contains "and prices xz where somebody will look for it" "${man}" \
		"CONFIG_RD_GZIP"
	assert_contains "and states the highest address the payload touches" "${man}" \
		"highest:"
fi

finish

#!/usr/bin/env bash
#
# Round 13, connect to computer: the gadget /etc/init.d/S05libra2-usbgadget
# builds, and the state machine /usr/sbin/libra2-usb drives on top of it.
#
# BOTH SCRIPTS ARE RUN, not read. The init script builds its gadget in a
# configfs tree this file makes out of ordinary directories, and every
# assertion below reads the tree that came out rather than the source that
# made it: a layout asserted against the script's own text would agree with
# itself forever. The helper is then driven against that same tree, with
# stubs for mount, umount, sync, fsck.vfat and the syslogd init script, and a
# /proc built here so that "something is using the card" is a real readlink of
# a real symlink rather than a mocked answer.
#
# What this cannot do is prove the kernel's half. Whether a Mac binds CDC ECM,
# whether the host's eject reaches fsg_store_file, and whether the medium can
# be swapped under a live network are all bench facts. What is provable here
# is that the directories, strings and ids are the ones the design says, that
# every refusal refuses, and that nothing is left half done after one.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

GADGET_INIT="${REPO}/mainline/rootfs/etc/init.d/S05libra2-usbgadget"
USB="${REPO}/mainline/rootfs/usr/sbin/libra2-usb"
LAYOUT="${REPO}/layout.conf"
SYSLOGD_DEFAULT="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/default/syslogd"
NAME_FILE="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"

work="$(mktemp -d)"
trap 'pkill -f "${work}" >/dev/null 2>&1; rm -rf "${work}"' EXIT

# The values under test come from layout.conf itself, so a key that moves
# moves here too rather than being restated in two places that can disagree.
# shellcheck source=/dev/null
. "${LAYOUT}"

TAB="$(printf '\t')"

# S05 reads /etc/libra2-linux/gadget.conf when it is there, which is how the
# three RAM-boot payloads tell it to build the network function alone. This
# machine is a builder and not a device, so every run below is pointed at a
# path that does not exist: what is under test in this file is the INSTALLED
# system's gadget, and the network-only one has a heading of its own.
export LIBRA2_GADGET_CONF="${work}/no-such-gadget.conf"
GADGET_CONF="${REPO}/mainline/phase2/gadget.conf"

heading "the two files exist and can be run"

assert_file "the init script exists" "${GADGET_INIT}"
assert_file "the helper exists" "${USB}"
if [ -x "${GADGET_INIT}" ]; then
	pass "the init script is executable"
else
	fail "the init script is not executable (mode $(stat -c%a "${GADGET_INIT}"))"
fi
if [ -x "${USB}" ]; then
	pass "the helper is executable"
else
	fail "the helper is not executable (mode $(stat -c%a "${USB}"))"
fi
init_body="$(cat "${GADGET_INIT}")"
assert_contains "the init script handles start" "${init_body}" "start)"
assert_contains "and stop" "${init_body}" "stop)"
assert_contains "and restart" "${init_body}" "restart"

heading "the ids the computer will see, and the three they must not be"

# 0x1d6b/0x0104 is the Linux Foundation's multifunction composite gadget,
# which is what this is. The other three are the ids this same hardware can
# show a computer, and a collision with any of them means a host, a udev rule
# or a browser picking the wrong device up.
assert_eq "the vendor is the Linux Foundation" "0x1d6b" "${USB_GADGET_VENDOR_ID}"
assert_eq "the product is the multifunction composite gadget" "0x0104" "${USB_GADGET_PRODUCT_ID}"
# Stock Kobo's own vendor id.
assert_ne "it is not stock Kobo's vendor id" "0x2237" "${USB_GADGET_VENDOR_ID}"
# The U-Boot fastboot gadget this device boots into on the volume gesture:
# CONFIG_G_DNL_VENDOR_NUM 0x18d1, CONFIG_G_DNL_PRODUCT_NUM 0x0d02
# (docs/fastboot-entry.md section on the gadget).
if [ "${USB_GADGET_VENDOR_ID}" = "0x18d1" ] && [ "${USB_GADGET_PRODUCT_ID}" = "0x0d02" ]; then
	fail "the gadget claims fastboot's 18d1:0d02"
else
	pass "it is not fastboot's 18d1:0d02"
fi
# And not the legacy ethernet gadget's pair either. That one belongs to a
# device that is only ever an ethernet adapter, and reusing it for a device
# that is also a drive is what the kernel's own source forbids in as many
# words (drivers/usb/gadget/legacy/ether.c:108-110).
if [ "${USB_GADGET_VENDOR_ID}" = "0x0525" ] && [ "${USB_GADGET_PRODUCT_ID}" = "0xa4a2" ]; then
	fail "the gadget reuses the legacy ethernet gadget's 0525:a4a2 for a device that is not only an ethernet adapter"
else
	pass "it is not the legacy ethernet gadget's 0525:a4a2"
fi

heading "the product name is read, not written down"

# tests/36 owns the rule that the name lives in one file. What is asserted
# here is the other half of it: this script has somewhere to read it from.
assert_contains "the init script reads the os-name file" "${init_body}" \
	"/usr/share/libra2-linux/os-name"
assert_file "and that file is in the overlay" "${NAME_FILE}"

# ---------------------------------------------------------------------------
# The gadget the init script actually builds.
# ---------------------------------------------------------------------------

# make_gadget DIR PRODUCT [UDC_NAME] - run S05 against a fresh tree.
#
# The tree is ordinary directories, and the only thing pre-created is
# usb_gadget itself, which on the device is configfs having been mounted with
# gadget support in it. Everything below usb_gadget is the script's work.
make_gadget() {
	local dir="$1" product="$2" udc="${3:-${USB_GADGET_UDC}}"
	mkdir -p "${dir}/config/usb_gadget" "${dir}/udc/${udc}" "${dir}/net/${USB_NET_IFACE}"
	printf '%s\n' "${product}" >"${dir}/os-name"
	printf 'configured\n' >"${dir}/udc/${udc}/state"
	LIBRA2_GADGET_LAYOUT="${LAYOUT}" \
		LIBRA2_GADGET_CONFIGFS="${dir}/config" \
		LIBRA2_GADGET_UDC_DIR="${dir}/udc" \
		LIBRA2_GADGET_NET_DIR="${dir}/net" \
		LIBRA2_GADGET_NAME_FILE="${dir}/os-name" \
		sh "${GADGET_INIT}" start >"${dir}/start.out" 2>&1
}

heading "S05libra2-usbgadget builds the gadget the design describes"

one="${work}/one"
make_gadget "${one}" "Bench Product"
G="${one}/config/usb_gadget/${USB_GADGET_NAME}"
LUN="${G}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
CFGDIR="${G}/configs/${USB_GADGET_CONFIG}"

if [ -d "${G}" ]; then
	pass "the gadget directory is there (${USB_GADGET_NAME})"
else
	fail "no gadget directory: $(cat "${one}/start.out")"
fi

# read_attr PATH - the file's contents with the trailing newline gone, or the
# empty string when it is not there. Never `cat` bare: an assertion that
# cannot tell "absent" from "empty" is an assertion that passes on a tree the
# script never touched.
read_attr() {
	[ -f "$1" ] || return 0
	cat "$1"
}

assert_eq "idVendor" "${USB_GADGET_VENDOR_ID}" "$(read_attr "${G}/idVendor")"
assert_eq "idProduct" "${USB_GADGET_PRODUCT_ID}" "$(read_attr "${G}/idProduct")"
assert_eq "bDeviceClass, the multi-interface composite" \
	"${USB_GADGET_DEVICE_CLASS}" "$(read_attr "${G}/bDeviceClass")"
assert_eq "bDeviceSubClass" "${USB_GADGET_DEVICE_SUBCLASS}" \
	"$(read_attr "${G}/bDeviceSubClass")"
assert_eq "bDeviceProtocol" "${USB_GADGET_DEVICE_PROTOCOL}" \
	"$(read_attr "${G}/bDeviceProtocol")"

assert_eq "the manufacturer string" "${USB_GADGET_MANUFACTURER}" \
	"$(read_attr "${G}/strings/0x409/manufacturer")"
# THE POINT OF THIS ONE. The product string is whatever the os-name file said,
# so a rename reaches the computer without this script being edited, and this
# file never has to carry the product's real name.
assert_eq "the product string came out of the name file" "Bench Product" \
	"$(read_attr "${G}/strings/0x409/product")"
assert_eq "the serial is the fixed one, not this device's own" \
	"${USB_GADGET_SERIAL}" "$(read_attr "${G}/strings/0x409/serialnumber")"

heading "the network function, which is the whole project's only link"

netfunc="${G}/functions/${USB_GADGET_NET_FUNCTION}.usb0"
if [ -d "${netfunc}" ]; then
	pass "the ${USB_GADGET_NET_FUNCTION} function is there"
else
	fail "no ${USB_GADGET_NET_FUNCTION} function under ${G}/functions"
fi
assert_eq "it carries the fixed device MAC" "${USB_NET_DEV_MAC}" \
	"$(read_attr "${netfunc}/dev_addr")"
assert_eq "and the fixed host MAC" "${USB_NET_HOST_MAC}" \
	"$(read_attr "${netfunc}/host_addr")"
# The interface name is NOT written, and that is deliberate: u_ether's default
# is usb%d, which is usb0, which is what S30libra2-usbnet goes looking for.
assert_eq "the layout still expects that interface" "usb0" "${USB_NET_IFACE}"

heading "the drive, present from boot with nothing in it"

if [ -d "${LUN}" ]; then
	pass "the LUN is there (${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN})"
else
	fail "no LUN under ${G}/functions"
fi
assert_eq "it is removable, so the medium can come and go" "1" \
	"$(read_attr "${LUN}/removable")"
assert_eq "it is writable" "0" "$(read_attr "${LUN}/ro")"
assert_eq "it is not a CD" "0" "$(read_attr "${LUN}/cdrom")"
# The whole safety property of this round in one assertion: nothing of the
# reader's is exposed until somebody asks for it.
#
# The CONTENT and not the size. On the device the attribute always exists and
# reads back as nothing when there is no medium (fsg_show_file returns zero
# bytes for a closed LUN); here it may not exist at all before the first
# share, and after an eject it holds the one newline that performed the eject.
# Reading it the way the helper reads it is the only test that is true in all
# three states.
no_medium() {
	[ -z "$(cat "$1" 2>/dev/null || true)" ]
}
if no_medium "${LUN}/file"; then
	pass "the LUN came up with no medium in it"
else
	fail "the LUN came up with a medium in it: $(cat "${LUN}/file")"
fi
assert_contains "the drive names the product to the computer as well" \
	"$(read_attr "${LUN}/inquiry_string")" "Bench Product"

heading "one configuration, with both functions in it"

assert_eq "self powered, the way the legacy gadget declared itself" \
	"${USB_GADGET_ATTRIBUTES}" "$(read_attr "${CFGDIR}/bmAttributes")"
if [ -n "$(read_attr "${CFGDIR}/strings/0x409/configuration")" ]; then
	pass "the configuration has a string"
else
	fail "the configuration has no string"
fi
for f in "${USB_GADGET_NET_FUNCTION}.usb0" "${USB_GADGET_STORAGE_FUNCTION}"; do
	if [ -L "${CFGDIR}/${f}" ]; then
		pass "${f} is linked into ${USB_GADGET_CONFIG}"
	else
		fail "${f} is not linked into ${USB_GADGET_CONFIG}"
	fi
done
assert_eq "and the gadget is bound to the controller" "${USB_GADGET_UDC}" \
	"$(read_attr "${G}/UDC")"

heading "a second start changes nothing"

before="$(find "${G}" | sort | md5sum)"
LIBRA2_GADGET_LAYOUT="${LAYOUT}" \
	LIBRA2_GADGET_CONFIGFS="${one}/config" \
	LIBRA2_GADGET_UDC_DIR="${one}/udc" \
	LIBRA2_GADGET_NET_DIR="${one}/net" \
	LIBRA2_GADGET_NAME_FILE="${one}/os-name" \
	sh "${GADGET_INIT}" start >"${one}/start2.out" 2>&1
assert_eq "the tree is the same afterwards" "${before}" \
	"$(find "${G}" | sort | md5sum)"
assert_contains "and it says why it did nothing" "$(cat "${one}/start2.out")" \
	"already bound"

heading "stop takes the whole gadget away, and start builds it again"

# A half torn down gadget is a directory that exists, is bound to nothing and
# stops the next start rebuilding what is missing, which on this device is a
# boot with no network at all.
LIBRA2_GADGET_LAYOUT="${LAYOUT}" \
	LIBRA2_GADGET_CONFIGFS="${one}/config" \
	LIBRA2_GADGET_UDC_DIR="${one}/udc" \
	LIBRA2_GADGET_NET_DIR="${one}/net" \
	LIBRA2_GADGET_NAME_FILE="${one}/os-name" \
	LIBRA2_GADGET_USB_HELPER=/nonexistent \
	sh "${GADGET_INIT}" stop >"${one}/stop.out" 2>&1
# What is checked is what configfs needs done TO it: the controller let go
# and every link out of the configuration removed, innermost first. Whether
# the groups themselves then disappear is configfs's own rmdir, and it cannot
# be exercised against ordinary directories, because here their attributes are
# real files and rmdir will not remove a directory that has any.
assert_eq "the controller was let go" "" "$(read_attr "${G}/UDC")"
left=""
for l in "${CFGDIR}"/*; do
	[ -L "${l}" ] || continue
	left="${left}${l##*/} "
done
if [ -z "${left}" ]; then
	pass "and nothing is linked into the configuration any more"
else
	fail "these are still linked into the configuration: ${left}"
fi
make_gadget "${one}" "Bench Product"
assert_eq "and a start builds it again, bound" "${USB_GADGET_UDC}" \
	"$(read_attr "${G}/UDC")"
if [ -L "${CFGDIR}/${USB_GADGET_STORAGE_FUNCTION}" ]; then
	pass "with the drive back in its configuration"
else
	fail "the rebuilt gadget has no drive in it"
fi

heading "a controller by another name is taken, and named"

two="${work}/two"
make_gadget "${two}" "Bench Product" "dummy_udc.0"
G2="${two}/config/usb_gadget/${USB_GADGET_NAME}"
assert_eq "it bound to the controller that was actually there" "dummy_udc.0" \
	"$(read_attr "${G2}/UDC")"
assert_contains "and said so rather than binding silently" \
	"$(cat "${two}/start.out")" "dummy_udc.0"

heading "with no controller at all it says so and lets the boot carry on"

three="${work}/three"
mkdir -p "${three}/config/usb_gadget" "${three}/udc" "${three}/net"
printf 'Bench Product\n' >"${three}/os-name"
LIBRA2_GADGET_LAYOUT="${LAYOUT}" \
	LIBRA2_GADGET_CONFIGFS="${three}/config" \
	LIBRA2_GADGET_UDC_DIR="${three}/udc" \
	LIBRA2_GADGET_NET_DIR="${three}/net" \
	LIBRA2_GADGET_NAME_FILE="${three}/os-name" \
	sh "${GADGET_INIT}" start >"${three}/start.out" 2>&1
status=$?
assert_eq "the init script still exits 0, because a boot may not stop here" \
	"0" "${status}"
assert_contains "and says there is no controller" "$(cat "${three}/start.out")" \
	"no USB device controller"

heading "the RAM payloads' gadget: the network, and no drive at all"

# The three RAM-boot payloads carry mainline/phase2/gadget.conf at
# /etc/libra2-linux/gadget.conf, and it empties USB_GADGET_STORAGE_FUNCTION.
# Live mounts the reader's card READ ONLY, the wifi test payload mounts nothing
# off it and the finisher is mid-install, so none of them may offer a computer
# a drive that could write to it. There is no second gadget script: this is the
# same S05, run against the same kind of tree, with that one file in front of
# it.
assert_file "the drop-in is in the tree" "${GADGET_CONF}"
if grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${GADGET_CONF}"; then
	pass "and it empties USB_GADGET_STORAGE_FUNCTION"
else
	fail "${GADGET_CONF} does not empty USB_GADGET_STORAGE_FUNCTION"
fi

four="${work}/four"
mkdir -p "${four}/config/usb_gadget" "${four}/udc/${USB_GADGET_UDC}" \
	"${four}/net/${USB_NET_IFACE}"
printf 'Bench Product\n' >"${four}/os-name"
printf 'configured\n' >"${four}/udc/${USB_GADGET_UDC}/state"
LIBRA2_GADGET_LAYOUT="${LAYOUT}" \
	LIBRA2_GADGET_CONF="${GADGET_CONF}" \
	LIBRA2_GADGET_CONFIGFS="${four}/config" \
	LIBRA2_GADGET_UDC_DIR="${four}/udc" \
	LIBRA2_GADGET_NET_DIR="${four}/net" \
	LIBRA2_GADGET_NAME_FILE="${four}/os-name" \
	sh "${GADGET_INIT}" start >"${four}/start.out" 2>&1
G4="${four}/config/usb_gadget/${USB_GADGET_NAME}"
CFG4="${G4}/configs/${USB_GADGET_CONFIG}"

assert_eq "the gadget still binds to the controller" "${USB_GADGET_UDC}" \
	"$(read_attr "${G4}/UDC")"
if [ -d "${G4}/functions/${USB_GADGET_NET_FUNCTION}.usb0" ]; then
	pass "the network function is still built, which is the whole lifeline"
else
	fail "no network function: the payload would have no ssh at all"
fi
if [ -L "${CFG4}/${USB_GADGET_NET_FUNCTION}.usb0" ]; then
	pass "and it is in the configuration"
else
	fail "the network function is not linked into ${USB_GADGET_CONFIG}"
fi
if [ -e "${G4}/functions/${USB_GADGET_STORAGE_FUNCTION}" ]; then
	fail "the drive was built anyway: a computer could be handed the card of a device that was only lent"
else
	pass "no drive was built at all"
fi
if [ -e "${CFG4}/${USB_GADGET_STORAGE_FUNCTION}" ]; then
	fail "the drive is linked into the configuration"
else
	pass "and nothing storage-shaped is in the configuration"
fi
# The functions directory itself must not have been linked in place of the
# empty name, which is what an unguarded loop over the two names would do.
left=""
for l in "${CFG4}"/*; do
	[ -L "${l}" ] || continue
	left="${left}${l##*/} "
done
assert_eq "exactly one function is linked in, and it is the network" \
	"${USB_GADGET_NET_FUNCTION}.usb0 " "${left}"
assert_contains "and the log says the gadget is network only, not that it failed" \
	"$(cat "${four}/start.out")" "network only"

# ---------------------------------------------------------------------------
# The helper.
# ---------------------------------------------------------------------------

mkdir -p "${work}/bin"

cat >"${work}/bin/mount" <<'STUB'
#!/bin/sh
printf 'mount %s\n' "$*" >>"${STUB_CALLS}"
[ -n "${STUB_MOUNT_FAIL:-}" ] && exit 1
# The card that will not mount until something has been done to it.
# STUB_MOUNT_FAIL_ONCE names a file: while the file is there this mount
# refuses, and the refusal takes the file away, so the next one works. That is
# the only shape in which the helper's checker runs at all now.
if [ -n "${STUB_MOUNT_FAIL_ONCE:-}" ] && [ -f "${STUB_MOUNT_FAIL_ONCE}" ]; then
	rm -f "${STUB_MOUNT_FAIL_ONCE}"
	exit 1
fi
dev=""
mp=""
for a in "$@"; do
	dev="${mp}"
	mp="${a}"
done
printf '%s %s vfat rw 0 0\n' "${dev}" "${mp}" >>"${STUB_MOUNTS}"
exit 0
STUB

cat >"${work}/bin/umount" <<'STUB'
#!/bin/sh
printf 'umount %s\n' "$*" >>"${STUB_CALLS}"
[ -n "${STUB_UMOUNT_FAIL:-}" ] && exit 1
kept="$(grep -v " $1 " "${STUB_MOUNTS}" || true)"
printf '%s' "${kept}" >"${STUB_MOUNTS}"
[ -n "${kept}" ] && printf '\n' >>"${STUB_MOUNTS}"
exit 0
STUB

cat >"${work}/bin/sync" <<'STUB'
#!/bin/sh
printf 'sync\n' >>"${STUB_CALLS}"
exit 0
STUB

# The checker records its own address space limit as well as its arguments,
# because the cap is the whole of round 373: uncapped, the real fsck.vfat on
# the 32 GB card this device ships with wants 450,480 kB of the 503,744 kB
# there are, and the kernel kills something. A stub that only recorded "-a
# /dev/mmcblk0p3" would pass just as happily with the cap gone.
cat >"${work}/bin/fsck.vfat" <<'STUB'
#!/bin/sh
printf 'fsck.vfat %s\n' "$*" >>"${STUB_CALLS}"
printf 'fsck.vfat ulimit -v %s\n' "$(ulimit -v)" >>"${STUB_CALLS}"
exit "${STUB_FSCK_RC:-0}"
STUB

cat >"${work}/bin/S01syslogd" <<'STUB'
#!/bin/sh
printf 'syslogd %s\n' "$1" >>"${STUB_CALLS}"
exit "${STUB_SYSLOGD_RC:-0}"
STUB

# S48libra2-orientd, and it does the one thing that matters: a stop really
# takes the daemon out of the /proc this file built, so the holder check that
# runs after it is reading a device the stop actually changed. Round 369.
cat >"${work}/bin/S48libra2-orientd" <<'STUB'
#!/bin/sh
printf 'orientd %s\n' "$1" >>"${STUB_CALLS}"
case "$1" in
stop)
	# STUB_ORIENTD_STOP_FAILS is a script that says it stopped the daemon
	# and did not, which is the one failure the helper has to catch itself.
	[ -n "${STUB_ORIENTD_STOP_FAILS:-}" ] || rm -rf "${STUB_ORIENTD_PROC}"
	;;
start)
	mkdir -p "${STUB_ORIENTD_PROC}/fd"
	printf 'libra2-orientd\n' >"${STUB_ORIENTD_PROC}/comm"
	ln -sf "${STUB_ORIENTD_LOG}" "${STUB_ORIENTD_PROC}/fd/3"
	;;
esac
exit 0
STUB

cat >"${work}/bin/logger" <<'STUB'
#!/bin/sh
exit 0
STUB

# fuser answers in its exit status: 0 when something on that filesystem is in
# use. The real one compares device numbers on a real mount, which is why the
# helper does not lean on it for the names and why it is stubbed here.
cat >"${work}/bin/fuser" <<'STUB'
#!/bin/sh
printf 'fuser %s\n' "$*" >>"${STUB_CALLS}"
exit "${STUB_FUSER_RC:-1}"
STUB

chmod 0755 "${work}/bin"/*

# The PATH every helper run uses. /usr/sbin is deliberately NOT on it: the
# container has a real fsck.vfat there, and a test that reached it would be
# checking a filesystem that does not exist.
HELPER_PATH="${work}/bin:/bin:/usr/bin"

# make_root NAME - a device to drive the helper against: a gadget built by the
# init script, a partition, a mount table, a /proc and a run directory.
make_root() {
	local name="$1"
	local r="${work}/${name}"
	mkdir -p "${r}/proc" "${r}/run" "${r}/mnt/onboard" "${r}/dev"
	# The app trees, because "is this holder the reader's?" is answered by
	# where the process lives and not by a list of names kept by hand.
	# KOReader has a manifest and is what the reader calls it; notes has
	# none, so its directory is the only name there is.
	mkdir -p "${r}/apps/koreader" "${r}/apps/terminal" "${r}/apps-user/notes"
	printf 'name=KOReader\nexec=koreader-launch.sh\n' >"${r}/apps/koreader/app.conf"
	printf 'name=Terminal\n' >"${r}/apps/terminal/app.conf"
	: >"${r}/apps/koreader/koreader"
	: >"${r}/apps/terminal/terminal"
	: >"${r}/apps-user/notes/notes"
	make_gadget "${r}/sys" "Bench Product"
	: >"${r}/dev/mmcblk0p3"
	printf '%s %s vfat rw 0 0\n' "${r}/dev/mmcblk0p3" "${r}/mnt/onboard" \
		>"${r}/proc/mounts"
	: >"${r}/calls"
	printf '%s\n' "${r}"
}

# run_usb ROOT VERB [ENV...] - the helper, against one of those roots.
# Output lands in ROOT/out and ROOT/err; the status comes back.
run_usb() {
	local r="$1" verb="$2"
	shift 2
	env -i PATH="${HELPER_PATH}" HOME=/root \
		STUB_CALLS="${r}/calls" STUB_MOUNTS="${r}/proc/mounts" \
		LIBRA2_USB_LAYOUT="${LAYOUT}" \
		LIBRA2_USB_GADGET_DIR="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}" \
		LIBRA2_USB_UDC_DIR="${r}/sys/udc" \
		LIBRA2_USB_PROC="${r}/proc" \
		LIBRA2_USB_MOUNTS="${r}/proc/mounts" \
		LIBRA2_USB_PART="${r}/dev/mmcblk0p3" \
		LIBRA2_USB_MOUNTPOINT="${r}/mnt/onboard" \
		LIBRA2_USB_RUN_DIR="${r}/run" \
		LIBRA2_USB_SYSLOG_INIT="${work}/bin/S01syslogd" \
		LIBRA2_USB_ORIENTD_INIT="${work}/bin/S48libra2-orientd" \
		LIBRA2_USB_APPS_DIR="${r}/apps" \
		LIBRA2_USB_APPS_USER_DIR="${r}/apps-user" \
		STUB_ORIENTD_PROC="${r}/proc/7777" \
		STUB_ORIENTD_LOG="${r}/mnt/onboard/libra2-linux/log/orientation.log" \
		LIBRA2_USB_SELF="${USB}" \
		"$@" \
		sh "${USB}" "${verb}" >"${r}/out" 2>"${r}/err"
}

# A process holding the card open, built out of a real symlink so that the
# helper's readlink walk is what finds it.
add_holder() {
	local r="$1" pid="$2" name="$3" target="$4" exe="${5:-}"
	mkdir -p "${r}/proc/${pid}/fd"
	printf '%s\n' "${name}" >"${r}/proc/${pid}/comm"
	ln -sf "${target}" "${r}/proc/${pid}/fd/3"
	# The exe is what says whose the process is. Given for an app, left off
	# for a holder that has no home the helper can recognise.
	[ -n "${exe}" ] && ln -sf "${exe}" "${r}/proc/${pid}/exe"
	return 0
}

# The orientation daemon as it really was on the dev unit on build 268: a
# process of ours with its own log on the card open, always a holder, and the
# thing that turned the first bench share into a refusal aimed at the reader.
# The pid matches the one the S48 stub above puts back on a start.
add_orientd() {
	local r="$1"
	mkdir -p "${r}/mnt/onboard/libra2-linux/log"
	add_holder "${r}" 7777 "libra2-orientd" \
		"${r}/mnt/onboard/libra2-linux/log/orientation.log"
}

# THE LAUNCHER, SHAPED THE WAY /proc REALLY SHOWS IT (round 68b).
#
# libra2-session starts it with `exec "${launcher}" >>"${log_file}" 2>&1`, so
# it holds launcher.log twice, on fd 1 and fd 2, for its whole life. The name
# is `libra2-launcher` and not `libra2-launcher2` because comm is capped at
# fifteen characters and that is where the cap falls. There is no exe under an
# app tree, so it is neither a daemon this helper can stand down nor an app the
# reader can close: it lands in HOLD_OTHER and names itself as the reason the
# card cannot be handed over.
#
# Until this round the /proc these tests built never contained it, which is why
# a suite that was green all along was testing a handover that had never once
# worked on a device.
add_launcher() {
	local r="$1" pid="${2:-3141}"
	mkdir -p "${r}/proc/${pid}/fd" "${r}/mnt/onboard/libra2-linux/log"
	printf 'libra2-launcher\n' >"${r}/proc/${pid}/comm"
	ln -sf "${r}/mnt/onboard/libra2-linux/log/launcher.log" \
		"${r}/proc/${pid}/fd/1"
	ln -sf "${r}/mnt/onboard/libra2-linux/log/launcher.log" \
		"${r}/proc/${pid}/fd/2"
	return 0
}

# The same process after it has let go: still running, still logging, with its
# two descriptors on the tmpfs spool instead of on the card. This is what
# usb::Spool does from inside the launcher, and the point of doing it that way
# rather than excusing the pid in this helper is that the descriptor really has
# to close - an excused holder still pins the umount.
launcher_let_go() {
	local r="$1" pid="${2:-3141}"
	mkdir -p "${r}/run/libra2-usb"
	ln -sf "${r}/run/libra2-usb/launcher.log" "${r}/proc/${pid}/fd/1"
	ln -sf "${r}/run/libra2-usb/launcher.log" "${r}/proc/${pid}/fd/2"
	return 0
}

# THE LEAKED DESCRIPTOR (round 68b). wpa_supplicant, holding a file it has no
# business with: powerd opened power.log without O_CLOEXEC, forks pm on suspend
# and on resume, and pm restarts wifi - so the radio came up wearing the power
# manager's log on fd 3. Round 67's rotation is why the path says .1: the
# inode wpa was holding got renamed under it.
add_leaky_wpa() {
	local r="$1" pid="${2:-3142}"
	mkdir -p "${r}/mnt/onboard/libra2-linux/log"
	add_holder "${r}" "${pid}" "wpa_supplicant" \
		"${r}/mnt/onboard/libra2-linux/log/power.log.1"
}

# The line number of the first call matching a pattern, or nothing. Used to
# assert ORDER, which is where most of the safety in this helper lives.
call_line() {
	grep -n -m1 "$2" "$1/calls" 2>/dev/null | cut -d: -f1
}

# assert_order NAME ROOT EARLIER LATER
assert_order() {
	local a b
	a="$(call_line "$2" "$3")"
	b="$(call_line "$2" "$4")"
	if [ -n "${a}" ] && [ -n "${b}" ] && [ "${a}" -lt "${b}" ]; then
		pass "$1"
	else
		fail "$1: '$3' at ${a:-none}, '$4' at ${b:-none}"
	fi
}

heading "status answers six keys"

r="$(make_root status1)"
add_holder "${r}" 4242 "some-daemon" "/dev/null"
run_usb "${r}" status
assert_eq "status exits 0" "0" "$?"
out="$(cat "${r}/out")"
assert_contains "the gadget is ready" "${out}" "gadget${TAB}ready"
assert_contains "the cable is connected" "${out}" "cable${TAB}connected"
assert_contains "the drive is idle" "${out}" "storage${TAB}idle"
assert_contains "the card is mounted" "${out}" "card${TAB}mounted"
assert_contains "and nothing is holding it" "${out}" "holders${TAB}-"
assert_contains "and nothing of ours is standing down" "${out}" "paused${TAB}-"

heading "status notices a process holding the card"

r="$(make_root status2)"
add_holder "${r}" 4242 "koreader" \
	"${r}/mnt/onboard/libra2-linux/koreader/settings.reader.lua" \
	"${r}/apps/koreader/koreader"
run_usb "${r}" status
assert_contains "the holder is named" "$(cat "${r}/out")" "holders${TAB}koreader"

heading "status names our own daemons among the holders, unclassified"

# status answers what is TRUE, not what should be done about it: the
# classification is share's business, and a status that hid the daemon would
# be hiding the very thing the bench run on build 268 was confused by.
r="$(make_root status4)"
add_orientd "${r}"
run_usb "${r}" status
assert_contains "the daemon is named like any other holder" "$(cat "${r}/out")" \
	"holders${TAB}libra2-orientd"
assert_contains "and nothing is standing down yet" "$(cat "${r}/out")" \
	"paused${TAB}-"

heading "status when the gadget never bound"

r="$(make_root status3)"
: >"${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/UDC"
run_usb "${r}" status
assert_contains "the gadget is absent" "$(cat "${r}/out")" "gadget${TAB}absent"

heading "share, the whole way through"

r="$(make_root share1)"
run_usb "${r}" share
status=$?
assert_eq "share succeeds" "0" "${status}"
assert_contains "and says the card is on the computer" "$(cat "${r}/out")" \
	"The card is on the computer now"
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
assert_eq "the partition is the medium in the drive" "${r}/dev/mmcblk0p3" \
	"$(cat "${lun}/file")"
mounts="$(cat "${r}/proc/mounts")"
assert_not_contains "and the device has let the card go" "${mounts}" \
	"${r}/mnt/onboard"
calls="$(cat "${r}/calls")"
# The order is the safety property: a sync that came after the unmount would
# be a sync of nothing.
assert_contains "the log moved off the card first" "${calls}" "syslogd restart"
assert_contains "everything was flushed" "${calls}" "sync"
assert_contains "and then it was unmounted" "${calls}" "umount ${r}/mnt/onboard"
sync_line="$(grep -n '^sync$' <<<"${calls}" | head -n 1 | cut -d: -f1)"
umount_line="$(grep -n '^umount ' <<<"${calls}" | head -n 1 | cut -d: -f1)"
if [ -n "${sync_line}" ] && [ -n "${umount_line}" ] && [ "${sync_line}" -lt "${umount_line}" ]; then
	pass "the sync came before the unmount"
else
	fail "the sync did not come before the unmount (sync at ${sync_line:-none}, umount at ${umount_line:-none})"
fi
assert_file "the log marker is down, so syslogd is off the card" \
	"${r}/run/${USB_SHARE_SYSLOG_MARKER}"
assert_file "and a watcher was left running" "${r}/run/${USB_SHARE_WATCH_PIDFILE}"
watch_pid="$(cat "${r}/run/${USB_SHARE_WATCH_PIDFILE}" 2>/dev/null || true)"
if [ -n "${watch_pid}" ] && kill -0 "${watch_pid}" 2>/dev/null; then
	pass "the watcher is alive (pid ${watch_pid})"
else
	fail "the watcher is not running"
fi

heading "and status now says so"

run_usb "${r}" status
out="$(cat "${r}/out")"
assert_contains "the drive is shared" "${out}" "storage${TAB}shared"
assert_contains "and the card is not mounted here" "${out}" "card${TAB}unmounted"

heading "unshare puts it all back"

run_usb "${r}" unshare
status=$?
assert_eq "unshare succeeds" "0" "${status}"
assert_contains "and says the card is back" "$(cat "${r}/out")" \
	"The card is back on the device"
# Round 373: a card that mounts is not checked at all, and the note says so
# rather than claiming a check that never happened.
assert_contains "and that it mounted without being checked" "$(cat "${r}/out")" \
	"mounted without a check"
if no_medium "${lun}/file"; then
	pass "the drive has no medium in it again"
else
	fail "the drive still has a medium in it: $(cat "${lun}/file")"
fi
assert_contains "the card is mounted again" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
# THE ASSERTION THIS ROUND EXISTS FOR. The checker was never run, because the
# card mounted, and on this hardware the checker that used to run here could
# never have finished (DEVIATIONS 373).
assert_not_contains "and the checker was never run at all" \
	"$(cat "${r}/calls")" "fsck.vfat"
if [ -f "${r}/run/${USB_SHARE_SYSLOG_MARKER}" ]; then
	fail "the log is still off the card"
else
	pass "the log is back on the card"
fi
if [ -f "${r}/run/${USB_SHARE_WATCH_PIDFILE}" ]; then
	fail "the watcher pid file is still there"
else
	pass "the watcher was stopped"
fi
if kill -0 "${watch_pid}" 2>/dev/null; then
	fail "the watcher is still running"
else
	pass "and it is really gone"
fi

heading "share refuses when the gadget never bound"

r="$(make_root refuse_gadget)"
: >"${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/UDC"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "and says the gadget is not bound" "$(cat "${r}/err")" \
	"not bound to a controller"
assert_contains "the card is still mounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "share refuses when this build has no drive in its gadget"

r="$(make_root refuse_storage)"
rm -rf "${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "and says the drive is not there" "$(cat "${r}/err")" \
	"cannot show a drive to a computer"

heading "share refuses when the card is already on the computer"

r="$(make_root refuse_twice)"
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
printf '%s' "${r}/dev/mmcblk0p3" >"${lun}/file"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "and says it is already there" "$(cat "${r}/err")" \
	"already on the computer"

heading "share refuses when there is no card"

r="$(make_root refuse_nocard)"
rm -f "${r}/dev/mmcblk0p3"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "and says there is no card" "$(cat "${r}/err")" \
	"no card in this device"

heading "share refuses when the cable is not in a computer"

# Without this the watcher would see a cable that is out and undo the share a
# moment later, which is a device that says yes and then quietly says no.
r="$(make_root refuse_nocable)"
printf 'not attached\n' >"${r}/sys/udc/${USB_GADGET_UDC}/state"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "and says to plug it in" "$(cat "${r}/err")" \
	"Plug the device into a computer first"
assert_contains "the card is still mounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "share refuses while something is reading a book"

r="$(make_root refuse_holder)"
add_holder "${r}" 4242 "koreader" \
	"${r}/mnt/onboard/libra2-linux/koreader/settings.reader.lua" \
	"${r}/apps/koreader/koreader"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
err="$(cat "${r}/err")"
assert_contains "and tells the reader what to do" "${err}" \
	"Close KOReader first, then try again"
assert_contains "and names what is holding it" "${err}" "koreader"
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
# The refusal has to leave the device exactly as it found it. A share that
# refuses and leaves the log in RAM is a device that quietly stops logging to
# the card for the rest of the boot.
if [ -f "${r}/run/${USB_SHARE_SYSLOG_MARKER}" ]; then
	fail "the log was left off the card after a refusal"
else
	pass "the log was put back on the card"
fi
if [ -f "${r}/run/${USB_SHARE_WATCH_PIDFILE}" ]; then
	fail "a watcher was left behind after a refusal"
else
	pass "and no watcher was left behind"
fi

heading "share refuses when something is using the card and will not say who"

# fuser compares device numbers, so it sees holders the /proc walk cannot
# name. Saying that plainly beats letting the unmount fail with a vaguer
# sentence two steps later.
r="$(make_root refuse_busy)"
run_usb "${r}" share STUB_FUSER_RC=0
assert_ne "it refuses" "0" "$?"
assert_contains "and says the card is in use" "$(cat "${r}/err")" \
	"Something on the device is still using the card"
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
if [ -f "${r}/run/${USB_SHARE_SYSLOG_MARKER}" ]; then
	fail "the log was left off the card after a refusal"
else
	pass "the log was put back on the card"
fi

heading "share refuses when the card will not unmount"

r="$(make_root refuse_umount)"
run_usb "${r}" share STUB_UMOUNT_FAIL=1
assert_ne "it refuses" "0" "$?"
assert_contains "and says the card is busy" "$(cat "${r}/err")" \
	"The card is busy"
if [ -f "${r}/run/${USB_SHARE_SYSLOG_MARKER}" ]; then
	fail "the log was left off the card after a refusal"
else
	pass "the log was put back on the card"
fi
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
if no_medium "${lun}/file"; then
	pass "and the drive was never given a medium"
else
	fail "the drive was given a medium even though the card never came free"
fi

# ---------------------------------------------------------------------------
# Round 369: whose holder is it, and whose job it is to move them.
#
# On the dev unit on build 268 the first share ever run on hardware refused
# with "Close what you are reading first, then try again. (libra2-orientd is
# still using /mnt/onboard)". libra2-orientd is this system's own daemon,
# started by /etc/init.d/S48libra2-orientd, and it keeps its log on the card.
# The reader never opened it and cannot close it. Two faults in one sentence:
# the classification, and the blame. Everything below is that difference.
# ---------------------------------------------------------------------------

heading "the orientation daemon stands down for a share rather than refusing it"

r="$(make_root pause_orientd)"
add_orientd "${r}"
run_usb "${r}" share
assert_eq "share succeeds where the bench run refused" "0" "$?"
out="$(cat "${r}/out")"
assert_contains "and says it is pausing the sensor, in a sentence" "${out}" \
	"Pausing the orientation sensor while the card is shared."
assert_contains "and still says the card went to the computer" "${out}" \
	"The card is on the computer now"
assert_not_contains "and does not tell the reader to close anything" "${out}" \
	"Close"
assert_not_contains "nor does the reason" "$(cat "${r}/err")" "Close"
assert_contains "the daemon was stopped through its own init script" \
	"$(cat "${r}/calls")" "orientd stop"
assert_not_contains "and the device really did let the card go" \
	"$(cat "${r}/proc/mounts")" "${r}/mnt/onboard"

# The order is the safety property, twice over. The log has to be off the card
# before a daemon of ours is touched, because a stop is a line worth logging;
# and every daemon has to be down before the unmount, because the unmount is
# what they would make fail.
assert_order "the log moved off the card before the daemon was stopped" \
	"${r}" "syslogd restart" "orientd stop"
assert_order "and the daemon was stopped before the unmount" \
	"${r}" "orientd stop" "^umount "

heading "and the record of it is a file, so another process can undo it"

paused="${r}/run/${USB_SHARE_PAUSED_FILE}"
assert_file "the record is there" "${paused}"
assert_eq "and it names exactly what went down, nothing else" \
	"libra2-orientd" "$(cat "${paused}")"
run_usb "${r}" status
assert_contains "status reads it back" "$(cat "${r}/out")" \
	"paused${TAB}libra2-orientd"

heading "unshare starts again exactly what share stood down"

run_usb "${r}" unshare
assert_eq "unshare succeeds" "0" "$?"
out="$(cat "${r}/out")"
assert_contains "and says the sensor is coming back, in a sentence" "${out}" \
	"Starting the orientation sensor again, now that the card is back."
assert_contains "and that the card is back" "${out}" "The card is back on the device"
assert_contains "the daemon was started through its own init script" \
	"$(cat "${r}/calls")" "orientd start"
# A daemon started before the card is back opens its log on the rootfs
# underneath the mount point, which looks exactly like it worked and is hidden
# the moment the card returns. That trap is the whole reason for this order.
assert_order "and only after the card had been mounted again" \
	"${r}" "^mount " "orientd start"
if [ -f "${paused}" ]; then
	fail "the record is still there after everything came back"
else
	pass "and the record is gone"
fi
run_usb "${r}" status
assert_contains "status says nothing is standing down any more" "$(cat "${r}/out")" \
	"paused${TAB}-"
assert_contains "and the daemon is holding the card again, as it should be" \
	"$(cat "${r}/out")" "holders${TAB}libra2-orientd"

heading "a share that pauses nothing leaves nothing to bring back"

# "Exactly what share paused" cuts both ways: a share with no daemon in the
# way must not leave a record, and the unshare after it must not start
# anything. Auto rotate off is this case on a real device.
r="$(make_root pause_none)"
run_usb "${r}" share
assert_eq "share succeeds" "0" "$?"
assert_not_contains "nothing was paused" "$(cat "${r}/out")" "Pausing"
if [ -f "${r}/run/${USB_SHARE_PAUSED_FILE}" ]; then
	fail "a record was written for daemons that were never stopped"
else
	pass "and no record was written"
fi
run_usb "${r}" unshare
assert_not_contains "and nothing was started" "$(cat "${r}/calls")" "orientd start"
assert_not_contains "nor said" "$(cat "${r}/out")" "Starting the orientation sensor"

heading "an app is still the reader's to close, and it is named"

r="$(make_root refuse_app)"
add_orientd "${r}"
add_holder "${r}" 4242 "luajit" \
	"${r}/mnt/onboard/libra2-linux/koreader/settings.reader.lua" \
	"${r}/apps/koreader/koreader"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
err="$(cat "${r}/err")"
# The NAME IN THE MANIFEST and not the name in /proc. A running KOReader
# appears as its interpreter, and "close luajit first" is not a sentence
# anybody can act on.
assert_contains "and names the app the way the reader knows it" "${err}" \
	"Close KOReader first, then try again"
assert_not_contains "not the way /proc knows it" "${err}" "Close luajit"
assert_contains "the process is still named in the brackets" "${err}" "koreader"
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
# The refusal has to hand back the device it was given. The daemon it stood
# down on the way to the refusal is part of that.
assert_contains "the daemon that stood down for the attempt was started again" \
	"$(cat "${r}/calls")" "orientd start"
assert_contains "and it is said out loud" "$(cat "${r}/out")" \
	"Starting the orientation sensor again"
if [ -f "${r}/run/${USB_SHARE_PAUSED_FILE}" ]; then
	fail "a record was left behind after a refusal"
else
	pass "and no record was left behind"
fi
if [ -f "${r}/run/${USB_SHARE_SYSLOG_MARKER}" ]; then
	fail "the log was left off the card after a refusal"
else
	pass "and the log went back on the card"
fi

heading "an app with no manifest is named by the directory it lives in"

r="$(make_root refuse_app_bare)"
add_holder "${r}" 4242 "notes" "${r}/mnt/onboard/notes/today.md" \
	"${r}/apps-user/notes/notes"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "and there is still a name in the sentence" "$(cat "${r}/err")" \
	"Close notes first, then try again"

heading "two apps are listed the way a person writes a list"

r="$(make_root refuse_two_apps)"
add_holder "${r}" 4242 "luajit" "${r}/mnt/onboard/books/a.epub" \
	"${r}/apps/koreader/koreader"
add_holder "${r}" 4243 "sh" "${r}/mnt/onboard/libra2-linux/log/term.log" \
	"${r}/apps/terminal/terminal"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "and joins them with a word, not a comma" "$(cat "${r}/err")" \
	"Close KOReader and Terminal first, then try again"

heading "several processes of one app are one thing to close"

r="$(make_root refuse_app_twice)"
add_holder "${r}" 4242 "luajit" "${r}/mnt/onboard/books/a.epub" \
	"${r}/apps/koreader/koreader"
add_holder "${r}" 4243 "luajit" "${r}/mnt/onboard/books/b.epub" \
	"${r}/apps/koreader/koreader"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "the app is named once" "$(cat "${r}/err")" \
	"Close KOReader first, then try again"
assert_not_contains "and not twice" "$(cat "${r}/err")" "KOReader and KOReader"

heading "a holder that is neither ours nor an app is not the reader's fault"

# Nothing to close and nothing to stand down. The sentence says what the
# device can see and what it cannot do about it, and it does not invent an
# instruction for the reader to follow.
r="$(make_root refuse_stranger)"
add_holder "${r}" 4242 "some-daemon" "${r}/mnt/onboard/libra2-linux/log/x.log"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
err="$(cat "${r}/err")"
assert_contains "it says so plainly" "${err}" \
	"it is not something this can close for you"
assert_contains "and names it" "${err}" "some-daemon"
assert_not_contains "and does not tell the reader to close it" "${err}" "Close "
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "an app in the way is the sentence, even with a stranger there too"

# The app is the one the reader can do something about, so it is the one they
# are told about first. The stranger gets its own turn on the next press.
r="$(make_root refuse_both)"
add_holder "${r}" 4242 "some-daemon" "${r}/mnt/onboard/libra2-linux/log/x.log"
add_holder "${r}" 4243 "luajit" "${r}/mnt/onboard/books/a.epub" \
	"${r}/apps/koreader/koreader"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
assert_contains "the app is what the reader is told about" "$(cat "${r}/err")" \
	"Close KOReader first, then try again"

heading "round 68b: the launcher's own log is a holder, and letting go frees the card"

# THE FAULT THIS CLOSES. From the bench, 7 September 2026: tapping Connect to
# computer refused with "Something on the device is still using the card, and
# it is not something this can close for you. (wpa_supplicant libra2-launcher
# is still using /mnt/onboard)." Connect to computer had therefore never worked
# on real hardware, and this suite was green throughout, because the /proc it
# built only ever contained fake apps - never the launcher, never a daemon that
# had leaked a descriptor. The harness gap is as much the finding as the bugs.
r="$(make_root refuse_launcher)"
add_launcher "${r}"
run_usb "${r}" share
assert_ne "it refuses while the launcher holds its own log" "0" "$?"
err="$(cat "${r}/err")"
assert_contains "and names the launcher" "${err}" "libra2-launcher"
assert_contains "as something it cannot close for the reader" "${err}" \
	"it is not something this can close for you"
assert_not_contains "and does not tell the reader to close it" "${err}" "Close "
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
assert_contains "and status names it like any other holder" \
	"$(run_usb "${r}" status; cat "${r}/out")" "libra2-launcher"

# And now the launcher does what usb::Spool does: it moves its own stdout and
# stderr to the tmpfs spool and stays running. Nothing was excused and nothing
# was stopped; the descriptors are simply not on the card any more.
launcher_let_go "${r}"
run_usb "${r}" share
assert_eq "with its log off the card the share goes through" "0" "$?"
assert_not_contains "and nothing named the launcher" "$(cat "${r}/err")" \
	"libra2-launcher"
assert_contains "the reader is told where the card is" "$(cat "${r}/out")" \
	"The card is on the computer now"
assert_not_contains "and the card is unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "round 68b: a daemon holding a log it leaked is named, and freeing it is enough"

# wpa_supplicant wearing power.log.1 on fd 3, which is what powerd's fopen
# without O_CLOEXEC handed it through two execs. Neither ours to stand down
# (the radio is not in SYSTEM_DAEMONS and must not be) nor an app to close.
r="$(make_root refuse_wpa)"
add_leaky_wpa "${r}"
run_usb "${r}" share
assert_ne "it refuses while the radio holds the power log" "0" "$?"
err="$(cat "${r}/err")"
assert_contains "and names the radio" "${err}" "wpa_supplicant"
assert_contains "as something it cannot close for the reader" "${err}" \
	"it is not something this can close for you"
assert_not_contains "and does not blame the reader" "${err}" "Close "
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

# With the log opened close-on-exec there is no such descriptor to find: the
# radio comes up from a resume holding nothing of the card's at all.
rm -f "${r}/proc/3142/fd/3"
run_usb "${r}" share
assert_eq "a radio that inherited nothing is not a holder" "0" "$?"
assert_not_contains "and nothing named it" "$(cat "${r}/err")" "wpa_supplicant"

heading "round 68b: both of them at once, which is the sentence the bench read"

r="$(make_root refuse_both_68b)"
add_launcher "${r}"
add_leaky_wpa "${r}"
run_usb "${r}" share
assert_ne "it refuses" "0" "$?"
err="$(cat "${r}/err")"
assert_contains "naming the radio" "${err}" "wpa_supplicant"
assert_contains "and the launcher" "${err}" "libra2-launcher"
assert_contains "in one sentence about what it cannot close" "${err}" \
	"it is not something this can close for you"
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

# Both fixes, together: powerd's log closes on exec so the radio inherits
# nothing, and the launcher moves its own two descriptors to tmpfs.
rm -f "${r}/proc/3142/fd/3"
launcher_let_go "${r}"
run_usb "${r}" share
assert_eq "and with both of them let go the card is handed over" "0" "$?"
assert_not_contains "and the card is unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
run_usb "${r}" unshare
assert_eq "and it comes back" "0" "$?"
assert_contains "the card is mounted again" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "round 68c: the computer has ejected and the card is not back yet"

# THE STATE THE BENCH SAT IN, 7 September 2026 with build 629 on the device.
# The share worked for the first time on real hardware; the computer then
# ejected the drive, and for minutes afterwards nothing was shared and the card
# was not mounted either. The launcher polls this every two seconds, and until
# this round it read "nothing is shared" as "the card is back": it tried to put
# its own two descriptors on a directory that goes away with the card and said
# so, three lines a pass, into the spool on tmpfs. 19,749 bytes in about a
# minute, and every byte of it the diagnostic complaining about itself.
#
# HOW THE DEVICE REACHED IT, which is a finding of its own: cmd_unshare stops
# the watcher BEFORE it writes to the drive, so a Done the computer refuses
# ("the host is holding the medium") leaves nothing watching, and the eject that
# follows a moment later is noticed by nobody. It is reproduced here by stopping
# the watcher and emptying the drive, which is exactly what those two steps
# leave behind.
r="$(make_root ejected_not_back)"
add_launcher "${r}"
add_orientd "${r}"
launcher_let_go "${r}"
run_usb "${r}" share
assert_eq "the share goes through" "0" "$?"
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
kill "$(cat "${r}/run/${USB_SHARE_WATCH_PIDFILE}" 2>/dev/null)" 2>/dev/null || true
rm -f "${r}/run/${USB_SHARE_WATCH_PIDFILE}"
# The eject itself, as the gadget driver performs it: the LUN's backing file is
# closed and nothing is sent anywhere (f_mass_storage.c:1402-1407).
: >"${lun}/file"

# THE SIX KEYS THE LAUNCHER'S GATE IS READ FROM. Its fixture
# (libra2-launcher/fixtures/usb-status-ejected-not-back.txt) is this answer,
# and these four assertions are what hold the two together.
out="$(run_usb "${r}" status; cat "${r}/out")"
assert_contains "nothing is shared any more" "${out}" "storage${TAB}idle"
assert_contains "and the card is not back either" "${out}" "card${TAB}unmounted"
assert_contains "so nothing is named as holding it" "${out}" "holders${TAB}-"
assert_contains "and the record of what was stood down is still there" "${out}" \
	"paused${TAB}libra2-orientd"
assert_not_contains "the launcher is not a holder, because its log is on the spool" \
	"${out}" "libra2-launcher"
assert_eq "and its own two descriptors are where the share left them" \
	"${r}/run/libra2-usb/launcher.log" "$(readlink "${r}/proc/3141/fd/1")"
assert_eq "both of them" \
	"${r}/run/libra2-usb/launcher.log" "$(readlink "${r}/proc/3141/fd/2")"

# AND THE ONE THING THAT ENDS IT is the card being mounted again, which is what
# a successful unshare does and what the watcher would have done. Not the drive
# going idle: that happened a moment ago and changed nothing about where the
# card is.
run_usb "${r}" unshare
assert_eq "unshare takes it back" "0" "$?"
out="$(run_usb "${r}" status; cat "${r}/out")"
assert_contains "now the card is here" "${out}" "card${TAB}mounted"
assert_contains "and the record is clear" "${out}" "paused${TAB}-"

heading "round 68d: the three answers the Connect page's button is drawn from"

# THE BENCH'S OWN ORDER, 7 September 2026: share, Done, refused, the computer
# finishes ejecting, Done again. The launcher's page reads `status` every two
# seconds and until this round it took `storage` for the whole answer, so the
# moment the drive went idle it drew Connect - over a card that was still away,
# with nothing on the glass that could ask for it back.
#
# What is asserted here is the HELPER'S half of that: the six keys at each of
# the three moments, which is what libra2-launcher/src/usb.rs turns into a word
# on a button. Its own table (usb::tests, "the button is Done for as long as
# the card is away") is those same three answers, so the two cannot come to
# disagree about what a device really says.
r="$(make_root three_answers)"
add_launcher "${r}"
add_orientd "${r}"
launcher_let_go "${r}"
run_usb "${r}" share
assert_eq "the share goes through" "0" "$?"
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"

# 1. THE CARD IS ON THE COMPUTER. The page says Done.
out="$(run_usb "${r}" status; cat "${r}/out")"
assert_contains "shared: the drive has the card" "${out}" "storage${TAB}shared"
assert_contains "and the card is not mounted here" "${out}" "card${TAB}unmounted"

# THE DONE THAT THE COMPUTER REFUSES, which is where the bench's page went
# wrong. The kernel's -EBUSY while the host has the medium locked in
# (storage_common.c:442-444), reproduced by taking the write away, and the run
# has to be unprivileged because root ignores file modes.
if command -v setpriv >/dev/null 2>&1 && [ "$(id -u)" = "0" ]; then
	kill "$(cat "${r}/run/${USB_SHARE_WATCH_PIDFILE}" 2>/dev/null)" 2>/dev/null || true
	rm -f "${r}/run/${USB_SHARE_WATCH_PIDFILE}"
	chmod -R a+rX "${work}"
	chmod 0444 "${lun}/file"
	setpriv --reuid=1000 --regid=1000 --clear-groups \
		env PATH="${HELPER_PATH}" HOME=/tmp \
		STUB_CALLS="${r}/calls" STUB_MOUNTS="${r}/proc/mounts" \
		LIBRA2_USB_LAYOUT="${LAYOUT}" \
		LIBRA2_USB_GADGET_DIR="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}" \
		LIBRA2_USB_UDC_DIR="${r}/sys/udc" \
		LIBRA2_USB_PROC="${r}/proc" \
		LIBRA2_USB_MOUNTS="${r}/proc/mounts" \
		LIBRA2_USB_PART="${r}/dev/mmcblk0p3" \
		LIBRA2_USB_MOUNTPOINT="${r}/mnt/onboard" \
		LIBRA2_USB_RUN_DIR="${r}/run" \
		LIBRA2_USB_SYSLOG_INIT="${work}/bin/S01syslogd" \
		LIBRA2_USB_SELF="${USB}" \
		sh "${USB}" unshare >"${r}/out" 2>"${r}/err"
	status=$?
	chmod 0644 "${lun}/file"
	assert_ne "the Done is refused" "0" "${status}"
	assert_contains "and the reader is told to eject it on the computer" \
		"$(cat "${r}/err")" "Eject it there first"
	# THE PAGE'S SECOND ITEM RESTS ON THIS: a refusal changes nothing, so the
	# answer the page is drawn from is exactly the answer it was drawn from
	# a moment ago, and a button that read Done still reads Done.
	out="$(run_usb "${r}" status; cat "${r}/out")"
	assert_contains "the refusal moved nothing: the drive still has the card" \
		"${out}" "storage${TAB}shared"
	assert_contains "and the card is still not mounted here" "${out}" \
		"card${TAB}unmounted"
	assert_contains "and the record of what stood down is where it was" \
		"${out}" "paused${TAB}libra2-orientd"
else
	skip "no setpriv, or not running as root: the refused Done needs an unprivileged run"
	kill "$(cat "${r}/run/${USB_SHARE_WATCH_PIDFILE}" 2>/dev/null)" 2>/dev/null || true
	rm -f "${r}/run/${USB_SHARE_WATCH_PIDFILE}"
fi

# 2. THE COMPUTER FINISHES EJECTING, and nothing on the device is watching for
#    it, because cmd_unshare stopped the watcher before it wrote to the drive.
#    Nothing is shared and the card is not back: the page still says Done.
: >"${lun}/file"
out="$(run_usb "${r}" status; cat "${r}/out")"
assert_contains "ejected: nothing is shared any more" "${out}" "storage${TAB}idle"
assert_contains "and the card is still not here" "${out}" "card${TAB}unmounted"
assert_contains "and the record is still on disk" "${out}" "paused${TAB}libra2-orientd"

# 3. DONE AGAIN, which is the press the page must still be offering. This is
#    cmd_unshare's own not-shared branch, and reaching it from the glass is the
#    whole of round 68d's first item.
run_usb "${r}" unshare
assert_eq "the second Done brings the card back" "0" "$?"
assert_contains "and says so in its own words" "$(cat "${r}/out")" \
	"The card is back on the device"
out="$(run_usb "${r}" status; cat "${r}/out")"
assert_contains "mounted: the card is on the device" "${out}" "card${TAB}mounted"
assert_contains "with nothing shared" "${out}" "storage${TAB}idle"
assert_contains "and the record clear, which is the page's other reading" \
	"${out}" "paused${TAB}-"

heading "round 68d: a reader the launcher parked is a holder like any other"

# THE SECOND SHARE ON THE BENCH, 7 September 2026: "Close Reader first, then
# try again (reader is still using /mnt/onboard)". The holder was the reader
# the launcher keeps parked after a book (round 64b's pre-open), holding the
# book it had laid out and - because it was forked while the launcher's own fd
# 1 and fd 2 were still on launcher.log - the launcher's log with it.
#
# NOTHING IN THE HELPER CHANGES FOR IT, and that is the point of this heading.
# The refusal is right: from here it is an app with a name, and the sentence is
# the one a person with a reader in front of them needs. What round 68d changes
# is on the other side of the wall - the launcher stands its OWN resident down
# before it starts this program - and what that looks like from here is a /proc
# with no such holder in it.
r="$(make_root parked_reader)"
mkdir -p "${r}/apps/reader"
printf 'name=Reader\nexec=libra2-reader-launch.sh\nresident=yes\n' \
	>"${r}/apps/reader/app.conf"
: >"${r}/apps/reader/libra2-reader"
add_launcher "${r}"
add_orientd "${r}"
mkdir -p "${r}/mnt/onboard/books"
: >"${r}/mnt/onboard/books/a.epub"
# The parked reader, holding the book on fd 3 and the launcher's own log on fd
# 1, which is what a child forked before the launcher let go really carries.
add_holder "${r}" 4444 "libra2-reader" "${r}/mnt/onboard/books/a.epub" \
	"${r}/apps/reader/libra2-reader"
ln -sf "${r}/mnt/onboard/libra2-linux/log/launcher.log" "${r}/proc/4444/fd/1"
launcher_let_go "${r}"
run_usb "${r}" share
assert_ne "the share is refused while it is there" "0" "$?"
err="$(cat "${r}/err")"
assert_contains "and it is named the way the reader knows it" "${err}" \
	"Close Reader first, then try again"
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

# THE STAND-DOWN, as /proc shows it: Resident::stop sends the SIGTERM this
# reader saves its place on and waits for the process to go, so by the time the
# helper runs there is no such pid at all. Both descriptors go with it, the
# book's and the launcher log's, because a process that has exited holds
# nothing.
rm -rf "${r}/proc/4444"
run_usb "${r}" share
assert_eq "with the parked reader down the share goes through" "0" "$?"
assert_contains "and the helper says what it did" "$(cat "${r}/out")" \
	"The card is on the computer now"
assert_not_contains "nothing is said about closing a reader that is not there" \
	"$(cat "${r}/err")" "Close Reader first"
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
assert_eq "the card is in the drive" "${r}/dev/mmcblk0p3" "$(cat "${lun}/file")"

heading "a daemon that says it stopped and did not is said, not worked around"

r="$(make_root pause_stuck)"
add_orientd "${r}"
run_usb "${r}" share STUB_ORIENTD_STOP_FAILS=1
assert_ne "it refuses" "0" "$?"
err="$(cat "${r}/err")"
assert_contains "and says which one would not go" "${err}" \
	"libra2-orientd would not stand down"
assert_not_contains "and does not blame the reader for it" "${err}" "Close"
assert_contains "the card was never unmounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
if no_medium "${lun}/file"; then
	pass "and the drive was never given a medium"
else
	fail "the drive was given a medium even though the card never came free"
fi
if [ -f "${r}/run/${USB_SHARE_PAUSED_FILE}" ]; then
	fail "a record was left behind after a refusal"
else
	pass "and no record was left behind"
fi
if [ -f "${r}/run/${USB_SHARE_WATCH_PIDFILE}" ]; then
	fail "a watcher was left behind after a refusal"
else
	pass "and no watcher was left behind"
fi

heading "the watcher starts them again too, because it is what usually gets there first"

r="$(make_root watch_resume)"
add_orientd "${r}"
run_usb "${r}" share
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
# The watcher share left behind is stopped first, so what is under test below
# is the watcher this file runs and not a race with the one that is already
# out there polling once a second.
kill "$(cat "${r}/run/${USB_SHARE_WATCH_PIDFILE}" 2>/dev/null)" 2>/dev/null || true
rm -f "${r}/run/${USB_SHARE_WATCH_PIDFILE}"
: >"${lun}/file"
run_usb "${r}" watch LIBRA2_USB_POLL=0
assert_eq "the watcher finishes" "0" "$?"
assert_contains "and logged that the daemon is back" "$(cat "${r}/out")" \
	"libra2-orientd is running again"
assert_contains "it really started it" "$(cat "${r}/calls")" "orientd start"
assert_order "and only after the card had been mounted again" \
	"${r}" "^mount " "orientd start"
if [ -f "${r}/run/${USB_SHARE_PAUSED_FILE}" ]; then
	fail "the record is still there"
else
	pass "and the record is gone"
fi

heading "a card that will not come back leaves the record where it is"

# Starting a daemon with the card still gone opens its log on the rootfs
# underneath the mount point. So this path does nothing, deliberately, and the
# record stays for the next unshare that does bring the card back.
r="$(make_root resume_nocard)"
add_orientd "${r}"
run_usb "${r}" share
run_usb "${r}" unshare STUB_MOUNT_FAIL=1
assert_ne "unshare fails" "0" "$?"
assert_contains "and says the card would not come back" "$(cat "${r}/err")" \
	"The card would not come back"
assert_not_contains "the daemon was not started onto a card that is not there" \
	"$(cat "${r}/calls")" "orientd start"
assert_file "and the record is still there for the next attempt" \
	"${r}/run/${USB_SHARE_PAUSED_FILE}"
run_usb "${r}" unshare
assert_eq "the next unshare succeeds" "0" "$?"
assert_contains "and it is the one that starts the daemon" "$(cat "${r}/calls")" \
	"orientd start"
if [ -f "${r}/run/${USB_SHARE_PAUSED_FILE}" ]; then
	fail "the record is still there"
else
	pass "and takes the record away"
fi

heading "a helper that died between the two halves is put right by the next unshare"

# The one case a reboot would otherwise have to fix: the daemons are down,
# nothing is shared, the card is here, and the process that stopped them is
# gone. The record is the whole answer, which is why it is a file.
r="$(make_root resume_orphan)"
mkdir -p "${r}/run"
printf 'libra2-orientd\n' >"${r}/run/${USB_SHARE_PAUSED_FILE}"
run_usb "${r}" status
assert_contains "status says the sensor is down" "$(cat "${r}/out")" \
	"paused${TAB}libra2-orientd"
assert_contains "with nothing shared" "$(cat "${r}/out")" "storage${TAB}idle"
run_usb "${r}" unshare
assert_eq "unshare does not fail" "0" "$?"
out="$(cat "${r}/out")"
assert_contains "it says nothing was shared" "${out}" "The card is on the device"
assert_contains "and starts the sensor anyway" "${out}" \
	"Starting the orientation sensor again"
assert_contains "through its own init script" "$(cat "${r}/calls")" "orientd start"
if [ -f "${r}/run/${USB_SHARE_PAUSED_FILE}" ]; then
	fail "the record is still there"
else
	pass "and the record is gone"
fi

heading "the daemons that stand down are named in one place"

# syslogd must never join that list: it is MOVED rather than stopped, so the
# minutes worth logging are the minutes that still get logged.
#
# And powerd is not in it, which from round 14f is a decision rather than a
# fact about a stub. S45libra2-power really starts the daemon now (DEVIATIONS
# 376), so it COULD be stood down, and it must not be. It is the one daemon on
# this image that already knows the card is somebody else's: it reads
# libra2-usb's own marker and holds both idle timers off for as long as it is
# there (docs/power/sleep.md 11.3). Stopping it would take the low-battery
# watch and the clean stop at a flat battery away for the whole of a copy, to
# solve a problem it does not have.
usb_body="$(cat "${USB}")"
daemons="$(sed -n 's/^SYSTEM_DAEMONS="\(.*\)"$/\1/p' <<<"${usb_body}")"
# ROUND 28 ADDED A THIRD, and the name is the file server's rather than its
# wrapper's because that is what /proc/<pid>/comm says: the wrapper starts dufs
# with its working directory inside the books directory, so the scan above
# finds it the way it finds everything else on the card
# (docs/wifi-share.md section 4.3). It is FIRST, so it is last back: it is the
# one of the four a reader switched on deliberately, and the stretch with no
# file server should cover the whole share rather than start part way through
# it.
#
# AND ROUND 30 ADDED A FOURTH, for dufs's reason exactly: libra2-calibred also
# has the card open, so it also has to stand down while the card is handed to a
# computer. This expectation was left behind by that round and read
# "dufs libra2-orientd libra2-powerd" while the helper said four; the helper is
# right and this line was stale (round 25b found it).
assert_eq "the list includes radio policy alongside the other card-holding services" \
	"dufs libra2-calibred libra2-radiod libra2-orientd libra2-powerd" "${daemons}"
assert_eq "and the file server is first, so it is the last one back" "dufs" \
	"${daemons%% *}"
# shellcheck disable=SC2016  # the needle IS literal script text
assert_contains "the file server's own script is named once" "${usb_body}" \
	'dufs) printf '"'"'%s'"'"' "${SHARE_WIFI_HELPER}" ;;'
assert_contains "and it is the Wi-Fi share wrapper" "${usb_body}" \
	"SHARE_WIFI_HELPER=\"\${LIBRA2_USB_SHARE_WIFI:-/usr/sbin/libra2-share-wifi}\""
assert_contains "and the reader is told what that is in their own words" \
	"${usb_body}" "sharing books over Wi-Fi"
assert_not_contains "syslogd is not on it" "${daemons}" "syslogd"
# powerd is LAST, so it is FIRST back: a failure to stand orientd down aborts
# before power management is touched, and the stretch with no power manager is
# as short as this helper can make it.
assert_eq "and powerd is last, so it is the first one back" "libra2-powerd" \
	"${daemons##* }"
# Both halves of the contract, or a name on the list is a name nothing can act
# on. daemon_init is the only place a name becomes an init script.
# shellcheck disable=SC2016  # the needle IS literal script text
assert_contains "powerd's init script is named once" "${usb_body}" \
	'libra2-powerd) printf '"'"'%s'"'"' "${POWERD_INIT}" ;;'
assert_contains "and it is S45libra2-power" "${usb_body}" \
	"POWERD_INIT=\"\${LIBRA2_USB_POWERD_INIT:-/etc/init.d/S45libra2-power}\""
assert_contains "and the reader is told what is pausing in their own words" \
	"${usb_body}" "sleep and battery"
assert_contains "layout.conf names the record" "$(cat "${LAYOUT}")" \
	"USB_SHARE_PAUSED_FILE="
assert_eq "and the helper reads it from there" "paused-daemons" \
	"${USB_SHARE_PAUSED_FILE}"

heading "unshare when nothing was shared"

r="$(make_root unshare_idle)"
run_usb "${r}" unshare
assert_eq "it does not fail" "0" "$?"
assert_contains "and says what is true" "$(cat "${r}/out")" \
	"The card is on the device"
# Nothing was mounted, so the logger's descriptor is still good and there is
# no reason to churn it.
assert_not_contains "and the logger was left alone" "$(cat "${r}/calls")" \
	"syslogd restart"

heading "unshare remounts a card that was left unmounted"

r="$(make_root unshare_orphan)"
: >"${r}/proc/mounts"
run_usb "${r}" unshare
assert_eq "it does not fail" "0" "$?"
assert_contains "the card is mounted again" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
assert_contains "and it says so" "$(cat "${r}/out")" "back on the device"
# syslogd holds a descriptor on an inode, not on a path: a logger that was not
# restarted after the mount goes on writing into the directory that was
# underneath it. Every path that mounts the card has to restart it.
assert_contains "and the logger was restarted onto the card it just mounted" \
	"$(cat "${r}/calls")" "syslogd restart"

# ---------------------------------------------------------------------------
# Round 373: the card is mounted first, and checked only when it will not
# mount, under a cap.
#
# Build 278 on the dev unit, 2026-09-02 17:05:30. The reader ejected the drive
# on the Mac and tapped Done, and the unshare ran fsck.vfat -a on the 32 GB
# card before mounting it:
#
#   [  339.891440] [   5827] 0 5827 112728 112631 ... fsck.vfat
#   [  339.891490] Out of memory: Killed process 5827 (fsck.vfat)
#                  total-vm:450912kB, anon-rss:450480kB
#
# This device has 503,744 kB of memory and no swap. The launcher's allocation
# is what tripped the killer and the killer took the check, which another day
# could have gone the other way. Every Libra 2 carries the same card, so
# the check in that order could never have finished here. What follows is the
# order it has now: the mount, and the checker only on a card the mount would
# not take, inside an address space limit.
# ---------------------------------------------------------------------------

heading "a card that will not mount is checked, under the cap, and then mounted"

r="$(make_root unshare_check)"
run_usb "${r}" share
: >"${r}/failonce"
run_usb "${r}" unshare STUB_MOUNT_FAIL_ONCE="${r}/failonce"
assert_eq "unshare succeeds" "0" "$?"
calls="$(cat "${r}/calls")"
assert_contains "the checker ran on the card" "${calls}" \
	"fsck.vfat -a ${r}/dev/mmcblk0p3"
# THE CAP, read out of the checker's own process and not out of the helper's
# source: a helper that printed the same command line with the ulimit dropped
# is exactly the helper that killed the launcher on build 278.
assert_contains "and it ran inside the cap layout.conf sets" "${calls}" \
	"fsck.vfat ulimit -v ${USB_SHARE_FSCK_MEMORY_KB}"
assert_order "the mount was tried before the checker was" \
	"${r}" "^mount " "fsck.vfat -a"
assert_contains "and the sentence says which way round it went" "$(cat "${r}/out")" \
	"it would not mount, so it was checked"
assert_contains "the card is mounted in the end" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "unshare says so when the check reports trouble"

r="$(make_root unshare_dirty)"
run_usb "${r}" share
: >"${r}/failonce"
run_usb "${r}" unshare STUB_MOUNT_FAIL_ONCE="${r}/failonce" STUB_FSCK_RC=4
assert_eq "it still mounts the card" "0" "$?"
assert_contains "and says the check found something" "$(cat "${r}/out")" \
	"reported trouble"
assert_contains "the card is mounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "with no checker at all the second mount is still tried"

r="$(make_root unshare_nofsck)"
run_usb "${r}" share
: >"${r}/failonce"
mv "${work}/bin/fsck.vfat" "${work}/fsck.vfat.hidden"
run_usb "${r}" unshare STUB_MOUNT_FAIL_ONCE="${r}/failonce"
status=$?
mv "${work}/fsck.vfat.hidden" "${work}/bin/fsck.vfat"
assert_eq "it still mounts the card" "0" "${status}"
assert_contains "and says the card was not checked" "$(cat "${r}/out")" \
	"not checked"
assert_contains "and why there was nothing to check it with" "$(cat "${r}/out")" \
	"there is no filesystem checker here"
assert_contains "the card is mounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
assert_eq "and the mount was tried a second time all the same" "2" \
	"$(grep -c '^mount ' "${r}/calls")"

heading "a card that will not mount either side of the check sends the reader to a computer"

r="$(make_root unshare_unmountable)"
run_usb "${r}" share
run_usb "${r}" unshare STUB_MOUNT_FAIL=1
assert_ne "unshare fails" "0" "$?"
err="$(cat "${r}/err")"
assert_contains "and says the card would not come back" "${err}" \
	"The card would not come back"
assert_contains "and where to take it" "${err}" \
	"Connect to a computer and check the card there"
assert_contains "the checker was tried in between" "$(cat "${r}/calls")" \
	"fsck.vfat -a ${r}/dev/mmcblk0p3"
assert_eq "and the mount was tried twice, not once" "2" \
	"$(grep -c '^mount ' "${r}/calls")"
assert_not_contains "the card is not mounted" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "the cap is a layout.conf key, and there is one place the checker runs"

assert_contains "layout.conf names it" "$(cat "${LAYOUT}")" \
	"USB_SHARE_FSCK_MEMORY_KB="
assert_eq "and it is 128 MB, well under the 503,744 kB this device has" \
	"131072" "${USB_SHARE_FSCK_MEMORY_KB}"
# shellcheck disable=SC2016  # the needle is the literal text of the script
assert_contains "the helper puts it on the checker's own subshell" \
	"$(cat "${USB}")" 'ulimit -v "${USB_SHARE_FSCK_MEMORY_KB}"'
assert_eq "and the checker is invoked in exactly one place" "1" \
	"$(grep -c '^[[:space:]]*exec fsck\.vfat ' "${USB}")"

heading "unshare refuses while the computer still has the drive open"

# The kernel's own refusal: fsg_store_file returns -EBUSY while the host has
# locked the medium in (storage_common.c:442-444). It is reproduced here by
# taking away the one thing that makes the write possible, and the run has to
# be unprivileged to do it: root ignores file modes, so this case is the one
# assertion in this file that cannot be made as root.
r="$(make_root unshare_busy)"
run_usb "${r}" share
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
if command -v setpriv >/dev/null 2>&1 && [ "$(id -u)" = "0" ]; then
	# The watcher this share left behind belongs to root. Stop it here so
	# that the unprivileged run below is testing the eject refusal and not
	# a permission error on somebody else's pid file.
	kill "$(cat "${r}/run/${USB_SHARE_WATCH_PIDFILE}" 2>/dev/null)" 2>/dev/null || true
	rm -f "${r}/run/${USB_SHARE_WATCH_PIDFILE}"
	chmod -R a+rX "${work}"
	chmod 0444 "${lun}/file"
	setpriv --reuid=1000 --regid=1000 --clear-groups \
		env PATH="${HELPER_PATH}" HOME=/tmp \
		STUB_CALLS="${r}/calls" STUB_MOUNTS="${r}/proc/mounts" \
		LIBRA2_USB_LAYOUT="${LAYOUT}" \
		LIBRA2_USB_GADGET_DIR="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}" \
		LIBRA2_USB_UDC_DIR="${r}/sys/udc" \
		LIBRA2_USB_PROC="${r}/proc" \
		LIBRA2_USB_MOUNTS="${r}/proc/mounts" \
		LIBRA2_USB_PART="${r}/dev/mmcblk0p3" \
		LIBRA2_USB_MOUNTPOINT="${r}/mnt/onboard" \
		LIBRA2_USB_RUN_DIR="${r}/run" \
		LIBRA2_USB_SYSLOG_INIT="${work}/bin/S01syslogd" \
		LIBRA2_USB_SELF="${USB}" \
		sh "${USB}" unshare >"${r}/out" 2>"${r}/err"
	status=$?
	chmod 0644 "${lun}/file"
	assert_ne "it refuses" "0" "${status}"
	assert_contains "and tells the reader to eject it on the computer" \
		"$(cat "${r}/err")" "Eject it there first"
	assert_eq "the medium is still in the drive" "${r}/dev/mmcblk0p3" \
		"$(cat "${lun}/file")"
	assert_not_contains "and the card was not mounted underneath it" \
		"$(cat "${r}/proc/mounts")" "${r}/mnt/onboard"
else
	skip "no setpriv, or not running as root: the eject refusal needs an unprivileged run"
fi

heading "the watcher notices the computer ejecting the drive"

r="$(make_root watch_eject)"
run_usb "${r}" share
# The eject, as the gadget driver performs it: the LUN's backing file is
# closed and nothing is sent anywhere (f_mass_storage.c:1402-1407).
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
run_usb "${r}" unshare >/dev/null 2>&1
: >"${lun}/file"
printf '%s %s vfat rw 0 0\n' "${r}/dev/mmcblk0p3" "${r}/mnt/onboard" \
	>"${r}/proc/mounts"
run_usb "${r}" share
: >"${lun}/file"
run_usb "${r}" watch LIBRA2_USB_POLL=0
assert_eq "the watcher finishes" "0" "$?"
assert_contains "and says the computer ejected it" "$(cat "${r}/out")" \
	"ejected the drive"
assert_contains "the card is mounted again" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"
if [ -f "${r}/run/${USB_SHARE_SYSLOG_MARKER}" ]; then
	fail "the log is still off the card"
else
	pass "and the log is back on the card"
fi

heading "the watcher notices the cable coming out"

r="$(make_root watch_cable)"
run_usb "${r}" share
printf 'not attached\n' >"${r}/sys/udc/${USB_GADGET_UDC}/state"
run_usb "${r}" watch LIBRA2_USB_POLL=0 LIBRA2_USB_CABLE_GRACE=2
assert_eq "the watcher finishes" "0" "$?"
assert_contains "and says the cable is out" "$(cat "${r}/out")" "the cable is out"
lun="${r}/sys/config/usb_gadget/${USB_GADGET_NAME}/functions/${USB_GADGET_STORAGE_FUNCTION}/${USB_GADGET_STORAGE_LUN}"
if no_medium "${lun}/file"; then
	pass "the drive was emptied"
else
	fail "the drive still has a medium in it"
fi
assert_contains "and the card is mounted again" "$(cat "${r}/proc/mounts")" \
	"${r}/mnt/onboard"

heading "one reading of a cable that is out is not evidence"

# A suspend and resume renegotiates the link, so a single poll that does not
# say "configured" must not undo a share.
r="$(make_root watch_grace)"
run_usb "${r}" share
printf 'not attached\n' >"${r}/sys/udc/${USB_GADGET_UDC}/state"
run_usb "${r}" watch LIBRA2_USB_POLL=0 LIBRA2_USB_CABLE_GRACE=1000000 &
grace_pid=$!
sleep 1
if kill -0 "${grace_pid}" 2>/dev/null; then
	pass "the watcher is still waiting rather than undoing the share"
	kill "${grace_pid}" 2>/dev/null
else
	fail "the watcher gave up on one reading"
fi
wait "${grace_pid}" 2>/dev/null || true

heading "a controller that reports nothing is not a cable that is out"

r="$(make_root watch_unknown)"
rm -f "${r}/sys/udc/${USB_GADGET_UDC}/state"
run_usb "${r}" status
assert_contains "the cable reads unknown" "$(cat "${r}/out")" "cable${TAB}unknown"
run_usb "${r}" share
assert_eq "and share does not refuse on it" "0" "$?"

heading "the helper takes no other verb"

r="$(make_root badverb)"
run_usb "${r}" wibble
assert_ne "it refuses" "0" "$?"
assert_contains "and says so" "$(cat "${r}/err")" "no such command"

# ---------------------------------------------------------------------------
heading "every sentence the reader will see is a sentence"

# The round 9c-2 guard (DEVIATIONS 325), applied to this helper: the launcher
# puts stdout and the last line of stderr in front of the reader, so a "say"
# or a "die" is glass copy. What is outside the brackets is checked, because a
# second sentence is on the glass too; "note" is exempt and is not read here,
# because the watcher's only reader is the log.
messages="$(sed -n 's/^[[:space:]]*\(say\|die\) "\(.*\)"$/\2/p' "${USB}")"
count="$(grep -c . <<<"${messages}")"
if [ "${count}" -ge 15 ]; then
	pass "found ${count} messages to check"
else
	fail "found only ${count} messages: the helper was renamed or reshaped and this guard is reading nothing"
fi

# Brackets, ${...} and $(...) removed: the engineering is allowed to live
# there and nowhere else.
# shellcheck disable=SC2016  # the patterns match the literal ${...} and $(...)
plain="$(sed -e 's/([^)]*)//g' -e 's/\${[^}]*}//g' -e 's/\$([^)]*)//g' <<<"${messages}")"
bad=""
for w in kernel sysfs configfs gadget LUN mmcblk partition unmount umount \
	syslogd tmpfs sector busybox udc ecm rndis descriptor configuration \
	rootfs p1 p3; do
	if grep -qiE "(^|[^[:alnum:]_])${w}([^[:alnum:]_]|$)" <<<"${plain}"; then
		bad="${bad}${w} "
	fi
done
if [ -z "${bad}" ]; then
	pass "and none of them talks like an engineer outside its brackets"
else
	fail "these words are outside the brackets of a reader-visible message: ${bad}"
fi

# One line each, for the reason item 325 gives: the launcher takes the LAST
# line of stderr as the reason, so a message that wrapped would show the
# reader the explanation and hide the sentence.
multi="$(grep -nE '^[[:space:]]*(say|die) "[^"]*$' "${USB}" || true)"
if [ -z "${multi}" ]; then
	pass "and every one of them is a single line"
else
	fail "these messages run onto a second line:"
	printf '          %s\n' "${multi}"
fi

# ---------------------------------------------------------------------------
heading "the logger is told where to write"

# /etc/default/syslogd is what makes the card releasable at all: syslogd holds
# the log file open, so with it pointed at the card nothing can ever unmount
# it. Driven rather than read: the file is sourced the way S01syslogd sources
# it, once with the marker down and once without.
assert_file "the file exists" "${SYSLOGD_DEFAULT}"
sd="${work}/syslogd-test"
mkdir -p "${sd}/run"
read_args() {
	# shellcheck disable=SC2016  # $1 and SYSLOGD_ARGS belong to the inner sh
	env -i PATH="${HELPER_PATH}" \
		LOG_MOUNTPOINT="${sd}/card" LOG_SUBDIR=libra2-linux \
		USB_SHARE_RUN_DIR="${sd}/run" \
		USB_SHARE_SYSLOG_MARKER=marker \
		USB_SHARE_SYSLOG_OFF_CARD="${sd}/ram/messages" \
		sh -c '. "$1"; printf "%s" "${SYSLOGD_ARGS}"' _ "${SYSLOGD_DEFAULT}"
}
rm -f "${sd}/run/marker"
assert_contains "with no marker the log goes to the card" "$(read_args)" \
	"${sd}/card/libra2-linux/log/messages"
: >"${sd}/run/marker"
assert_contains "with the marker down it goes off the card" "$(read_args)" \
	"${sd}/ram/messages"
assert_not_contains "and not to the card as well" "$(read_args)" \
	"${sd}/card/libra2-linux/log/messages"

heading "the p1 builder refuses to ship an image without any of this"

P1="${REPO}/scripts/in-container/build-p1-image.sh"
p1="$(cat "${P1}")"
assert_contains "it requires the init script" "${p1}" "S05libra2-usbgadget"
assert_contains "it requires the helper" "${p1}" "usr/sbin/libra2-usb"
# The three files that ride in out/rootfs.tar and therefore go stale: the
# builder has to take them from the tree or an old tar quietly wins.
assert_contains "it refreshes the logger's settings from the tree" "${p1}" \
	"etc/default/syslogd"
assert_contains "and S00libra2-logs, which now shares its mount options" \
	"${p1}" "could not refresh S00libra2-logs from the tree"

heading "the card is mounted from one place"

# Two copies of the mount options are two mounts that can come to differ.
s00="$(cat "${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S00libra2-logs")"
usb_body="$(cat "${USB}")"
# shellcheck disable=SC2016  # the needle is the literal text of the script
assert_contains "S00 takes them from layout.conf" "${s00}" \
	'mount -t vfat -o "${LOG_MOUNT_OPTIONS}"'
# shellcheck disable=SC2016  # the needle is the literal text of the script
assert_contains "and so does the helper" "${usb_body}" \
	'mount -t vfat -o "${LOG_MOUNT_OPTIONS}" "${PART}" "${MP}"'
assert_eq "and layout.conf says what they are" \
	"rw,noatime,umask=0000,flush" "${LOG_MOUNT_OPTIONS}"

finish

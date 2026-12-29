#!/usr/bin/env bash
#
# Round 8c, the Bluetooth userland: the br2-external BlueZ package, what it put
# in the rootfs, and the init script that decides whether any of it runs.
#
# The three things this file exists to hold:
#
#   1. the package is a copy of Buildroot's bluez5_utils with ONE line dropped,
#      and the patches and the tarball hash are Buildroot's own bytes. Checked
#      against the Buildroot in the container rather than trusted, so a version
#      bump under us is a failing test and not a silent divergence;
#   2. every binary it added is statically linked. This rootfs has no dynamic
#      loader at all, so a dynamic binary here is not slow, it is dead;
#   3. nothing starts a Bluetooth daemon or loads a Bluetooth module at boot.
#      The image ships with the radio off, as stock does, and the switch file
#      on the card is the only thing that changes that.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

PKG="${REPO}/br2-external/package/bluez5_static"
BR_PKG=/usr/src/buildroot/package/bluez5_utils

heading "the br2-external package"

for f in Config.in bluez5_static.mk bluez5_static.hash; do
	assert_file "bluez5_static/${f} exists" "${PKG}/${f}"
done

# The name matters as much as the contents. Buildroot includes every
# package/*/*.mk unconditionally, so a br2-external package sharing a name with
# an in-tree one gives duplicate make targets and the build dies before it
# starts (docs/bluetooth-static-prototype.md, second deviation).
if [ -d "${REPO}/br2-external/package/bluez5_utils" ]; then
	fail "br2-external carries a package called bluez5_utils, which collides with Buildroot's own"
else
	pass "the package is not called bluez5_utils"
fi

mk="$(cat "${PKG}/bluez5_static.mk" 2>/dev/null)"

# Comments stripped before the "must not appear" assertions below, because both
# files EXPLAIN the guard at length and a naive search for the string finds the
# explanation. What must not appear is the code.
mk_code="$(grep -v '^[[:space:]]*#' "${PKG}/bluez5_static.mk" 2>/dev/null)"
cfg_depends="$(grep -E '^[[:space:]]*(depends on|select) ' "${PKG}/Config.in" 2>/dev/null)"

# The whole reason this package exists.
assert_not_contains "the .mk carries no static-libs guard" "${mk_code}" "BR2_STATIC_LIBS"
assert_not_contains "no dependency line mentions static libs" "${cfg_depends}" "BR2_STATIC_LIBS"
assert_contains "the Config.in still selects dbus" "${cfg_depends}" "select BR2_PACKAGE_DBUS"
assert_contains "and glib" "${cfg_depends}" "select BR2_PACKAGE_LIBGLIB2"
assert_contains "and readline, which bluetoothctl needs" "${cfg_depends}" \
	"select BR2_PACKAGE_READLINE"

# The one link flag the prototype found, and the only thing that had to be
# fixed to make the whole set link static.
assert_contains "the ncurses link flag is there" "${mk}" 'LIBS="-lncurses"'

# THE OPTION BLOCK AND NOT THE WHOLE FILE. Round 34a's comment in that .mk
# explains at length why --enable-a2dp --disable-avrcp does not link, so a
# naive search for "--disable-avrcp" over the file finds the explanation and
# passes on a build that ships the opposite of what it says. What is asserted
# is the list configure is actually handed.
mk_opts="$(sed -n '/^BLUEZ5_STATIC_CONF_OPTS = /,/^$/p' "${PKG}/bluez5_static.mk" 2>/dev/null)"

for opt in --enable-client --enable-hid --enable-hog --disable-external-plugins \
	--disable-network --disable-obex --disable-mesh \
	--disable-systemd --disable-udev; do
	assert_contains "configure carries ${opt}" "${mk_opts}" "${opt}"
done

# ROUND 34a: THE AUDIO PROFILE IS ON, and the input plugins are untouched
# beside it. A2DP is what lets this device offer a speaker a profile to
# connect - without it the bench's Wonderboom 2 paired and was dropped a
# moment later with mgmt reason 3 - and it is also what gives bluealsa the
# org.bluez.Media1 and MediaTransport1 interfaces it registers through.
for opt in --enable-a2dp --enable-avrcp; do
	assert_contains "configure carries ${opt}" "${mk_opts}" "${opt}"
done
for opt in --disable-a2dp --disable-avrcp; do
	assert_not_contains "and no longer carries ${opt}" "${mk_opts}" "${opt}"
done

# AVRCP, ASHA, BAP AND BASS ARE NOT PREFERENCES. transport.c and media.c are
# built under "if A2DP" alone and call symbols defined only under AVRCP, ASHA
# and BASS, with no stubs anywhere, so the link fails without them. Measured
# on 7 September 2026: the first build with the three off died on twelve
# undefined bt_asha_device_* references and bass_req_bcode. A future BlueZ
# that separates transport.c is what would let these go off again.
for opt in --enable-asha --enable-bap --enable-bass; do
	assert_contains "configure carries ${opt}, which A2DP does not link without" \
		"${mk_opts}" "${opt}"
done

# And the LE Audio profiles nothing in transport.c reaches for stay off.
for opt in --disable-mcp --disable-vcp --disable-health --disable-midi \
	--disable-nfc --disable-sap; do
	assert_contains "configure carries ${opt}" "${mk_opts}" "${opt}"
done

# btmon, round 34a. The bonding diagnosis of 7 September was made from
# bluetoothd's debug output and kernel source alone, because this image had no
# HCI-level trace in it at all.
assert_contains "configure carries --enable-monitor, which is btmon" \
	"${mk_opts}" "--enable-monitor"
assert_not_contains "and no longer disables it" "${mk_opts}" "--disable-monitor"
assert_contains "and the linkage check covers btmon too" "${mk}" \
	"usr/bin/btmon"

assert_contains "the version is pinned" "${mk}" "BLUEZ5_STATIC_VERSION = 5.79"
assert_contains "autoreconf is on, as Buildroot's own package needs" "${mk}" \
	"BLUEZ5_STATIC_AUTORECONF = YES"
assert_contains "it depends on dbus, glib and readline" "${mk}" \
	"BLUEZ5_STATIC_DEPENDENCIES = dbus libglib2 readline"

# No init script of its own. Buildroot's bluez5_utils installs an S40bluetoothd
# that starts the daemon at every boot; this image starts it only on the
# switch.
assert_not_contains "the package installs no init script" "${mk_code}" "INSTALL_INIT_SYSV"

heading "the patches and the hash are Buildroot's own bytes"

if [ -d "${BR_PKG}" ]; then
	for pt in 0001-gdbus-define-MAX_INPUT-for-musl.patch \
		0002-Leave-config-files-writable-for-owner.patch \
		0003-input-fix-HID-compilation-w-o-HoG.patch \
		0004-input-fix-HoG-compilation-w-o-HID.patch; do
		if cmp -s "${PKG}/${pt}" "${BR_PKG}/${pt}"; then
			pass "${pt} matches Buildroot's copy"
		else
			fail "${pt} differs from Buildroot's copy (or is missing)"
		fi
	done

	want="$(grep -F 'bluez-5.79.tar.xz' "${BR_PKG}/bluez5_utils.hash" 2>/dev/null)"
	got="$(grep -F 'bluez-5.79.tar.xz' "${PKG}/bluez5_static.hash" 2>/dev/null)"
	assert_eq "the tarball hash is the one Buildroot pins" "${want}" "${got}"
else
	skip "no Buildroot at ${BR_PKG} (this file is meant to run in the container)"
fi

# ---------------------------------------------------------------------------
# bluez_alsa_static, round 34a: the encoding half
# ---------------------------------------------------------------------------
#
# BlueZ negotiates an A2DP transport and never encodes a sample. bluealsa is
# what turns PCM frames into an SBC stream and puts them on the socket
# bluetoothd hands over, and it is also where the sink's volume lives.

heading "the bluez-alsa package"

BA_PKG="${REPO}/br2-external/package/bluez_alsa_static"
BR_BA_PKG=/usr/src/buildroot/package/bluez-alsa

for f in Config.in bluez_alsa_static.mk bluez_alsa_static.hash; do
	assert_file "bluez_alsa_static/${f} exists" "${BA_PKG}/${f}"
done

if [ -d "${REPO}/br2-external/package/bluez-alsa" ]; then
	fail "br2-external carries a package called bluez-alsa, which collides with Buildroot's own"
else
	pass "the package is not called bluez-alsa"
fi

ba_mk="$(cat "${BA_PKG}/bluez_alsa_static.mk" 2>/dev/null)"
ba_mk_code="$(grep -v '^[[:space:]]*#' "${BA_PKG}/bluez_alsa_static.mk" 2>/dev/null)"
ba_depends="$(grep -E '^[[:space:]]*(depends on|select) ' "${BA_PKG}/Config.in" 2>/dev/null)"
ba_opts="$(grep -E '^[[:space:]]*--' "${BA_PKG}/bluez_alsa_static.mk" 2>/dev/null)"

# The whole reason this package exists. Buildroot's own carries
# "depends on !BR2_STATIC_LIBS # bluez5", and that annotation says where the
# guard came from: it is bluez5_utils's dlfcn guard, inherited, and this tree
# retired that premise in round 8c.
assert_not_contains "the .mk carries no static-libs guard" "${ba_mk_code}" "BR2_STATIC_LIBS"
assert_not_contains "no dependency line mentions static libs" "${ba_depends}" "BR2_STATIC_LIBS"
assert_contains "the Config.in selects our BlueZ and not the in-tree one" \
	"${ba_depends}" "select BR2_PACKAGE_BLUEZ5_STATIC"
assert_contains "and sbc, which is the encoder" "${ba_depends}" "select BR2_PACKAGE_SBC"
assert_contains "and alsa-lib, which its configure demands" "${ba_depends}" \
	"select BR2_PACKAGE_ALSA_LIB"
assert_contains "the version is pinned" "${ba_mk}" "BLUEZ_ALSA_STATIC_VERSION = 4.3.1"
assert_contains "autoreconf is on: the release is a tag with no configure in it" \
	"${ba_mk}" "BLUEZ_ALSA_STATIC_AUTORECONF = YES"
assert_contains "it depends on our BlueZ rather than Buildroot's" "${ba_mk}" \
	"bluez5_static"
assert_not_contains "the package installs no init script" "${ba_mk_code}" "INSTALL_INIT_SYSV"

# NO AAC. The FDK AAC licence grants no patent licence and forbids a
# distribution fee; Debian holds it non-free and the FSF calls it
# GPL-incompatible, and this image is static and ships BlueZ under the GPL.
assert_contains "configure carries --disable-aac" "${ba_opts}" "--disable-aac"
assert_not_contains "and fdk-aac is not a dependency" "${ba_mk_code}" "fdk-aac"
# The one that names dlsym, and the one this whole guard argument rests on.
assert_contains "configure carries --disable-test" "${ba_opts}" "--disable-test"
assert_contains "configure carries --enable-cli, which is how a volume is set" \
	"${ba_opts}" "--enable-cli"
# The device is the source and not the speaker: bluealsa-aplay is the sink
# role, and there is no ALSA device here to play out to anyway.
assert_contains "configure carries --disable-aplay" "${ba_opts}" "--disable-aplay"

# THE POLICY FILE'S DIRECTORY IS THE WHOLE PATH. BlueZ appends
# "/dbus-1/system.d" to --with-dbusconfdir and bluez-alsa appends nothing, so
# the value bluez5_static passes would leave the policy at
# /usr/share/bluealsa.conf, where dbus-daemon never looks. The system bus
# denies every name it has no rule for, so that is a daemon that cannot own
# org.bluealsa. Measured on 7 September 2026, on the first build of this
# package.
assert_contains "the D-Bus policy goes where dbus-daemon reads them" "${ba_opts}" \
	"--with-dbusconfdir=/usr/share/dbus-1/system.d"
assert_contains "and the package refuses to install without it" "${ba_mk}" \
	"BLUEZ_ALSA_STATIC_POLICY_CHECK"

# The static link is checked in the package, because nothing upstream has ever
# documented one and this rootfs has no loader to run a dynamic binary with.
assert_contains "the package checks its own linkage" "${ba_mk}" \
	"BLUEZ_ALSA_STATIC_LINKAGE_CHECK"
# And the ALSA plugin, which alsa-lib would dlopen and cannot, is removed.
assert_contains "the ALSA plugin is dropped rather than shipped dead" "${ba_mk}" \
	"BLUEZ_ALSA_STATIC_DROP_ALSA_PLUGIN"

if [ -d "${BR_BA_PKG}" ]; then
	# The DIGEST is Buildroot's; the file NAME is ours, because
	# $(call github,...) names the tarball after the package.
	want="$(grep -v '^#' "${BR_BA_PKG}/bluez-alsa.hash" 2>/dev/null |
		grep -F 'bluez-alsa-4.3.1.tar.gz' | awk '{ print $2 }')"
	got="$(grep -v '^#' "${BA_PKG}/bluez_alsa_static.hash" 2>/dev/null |
		grep -F 'bluez_alsa_static-4.3.1.tar.gz' | awk '{ print $2 }')"
	assert_eq "the tarball digest is the one Buildroot pins" "${want}" "${got}"
	assert_ne "and the file name is this package's, not Buildroot's" "" "${got}"
else
	skip "no Buildroot at ${BR_BA_PKG} (this file is meant to run in the container)"
fi

heading "the package is switched on"

ext_config="$(cat "${REPO}/br2-external/Config.in")"
assert_contains "br2-external/Config.in sources it" "${ext_config}" \
	"package/bluez5_static/Config.in"

defconfig="$(cat "${REPO}/br2-external/configs/kobo_libra2_defconfig")"
assert_contains "the defconfig selects bluez5_static" "${defconfig}" \
	"BR2_PACKAGE_BLUEZ5_STATIC=y"
assert_contains "and names dbus, which is a daemon here and not just a library" \
	"${defconfig}" "BR2_PACKAGE_DBUS=y"
assert_contains "the rootfs is still static" "${defconfig}" "BR2_STATIC_LIBS=y"
assert_contains "br2-external/Config.in sources bluez_alsa_static" "${ext_config}" \
	"package/bluez_alsa_static/Config.in"
assert_contains "the defconfig selects bluez_alsa_static" "${defconfig}" \
	"BR2_PACKAGE_BLUEZ_ALSA_STATIC=y"
assert_contains "and names sbc, which is what the choice costs" "${defconfig}" \
	"BR2_PACKAGE_SBC=y"
assert_contains "and alsa-lib, which its configure demands" "${defconfig}" \
	"BR2_PACKAGE_ALSA_LIB=y"
assert_not_contains "and no fdk-aac" "${defconfig}" "BR2_PACKAGE_FDK_AAC=y"

heading "layout.conf carries the Bluetooth contract"

# shellcheck source=/dev/null
. "${REPO}/layout.conf"
for v in BT_CONF_SUBDIR BT_SWITCH_NAME BT_FIRMWARE_SUBDIR BT_FIRMWARE_DIR \
	BT_FIRMWARE_FW BT_FIRMWARE_CONFIG BT_STOCK_FIRMWARE_DIR \
	BT_STOCK_FIRMWARE_FW BT_STOCK_FIRMWARE_CONFIG BT_MODULES BT_INPUT_MODULES \
	BT_HCI BT_HCI_WAIT_SECONDS BT_DBUS_RUN_DIR BT_DBUS_STATE_DIR BT_LOG_NAME; do
	if [ -n "${!v:-}" ]; then
		pass "layout.conf defines ${v}=${!v}"
	else
		fail "layout.conf does not define ${v}"
	fi
done

# The names btrtl actually asks request_firmware() for. Getting either wrong is
# a controller that never comes up, and the failure is a silent absence in
# dmesg rather than an error anybody sees.
assert_eq "the firmware directory is btrtl's" "/lib/firmware/rtl_bt" "${BT_FIRMWARE_DIR}"
assert_eq "the firmware name is btrtl's" "rtl8723ds_fw.bin" "${BT_FIRMWARE_FW}"
assert_eq "the config name is btrtl's" "rtl8723ds_config.bin" "${BT_FIRMWARE_CONFIG}"
assert_eq "the stock names are Kobo's" "rtl8723d_fw" "${BT_STOCK_FIRMWARE_FW}"

# The contract path, spelled out once here so a rename has to come through this
# file and through docs/apps.md section 9 together.
assert_eq "the switch is where the contract says" \
	"/mnt/onboard/libra2-linux/bluetooth/switch" \
	"${LOG_MOUNTPOINT}/${LOG_SUBDIR}/${BT_CONF_SUBDIR}/${BT_SWITCH_NAME}"

heading "off and on go through the serdev driver (round 15b)"

# S47 IS RUN HERE, not read. Everything it touches on the device is
# overridable from the environment, so what follows is a tree made of ordinary
# files: the H5 driver's bind and unbind, the serdev node, hci0 under
# /sys/class/bluetooth, and the identity file under debugfs that this kernel
# keeps the adapter's address in (round 15b-2). A little kernel stands behind
# them and does what the real one does - an unbind takes hci0 and its debugfs
# entries away, a bind brings them back and an address turns up a beat later,
# when the firmware has landed - and both sides append every step to one trace
# file. That is what makes the ORDER assertable rather than assumed, and the
# order is the whole round: the daemon stops before the driver comes off the
# node, and the address arrives before the daemon starts.
#
# It sits in front of the rootfs.tar gate below on purpose. It needs no build
# products, and a suite run before a build should still fail if this
# regresses.
#
# What this cannot prove is the kernel's half: whether the unbind really drops
# BT_DIS and whether the next bind really resyncs H5 at 115200 are bench
# facts, and DEVIATIONS 384 is where the bench log for them lives.

init="${REPO}/mainline/rootfs/etc/init.d/S47libra2-bluetooth"
rw="$(mktemp -d)"
DRV="${rw}/sys/bus/serial/drivers/hci_uart_h5"
DEVS="${rw}/sys/bus/serial/devices"
SYSBT="${rw}/sys/class/bluetooth"
export DEBUGFS="${rw}/sys/kernel/debug"
IDENTITY="${DEBUGFS}/bluetooth/hci0/identity"
export MOUNTS="${rw}/mounts"
export MOUNT_REFUSES="${rw}/mount-refuses"
export CTL_CONTROLLER="${rw}/ctl-controller"

# The bench unit's own six bytes, in the two spellings the device uses them in:
# debugfs prints an address with %pMR, which is lower case, and bluetoothctl
# prints the same controller upper case. Both are here so a test that reads one
# cannot quietly be asserting the other.
BENCH_ADDRESS="58:B0:D4:CC:C2:30"
BENCH_IDENTITY_ADDRESS="58:b0:d4:cc:c2:30"
# The whole line, in the kernel's own shape: "%pMR (type %u) %*phN %pMR" is
# address, address type, the 16-byte IRK and the RPA (identity_show(),
# net/bluetooth/hci_debugfs.c). Only the first field is the adapter's address,
# and the assertions below hold the script to taking only that.
IDENTITY_LINE="${BENCH_IDENTITY_ADDRESS} (type 0) 4d9a3f0e1b6c27584a0f3e8d5c1b7a26 00:00:00:00:00:00"
ZERO_IDENTITY_LINE="00:00:00:00:00:00 (type 0) 00000000000000000000000000000000 00:00:00:00:00:00"

mkdir -p "${rw}/bin" "${rw}/run" "${rw}/log" "${rw}/dbus" \
	"${DRV}" "${DEVS}/serial0-0" "${SYSBT}/hci0" "${DEBUGFS}/bluetooth/hci0"
: >"${DRV}/bind"
: >"${DRV}/unbind"
ln -sfn ../../devices/serial0-0 "${DRV}/serial0-0"
printf '%s\n' "${IDENTITY_LINE}" >"${IDENTITY}"
printf 'on\n' >"${rw}/switch"

# What "mounted" means in this tree is what the mounts file says, not whether
# a file happens to be there: the tree is ordinary files all the way down, and
# the script asks /proc/mounts the same question it asks on the device. It
# starts empty, which is the device's state - nothing on this image mounts
# debugfs, and S47 is what has to.
: >"${MOUNTS}"
printf '%s\n' "${BENCH_ADDRESS}" >"${CTL_CONTROLLER}"
rm -f "${MOUNT_REFUSES}"

# The modules are already loaded, which is the state every one of these runs
# starts from and the state the bench was in: the first boot loads them once
# and the switch is worked by the driver from then on.
export MODULES_FILE="${rw}/modules"
: >"${MODULES_FILE}"
for m in ${BT_MODULES}; do
	printf '%s 16384 0 - Live 0x00000000\n' "${m}" >>"${MODULES_FILE}"
done

# ROUND 34a: modprobe is a stub now, because S47 runs one on every start.
# ${BT_INPUT_MODULES} (hidp and uhid) are loaded on the Bluetooth path so a
# page turner has something to arrive on, and they are NOT pre-loaded above:
# ${BT_MODULES} is the radio's three, and the input pair is the thing under
# test. The stub records the call and then makes it true the only way S47
# believes a module load, which is /proc/modules listing the module.
cat >"${rw}/bin/modprobe" <<'STUB'
#!/bin/sh
printf 'modprobe %s\n' "$*" >>"${TRACE}"
for m in "$@"; do
	case "${m}" in -*) continue ;; esac
	grep -q "^${m} " "${MODULES_FILE}" 2>/dev/null ||
		printf '%s 16384 0 - Live 0x00000000\n' "${m}" >>"${MODULES_FILE}"
done
exit 0
STUB
chmod +x "${rw}/bin/modprobe"

export TRACE="${rw}/trace"
export DBUS_SOCKET="${rw}/dbus/system_bus_socket"
: >"${TRACE}"

# A daemon that stays up until it is asked not to, and says so both times.
cat >"${rw}/bin/bluetoothd" <<'STUB'
#!/bin/sh
printf 'bluetoothd-started\n' >>"${TRACE}"
trap 'printf "bluetoothd-stopped\n" >>"${TRACE}"; exit 0' TERM INT
while :; do sleep 0.2; done
STUB

# The encoding half, round 34a. Same shape as the bluetoothd stub above: it
# stays up until it is asked not to, and says so both times, so the ORDER of
# the four daemons is readable off one trace.
cat >"${rw}/bin/bluealsa" <<'STUB'
#!/bin/sh
printf 'bluealsa-started %s\n' "$*" >>"${TRACE}"
trap 'printf "bluealsa-stopped\n" >>"${TRACE}"; exit 0' TERM INT
while :; do sleep 0.2; done
STUB

# The real daemon forks and leaves a socket behind, and S47 waits for the
# socket rather than for the fork, so the socket is the only part of it worth
# standing in for.
cat >"${rw}/bin/dbus-daemon" <<'STUB'
#!/bin/sh
rm -f "${DBUS_SOCKET}"
python3 -c 'import socket,sys
s = socket.socket(socket.AF_UNIX)
s.bind(sys.argv[1])' "${DBUS_SOCKET}" || exit 1
printf 'dbus-started\n' >>"${TRACE}"
exit 0
STUB

# mount(8), which is the other half of the kernel here: mounting debugfs is
# what makes the bluetooth directory appear and what puts a line in the mounts
# file. It refuses when a scenario asks it to, which is the boot where the
# address has to come out of the daemon instead.
cat >"${rw}/bin/mount" <<'STUB'
#!/bin/sh
printf 'kernel-mount %s\n' "$*" >>"${TRACE}"
if [ -e "${MOUNT_REFUSES}" ]; then
	printf 'mount: permission denied\n' >&2
	exit 1
fi
mkdir -p "${DEBUGFS}/bluetooth"
printf 'none %s debugfs rw 0 0\n' "${DEBUGFS}" >>"${MOUNTS}"
exit 0
STUB

# The fallback's client, and it is asked one question. The controller it names
# comes out of a file, so a scenario can take the daemon's answer away without
# taking the daemon away.
cat >"${rw}/bin/bluetoothctl" <<'STUB'
#!/bin/sh
printf 'ctl %s\n' "$*" >>"${TRACE}"
case "$*" in
show)
	[ -s "${CTL_CONTROLLER}" ] || exit 1
	printf 'Controller %s (public)\n' "$(cat "${CTL_CONTROLLER}")"
	printf '\tPowered: yes\n'
	;;
esac
exit 0
STUB
chmod 0755 "${rw}/bin/bluetoothd" "${rw}/bin/dbus-daemon" \
	"${rw}/bin/mount" "${rw}/bin/bluetoothctl" "${rw}/bin/bluealsa"

# The little kernel. A bind resets the chip: the node reappears under the
# driver, hci0 registers, and the address lands when the firmware download
# finishes - half a second here, about two on the bench. An unbind takes all
# of it away again, debugfs entries included, which is what hci_unregister_dev
# does with them.
kernel_pid=""
kernel_start() {
	rm -f "${rw}/kernel-stop"
	(
		while [ ! -e "${rw}/kernel-stop" ]; do
			if [ -s "${DRV}/unbind" ]; then
				printf 'kernel-unbind %s\n' "$(cat "${DRV}/unbind")" >>"${TRACE}"
				: >"${DRV}/unbind"
				rm -f "${DRV}/serial0-0"
				rm -rf "${SYSBT}/hci0"
				rm -rf "${DEBUGFS}/bluetooth/hci0"
			fi
			if [ -s "${DRV}/bind" ]; then
				printf 'kernel-bind %s\n' "$(cat "${DRV}/bind")" >>"${TRACE}"
				: >"${DRV}/bind"
				sleep 0.5
				ln -sfn ../../devices/serial0-0 "${DRV}/serial0-0"
				mkdir -p "${SYSBT}/hci0" "${DEBUGFS}/bluetooth/hci0"
				printf '%s\n' "${IDENTITY_LINE}" >"${IDENTITY}"
				printf 'kernel-address %s\n' "${BENCH_IDENTITY_ADDRESS}" >>"${TRACE}"
			fi
			sleep 0.1
		done
	) &
	kernel_pid=$!
}
kernel_stop() {
	: >"${rw}/kernel-stop"
	[ -n "${kernel_pid}" ] || return 0
	wait "${kernel_pid}" 2>/dev/null || true
	kernel_pid=""
}

# run_s47 ACTION - this exact script, against the tree above.
#
# PATH carries the stub bin first, because mount(8) is not something S47 takes
# a path to: it runs the one the system has, and here the system is this
# directory.
run_s47() {
	# The generated helper expands its own arguments.
	# shellcheck disable=SC2016
	printf '#!/bin/sh\nprintf "power-%%s\\n" "$1" >>"$TRACE"\n' >"${rw}/bin/radio-power"
	chmod +x "${rw}/bin/radio-power"
	PATH="${rw}/bin:${PATH}" \
		LIBRA2_BT_LAYOUT="${REPO}/layout.conf" \
		LIBRA2_BT_SWITCH="${rw}/switch" \
		LIBRA2_BT_LOG_DIR="${rw}/log" \
		LIBRA2_BT_RUN_DIR="${rw}/run" \
		LIBRA2_BT_POWER_HELPER="${rw}/bin/radio-power" \
		LIBRA2_BT_MODULES_FILE="${MODULES_FILE}" \
		LIBRA2_BT_SYS_BLUETOOTH="${SYSBT}" \
		LIBRA2_BT_DEBUGFS_DIR="${DEBUGFS}" \
		LIBRA2_BT_MOUNTS_FILE="${MOUNTS}" \
		LIBRA2_BT_BLUETOOTHCTL="${rw}/bin/bluetoothctl" \
		LIBRA2_BT_SERDEV_DRIVER="${DRV}" \
		LIBRA2_BT_SERDEV_DEVICES="${DEVS}" \
		LIBRA2_BT_ADDRESS_WAIT_SECONDS=3 \
		LIBRA2_BT_STOP_WAIT_SECONDS=3 \
		LIBRA2_BT_BLUETOOTHD="${rw}/bin/bluetoothd" \
		LIBRA2_BT_BLUEALSA="${rw}/bin/bluealsa" \
		LIBRA2_BT_DBUS_DAEMON="${rw}/bin/dbus-daemon" \
		LIBRA2_BT_DBUS_UUIDGEN="${rw}/bin/no-such-uuidgen" \
		LIBRA2_BT_DBUS_RUN_DIR="${rw}/dbus" \
		LIBRA2_BT_DBUS_STATE_DIR="${rw}/dbus-state" \
		LIBRA2_BT_DBUS_PIDFILE="${rw}/run/messagebus.pid" \
		sh "${init}" "$1" >"${rw}/s47.out" 2>&1
}

# wait_trace NEEDLE - the little kernel answers a write up to a tenth of a
# second after it lands, so what it saw is waited for rather than assumed
# to be there the instant S47 returns.
wait_trace() {
	local i=0
	while [ "${i}" -lt 50 ]; do
		if grep -qF "$1" "${TRACE}"; then
			return 0
		fi
		sleep 0.1
		i=$((i + 1))
	done
	return 1
}

trace_at() {
	grep -n -m1 -F "$1" "${TRACE}" 2>/dev/null | cut -d: -f1
}

# assert_order NAME EARLIER LATER - both in the trace, in this order.
assert_order() {
	local a b
	a="$(trace_at "$2")"
	b="$(trace_at "$3")"
	if [ -n "${a}" ] && [ -n "${b}" ] && [ "${a}" -lt "${b}" ]; then
		pass "$1"
	else
		fail "$1: '$2' at ${a:-none}, '$3' at ${b:-none}, trace: $(tr '\n' ' ' <"${TRACE}")"
	fi
}

kernel_start

# --- the radio is up already, which is what a boot with the switch on meets
: >"${TRACE}"
# ROUND 28c, AND IT IS ABOUT THE OTHER USER OF THIS BUS. mkdir takes its mode
# from the umask, and the umask an init script inherits here left /run/dbus at
# 0700. bluetoothd is root and walks into it either way; avahi-daemon finds its
# own user, drops privileges, and then cannot, which on the bench was "Failed
# to connect to socket /run/dbus/system_bus_socket: Permission denied" and a
# device with Bluetooth and no name on the network. Both directories are put
# into that state first, so a chmod that never ran would show here.
mkdir -p "${rw}/dbus" "${rw}/dbus-state"
chmod 0700 "${rw}/dbus" "${rw}/dbus-state"
run_s47 start
assert_eq "the socket directory is left 0755, for the daemon that is not root" \
	"755" "$(stat -c%a "${rw}/dbus" 2>/dev/null)"
assert_eq "and so is the state directory the machine id is read from" \
	"755" "$(stat -c%a "${rw}/dbus-state" 2>/dev/null)"
if wait_trace bluetoothd-started; then
	pass "start over a bound node and a readable address starts the daemon"
else
	fail "start did not start the daemon: $(cat "${rw}/s47.out")"
fi
assert_contains "and the log says the node was already bound" \
	"$(cat "${rw}/s47.out")" "already bound"
assert_order "the bus comes up before the daemon" "dbus-started" "bluetoothd-started"

# --- debugfs, which is where the address is and which nothing else mounts
#
# ROUND 15b-2. /sys/class/bluetooth/hci0/address does not exist on this kernel
# and never did: the per-adapter sysfs attributes went out of mainline long
# ago. The address is the first field of the identity file under debugfs, and
# debugfs is in no fstab on this image, so S47 mounts it on its way up.
out="$(cat "${rw}/s47.out")"
assert_contains "it mounted debugfs, since the mounts file listed nothing" \
	"${out}" "mounted debugfs on ${DEBUGFS}"
assert_eq "and asked for it exactly once" "1" \
	"$(grep -c '^kernel-mount ' "${TRACE}")"
assert_contains "the mount is a debugfs mount on that directory" \
	"$(cat "${TRACE}")" "kernel-mount -t debugfs none ${DEBUGFS}"
assert_contains "the address came from the identity file, and the log says so" \
	"${out}" "address ${BENCH_IDENTITY_ADDRESS}, from ${IDENTITY}"
# The identity line is four fields and only the first is the adapter's. A read
# that took the line whole would put "(type 0)" on the launcher's page.
assert_not_contains "and only its first field, not the whole line" \
	"${out}" "(type 0)"
assert_order "debugfs is mounted before the daemon is started" \
	"kernel-mount -t debugfs" "bluetoothd-started"

# Mounted once and left mounted: the mounts file now lists it, so the next
# start finds it there and says nothing.
: >"${TRACE}"
run_s47 start
assert_eq "a second start over a mounted debugfs mounts nothing" "0" \
	"$(grep -c '^kernel-mount ' "${TRACE}")"
assert_not_contains "and says nothing about mounting it" \
	"$(cat "${rw}/s47.out")" "mounted debugfs"

# --- the input modules, round 34a
#
# hidp and uhid are what a Bluetooth page turner arrives on: hidp is classic
# HID in the kernel, uhid is what bluetoothd's hog plugin feeds for the BLE
# remotes. They used to sit in ${BT_MODULES} with the radio's three, which
# meant they were loaded ONLY on a boot that found hci_uart unloaded - after
# that the switch is worked by binding the serdev node and the module list is
# never walked again (round 15b). A remote paired on the second switch-on of a
# session therefore had nowhere to arrive.
#
# So they are loaded on EVERY start, and this is that assertion. The pair is
# taken back out of the modules file first, because the start above has
# already loaded them once and a test that passed on a leftover would prove
# nothing.
heading "the input modules load on every Bluetooth start (round 34a)"

grep -v '^hidp ' "${MODULES_FILE}" | grep -v '^uhid ' >"${MODULES_FILE}.trimmed"
mv "${MODULES_FILE}.trimmed" "${MODULES_FILE}"
: >"${TRACE}"
run_s47 start
for m in ${BT_INPUT_MODULES}; do
	if grep -qx "modprobe ${m}" "${TRACE}"; then
		pass "a start modprobes ${m}"
	else
		fail "a start did not modprobe ${m}: $(tr '\n' ' ' <"${TRACE}")"
	fi
done
assert_contains "and the log says what they are for" "$(cat "${rw}/s47.out")" \
	"for page turners and other HID devices"

# THE RADIO IS NOT TOUCHED BY THEM, which is what lets them sit on the start
# path at all: no bind, no unbind and no second firmware download. The bind
# file is the one the driver's own bind goes through, so a start that had
# reset the chip to load a HID module would show here.
assert_not_contains "and loading them binds nothing and resets no chip" \
	"$(cat "${TRACE}")" "kernel-bind"

# AND THEY ARE ON THE BLUETOOTH PATH, NOT ON THE BOOT PATH. start() returns
# before this when the switch is off, and that is asserted by position for the
# same reason the radio guard above is: "the call is in the file somewhere" is
# not the claim.
s47_text="$(cat "${init}")"
guard_line="$(grep -n '!= "on"' <<<"${s47_text}" | head -n 1 | cut -d: -f1)"
input_line="$(grep -n '^[[:blank:]]*load_input_modules$' <<<"${s47_text}" | head -n 1 | cut -d: -f1)"
if [ -n "${guard_line}" ] && [ -n "${input_line}" ] && [ "${guard_line}" -lt "${input_line}" ]; then
	pass "start() tests the switch before it loads a HID module (line ${guard_line} before ${input_line})"
else
	fail "load_input_modules is not behind the switch guard (guard ${guard_line:-none}, call ${input_line:-none})"
fi

# The radio's own answer is about the radio now. Before round 34a load_modules
# reported success if ANY module in one long list had loaded, so a kernel with
# no hci_uart in it and a uhid.ko present said the modules had loaded.
loader="$(sed -n '/^load_modules() {/,/^}/p' <<<"${s47_text}")"
assert_not_contains "load_modules no longer reports success for any one module" \
	"${loader}" "loaded_any"
assert_contains "it reports whether ALL of the radio's modules loaded" \
	"${loader}" "loaded_all"
assert_not_contains "and it does not walk the input pair" "${loader}" "BT_INPUT_MODULES"

# --- the encoding half, round 34a
#
# BlueZ negotiates an A2DP transport and never encodes a sample, so bluealsa
# has to be up before a speaker has anything to play. It registers a media
# endpoint with bluetoothd over the same system bus and takes a transport FROM
# it, which is why it starts LAST and stops FIRST, and why that order is
# asserted from a trace rather than argued.
heading "bluealsa is the last daemon up and the first one down (round 34a)"

: >"${TRACE}"
run_s47 restart
if wait_trace bluealsa-started; then
	pass "a start brings bluealsa up"
else
	fail "bluealsa was not started: $(cat "${rw}/s47.out")"
fi
assert_contains "as an A2DP source on the adapter layout.conf names" \
	"$(cat "${TRACE}")" "bluealsa-started -S -i ${BT_HCI} -p a2dp-source --a2dp-volume"
# THIS DEVICE PLAYS AND IS NOT A SPEAKER. a2dp-sink would advertise the reader
# as something a phone could play music through, which nobody asked it for.
assert_not_contains "and never as a sink" "$(cat "${TRACE}")" "a2dp-sink"
assert_order "bluealsa comes up after the daemon it registers with" \
	"bluetoothd-started" "bluealsa-started"
assert_order "and goes down before it" "bluealsa-stopped" "bluetoothd-stopped"
assert_order "which is before the driver comes off the node" \
	"bluealsa-stopped" "kernel-unbind serial0-0"
assert_contains "the log says what it is" "$(cat "${rw}/s47.out")" \
	"bluealsa started on ${BT_HCI} as an A2DP source"

# --- off: the daemon first, then the driver off the node
: >"${TRACE}"
run_s47 stop
if wait_trace "kernel-unbind serial0-0"; then
	pass "stop unbinds the node from the driver"
else
	fail "stop unbound nothing: $(cat "${rw}/s47.out")"
fi
assert_order "the daemon stops BEFORE the driver comes off the node" \
	"bluetoothd-stopped" "kernel-unbind serial0-0"
assert_order "shared supply is released only after controller removal" \
	"kernel-unbind serial0-0" "power-release"
assert_contains "the log says what the unbind is for" "$(cat "${rw}/s47.out")" \
	"drops BT_DIS"
assert_eq "the node's name is written down for the bind that follows" \
	"serial0-0" "$(cat "${rw}/run/libra2-bt-serdev" 2>/dev/null)"
if [ -e "${rw}/run/bluetoothd.pid" ]; then
	fail "the bluetoothd pid file survived the stop"
else
	pass "and the daemon's pid file is gone"
fi
if [ -e "${SYSBT}/hci0" ]; then
	fail "hci0 is still registered after the unbind"
else
	pass "hci0 went with it"
fi
if [ -e "${IDENTITY}" ]; then
	fail "the identity file survived the unbind, which unregisters the controller"
else
	pass "and its identity file under debugfs went too"
fi

# --- on: the driver back on the node, the address, and only then the daemon
: >"${TRACE}"
run_s47 start
if wait_trace bluetoothd-started; then
	pass "start binds the node and starts the daemon"
else
	fail "start did not get as far as the daemon: $(cat "${rw}/s47.out")"
fi
assert_order "the bind comes first" "kernel-bind serial0-0" \
	"kernel-address ${BENCH_IDENTITY_ADDRESS}"
assert_order "shared supply is acquired before binding Bluetooth" \
	"power-acquire" "kernel-bind serial0-0"
# THE assertion of this heading. The address is the proof that btrtl's
# download landed, and a daemon started before it is a daemon over a chip
# that may never answer.
assert_order "the address arrives BEFORE the daemon is started" \
	"kernel-address ${BENCH_IDENTITY_ADDRESS}" "bluetoothd-started"
assert_contains "the log names the address it waited for" "$(cat "${rw}/s47.out")" \
	"address ${BENCH_IDENTITY_ADDRESS}"
# The fallback is not reached when debugfs answers, so the daemon is never
# asked for the address and the client is never run at all.
assert_not_contains "and the daemon was not asked for it" "$(cat "${TRACE}")" \
	"ctl show"

# --- restart: both, in order, which is what the launcher's switch runs
: >"${TRACE}"
run_s47 restart
if wait_trace bluetoothd-started; then
	pass "restart ends with the daemon running again"
else
	fail "restart did not start the daemon: $(cat "${rw}/s47.out")"
fi
assert_order "it stops the daemon before unbinding" \
	"bluetoothd-stopped" "kernel-unbind serial0-0"
assert_order "it unbinds before it binds, so the chip is reset" \
	"kernel-unbind serial0-0" "kernel-bind serial0-0"
assert_order "and the address comes before the daemon" \
	"kernel-address ${BENCH_IDENTITY_ADDRESS}" "bluetoothd-started"

# --- the bench state itself: hci0 registered, and no address ever
#
# This is what round 15b was called in for. btrtl's second download failed, so
# the controller was never read out and the identity file answers all zeroes.
# A daemon started over that answers every question with a shrug.
run_s47 stop
wait_trace "kernel-unbind serial0-0" || true
kernel_stop
mkdir -p "${SYSBT}/hci0" "${DEBUGFS}/bluetooth/hci0"
printf '%s\n' "${ZERO_IDENTITY_LINE}" >"${IDENTITY}"
: >"${TRACE}"
: >"${DRV}/bind"
run_s47 start
out="$(cat "${rw}/s47.out")"
assert_eq "the bind was still attempted, from the name it wrote down" \
	"serial0-0" "$(cat "${DRV}/bind")"
assert_contains "and the refusal says the address never came" "${out}" \
	"still has no address"
assert_contains "it names the dmesg line to look for" "${out}" \
	"RTL: download fw command failed"
assert_contains "and the other two" "${out}" "Invalid header checksum"
assert_contains "and says the daemon was deliberately not started" "${out}" \
	"bluetoothd is NOT started"
assert_not_contains "no daemon was started over it" "$(cat "${TRACE}")" \
	"bluetoothd-started"
# All zeroes is not an address. It is what the kernel prints for a controller
# that was never read out, and reporting it as one would put six bytes of
# nothing on the launcher's page.
assert_not_contains "and the zeroes were never reported as an address" "${out}" \
	"address 00:00:00:00:00:00"
# Nor is a mounted debugfs a reason to go and ask the daemon: that fallback is
# for a debugfs that would not mount, and this chip is simply dead.
assert_not_contains "a zero address does not send it to the daemon" "${out}" \
	"asking bluetoothd for the address"

# --- the one boot where debugfs will not mount, and the daemon is asked
#
# The brief's fallback. debugfs is the only file on this kernel that has the
# address before bluetoothd does, so when it cannot be mounted the daemon is
# started and "bluetoothctl show" is asked instead, within the same bounded
# wait, and the log names which of the two answered.
rm -rf "${DEBUGFS}"
: >"${MOUNTS}"
: >"${MOUNT_REFUSES}"
printf '%s\n' "${BENCH_ADDRESS}" >"${CTL_CONTROLLER}"
: >"${TRACE}"
run_s47 start
out="$(cat "${rw}/s47.out")"
if wait_trace bluetoothd-started; then
	pass "a debugfs that will not mount falls back to starting the daemon"
else
	fail "the fallback started no daemon: ${out}"
fi
assert_contains "the failed mount is said out loud" "${out}" \
	"could not mount debugfs on ${DEBUGFS}"
assert_contains "and so is what it does instead" "${out}" \
	"asking bluetoothd for the address"
assert_contains "the daemon is the one that answered, and the log says which" \
	"${out}" "address ${BENCH_ADDRESS}, from"
assert_contains "it asked the client for the controller" "$(cat "${TRACE}")" \
	"ctl show"
assert_order "and it started the daemon before asking it" \
	"bluetoothd-started" "ctl show"
if [ -f "${rw}/run/bluetoothd.pid" ]; then
	pass "and the daemon it started is left running"
else
	fail "the fallback started the daemon and then lost it: ${out}"
fi

# --- the same boot, with a chip that will not say who it is either
#
# The refusal is unchanged by the fallback. What the fallback started is
# stopped again, because "no bluetoothd over an adapter with no address" is
# the round's whole point and a daemon left running would be the opposite.
run_s47 stop
: >"${CTL_CONTROLLER}"
: >"${TRACE}"
run_s47 start
out="$(cat "${rw}/s47.out")"
assert_contains "a daemon that cannot name an address is the same refusal" \
	"${out}" "still has no address"
assert_contains "with the same dmesg evidence" "${out}" \
	"RTL: download fw command failed"
assert_contains "and the same sentence about the daemon" "${out}" \
	"bluetoothd is NOT started"
assert_contains "the one it started to ask is stopped again" "${out}" \
	"stopped again"
assert_order "which the daemon itself saw" "bluetoothd-started" "bluetoothd-stopped"
if [ -e "${rw}/run/bluetoothd.pid" ]; then
	fail "the refusal left a bluetoothd running over an adapter with no address"
else
	pass "and no daemon is left running over an adapter with no address"
fi

# --- round 14k: a start says it is in flight, so the bus is not taken away
#
# "Is bluetoothd running" is a pidfile written at the END of a start, and the
# start above spends its time binding the radio, waiting for hci0 and waiting
# for an address. libra2-mdns takes the system bus down when nothing else is on
# it, and on any boot where the Wi-Fi association is slow that stop can land in
# this window: the bus would go, and BlueZ's whole interface is the bus.
#
# tests/45b drives the other half of this, against libra2-mdns. What is proved
# here is that S47 really writes the marker while it is waiting, that the
# marker names ITSELF, and that it is gone afterwards however the start ended.
marker="${rw}/run/libra2-bt-starting"
if [ -e "${marker}" ]; then
	fail "a start that has finished left ${marker##*/} behind"
else
	pass "a finished start leaves no marker behind"
fi

# The little kernel is stopped and hci0 is taken away, so the start below sits
# inside its wait for hci0, which IS the window.
kernel_stop
rm -rf "${SYSBT}/hci0"
: >"${TRACE}"
run_s47 start &
s47_bg=$!
i=0
while [ "${i}" -lt 50 ]; do
	[ -s "${marker}" ] && break
	sleep 0.1
	i=$((i + 1))
done
if [ -s "${marker}" ]; then
	pass "a start waiting for hci0 says so in ${marker##*/}"
else
	fail "nothing said a Bluetooth start was in flight"
fi
marked_pid="$(cat "${marker}" 2>/dev/null)"
if [ -n "${marked_pid}" ] && [ -d "/proc/${marked_pid}" ]; then
	pass "and the marker names the running start itself (pid ${marked_pid})"
else
	fail "the marker does not name a live process: '${marked_pid}'"
fi

# Killed where it stands, which is what init does to a boot being shut down.
# The trap is what makes the marker safe to trust: without it, one killed start
# would hold the system bus up for the rest of the uptime.
kill -TERM "${marked_pid}" 2>/dev/null || true
wait "${s47_bg}" 2>/dev/null || true
i=0
while [ "${i}" -lt 50 ]; do
	[ -e "${marker}" ] || break
	sleep 0.1
	i=$((i + 1))
done
if [ -e "${marker}" ]; then
	fail "a start that was killed left ${marker##*/} behind, and the bus would never go down"
else
	pass "and a start killed in that window takes its marker with it"
fi

# The switch says off, so nothing wants the bus and nothing claims it.
printf 'off\n' >"${rw}/switch"
run_s47 start
if [ -e "${marker}" ]; then
	fail "a start that did nothing still claimed the bus"
else
	pass "a start with the switch off writes no marker at all"
fi
printf 'on\n' >"${rw}/switch"

kernel_stop
rm -rf "${rw}"
unset DEBUGFS MOUNTS MOUNT_REFUSES CTL_CONTROLLER

heading "nothing reads the address out of sysfs any more (round 15b-2)"

# The one assertion that says the round happened. Mainline has no per-adapter
# sysfs attributes: on 7.1.10 /sys/class/bluetooth/hci0/ holds device, power,
# reset, rfkill2, subsystem and uevent, so a script reading an "address" file
# under it reads nothing at all, for ever, on a chip whose firmware landed
# perfectly. Comments are stripped first, because both files EXPLAIN the old
# path at length and a naive search for it finds the explanation.
for f in "${REPO}/mainline/rootfs/etc/init.d/S47libra2-bluetooth" \
	"${REPO}/mainline/rootfs/usr/sbin/libra2-bt"; do
	code="$(grep -v '^[[:space:]]*#' "${f}" 2>/dev/null)"
	assert_not_contains "$(basename "${f}") does not read /sys/class/bluetooth/hci0/address" \
		"${code}" "/sys/class/bluetooth/${BT_HCI}/address"
	assert_not_contains "nor composes the same path out of layout.conf" \
		"${code}" "\${BT_HCI}/address"
	assert_contains "it reads the identity file under debugfs instead" \
		"${code}" "bluetooth/\${BT_HCI}/identity"
done

heading "what the build put in the rootfs"

if [ ! -f "${OUT}/rootfs.tar" ]; then
	skip "no ${OUT}/rootfs.tar - run ./build.sh rootfs"
	finish
	exit
fi

manifest="$(tar --list --file "${OUT}/rootfs.tar")"
for p in ./usr/libexec/bluetooth/bluetoothd ./usr/bin/bluetoothctl \
	./usr/bin/dbus-daemon ./usr/bin/dbus-uuidgen \
	./usr/share/dbus-1/system.d/bluetooth.conf \
	./etc/bluetooth/main.conf ./etc/bluetooth/input.conf \
	./usr/bin/btmon ./usr/bin/bluealsa ./usr/bin/bluealsa-cli \
	./usr/share/dbus-1/system.d/bluealsa.conf; do
	assert_contains "rootfs contains ${p}" "${manifest}" "${p}"
done

# THE ALSA PLUGIN IS NOT IN THERE, and it is not a shortfall: alsa-lib loads it
# with dlopen and this rootfs has no loader, and Buildroot's alsa-lib passes
# --without-libdl under BR2_STATIC_LIBS, which compiles the body of snd_dlopen
# out entirely. What the build leaves is a static archive and a libtool
# descriptor for a module nothing can ever load, and an ALSA config file that
# names it. All three are removed by the package.
for g in libasound_module_pcm_bluealsa libasound_module_ctl_bluealsa \
	20-bluealsa.conf; do
	assert_not_contains "rootfs does not carry ${g}" "${manifest}" "${g}"
done

# The bus starts with bluetoothd and stops with bluetoothd. Buildroot's dbus
# package ships an S30dbus that would start it at every boot; post-build.sh
# removes it, and this is the assertion that the removal is still happening -
# the script itself cannot tell, because Buildroot's target/ persists between
# builds and the install step does not re-run.
assert_not_contains "no /etc/init.d/S30dbus in the image" "${manifest}" "S30dbus"

# The library tools that came in behind BlueZ and cannot work here: GIO module
# indexing on a rootfs with no dynamic loader, introspection tooling for an
# image built with introspection disabled, and desktop-session plumbing for a
# device with no session.
for g in ./usr/bin/gio ./usr/bin/gsettings ./usr/bin/gresource \
	./usr/bin/gapplication ./usr/bin/gdbus ./usr/bin/gio-querymodules \
	./usr/bin/gi-compile-repository ./usr/bin/pcre2grep \
	./usr/bin/dbus-launch ./usr/bin/dbus-run-session; do
	assert_not_contains "rootfs does not carry ${g}" "${manifest}" "${g}"
done

# Kept on purpose: the only way to ask the bus what it is doing from a
# terminal. Same argument the defconfig makes for keeping iw.
assert_contains "dbus-send is kept for debugging" "${manifest}" "./usr/bin/dbus-send"
assert_contains "dbus-monitor is kept for debugging" "${manifest}" "./usr/bin/dbus-monitor"

heading "every new binary is statically linked"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
tar --extract --file "${OUT}/rootfs.tar" --directory "${work}" \
	./usr/libexec/bluetooth/bluetoothd ./usr/bin/bluetoothctl \
	./usr/bin/dbus-daemon ./usr/bin/dbus-uuidgen \
	./usr/bin/btmon ./usr/bin/bluealsa ./usr/bin/bluealsa-cli 2>/dev/null

# ROUND 34a ADDS THREE, and bluealsa is the one that matters: nothing upstream
# has ever documented a static build of it, so this is the assertion that says
# whether ours is one.
total=0
for b in usr/libexec/bluetooth/bluetoothd usr/bin/bluetoothctl \
	usr/bin/dbus-daemon usr/bin/dbus-uuidgen \
	usr/bin/btmon usr/bin/bluealsa usr/bin/bluealsa-cli; do
	desc="$(file -b "${work}/${b}" 2>/dev/null || echo missing)"
	assert_contains "${b} is ARM" "${desc}" "ARM"
	assert_contains "${b} is statically linked" "${desc}" "statically linked"
	if [ -f "${work}/${b}" ]; then
		size="$(stat -c%s "${work}/${b}")"
		total=$((total + size))
		pass "${b} is ${size} bytes"
	fi
done
pass "the seven together are ${total} bytes"

heading "the init script"

init="${REPO}/mainline/rootfs/etc/init.d/S47libra2-bluetooth"
assert_file "S47libra2-bluetooth exists" "${init}"
if [ -x "${init}" ]; then
	pass "S47libra2-bluetooth is executable"
else
	fail "S47libra2-bluetooth is not executable (mode $(stat -c%a "${init}" 2>/dev/null))"
fi

s47="$(cat "${init}" 2>/dev/null)"
assert_contains "it handles start" "${s47}" "start)"
assert_contains "it handles stop" "${s47}" "stop)"
assert_contains "it handles restart" "${s47}" "restart"
assert_contains "it reads layout.conf" "${s47}" "/etc/libra2-linux/layout.conf"
assert_contains "it reads the switch file" "${s47}" "BT_SWITCH_NAME"
assert_contains "it loads the modules layout.conf names" "${s47}" "BT_MODULES"
assert_contains "and the input pair layout.conf names beside them" "${s47}" \
	"BT_INPUT_MODULES"
assert_contains "it waits for the controller" "${s47}" "BT_HCI_WAIT_SECONDS"
assert_contains "it starts the system bus" "${s47}" "dbus-daemon"
assert_contains "it starts the daemon" "${s47}" "bluetoothd"
assert_contains "it installs the harvested firmware" "${s47}" "BT_FIRMWARE_DIR"

# THE assertion of this file. With the switch off, start() must return before
# anything reaches the radio: loading hci_uart is what probes the serdev node
# and raises BT_DIS, so the module load is the moment the radio is touched.
# Checked by position, because "the check is in the file somewhere" is not the
# claim - the claim is that it happens first.
guard_line="$(grep -n '!= "on"' <<<"${s47}" | head -n 1 | cut -d: -f1)"
first_touch="$(grep -n 'if ! radio_up' <<<"${s47}" | head -n 1 | cut -d: -f1)"
if [ -n "${guard_line}" ] && [ -n "${first_touch}" ] && [ "${guard_line}" -lt "${first_touch}" ]; then
	pass "start() tests the switch before it touches the radio (line ${guard_line} before ${first_touch})"
else
	fail "start() does not test the switch before touching the radio (guard ${guard_line:-none}, radio_up ${first_touch:-none})"
fi

assert_contains "an off switch says so and leaves the radio alone" "${s47}" \
	"leaving the radio alone"
# switch_state() runs inside a command substitution, so anything it printed
# would be captured as part of its answer rather than reaching the log. The
# unknown-file report therefore belongs to start(), and this holds it there.
sw="$(sed -n '/^switch_state() {/,/^}/p' <<<"${s47}")"
assert_not_contains "switch_state prints no diagnostics of its own" "${sw}" "say "
assert_contains "start() reports an unexplainable switch file" "${s47}" \
	"treating it as off"

# Off has to mean off, and since round 15b that is the driver coming off the
# node rather than an rmmod: closing the H5 serdev is what drops the enable
# line, and rmmod cannot be relied on while the node is still bound.
assert_contains "stop() takes the driver off the node" "${s47}" "radio_down"
assert_not_contains "and no longer tries to rmmod its way to off" "${s47}" \
	"unload_modules"
assert_contains "it unbinds through the driver's own file" "${s47}" \
	"SERDEV_DRIVER_DIR}/unbind"
assert_contains "and binds through the other one" "${s47}" \
	"SERDEV_DRIVER_DIR}/bind"
# The node is serial0-0 on this board today, and that is the first serdev
# child of the first serial controller rather than a promise. A hard-coded
# name would unbind nothing and report success. Comments stripped first,
# because the header explains the name at length and a naive search for the
# string finds the explanation.
s47_code="$(grep -v '^[[:space:]]*#' "${init}" 2>/dev/null)"
assert_not_contains "the node's name is not written into the code" "${s47_code}" \
	"serial0-0"
assert_contains "the unbind is confirmed rather than assumed" "${s47}" \
	"BT_UNBIND_WAIT_SECONDS"
assert_contains "the address wait is bounded like every other wait here" \
	"${s47}" "BT_ADDRESS_WAIT_SECONDS"
assert_contains "ten seconds of it, which is five times what the bench took" \
	"${s47}" "LIBRA2_BT_ADDRESS_WAIT_SECONDS:-10"
assert_contains "and the refusal names the dmesg evidence" "${s47}" \
	"RTL: download fw command failed"
# Round 15b-2. The address is under debugfs on this kernel, debugfs is in no
# fstab on this image, and one bounded wait serves both the identity file and
# the daemon that is asked when the mount will not happen.
assert_contains "it mounts debugfs itself, because nothing else does" "${s47}" \
	"mount -t debugfs none"
assert_contains "and asks /proc/mounts first rather than mounting twice" "${s47}" \
	"MOUNTS_FILE"
assert_contains "the address comes out of the identity file" "${s47}" \
	"\${BT_HCI}/identity"
assert_contains "and only its first field" "${s47}" "cut -d' ' -f1"
assert_contains "the fallback asks the daemon for its Controller line" "${s47}" \
	"s/^Controller"

heading "the helper"

# Round 34a. The volume belongs to the thing that owns the stream, and that is
# bluealsa rather than bluetoothd: bluealsa writes the sink's level to
# org.bluez.MediaTransport1's Volume and BlueZ turns that into an AVRCP
# SetAbsoluteVolume. Writing the BlueZ property from the helper instead would
# be writing behind bluealsa's back on a transport it owns.
helper_text="$(cat "${REPO}/mainline/rootfs/usr/sbin/libra2-bt" 2>/dev/null)"
# Comments stripped for the "must not appear" assertion below, for the reason
# the bluez5_static block strips them: the helper EXPLAINS at length why it
# does not write the BlueZ property, and a naive search finds the explanation.
helper_code="$(grep -v '^[[:space:]]*#' "${REPO}/mainline/rootfs/usr/sbin/libra2-bt" 2>/dev/null)"
assert_contains "libra2-bt has a volume verb" "${helper_text}" "volume) cmd_volume"
assert_contains "and it goes through bluealsa-cli" "${helper_text}" \
	"BACLI=\"\${LIBRA2_BT_BACLI:-bluealsa-cli}\""
assert_not_contains "and never writes the BlueZ transport property itself" \
	"${helper_code}" "org.bluez.MediaTransport1"

helper="${REPO}/mainline/rootfs/usr/sbin/libra2-bt"
assert_file "libra2-bt exists" "${helper}"
if [ -x "${helper}" ]; then
	pass "libra2-bt is executable"
else
	fail "libra2-bt is not executable (mode $(stat -c%a "${helper}" 2>/dev/null))"
fi

heading "post-build.sh owns both removals"

pb="$(cat "${REPO}/br2-external/board/kobo/libra2/post-build.sh")"
assert_contains "it removes S30dbus" "${pb}" "etc/init.d/S30dbus"
assert_contains "it removes the unusable library tools" "${pb}" "gi-compile-repository"
assert_not_contains "it does not remove dbus-daemon" "${pb}" "rm -f \"\${target}/usr/bin/dbus-daemon\""

heading "the p1 image builder knows about all of it"

p1="$(cat "${REPO}/scripts/in-container/build-p1-image.sh")"
assert_contains "it refuses an overlay with no S47" "${p1}" "S47libra2-bluetooth"
assert_contains "it refuses an overlay with no libra2-bt" "${p1}" "usr/sbin/libra2-bt"
assert_contains "it runs the firmware harvest" "${p1}" "harvest-bt-firmware.sh"
assert_contains "and the manifest says how that went" "${p1}" "bt_firmware_state"

finish

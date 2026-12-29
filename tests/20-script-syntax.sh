#!/usr/bin/env bash
#
# The scripts that run on the device are parsed by busybox ash, not bash. A
# bashism in an init script is a boot that stops halfway with no console to
# tell you about it, so check them with the shell that will actually read them.
#
# There is no qemu gate here on purpose: qemu-system-arm cannot emulate the
# EPDC or this board, so a boot smoke test would prove nothing.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

heading "device-side scripts parse under busybox sh"

device_scripts=(
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S00libra2-logs
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S30libra2-usbnet
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S40libra2-wifi
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S45libra2-power
	# Round 8b: the weather fetcher, run by crond every half hour. It is the
	# one thing on this device that opens a socket, and a bashism in it is a
	# weather cell that never updates and never says why - crond swallows the
	# failure into the log and the glass shows a reading getting older.
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-weather
	# S99libra2-splash was here until round 6c retired it. It drew three
	# fbink lines at the end of rcS, and fbink draws in the framebuffer's
	# native landscape orientation while the launcher renders portrait, so
	# every boot flashed a sideways frame before the UI arrived.
	# The round 5a' mainline p1 overlay: these run on the device under
	# busybox ash on every standalone boot. S20 is what brings both the
	# display stack and the frontlight up, so a bashism in it is a panel
	# that is blank, dark, or both.
	"${REPO}"/mainline/rootfs/etc/init.d/S20libra2-display
	# mainline/rootfs/etc/init.d/S45libra2-power was here until round 14f
	# deleted it. It was the stub that stopped the mainline image sleeping
	# (DEVIATIONS 172, answered by 376); the real script is the rootfs
	# overlay one at the top of this list, and the p1 build now re-stages
	# that copy rather than shadowing it.
	# Round 11a: the waveform reader S20 runs in front of the EPDC modprobe.
	# The image carries no epdc.fw any more, so this script is the only thing
	# that puts one where the driver asks for it. A bashism in it is a panel
	# that never comes up, on every boot, on every device.
	"${REPO}"/mainline/rootfs/usr/sbin/libra2-waveform
	"${REPO}"/mainline/rootfs/usr/sbin/libra2-vcom
	# Round 5c-1: the launcher stack runs under busybox ash on every boot -
	# a bashism in the launcher is a menu that never appears, on a panel
	# with nothing else on it to say why.
	"${REPO}"/mainline/rootfs/etc/init.d/S46libra2-powerkey
	# Round 7d's governor script and round 8d's auto-rotate one. Both run
	# under busybox ash on every p1 boot, and round 67 put a rotate() in
	# each of them, which is new shell in two files that were never on this
	# list. A bashism in the first is a device that page turns at half
	# speed; in the second it is a screen that does not follow the device.
	"${REPO}"/mainline/rootfs/etc/init.d/S15libra2-cpufreq
	"${REPO}"/mainline/rootfs/etc/init.d/S48libra2-orientd
	# Round 6c: the script that puts root's authorized_keys where dropbear
	# will read it, with the modes it insists on. A bashism here is a
	# device that boots fine and refuses every key, in silence, which is
	# the lockout this round exists to end.
	"${REPO}"/mainline/rootfs/etc/init.d/S49libra2-authkeys
	# Round 8c: the Bluetooth pair. S47 decides at every boot whether the
	# radio is touched at all, and libra2-bt is what the launcher execs for
	# every Bluetooth verb - a bashism in either is a Bluetooth page whose
	# buttons do nothing, on a device with no console to say why.
	"${REPO}"/mainline/rootfs/etc/init.d/S47libra2-bluetooth
	"${REPO}"/mainline/rootfs/usr/sbin/libra2-bt
	# Round 9c: the updater. It runs under busybox ash twice on every
	# install - once as itself, and once re-executed from a tmpfs by a
	# busybox it staged there - and the second of those happens with the
	# rootfs about to be overwritten. A bashism in it is a device that
	# stops halfway through replacing its own root partition.
	"${REPO}"/mainline/rootfs/usr/sbin/libra2-update
	# Round 13: the USB gadget and the drive. S05 is what creates the
	# gadget now that the kernel builds none of its own, so a bashism in it
	# is a device that boots with no network at all, on a machine whose only
	# link is the cable; libra2-usb is what the launcher execs to hand the
	# card over and take it back, and it unmounts a filesystem to do it.
	# /etc/default/syslogd is not a program but it is sourced by
	# S01syslogd under this same shell on every boot and on every share, and
	# a bashism there is a device with no log and, worse, a logger that
	# never lets go of the card.
	"${REPO}"/mainline/rootfs/etc/init.d/S05libra2-usbgadget
	"${REPO}"/mainline/rootfs/usr/sbin/libra2-usb
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/etc/default/syslogd
	# Round 12: the way back to Kobo. It writes four raw slots and then
	# hands the device to Kobo's own restore, so a bashism in it is a
	# device stopped halfway between two systems, on a machine whose owner
	# has just asked for their Kobo back.
	"${REPO}"/mainline/rootfs/usr/sbin/libra2-return-to-kobo
	# The v1 shell launcher used to be listed here. Round 6b retired it and
	# round 7f deleted it: it drew through fbink from end to end, and the
	# last three fbink callers were the point of that round.
	"${REPO}"/mainline/rootfs/usr/bin/libra2-appsync
	# Round 25: the other half of the app model. libra2-session runs it before
	# it execs the launcher, and libra2-usb runs it either side of handing the
	# card to a computer. A bashism in it is a My Apps with no KOReader on it
	# and, worse, a "Connect to computer" that refuses because a loop device
	# nobody can name is still holding the card.
	"${REPO}"/mainline/rootfs/usr/sbin/libra2-appmount
	# Round 22: the session wrapper. inittab respawns THIS, so a bashism in
	# it is a device that boots to a panel with nothing on it and no console
	# to say why - the one failure on this device nobody can diagnose.
	"${REPO}"/mainline/rootfs/usr/sbin/libra2-session
	# Round 5c-2: the KOReader wrapper runs under busybox ash on every
	# launch; a bashism here is a menu entry that dies into a banner.
	"${REPO}"/mainline/apps/koreader/koreader-launch.sh
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/wifi
	# Round 9d: the helper the WiFi page execs for every verb, and the hook
	# busybox's own udhcpc script runs when an address arrives. A bashism in
	# the first is a page whose buttons do nothing; in the second it is a
	# clock that stays at 1970 and a weather cell that never fills, both in
	# silence, because udhcpc swallows what its script says.
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-wifi
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/udhcpc/default.script.d/50libra2-network-up
	# Round 11b: the finisher. It runs on a stranger's device, from RAM,
	# right after a browser has overwritten their system partition, and it
	# is the only payload in this tree that WRITES. A bashism in any of the
	# three is an install that stops with the boot gate unwritten, on a
	# machine whose owner is watching the panel.
	"${REPO}"/mainline/phase2/finish/init
	"${REPO}"/mainline/phase2/finish/libra2-finish
	"${REPO}"/mainline/phase2/finish/ntx-header
	# Round 18a: the backup pass, at the other end of the same install. It
	# runs on a stranger's device, from RAM, BEFORE anything has been
	# written, and it copies 700 MB onto their own card. A bashism in any of
	# the three is a reader who did the button sequence, watched nothing
	# happen, and then installed with no backup after all.
	"${REPO}"/mainline/phase2/backup/init
	"${REPO}"/mainline/phase2/backup/libra2-backup
	"${REPO}"/mainline/phase2/backup/ram-boot-gate
	# The live image's replacement for S00libra2-logs. It runs on somebody
	# else's device, as the first thing rcS does, and it is what decides
	# where that session may write. A bashism here is a live session with no
	# books and no settings on a machine we do not own.
	"${REPO}"/mainline/phase2/live/S00libra2-logs
	# The deaf-radio instrument. It runs on the device during a field
	# session, where a bashism costs a whole boot gesture to discover.
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/wifi-listen
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/pm
	"${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/battery
	"${REPO}"/installer/flash-rootfs.sh
	"${REPO}"/installer/preflight.sh
	# Round 8c: run by stage 1 of the installer, on the device, under the
	# stock Kobo busybox, while the stock rootfs is still there to read.
	"${REPO}"/installer/harvest-bt-firmware.sh
	# Not a device-side script today, but phase 2 would run it on the device
	# to change how the machine boots, so it is held to the same rules now
	# rather than being rewritten under pressure later.
	"${REPO}"/tools/ubootenv.sh
	# This one really does run on the device in phase 2: it is the tool that
	# arms the boot-once flag.
	"${REPO}"/tools/arm-experiment.sh
	# Round 7d-2 added this one to the list, which is late: the page-turn
	# probe has run on the device under busybox ash since round 7d, and its
	# cleanup path is now the thing that hands the panel back to the owner
	# (it kills the launcher so the mxcfb latch releases). A bashism in that
	# path is a frozen screen on somebody's desk.
	"${REPO}"/tools/page-turn-probe.sh
	# Round 14's suspend probe, on the list from the day it was written. It
	# runs on the device, it is the instrument the sleep round is judged
	# with, and the leg that matters most is the one where the device has
	# just come back from a suspend and the script has to keep working.
	"${REPO}"/tools/sleep-probe.sh
)

for s in "${device_scripts[@]}"; do
	rel="${s#"${REPO}"/}"
	assert_file "exists: ${rel}" "${s}"
	if out="$(busybox sh -n "${s}" 2>&1)"; then
		pass "busybox sh -n ${rel}"
	else
		fail "busybox sh -n ${rel}: ${out}"
	fi
done

heading "init scripts are executable and take start/stop"

for s in "${REPO}"/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S*; do
	rel="$(basename "${s}")"
	if [ -x "${s}" ]; then
		pass "executable: ${rel}"
	else
		fail "executable: ${rel} (mode $(stat -c%a "${s}"))"
	fi
	body="$(cat "${s}")"
	assert_contains "${rel} handles start" "${body}" "start)"
	assert_contains "${rel} handles stop" "${body}" "stop)"
	assert_contains "${rel} handles restart" "${body}" "restart"
done

heading "no device-side script uses a tr character class"

# Kobo's busybox 1.31 tr emits nothing for [:print:]. Anything that runs on the
# device has to use literal ranges instead.
for s in "${device_scripts[@]}"; do
	rel="${s#"${REPO}"/}"
	# Strip comments first: preflight.sh mentions the class in a comment
	# explaining why it does not use it.
	#
	# Capture, then match a herestring, never `sed ... | grep -q`. This
	# file runs under `set -o pipefail`, where that pipeline reports 141
	# if grep matches and exits while sed still has writes pending
	# (DEVIATIONS 208/210). Note which way that breaks HERE: 141 is
	# non-zero, so the `if` takes the else branch and the assertion
	# announces "uses no tr character class": a PASS, for a script that
	# uses one. The test would certify the exact bug it exists to catch,
	# and a POSIX class in a device script means Kobo's busybox 1.31 tr
	# silently emits nothing. Demonstrated rather than theorised: forcing
	# this pipeline to 141 makes the assertion below print PASS.
	stripped="$(sed 's/#.*//' "${s}")"
	if grep -qE "tr[^|]*\[:(print|alnum|alpha|digit|space|upper|lower|punct):\]" \
		<<<"${stripped}"; then
		fail "${rel} passes a POSIX character class to tr"
	else
		pass "${rel} uses no tr character class"
	fi
done

heading "layout.conf is plain KEY=VALUE"

assert_ok "layout.conf parses as sh" busybox sh -n "${REPO}/layout.conf"

# Sourcing it must not run anything or leave anything undefined.
# shellcheck source=/dev/null
. "${REPO}/layout.conf"
for v in TARGET_DISK TARGET_ROOTFS_PART RECOVERY_PART LOG_PART \
	ROOTFS_SIZE_MIB ROOTFS_LABEL ROOTFS_EXT4_FEATURES \
	USB_NET_ADDR USB_NET_IFACE RESCUE_SSH_PORT \
	WIFI_IFACE WIFI_MODULES WIFI_CONF_SUBDIR WIFI_CTRL_DIR WIFI_WPA_DRIVER \
	WIFI_IFACE_WAIT_SECONDS WIFI_DHCP_WAIT_SECONDS \
	POWER_STATE POWER_STATE_EXTENDED POWER_SLEEP_STATE POWER_STANDBY_STATE \
	POWER_RTC_WAKE_ALARM POWER_RTC_WAKE_SINCE_EPOCH POWER_RTC_WALL_DIR \
	POWER_SUPPLY_DIR POWER_NET_DIR POWER_INPUT_DEVICES POWER_INHIBIT_NAME \
	POWER_LOW_BATTERY_NAME POWER_LAUNCHER_PROCESS \
	POWER_LOG_NAME POWER_CONF_NAME POWER_SSH_PORT \
	POWER_SLEEP_AFTER_MINUTES POWER_POWEROFF_AFTER_MINUTES \
	BT_CONF_SUBDIR BT_SWITCH_NAME BT_FIRMWARE_SUBDIR BT_FIRMWARE_DIR \
	BT_FIRMWARE_FW BT_FIRMWARE_CONFIG BT_STOCK_FIRMWARE_DIR \
	BT_STOCK_FIRMWARE_FW BT_STOCK_FIRMWARE_CONFIG BT_MODULES BT_INPUT_MODULES \
	BT_HCI BT_HCI_WAIT_SECONDS BT_DBUS_RUN_DIR BT_DBUS_STATE_DIR BT_LOG_NAME \
	USB_NET_DHCPD_CONF USB_NET_DHCPD_LEASES \
	LOG_MOUNT_OPTIONS \
	USB_GADGET_CONFIGFS USB_GADGET_NAME USB_GADGET_UDC \
	USB_GADGET_VENDOR_ID USB_GADGET_PRODUCT_ID USB_GADGET_SERIAL \
	USB_GADGET_DEVICE_CLASS USB_GADGET_DEVICE_SUBCLASS \
	USB_GADGET_DEVICE_PROTOCOL USB_GADGET_ATTRIBUTES \
	USB_GADGET_MANUFACTURER USB_GADGET_NET_FUNCTION USB_GADGET_CONFIG \
	USB_GADGET_STORAGE_FUNCTION USB_GADGET_STORAGE_LUN \
	USB_SHARE_RUN_DIR USB_SHARE_SYSLOG_MARKER USB_SHARE_WATCH_PIDFILE \
	USB_SHARE_SYSLOG_OFF_CARD USB_SHARE_POLL_SECONDS \
	USB_SHARE_CABLE_GRACE_POLLS USB_SHARE_FSCK_MEMORY_KB \
	UBOOT_OFFSET HWCONFIG_OFFSET KERNEL_OFFSET SERIAL_OFFSET \
	HWCONFIG_OFF_SYSPARTTYPE DONOR_REGION_END; do
	if [ -n "${!v:-}" ]; then
		pass "layout.conf defines ${v}=${!v}"
	else
		fail "layout.conf does not define ${v}"
	fi
done

heading "the RAM payloads' gadget drop-in is plain KEY=VALUE too"

# mainline/phase2/gadget.conf ships inside the three RAM-boot payloads at
# /etc/libra2-linux/gadget.conf and S05libra2-usbgadget sources it on a device,
# under busybox ash, as the sixth thing rcS does. A bashism in it is a payload
# with no USB network and no ssh, which for Live's refusal path and for the
# finisher is the whole of what a session can say.
gadget_conf="${REPO}/mainline/phase2/gadget.conf"
assert_file "the drop-in is in the tree" "${gadget_conf}"
assert_ok "it parses as sh" busybox sh -n "${gadget_conf}"
# It may only narrow what layout.conf said, so the one key it sets is the one
# key it is allowed to set, and it sets it empty.
keys="$(grep -E '^[A-Za-z_][A-Za-z0-9_]*=' "${gadget_conf}" | cut -d= -f1 | sort -u | tr '\n' ' ')"
assert_eq "and it sets exactly one key" "USB_GADGET_STORAGE_FUNCTION " "${keys}"
if grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}"; then
	pass "empty, which is what makes a payload's gadget the network alone"
else
	fail "USB_GADGET_STORAGE_FUNCTION is not empty, so a payload would offer a computer a drive onto a borrowed card"
fi

heading "layout.conf offsets agree with the boot chain document"

# These are the numbers docs/boot-chain.md cites out of Kobo's U-Boot. If one
# of them drifts, the document and the scripts stop agreeing and this fails.
assert_eq "U-Boot at sector 2" "1024" "$((UBOOT_OFFSET))"
assert_eq "serial at sector 1" "512" "$((SERIAL_OFFSET))"
assert_eq "hwconfig at sector 1024" "524288" "$((HWCONFIG_OFFSET))"
assert_eq "device tree at sector 1286" "658432" "$((DTB_OFFSET))"
assert_eq "U-Boot env at sector 1536" "786432" "$((UBOOT_ENV_OFFSET))"
assert_eq "kernel at sector 2048" "1048576" "$((KERNEL_OFFSET))"
assert_eq "waveform at sector 14336" "7340032" "$((WAVEFORM_OFFSET))"
assert_eq "logo at sector 34816" "17825792" "$((LOGO_OFFSET))"
assert_eq "hwconfig block is 110 bytes" "110" "${HWCONFIG_LENGTH}"

finish

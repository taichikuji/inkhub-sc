#!/usr/bin/env bash
#
# Round 2a: WiFi. Everything here is hardware-free - no radio is switched on by
# a test - so what can be checked is what the image carries and what the
# scripts say they will do.
#
# The assertions that matter most are the negative ones. WiFi is an addition to
# a device whose only lifeline is SSH over USB gadget ethernet, so the WiFi
# script must be a no-op without a config, must never block the boot, and must
# never return non-zero into rcS.
#
# Nearly every assertion here matches literal script text - '${WPA_CONF}' means
# those nine characters in the file, not the value of anything - so single
# quotes are the point throughout and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"

OVERLAY="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay"
S40="${OVERLAY}/etc/init.d/S40libra2-wifi"
S00="${OVERLAY}/etc/init.d/S00libra2-logs"
HELPER="${OVERLAY}/usr/sbin/wifi"
TEMPLATE="${OVERLAY}/usr/share/libra2-linux/wpa_supplicant.conf.example"
DROPBEAR_DEFAULTS="${OVERLAY}/etc/default/dropbear"

heading "layout.conf carries the WiFi facts"

for v in WIFI_IFACE WIFI_MODULES WIFI_STOCK_MODULE_DIR WIFI_CONF_SUBDIR \
	WIFI_CTRL_DIR WIFI_WPA_DRIVER WIFI_IFACE_WAIT_SECONDS \
	WIFI_DHCP_WAIT_SECONDS; do
	if [ -n "${!v:-}" ]; then
		pass "layout.conf defines ${v}=${!v}"
	else
		fail "layout.conf does not define ${v}"
	fi
done

# Measured on the dev device: stock rcS reads WIFI=RTL8723DS out of hwconfig
# and picks 8723ds on wlan0, and sdio_wifi_pwr powers the chip first.
assert_eq "the interface is the one stock uses" "wlan0" "${WIFI_IFACE}"
assert_eq "power module first, radio second" "sdio_wifi_pwr 8723ds" "${WIFI_MODULES}"
assert_eq "Kobo's own module directory" "/drivers/mx6sll-ntx/wifi" "${WIFI_STOCK_MODULE_DIR}"
if [ "${WIFI_IFACE_WAIT_SECONDS}" -le 10 ]; then
	pass "the interface wait is at most 10s (${WIFI_IFACE_WAIT_SECONDS})"
else
	fail "the interface wait is ${WIFI_IFACE_WAIT_SECONDS}s, the spec says 10 at most"
fi

heading "Buildroot builds wpa_supplicant the way the defconfig says"

defconfig="$(cat "${REPO}/br2-external/configs/kobo_libra2_defconfig")"
for opt in BR2_PACKAGE_WPA_SUPPLICANT=y \
	BR2_PACKAGE_WPA_SUPPLICANT_NL80211=y \
	BR2_PACKAGE_WPA_SUPPLICANT_WEXT=y \
	BR2_PACKAGE_WPA_SUPPLICANT_CLI=y \
	BR2_PACKAGE_WPA_SUPPLICANT_PASSPHRASE=y; do
	assert_contains "defconfig sets ${opt}" "${defconfig}" "${opt}"
done
assert_not_contains "no dbus control interface" "${defconfig}" \
	"BR2_PACKAGE_WPA_SUPPLICANT_DBUS=y"

if [ -f "${OUT}/buildroot.config" ]; then
	brconf="$(cat "${OUT}/buildroot.config")"
	for opt in BR2_PACKAGE_WPA_SUPPLICANT=y \
		BR2_PACKAGE_WPA_SUPPLICANT_NL80211=y \
		BR2_PACKAGE_WPA_SUPPLICANT_WEXT=y \
		BR2_PACKAGE_WPA_SUPPLICANT_CLI=y \
		BR2_PACKAGE_WPA_SUPPLICANT_PASSPHRASE=y \
		BR2_PACKAGE_LIBNL=y; do
		assert_contains "the build that ran had ${opt}" "${brconf}" "${opt}"
	done
	assert_contains "the control interface came with wpa_cli" "${brconf}" \
		"BR2_PACKAGE_WPA_SUPPLICANT_CTRL_IFACE=y"
	assert_contains "the build that ran had the global patch dir" "${brconf}" \
		'BR2_GLOBAL_PATCH_DIR="$(BR2_EXTERNAL_KOBO_LIBRA2_PATH)/patches"'
else
	skip "out/buildroot.config is missing; run ./build.sh rootfs"
fi

heading "the wpa_passphrase patch is where Buildroot will find it"

# Round 9d-2. wpa_supplicant 2.11 calls tcgetattr on stdin before reading a
# passphrase and treats the failure as fatal, so a pipe - the only way
# /usr/sbin/libra2-wifi ever hands it one - died with "tcgetattr: Not a tty"
# and every join from the page failed. The fix is upstream's own, backported.
assert_contains "defconfig sets the global patch dir" "${defconfig}" \
	'BR2_GLOBAL_PATCH_DIR="$(BR2_EXTERNAL_KOBO_LIBRA2_PATH)/patches"'

patch_dir="${REPO}/br2-external/patches/wpa_supplicant"
patch_file="${patch_dir}/0001-wpa_passphrase-Fix-reading-password-without-TTY.patch"
if [ -d "${REPO}/br2-external/patches" ]; then
	pass "br2-external/patches exists (Buildroot refuses to build without it)"
else
	fail "br2-external/patches is missing; every build stops on it"
fi
if [ -f "${patch_file}" ]; then
	pass "the patch is at br2-external/patches/wpa_supplicant/, where the package name puts it"
	patch_text="$(cat "${patch_file}")"
	assert_contains "it names the upstream commit it backports" "${patch_text}" \
		"e73a8f30868ea36f0f2159c95d9e3d9412d3b821"
	assert_contains "it names the commit that broke it" "${patch_text}" \
		"5102d7411f01"
	assert_contains "it patches the one file" "${patch_text}" \
		"a/wpa_supplicant/wpa_passphrase.c"
	assert_contains "the ENOTTY branch is the whole of the fix" "${patch_text}" \
		"if (errno == ENOTTY) {"
	assert_contains "and the restore is skipped with it" "${patch_text}" \
		"if (!notty &&"
else
	fail "no ${patch_file}"
fi

# Buildroot applies patches once, at .stamp_patched, and that stamp lives in a
# docker volume that outlives the checkout. Without this the patch lands
# nowhere on a tree that has already built the package, and the build says it
# succeeded with the old binary in the image.
brs="$(cat "${REPO}/scripts/in-container/build-rootfs.sh")"
assert_contains "the rootfs build checksums the patch set" "${brs}" \
	'_patch_stamp="${O}/.libra2-global-patches"'
assert_contains "and dircleans the package when it moves" "${brs}" \
	'make -C "${O}" "${_pkg}-dirclean"'

heading "round 67: wifi.log and boot.log are bounded"

# WHY HERE, in front of the artefact gate below: these two writers append to
# the card on every boot and grew forever until this round, and an assertion
# that only runs on a machine with a built rootfs would say nothing on the
# machine where the change is made.
#
# wifi.log is driven for real. S40 takes its layout from an installed
# /etc/libra2-linux/layout.conf, so pointing that at a temporary directory
# gives the real rotate() a real log to move; the switch is left absent, so
# start() returns having touched no radio.
s00_body="$(cat "${S00}")"
s40_body="$(cat "${S40}")"
assert_contains "S40 carries the bound the whole system uses" "${s40_body}" \
	"LOG_MAX_BYTES=262144"
assert_contains "and S00 carries the same one" "${s00_body}" "LOG_MAX_BYTES=262144"

# S00 cannot be run here - its start() mounts a vfat partition - so it gets the
# grep-shaped assertions this file uses elsewhere, on the three things that
# make a rotate a rotate: one generation by rename, the call in front of the
# lines this boot appends, and a failure that is a message rather than a fault.
assert_contains "boot.log is set aside rather than truncated" "${s00_body}" \
	'mv "${BOOT_LOG}" "${BOOT_LOG}.1"'
assert_contains "and it says so when it happens" "${s00_body}" "boot.log had reached"
assert_contains "start() calls it" "${s00_body}" "	rotate"
assert_contains "a card that will not take the rename is reported, not fatal" \
	"${s00_body}" "could not be set aside"

rot_root="$(mktemp -d)"
rot_conf=/etc/libra2-linux/layout.conf
if ! mkdir -p /etc/libra2-linux 2>/dev/null || [ -e "${rot_conf}" ]; then
	skip "cannot install a temporary /etc/libra2-linux/layout.conf here"
else
	sed -e "s#^LOG_MOUNTPOINT=.*#LOG_MOUNTPOINT=${rot_root}#" \
		"${REPO}/layout.conf" >"${rot_conf}"
	mkdir -p "${rot_root}/libra2-linux/log"
	wifilog="${rot_root}/libra2-linux/log/wifi.log"

	# Under the bound: appended to and left where it is. A rotation every
	# boot would be this round making the wear worse rather than better.
	printf 'a line from an earlier boot\n' >"${wifilog}"
	before="$(wc -c <"${wifilog}")"
	out="$(busybox sh "${S40}" start 2>&1)"
	status=$?
	assert_eq "S40 start exits 0 with a log to write" "0" "${status}"
	if [ -e "${wifilog}.1" ]; then
		fail "a wifi.log under the bound was rotated"
	else
		pass "a wifi.log under the bound is not touched"
	fi
	if [ "$(wc -c <"${wifilog}")" -gt "${before}" ]; then
		pass "and this boot's lines were appended to it"
	else
		fail "nothing was written to wifi.log at all"
	fi

	# At the bound, which is inclusive: moved whole, and the boot carries on.
	head -c 262144 /dev/zero | tr '\0' 'x' >"${wifilog}"
	printf 'THE-OLD-LOG\n' >>"${wifilog}"
	rm -f "${wifilog}.1"
	out="$(busybox sh "${S40}" start 2>&1)"
	status=$?
	assert_eq "S40 start still exits 0 when it rotates" "0" "${status}"
	assert_contains "and says what it set aside" "${out}" "wifi.log had reached"
	assert_file "wifi.log.1 is the file that filled up" "${wifilog}.1"
	if grep -q "THE-OLD-LOG" "${wifilog}.1" 2>/dev/null; then
		pass "with the bytes that were in wifi.log in it"
	else
		fail "wifi.log.1 is not the file that was set aside"
	fi
	if [ "$(wc -c <"${wifilog}")" -lt 262144 ]; then
		pass "and this boot's own lines are in a fresh wifi.log"
	else
		fail "wifi.log was not started again: $(wc -c <"${wifilog}") bytes"
	fi

	# One generation and no more: a second rotation replaces the first .1
	# rather than growing a chain of them on a card with no room for one.
	head -c 262144 /dev/zero | tr '\0' 'y' >"${wifilog}"
	busybox sh "${S40}" start >/dev/null 2>&1
	if [ -e "${wifilog}.2" ]; then
		fail "a second generation appeared"
	else
		pass "a second rotation replaces the first, one generation and no more"
	fi
	if grep -q "THE-OLD-LOG" "${wifilog}.1" 2>/dev/null; then
		fail "the older generation is still there, so .1 was not replaced"
	else
		pass "and .1 is the newer of the two"
	fi
	rm -f "${rot_conf}"
fi
rm -rf "${rot_root}"

heading "the binaries are in the image, static and ARM"

if [ ! -f "${OUT}/rootfs.tar" ]; then
	skip "out/rootfs.tar is missing; run ./build.sh rootfs"
	finish
	exit
fi

manifest="$(cat "${OUT}/rootfs-manifest.txt")"
# iw and wifi-listen are new in the deaf-radio round. Until the next
# ./build.sh rootfs they will be missing from an old out/rootfs.tar, and these
# two lines failing is the config contract working, not a broken suite.
for p in ./usr/sbin/wpa_supplicant ./usr/sbin/wpa_cli ./usr/sbin/wpa_passphrase \
	./usr/sbin/wifi ./usr/sbin/wifi-listen ./usr/sbin/iw \
	./etc/init.d/S40libra2-wifi \
	./usr/share/libra2-linux/wpa_supplicant.conf.example \
	./etc/default/dropbear; do
	assert_contains "rootfs contains ${p}" "${manifest}" " ${p}"
done

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
tar --extract --file "${OUT}/rootfs.tar" --directory "${work}" \
	./usr/sbin/wpa_supplicant ./usr/sbin/wpa_cli ./usr/sbin/wpa_passphrase \
	./usr/sbin/wifi ./etc/init.d/S40libra2-wifi ./bin/busybox \
	./usr/share/libra2-linux/wpa_supplicant.conf.example \
	./etc/default/dropbear 2>/dev/null

for b in usr/sbin/wpa_supplicant usr/sbin/wpa_cli usr/sbin/wpa_passphrase; do
	desc="$(file -b "${work}/${b}" 2>/dev/null || echo missing)"
	assert_contains "${b} is ARM" "${desc}" "ARM"
	assert_contains "${b} is statically linked" "${desc}" "statically linked"
done

# The helper is a script, so what matters is that it is executable.
mode="$(awk '$NF == "./usr/sbin/wifi" {print $1}' <<<"${manifest}")"
assert_eq "wifi helper is mode 0755 in the image" "-rwxr-xr-x" "${mode}"
mode="$(awk '$NF == "./etc/init.d/S40libra2-wifi" {print $1}' <<<"${manifest}")"
assert_eq "S40libra2-wifi is mode 0755 in the image" "-rwxr-xr-x" "${mode}"

heading "both driver back ends are compiled in, not just configured"

wpa_strings="$(strings "${work}/usr/sbin/wpa_supplicant" 2>/dev/null || true)"
if grep -qx "nl80211" <<<"${wpa_strings}"; then
	pass "the binary registers the nl80211 driver"
else
	fail "no nl80211 driver in the built wpa_supplicant"
fi
if grep -qx "wext" <<<"${wpa_strings}"; then
	pass "the binary registers the wext driver"
else
	fail "no wext driver in the built wpa_supplicant"
fi
# The configured driver string has to be one wpa_supplicant will accept, or
# S40 spends every boot failing and retrying.
for d in $(printf '%s\n' "${WIFI_WPA_DRIVER}" | tr ',' ' '); do
	if grep -qx "${d}" <<<"${wpa_strings}"; then
		pass "WIFI_WPA_DRIVER names a driver in the binary: ${d}"
	else
		fail "WIFI_WPA_DRIVER names ${d}, which this binary does not have"
	fi
done

heading "the built wpa_passphrase reads a passphrase off a pipe"

# The proof that the patch above is in the shipped binary and not only in the
# repository. The binary is ARM, so it runs under qemu-arm-static, which is in
# the build container for exactly this class of check (docker/Dockerfile).
#
# Piped with no trailing newline is what /usr/sbin/libra2-wifi does:
#   block="$(printf '%s' "${pass}" | "${PASSPHRASE_TOOL}" "${ssid}" 2>&1)"
# and the sed below is that helper's own, anchored to a line that does not
# start with a # so that the commented "#psk=" carrying the plain words is
# skipped. Both forms are run and their PSKs compared, so a pipe that produced
# some other answer would fail here rather than at a password sheet.
wpa_pass_bin="${work}/usr/sbin/wpa_passphrase"
wpa_pass_ssid="Some Network"
wpa_pass_words="correcthorse"
psk_of() {
	printf '%s\n' "$1" |
		sed -n 's/^[[:blank:]]*psk=\([0-9a-f]*\)[[:blank:]]*$/\1/p' | head -n 1
}
if [ ! -f "${wpa_pass_bin}" ]; then
	fail "no usr/sbin/wpa_passphrase came out of the image"
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	skip "running wpa_passphrase (no qemu-arm-static on this machine)"
else
	# Not chmod'd here on purpose: the image installs it 0755 and tar keeps
	# that, so a binary this cannot execute is a packaging bug to see rather
	# than one to paper over.
	mode="$(awk '$NF == "./usr/sbin/wpa_passphrase" {print $1}' <<<"${manifest}")"
	assert_eq "wpa_passphrase is mode 0755 in the image" "-rwxr-xr-x" "${mode}"
	piped="$(printf '%s' "${wpa_pass_words}" |
		qemu-arm-static "${wpa_pass_bin}" "${wpa_pass_ssid}" 2>&1)"
	piped_status=$?
	argv_out="$(qemu-arm-static "${wpa_pass_bin}" "${wpa_pass_ssid}" \
		"${wpa_pass_words}" 2>&1)"

	assert_eq "a piped passphrase exits 0" "0" "${piped_status}"
	assert_not_contains "the pipe is not refused as a terminal" "${piped}" \
		"Not a tty"
	assert_not_contains "and nothing complains about tcgetattr" "${piped}" \
		"tcgetattr"
	piped_psk="$(psk_of "${piped}")"
	argv_psk="$(psk_of "${argv_out}")"
	if [ "${#piped_psk}" -eq 64 ]; then
		pass "the piped run produced a 64 character PSK"
	else
		fail "the piped run produced no PSK. It said: ${piped}"
	fi
	assert_eq "the pipe and the argv form agree on the PSK" \
		"${argv_psk}" "${piped_psk}"
	assert_contains "the block carries the SSID it was given" "${piped}" \
		"ssid=\"${wpa_pass_ssid}\""
fi

heading "busybox covers the rest of the WiFi path"

applets="$(strings "${work}/bin/busybox" || true)"
for a in udhcpc usleep killall ifconfig rmmod cmp; do
	assert_contains "busybox provides ${a}" "${applets}" "${a}"
done
assert_contains "the DHCP script udhcpc needs is in the image" "${manifest}" \
	" ./usr/share/udhcpc/default.script"

heading "S40 does nothing at all unless somebody asked for WiFi"

s40="$(cat "${S40}")"
assert_contains "the config path is built from layout.conf" "${s40}" \
	'WIFI_DIR="${LOG_MOUNTPOINT}/${LOG_SUBDIR}/${WIFI_CONF_SUBDIR}"'
assert_contains "the config file is wpa_supplicant.conf" "${s40}" \
	'WPA_CONF="${WIFI_DIR}/wpa_supplicant.conf"'
# Round 9d put a switch in front of the config rule. The four rows of the
# table in docs/apps.md section 11, and the reason the fourth is not simply
# "absent means off": a card with a hand-placed config has turned WiFi on since
# round 2a, and an upgrade that switched somebody's radio off would be a
# regression dressed as a feature.
assert_contains "the switch is built from layout.conf too" "${s40}" \
	'WIFI_SWITCH="${WIFI_DIR}/${WIFI_SWITCH_NAME}"'

# The guard: the first thing start() does is read the switch, and the whole
# body is skipped unless the switch or the config says to carry on.
start_body="$(awk '/^start\(\) \{/{f=1} f{print} /^\}/{if(f)exit}' <<<"${s40}")"
if [ -z "${start_body}" ]; then
	fail "could not find start() in S40libra2-wifi"
else
	first="$(grep -vE '^[[:space:]]*(#|$|rotate)' <<<"${start_body}" | sed -n 2p)"
	assert_contains "the switch is the first thing start() reads" \
		"${first}" 'case "$(switch_state)" in'
	assert_contains "an off switch touches nothing" "${start_body}" \
		"the WiFi switch is off, leaving the radio alone"
	assert_contains "a switch that is neither word is read as off" "${start_body}" \
		"says neither on nor off"
	assert_contains "with no switch, the round-2a config rule still applies" \
		"${start_body}" 'no switch file, and ${WPA_CONF} is there'
	assert_contains "and it says so rather than failing silently" "${start_body}" \
		"leaving the radio alone"
	# No path out of start() may be non-zero: rcS runs it directly, and a
	# non-zero init script is how a boot ends up half done with no console.
	if grep -qE '^[[:space:]]*return 1$' <<<"${start_body}"; then
		fail "start() can return non-zero and stop the boot sequence"
	else
		pass "start() always returns success, whatever the radio does"
	fi
fi
assert_not_contains "S40 does not set -e" "${s40}" "set -e"

heading "the module load is the tolerant one, in the stock order"

assert_contains "modprobe first" "${s40}" "modprobe \"\${m}\""
assert_contains "insmod by path second" "${s40}" 'insmod "${path}"'
# shellcheck disable=SC2016  # matching literal script text
assert_contains "a 0-byte file is a builtin, not a failure" "${s40}" '! -s "${path}"'
assert_contains "and it says so" "${s40}" "0-byte stub"
assert_contains "it looks where Kobo keeps modules" "${s40}" "WIFI_STOCK_MODULE_DIR"
assert_contains "and where depmod looks" "${s40}" '/lib/modules/$(uname -r)'
assert_contains "the modules come from layout.conf, in order" "${s40}" \
	'for m in ${WIFI_MODULE_SET}'
assert_contains "unload is the same list reversed" "${s40}" 'for m in ${rev}'

heading "the module set matches the kernel that is running"

# Round 2c moved the appliance to mainline 7.1.10, where the vendor pair does
# not exist: 8723ds.ko is a prebuilt Realtek blob with vermagic
# 4.1.15-00868-g58a2758be07, and out/p1-mainline.ext4 carries no
# /drivers/mx6sll-ntx at all. Before this key existed, S40 on the mainline
# image found neither module and never brought wlan0 up. DEVIATIONS item 217.
for v in WIFI_MODULES_MAINLINE WIFI_STOCK_KERNEL_PREFIX; do
	if [ -n "${!v:-}" ]; then
		pass "layout.conf defines ${v}=${!v}"
	else
		fail "layout.conf does not define ${v}"
	fi
done
assert_eq "mainline drives this radio with rtw88, one module" \
	"rtw88_8723ds" "${WIFI_MODULES_MAINLINE}"
assert_eq "the stock kernel is told apart by its version prefix" \
	"4.1.15" "${WIFI_STOCK_KERNEL_PREFIX}"

helper="$(cat "${HELPER}")"
for f in "${s40}" "${helper}"; do
	assert_contains "the module set is chosen from uname -r" "${f}" \
		'case "$(uname -r)" in'
	assert_contains "stock kernel gets the vendor pair" "${f}" \
		'WIFI_MODULE_SET="${WIFI_MODULES}"'
	assert_contains "anything else gets rtw88" "${f}" \
		'WIFI_MODULE_SET="${WIFI_MODULES_MAINLINE}"'
done

heading "every wait is bounded and nothing blocks the boot"

assert_contains "the interface wait is bounded" "${s40}" "WIFI_IFACE_WAIT_SECONDS"
assert_contains "the lease wait is bounded" "${s40}" "WIFI_DHCP_WAIT_SECONDS"
assert_contains "the lease wait runs in the background" "${s40}" "log_address_when_up &"
assert_contains "a failure still continues the boot" "${s40}" \
	"continuing to boot without WiFi"
assert_contains "and says the lifeline is untouched" "${s40}" \
	"USB gadget ethernet is unaffected"

# Round 22: udhcpc is run with -f and backgrounded by the shell, which is the
# form that cannot hold up rcS AND gives the script a pid it can trust. -b used
# to do the first half and defeated the second: it forks, so the pid the shell
# was holding was not the client's, and the pidfile that was meant to say so
# was never written at all (see the heading below).
assert_contains "wpa_supplicant is backgrounded" "${s40}" "wpa_supplicant -B"
assert_contains "udhcpc is run in the foreground" "${s40}" "udhcpc -f"
assert_not_contains "and never forks itself into the background" "${s40}" "udhcpc -b"
assert_contains "with the shell backgrounding it instead" "${s40}" \
	'-p "${DHCP_PIDFILE}" </dev/null >/dev/null 2>&1 &'
assert_contains "wpa_supplicant gets the config" "${s40}" '-c "${WPA_CONF}"'
assert_contains "wpa_supplicant gets the configured driver" "${s40}" \
	'-D "${WIFI_WPA_DRIVER}"'
assert_contains "the control socket path is pinned for wpa_cli" "${s40}" \
	'-C "${WIFI_CTRL_DIR}"'

heading "round 22: one DHCP client on the radio, and it is the one in the pidfile"

# The same three questions tests/86b-usbnet-dhcpd.sh asks of S30, asked here
# because DEVIATIONS 415 named this script while it was fixing that one: "the
# same blind guard is in S40libra2-wifi, which starts udhcpc -p
# ${DHCP_PIDFILE}; -p goes through the same write_pidfile and writes the same
# nothing. Wifi has not been seen stacking clients, because its stop runs
# before its start and still has a killall of its own, but the guard is exactly
# as blind. It is named here and left for a wifi round." This is that round.
#
# A udhcpc serving some other interface is not this script's to stop, and the
# killall that used to be in stop() would have taken it with it.
assert_not_contains "no killall of udhcpc is left in the script" "${s40}" \
	"killall -q udhcpc"
assert_contains "the stop is by the pid in the pidfile" "${s40}" \
	'kill "${dhcp_old}"'
assert_contains "and it waits for the client to go before starting another" \
	"${s40}" 'pid_running "${dhcp_old}" || break'
assert_contains "a process that has gone but not been reaped is not running" \
	"${s40}" '[ "${pid_state}" != "Z" ]'
assert_contains "the script writes the pidfile itself, from the shell's own pid" \
	"${s40}" 'printf '"'"'%s\n'"'"' "${dhcp_pid}" >"${DHCP_PIDFILE}"'
assert_contains "and says why the pidfile has to be its own" "${s40}" \
	"CONFIG_FEATURE_PIDFILE is not set"
# Every bring-up replaces the client it finds rather than stepping over it,
# which is what makes "one client on this radio" true after a resume.
assert_contains "a bring-up stops the client it finds first" "${s40}" \
	"start_dhcp() {"$'\n'"	stop_dhcp"
# wpa_supplicant is NOT busybox: -P is its own and it really writes the file,
# so its killall stays where it is and this says so rather than leaving the
# asymmetry to look like an oversight.
assert_contains "wpa_supplicant keeps its own sweep, because -P really writes" \
	"${s40}" "killall -q wpa_supplicant"

heading "it survives being run on the stock system before a flash"

# The stock Kobo rootfs has no /run: it has /var/run, mounted tmpfs by its own
# rcS. Measured from the backup image. A pidfile written into a directory that
# does not exist is a wpa_supplicant that will not start, and the pre-flash
# live test is exactly where that would bite.
assert_contains "the run directory is chosen at run time" "${s40}" "if [ -d /run ]; then"
assert_contains "with /var/run as the fallback" "${s40}" "RUN_DIR=/var/run"
assert_contains "and the pidfiles follow it" "${s40}" \
	'WPA_PIDFILE="${RUN_DIR}/wpa_supplicant'

heading "the address goes to the log, and nowhere near the panel"

# Round 6c. S40 used to draw "wifi: <ip>" on the panel with fbink, and it had
# to wait on SPLASH_DONE_MARKER first so the splash's fbink -c could not wipe
# it. Both are gone with the splash: fbink writes in the framebuffer's NATIVE
# landscape orientation, the launcher renders portrait and rotates in
# software, so ANY boot-time draw is a sideways frame flashing up before the
# UI - which is what the owner saw and read as a broken device.
#
# The information is not lost, it moved: the address still goes to the log
# through say(), `wifi status` still prints it over USB, and the USB lifeline
# address now has a permanent home on the launcher's About screen.
assert_contains "the address is logged" "${s40}" 'say "${WIFI_IFACE} is ${ip}"'
# Comments stripped throughout: S40 explains this rule in prose, and the prose
# must not be read as the thing it forbids.
# shellcheck disable=SC2001  # a regex sed handles and bash expansion does not
s40_code="$(sed 's/#.*//' <<<"${s40}")"
assert_not_contains "S40 never calls fbink" "${s40_code}" "fbink"
assert_not_contains "and waits on no splash marker" "${s40_code}" "SPLASH_DONE_MARKER"
assert_not_contains "the retired screen row is gone with it" "${s40_code}" "WIFI_SPLASH_ROW"

heading "the splash is retired, in the tree and in layout.conf"

assert_refuses "S99libra2-splash is not in the overlay" \
	test -e "${OVERLAY}/etc/init.d/S99libra2-splash"
layout="$(cat "${REPO}/layout.conf")"
# Named in the prose that explains the retirement, so the assertion is on the
# SETTING, not on the word.
assert_not_contains "layout.conf no longer defines the marker" "${layout}" \
	"SPLASH_DONE_MARKER="
assert_not_contains "nor the screen row the line used" "${layout}" "WIFI_SPLASH_ROW="

heading "the template ships and says the awkward parts out loud"

assert_file "the template is in the overlay" "${TEMPLATE}"
template="$(cat "${TEMPLATE}" 2>/dev/null || true)"
assert_contains "it says the password is in plain text" "${template}" "PLAIN TEXT"
assert_contains "it says who can read it" "${template}" \
	"anyone holding the device can read"
assert_contains "it names the file to create" "${template}" \
	"cp wpa_supplicant.conf.example wpa_supplicant.conf"
assert_contains "it shows wpa_passphrase" "${template}" \
	"wpa_passphrase 'My Network' 'my password'"
assert_contains "it is honest that hashing is not encryption" "${template}" \
	"That is not encryption"
assert_contains "it warns SSH is now on WiFi" "${template}" \
	"SSH IS NOW REACHABLE OVER WIFI"
assert_contains "it points at the authorized_keys drop-in" "${template}" \
	"authorized_keys"
assert_contains "it points at the dropbear toggle" "${template}" \
	"/etc/default/dropbear"
assert_contains "it says what this build supports" "${template}" "WPA-PSK"
assert_contains "and what it does not" "${template}" "no WPA3/SAE"
assert_contains "it carries a usable network block" "${template}" "key_mgmt=WPA-PSK"

# The copy in the image has to be the same file, or the device shows different
# instructions from the ones in the repository.
if cmp -s "${TEMPLATE}" "${work}/usr/share/libra2-linux/wpa_supplicant.conf.example"; then
	pass "the template in the image matches the one in the overlay"
else
	fail "the template in the image has drifted from the overlay"
fi

heading "S00 puts the template on the FAT partition"

s00="$(cat "${S00}")"
assert_contains "S00 knows the WiFi directory" "${s00}" \
	'WIFI_DIR="${DROPIN_DIR}/${WIFI_CONF_SUBDIR}"'
assert_contains "S00 knows where the shipped template is" "${s00}" \
	"WIFI_TEMPLATE=/usr/share/libra2-linux/wpa_supplicant.conf.example"
assert_contains "S00 creates the directory" "${s00}" 'mkdir -p "${WIFI_DIR}"'
assert_contains "S00 writes the example" "${s00}" \
	'dest="${WIFI_DIR}/wpa_supplicant.conf.example"'
assert_contains "S00 calls it from start()" "${s00}" "	install_wifi_template"
# It refreshes a changed template but does not rewrite the card every boot.
assert_contains "it only writes when the template has changed" "${s00}" \
	'cmp -s "${WIFI_TEMPLATE}" "${dest}"'
# The user's own config is never touched.
assert_not_contains "S00 never writes wpa_supplicant.conf itself" "${s00}" \
	'/wpa_supplicant.conf"'

heading "the wifi helper"

helper="$(cat "${HELPER}")"
for verb in "up)" "down)" "status)" "scan)"; do
	assert_contains "wifi handles ${verb%)}" "${helper}" "${verb}"
done
# Round 9d: up and down go through libra2-wifi rather than straight at the
# init script. Calling the init script directly would do nothing at all on a
# device whose switch says off, and the only sign would be a status line.
assert_contains "up is the helper, not a second implementation" "${helper}" \
	'"${HELPER}" on'
assert_contains "down is the helper too" "${helper}" '"${HELPER}" off'
assert_eq "and that is libra2-wifi" "HELPER=/usr/sbin/libra2-wifi" \
	"$(grep -m1 '^HELPER=' <<<"${helper}")"
assert_contains "the usage points at the verbs the page uses" "${helper}" \
	"libra2-wifi join"
assert_contains "scan asks wpa_cli to scan" "${helper}" "wpa scan"
assert_contains "scan reads the results back" "${helper}" "wpa scan_results"
assert_contains "status reports the association state" "${helper}" "wpa_state="
assert_contains "status reports the address" "${helper}" "iface_ipv4"
assert_contains "wpa_cli is pointed at the pinned socket" "${helper}" \
	'-p "${WIFI_CTRL_DIR}"'
assert_contains "up without a config explains what to do" "${helper}" "no_config"

heading "wifi-listen, the deaf-radio instrument"

# Round 2c section 16 read "CCA = (0, 0, 0)" as proof the baseband had never
# seen energy. rtw88's own code says those counters cannot move in the state
# they were sampled in: rtw_watch_dog_work() returns early while a scan is in
# flight, and an idle interface takes the whole device into idle power save,
# where rtw_enter_ips() calls rtw_core_stop() and the watchdog is cancelled.
# Monitor mode is the only interface type that holds the hardware active
# (net/mac80211/iface.c: __ieee80211_recalc_idle counts local->monitors), and
# monitor mode needs iw. See DEVIATIONS items 218 and 219.
assert_contains "defconfig ships iw" "${defconfig}" "BR2_PACKAGE_IW=y"
if [ -n "${brconf:-}" ]; then
	assert_contains "the build that ran had BR2_PACKAGE_IW=y" "${brconf}" \
		"BR2_PACKAGE_IW=y"
fi

listen="$(cat "${OVERLAY}/usr/sbin/wifi-listen")"
assert_contains "it refuses to pretend without iw" "${listen}" "require iw"
assert_contains "it puts the interface into monitor mode" "${listen}" \
	'iw dev "${WIFI_IFACE}" set type monitor'
assert_contains "it sweeps more than one channel" "${listen}" \
	'for ch in ${CHANNELS}'
assert_eq "the channels are the three non-overlapping ones" "1 6 11" \
	"$(sed -n 's/^CHANNELS="\(.*\)"$/\1/p' <<<"${listen}")"
assert_contains "the primary measurement is frames, not debugfs" "${listen}" \
	"statistics/rx_packets"
assert_contains "and the SDIO host interrupt is sampled alongside it" "${listen}" \
	"host_irq_count"
assert_contains "it puts the interface back" "${listen}" \
	'iw dev "${WIFI_IFACE}" set type managed'
# The whole point is that a zero is only meaningful in the right state, so the
# script has to say which reading it just took rather than printing a number.
assert_contains "it distinguishes deaf from undelivered" "${listen}" \
	"in-band SDIO"
assert_not_contains "wifi-listen does not set -e" "${listen}" "set -e"

heading "S40 runs after the USB lifeline"

# rcS runs /etc/init.d/S??* in filename order, so this is the boot order.
order="$(find "${OVERLAY}/etc/init.d" -maxdepth 1 -name 'S*' -printf '%f\n' | sort)"
expected="S00libra2-logs
S30libra2-usbnet
S40libra2-wifi
S45libra2-power"
assert_eq "the init scripts are in the intended order" "${expected}" "${order}"

heading "dropbear posture is documented where it will be read"

assert_file "the dropbear defaults file ships" "${DROPBEAR_DEFAULTS}"
dbd="$(cat "${DROPBEAR_DEFAULTS}" 2>/dev/null || true)"
assert_contains "the toggle is commented out by default" "${dbd}" '#DROPBEAR_ARGS="-g"'
assert_contains "it says what -g does" "${dbd}" "disables password logins for root"
# -w disallows root logins entirely, keys included, and root is the only
# account here. Anyone reaching for it must meet this warning first.
assert_contains "it warns against -w" "${dbd}" "Not -w"
assert_contains "and says why" "${dbd}" "lock you out"
assert_contains "the steps are in order" "${dbd}" "authorized_keys"

assert_contains "README links the maintenance guide" "$(cat "${REPO}/README.md")" "docs/device-maintenance.md"
readme="$(cat "${REPO}/docs/device-maintenance.md")"
assert_contains "maintenance guide mentions the WiFi config location" "${readme}" \
	"libra2-linux/wifi/wpa_supplicant.conf"
assert_contains "maintenance guide mentions the SSH posture change" "${readme}" \
	"/etc/default/dropbear"

heading "the no-op path, run for real rather than grepped"

# Grepping a guard proves the text is there, not that the script behaves. This
# runs S40 and the helper under busybox with a layout.conf pointing at an empty
# temporary directory, so the config genuinely is absent. Only the no-config
# path is executed: the configured one would insmod and associate, which is the
# field test's job, not a test suite's.
fake_root="$(mktemp -d)"
installed_conf=/etc/libra2-linux/layout.conf
if ! mkdir -p /etc/libra2-linux 2>/dev/null || [ -e "${installed_conf}" ]; then
	skip "cannot install a temporary /etc/libra2-linux/layout.conf here"
else
	sed -e "s#^LOG_MOUNTPOINT=.*#LOG_MOUNTPOINT=${fake_root}#" \
		-e "s#^WIFI_IFACE_WAIT_SECONDS=.*#WIFI_IFACE_WAIT_SECONDS=1#" \
		"${REPO}/layout.conf" >"${installed_conf}"

	out="$(busybox sh "${S40}" start 2>&1)"
	status=$?
	assert_eq "S40 start exits 0 when there is no switch and no config" "0" "${status}"
	assert_contains "it says it is leaving the radio alone" "${out}" \
		"leaving the radio alone"
	assert_contains "it names the file it is looking for" "${out}" \
		"${fake_root}/libra2-linux/wifi/wpa_supplicant.conf"
	assert_not_contains "it never reached the modules" "${out}" "insmod"
	assert_not_contains "it never reached wpa_supplicant" "${out}" "wpa_supplicant started"

	# The switch off is the same silence, for a different reason, and it
	# holds even when a config is sitting right there.
	mkdir -p "${fake_root}/libra2-linux/wifi"
	printf 'ctrl_interface=/var/run/wpa_supplicant\nupdate_config=1\n' \
		>"${fake_root}/libra2-linux/wifi/wpa_supplicant.conf"
	printf 'off\n' >"${fake_root}/libra2-linux/wifi/switch"
	out="$(busybox sh "${S40}" start 2>&1)"
	status=$?
	assert_eq "S40 start exits 0 with the switch off" "0" "${status}"
	assert_contains "and says the switch is why" "${out}" "the WiFi switch is off"
	assert_not_contains "it never reached the modules" "${out}" "insmod"

	# A file that is neither word is reported, read as off, and left alone.
	printf 'maybe\n' >"${fake_root}/libra2-linux/wifi/switch"
	out="$(busybox sh "${S40}" start 2>&1)"
	assert_contains "an unreadable switch is read as off" "${out}" \
		"says neither on nor off"
	assert_eq "and is not rewritten" "maybe" \
		"$(cat "${fake_root}/libra2-linux/wifi/switch")"

	# The switch ON, on a device that has never joined anything: the config
	# has to be written before wpa_supplicant can be started with it, and it
	# has to carry update_config=1 or every network the page joins is
	# forgotten the moment it is joined.
	rm -f "${fake_root}/libra2-linux/wifi/wpa_supplicant.conf"
	printf 'on\n' >"${fake_root}/libra2-linux/wifi/switch"
	out="$(busybox sh "${S40}" start 2>&1)"
	status=$?
	assert_eq "S40 start still exits 0 with the switch on and no radio here" \
		"0" "${status}"
	assert_file "it wrote a first config" \
		"${fake_root}/libra2-linux/wifi/wpa_supplicant.conf"
	firstconf="$(cat "${fake_root}/libra2-linux/wifi/wpa_supplicant.conf")"
	assert_contains "with update_config=1, so save_config can write it" \
		"${firstconf}" "update_config=1"
	assert_contains "and the control socket the helper looks for" \
		"${firstconf}" "ctrl_interface=${WIFI_CTRL_DIR}"
	if [ -e "${fake_root}/libra2-linux/wifi/wpa_supplicant.conf.new" ]; then
		fail "the temporary config was left behind"
	else
		pass "no half written config left behind"
	fi
	# Back to a card with nothing of ours on it, which is what the helper
	# assertions below are about.
	rm -f "${fake_root}/libra2-linux/wifi/switch" \
		"${fake_root}/libra2-linux/wifi/wpa_supplicant.conf"

	out="$(busybox sh "${HELPER}" 2>&1)"
	status=$?
	assert_eq "wifi with no argument exits non-zero" "1" "${status}"
	assert_contains "and prints the usage" "${out}" "usage: wifi"

	out="$(busybox sh "${HELPER}" up 2>&1)"
	status=$?
	assert_eq "wifi up with no config exits non-zero" "1" "${status}"
	assert_contains "and says which file is missing" "${out}" \
		"there is no ${fake_root}/libra2-linux/wifi/wpa_supplicant.conf"
	assert_contains "and how to make one" "${out}" "wpa_passphrase"

	out="$(busybox sh "${HELPER}" status 2>&1)"
	assert_contains "wifi status reports the interface" "${out}" "interface:  wlan0"
	assert_contains "wifi status reports the missing config" "${out}" "config:     absent"
	assert_contains "wifi status reports no supplicant" "${out}" \
		"supplicant: not running"

	rm -f "${installed_conf}"
fi
rm -rf "${fake_root}"

# Lease-hook behavior runs independently in 45d-network-freshness.sh, even
# when no rootfs artifact exists.

heading "the new files reach the image"

# These two are new in round 9d and an out/rootfs.tar built before it has
# neither. That is not a failure, it is a build that has not been run yet, and
# saying which command fixes it is more use than a red line.
for p in ./usr/sbin/libra2-wifi ./usr/share/udhcpc/default.script.d/50libra2-network-up; do
	if grep -qF " ${p}" <<<"${manifest}"; then
		pass "rootfs contains ${p}"
	else
		skip "${p} is not in this out/rootfs.tar; run ./build.sh rootfs"
	fi
done
if grep -qx "ntpd" <<<"${applets}"; then
	pass "busybox in the image provides ntpd"
else
	skip "this busybox has no ntpd applet yet; run ./build.sh rootfs"
fi

heading "the image still has room"

img="${OUT}/rootfs.ext4"
if [ ! -f "${img}" ]; then
	skip "out/rootfs.ext4 is missing; run ./mkrootfs.sh"
else
	sb="$(dumpe2fs -h "${img}" 2>/dev/null)"
	total="$(sed -n 's/^Block count:[[:space:]]*//p' <<<"${sb}")"
	free="$(sed -n 's/^Free blocks:[[:space:]]*//p' <<<"${sb}")"
	bs="$(sed -n 's/^Block size:[[:space:]]*//p' <<<"${sb}")"
	used_mib=$(((total - free) * bs / 1048576))
	total_mib=$((total * bs / 1048576))
	printf '          %s MiB used of %s MiB\n' "${used_mib}" "${total_mib}"
	if [ "${used_mib}" -lt "${ROOTFS_SIZE_MIB}" ]; then
		pass "the image fits ROOTFS_SIZE_MIB with ${free} blocks free"
	else
		fail "the image does not fit ROOTFS_SIZE_MIB"
	fi
	# Adding wpa_supplicant should not have eaten the headroom either.
	if [ "$((free * bs / 1048576))" -gt 32 ]; then
		pass "more than 32 MiB of headroom remains"
	else
		fail "less than 32 MiB of headroom remains; the partition is 256 MiB"
	fi
fi

finish

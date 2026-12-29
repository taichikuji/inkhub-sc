#!/usr/bin/env bash
#
# What Buildroot actually produced. The rootfs is the round-1 deliverable, so
# these assertions are about the things a boot depends on being there.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

heading "rootfs tarball"

assert_file "out/rootfs.tar exists" "${OUT}/rootfs.tar"
assert_file "out/rootfs-manifest.txt exists" "${OUT}/rootfs-manifest.txt"
[ -f "${OUT}/rootfs.tar" ] || {
	finish
	exit
}

manifest="$(cat "${OUT}/rootfs-manifest.txt")"

for p in \
	./bin/busybox \
	./usr/bin/fbink \
	./usr/sbin/dropbear \
	./usr/bin/rsync \
	./usr/sbin/wpa_supplicant \
	./usr/sbin/wpa_cli \
	./usr/sbin/wpa_passphrase \
	./usr/sbin/wifi \
	./usr/sbin/libra2-mdns \
	./usr/sbin/libra2-resolve \
	./usr/sbin/avahi-daemon \
	./usr/bin/avahi-resolve \
	./usr/sbin/pm \
	./usr/sbin/battery \
	./usr/sbin/libra2-powerd \
	./etc/init.d/S00libra2-logs \
	./etc/init.d/S30libra2-usbnet \
	./etc/init.d/S40libra2-wifi \
	./etc/init.d/S45libra2-power \
	./etc/init.d/S50dropbear \
	./etc/libra2-linux/layout.conf \
	./etc/libra2-linux/modules-provenance \
	./etc/libra2-linux-release \
	./etc/default/syslogd \
	./etc/default/dropbear \
	./usr/share/libra2-linux/wpa_supplicant.conf.example \
	./usr/share/libra2-linux/power.conf.example \
	./etc/udhcpd.usb0.conf \
	./mnt/onboard/; do
	assert_contains "rootfs contains ${p}" "${manifest}" " ${p}"
done

heading "init scripts are executable in the image"

while read -r mode _ _ _ _ _ path; do
	case "${path}" in
	./etc/init.d/S*libra2-*)
		case "${mode}" in
		-rwxr-xr-x) pass "mode ${mode} ${path}" ;;
		*) fail "mode ${mode} ${path}: not 0755" ;;
		esac
		;;
	esac
done <<<"${manifest}"

heading "binaries are static ARM"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
tar --extract --file "${OUT}/rootfs.tar" --directory "${work}" \
	./bin/busybox ./usr/bin/fbink ./usr/sbin/dropbear \
	./usr/sbin/wpa_supplicant ./usr/sbin/libra2-powerd \
	./etc/libra2-linux-release ./etc/libra2-linux/layout.conf \
	./etc/libra2-linux/modules-provenance ./etc/default/syslogd \
	./etc/init.d/S30libra2-usbnet 2>/dev/null

for b in bin/busybox usr/bin/fbink usr/sbin/dropbear usr/sbin/wpa_supplicant \
	usr/sbin/libra2-powerd; do
	desc="$(file -b "${work}/${b}" 2>/dev/null || echo missing)"
	assert_contains "${b} is ARM" "${desc}" "ARM"
	assert_contains "${b} is statically linked" "${desc}" "statically linked"
done

heading "busybox has the applets the init scripts and the installer call"

# The rootfs is static-only, so kmod is unavailable and busybox has to cover
# module handling. See DEVIATIONS.md.
applets="$(strings "${work}/bin/busybox" || true)"
for a in depmod modprobe insmod lsmod rmmod mountpoint ifconfig logger syslogd \
	sha256sum blockdev dd sync fuser switch_root udhcpc udhcpd usleep killall cmp; do
	assert_contains "busybox provides ${a}" "${applets}" "${a}"
done

heading "release and layout are baked in"

release="$(cat "${work}/etc/libra2-linux-release")"
assert_contains "release names a version" "${release}" "LIBRA2_LINUX_VERSION="
assert_contains "release names a build date" "${release}" "LIBRA2_LINUX_BUILD_DATE="
assert_contains "release names the Buildroot version" "${release}" "LIBRA2_LINUX_BUILDROOT="

version_in_repo="$(tr -d '\n' <"${REPO}/VERSION")"
assert_contains "release matches VERSION" "${release}" "\"${version_in_repo}\""

# The copy in the image must be byte identical to the repository's, or the
# device and the installer would be working from different numbers.
if cmp -s "${REPO}/layout.conf" "${work}/etc/libra2-linux/layout.conf"; then
	pass "/etc/libra2-linux/layout.conf matches the repository's layout.conf"
else
	fail "/etc/libra2-linux/layout.conf has drifted from layout.conf"
fi

heading "the USB gadget script does not assume our own kernel"

usbnet="$(cat "${work}/etc/init.d/S30libra2-usbnet")"
assert_contains "tries g_ether" "${usbnet}" "modprobe g_ether"
assert_contains "falls back to a configfs gadget" "${usbnet}" "usb_gadget"
assert_contains "runs depmod when modules.dep is absent" "${usbnet}" "depmod -a"
assert_contains "reads the address from layout.conf" "${usbnet}" "USB_NET_ADDR"

# The stock modules all carry an empty "depends=", so modprobe cannot follow a
# dependency chain that is not recorded. The explicit insmod order is what is
# actually expected to work.
assert_contains "loads the gadget stack by hand" "${usbnet}" "try_insmod_chain"
chain="$(sed -n 's/^GADGET_CHAIN="\(.*\)"$/\1/p' <<<"${usbnet}")"
assert_eq "the chain is in dependency order" \
	"configfs libcomposite u_ether usb_f_ecm usb_f_ecm_subset usb_f_rndis g_ether" \
	"${chain}"
assert_contains "looks in Kobo's own module directory too" "${usbnet}" \
	"/drivers/mx6sll-ntx/usb/gadget"

# Everything except g_ether is builtin on the stock kernel, and Kobo ships
# 0-byte placeholder .ko files for the builtin ones. insmod on those fails.
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "recognises a 0-byte stub as a builtin" "${usbnet}" '! -s "${path}"'
assert_contains "and says so rather than reporting a failure" "${usbnet}" "0-byte stub"

heading "the gadget script never hangs or fails the boot"

# A device stuck in an init script has no console to say so, so every path out
# of this script has to reach the end of the boot.
assert_contains "the wait is bounded" "${usbnet}" "WAIT_SECONDS"
assert_contains "gadget failure still continues the boot" "${usbnet}" \
	"continuing to boot anyway"
# Only start() matters: the helpers return non-zero as ordinary control flow
# and their callers consume it. start() is what rcS runs.
start_body="$(awk '/^start\(\) \{/{f=1} f{print} /^\}/{if(f)exit}' <<<"${usbnet}")"
if [ -z "${start_body}" ]; then
	fail "could not find start() in the script"
elif grep -qE '^[[:space:]]*return 1$' <<<"${start_body}"; then
	fail "start() can return non-zero and stop the boot sequence"
else
	pass "start() always returns success, whatever happens to the gadget"
fi

heading "syslog is pointed at the FAT partition"

# shellcheck source=/dev/null
. "${REPO}/layout.conf"

# SOURCED, NOT GREPPED, since round 13. The file used to name the card
# outright; it now derives the path from layout.conf and switches to RAM while
# a computer has the card (docs/apps.md section 15), so the only honest check
# is to source it the way /etc/init.d/S01syslogd sources it and read what came
# out. A grep for the mount point would fail on a file that is doing exactly
# the right thing.
read_syslogd_args() {
	# shellcheck disable=SC2016  # SYSLOGD_ARGS belongs to the inner shell
	env LOG_MOUNTPOINT="${LOG_MOUNTPOINT}" LOG_SUBDIR="${LOG_SUBDIR}" \
		USB_SHARE_RUN_DIR="$1" \
		USB_SHARE_SYSLOG_MARKER="${USB_SHARE_SYSLOG_MARKER}" \
		USB_SHARE_SYSLOG_OFF_CARD="${USB_SHARE_SYSLOG_OFF_CARD}" \
		sh -c '. "$1"; printf "%s" "${SYSLOGD_ARGS}"' _ \
		"${work}/etc/default/syslogd"
}
marker_dir="$(mktemp -d)"
assert_contains "syslogd logs under the FAT mountpoint" \
	"$(read_syslogd_args "${marker_dir}")" "${LOG_MOUNTPOINT}/${LOG_SUBDIR}"
: >"${marker_dir}/${USB_SHARE_SYSLOG_MARKER}"
shared_args="$(read_syslogd_args "${marker_dir}")"
case "${shared_args}" in
*"${USB_SHARE_SYSLOG_OFF_CARD}"*)
	pass "and off it while a computer has the card"
	;;
*)
	# Under the item-99 stale-artefact contract, and the consequence is
	# not cosmetic: with the logger pinned to the card the card can never
	# be unmounted, so "connect to computer" refuses forever.
	fail "the image's /etc/default/syslogd does not move the log off the card: it predates round 13. Rerun ./build.sh rootfs"
	;;
esac
rm -rf "${marker_dir}"

heading "kernel modules provenance is recorded either way"

prov="$(cat "${work}/etc/libra2-linux/modules-provenance")"
if grep -q "NO KERNEL MODULES GRAFTED" <<<"${prov}"; then
	skip "built without --modules-from: /lib/modules is empty, image is not flashable"
	assert_contains "the empty case says so loudly" "${prov}" "Do not flash this image"
else
	assert_contains "grafted modules record their source" "${prov}" "Source:"
	assert_contains "grafted modules record a count" "${prov}" "Total .ko files:"

	heading "the graft landed in both places the device needs"

	# Kobo keeps modules at /drivers/<soc>/, not /lib/modules. The rootfs
	# carries both: the stock path for fidelity, and /lib/modules/<release>
	# so busybox depmod and modprobe can see them at all.
	assert_contains "rootfs carries the stock /drivers tree" "${manifest}" " ./drivers/"
	assert_contains "rootfs carries /lib/modules" "${manifest}" " ./lib/modules/"

	lib_ko="$(grep -c '^.* \./lib/modules/.*\.ko$' <<<"${manifest}" || true)"
	drv_ko="$(grep -c '^.* \./drivers/.*\.ko$' <<<"${manifest}" || true)"
	if [ "${lib_ko}" -gt 0 ]; then
		pass "${lib_ko} module(s) under /lib/modules"
	else
		fail "no .ko files under /lib/modules - depmod would find nothing"
	fi
	if [ "${drv_ko}" -gt 0 ]; then
		pass "${drv_ko} module(s) under /drivers"
	else
		fail "no .ko files under /drivers"
	fi

	# The gadget stack is the lifeline; without these there is no way in.
	for m in g_ether libcomposite u_ether usb_f_ecm; do
		if grep -q "\./lib/modules/.*/${m}\.ko$" <<<"${manifest}"; then
			pass "${m}.ko is where depmod will look"
		else
			fail "${m}.ko is not under /lib/modules"
		fi
	done

	# Every version directory must be a real graft. An empty one is exactly
	# what a stock Libra 2 ships and is what fooled the first extractor.
	releases="$(grep -oE '\./lib/modules/[^/]+/' <<<"${manifest}" | sort -u)"
	for r in ${releases}; do
		if grep -q "^.* ${r}.*\.ko$" <<<"${manifest}"; then
			pass "release directory ${r} holds modules"
		else
			fail "release directory ${r} is empty - that is not a graft"
		fi
	done
fi

finish

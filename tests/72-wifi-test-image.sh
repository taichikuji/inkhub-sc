#!/usr/bin/env bash
#
# out/phase2/wifi-test/: the RAM-bootable image that asks a SECOND, WORKING
# Libra 2 whether our kernel and our device tree can hear WiFi.
#
# Two kinds of assertion, in this order:
#
#   1. the safety gate, exercised for real against the two captured hwconfig
#      records and against mutated copies of them. This runs whether or not the
#      image has been built, because the gate is the part that decides whether
#      somebody else's device gets touched at all;
#   2. the built payload, read out of the artefacts. These skip without a
#      build (./mainline/phase2.sh wifi-test), or fail under --strict.
#
# The payload assertions are made against the bytes IN THE IMAGE, not against
# the sources it was built from: what matters is what the borrowed device would
# unpack and run.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/fastboot.conf
. "${REPO}/mainline/phase2/fastboot.conf"
# shellcheck source=mainline/phase2/wifi-test.conf
. "${REPO}/mainline/phase2/wifi-test.conf"

out="${OUT}/phase2/wifi-test"
phase2="${OUT}/phase2"
img="${out}/${WIFI_TEST_IMAGE_FILE}"
initramfs="${out}/${WIFI_TEST_INITRAMFS_FILE}"
payload="${REPO}/mainline/phase2/wifi-test"
mkcpio="${REPO}/tools/mkcpio.py"
strict="${LIBRA2_STRICT:-0}"

# Header field offsets, from struct andr_img_hdr in the vendor tree's
# include/android_image.h, the same names tests/68 uses.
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

heading "the safety gate, run for real"

gate="${payload}/hwcfg-gate"
ours="${REPO}/backups/recon/hwconfig-sector.bin"
theirs="${REPO}/backups/recon/hwconfig-sector-working-unit.bin"

assert_file "the gate script is in the tree" "${gate}"
assert_eq "the gate expects our board revision" "101" "${WIFI_TEST_EXPECT_BPCB}"
assert_eq "the gate expects our power management chipset" "6" "${WIFI_TEST_EXPECT_BPMIC}"

# run_gate LABEL FILE EXPECTED_STATUS
run_gate() {
	local name="$1" file="$2" want="$3" got
	if [ ! -f "${file}" ]; then
		missing "${name}: no ${file}"
		return
	fi
	WIFI_TEST_CONF="${REPO}/mainline/phase2/wifi-test.conf" \
		sh "${gate}" --file "${file}" >/dev/null 2>&1
	got=$?
	assert_eq "${name}" "${want}" "${got}"
}

run_gate "the gate passes on our own unit's record" "${ours}" 0
run_gate "the gate passes on the working unit's record" "${theirs}" 0

# The mutants. A gate that only ever sees records it likes has not been tested.
mutants="$(mktemp -d)"
trap 'rm -rf "${mutants}"' EXIT
if [ -f "${ours}" ]; then
	python3 - "${ours}" "${mutants}" <<'PY'
import sys

raw = open(sys.argv[1], "rb").read()
work = sys.argv[2]
for offset, value, name in ((16, 49, "bad-bpcb"), (60, 1, "bad-bpmic")):
    bad = bytearray(raw)
    bad[offset] = value
    open("%s/%s.bin" % (work, name), "wb").write(bytes(bad))
# A record that is not a record at all.
open(work + "/no-magic.bin", "wb").write(b"\0" * 512)
PY
	run_gate "the gate refuses a different bPCB" "${mutants}/bad-bpcb.bin" 1
	run_gate "the gate refuses a different bPMIC" "${mutants}/bad-bpmic.bin" 1
	run_gate "the gate refuses a record with no magic" "${mutants}/no-magic.bin" 1
else
	missing "no ${ours} to mutate"
fi

# The gate has to come first. Asserted against /init's own text: the line that
# runs the gate must precede every line that starts a service or hands over to
# init.
#
# Lines that START a service, not lines that talk about one: /init's comments
# name these scripts too, and a check that cannot tell a sentence from a
# command would move the day somebody explained the code.
init_gate="$(grep -n '^[^#]*hwcfg-gate' "${payload}/init" | head -1 | cut -d: -f1)"
init_first_service="$(grep -n '^[^#]*\(S05libra2-usbgadget\|S30libra2-usbnet\|S50dropbear\|exec /sbin/init\)' "${payload}/init" | head -1 | cut -d: -f1)"
if [ -n "${init_gate}" ] && [ -n "${init_first_service}" ] &&
	[ "${init_gate}" -lt "${init_first_service}" ]; then
	pass "/init runs the gate before it starts anything"
else
	fail "/init does not run the gate before it starts something"
fi

# ---------------------------------------------------------------------------
heading "the gadget is built before the network is configured on it"

# Round 13 turned CONFIG_USB_ETH off (DEVIATIONS 359), so this kernel brings up
# no USB gadget by itself. usb0 does not exist until S05libra2-usbgadget has
# built it out of configfs and bound it to the controller, and S30libra2-usbnet
# is what puts an address on the interface that appears. The wrong order is a
# borrowed device with no ssh at all, which is the one thing this payload
# cannot be.
init_s05="$(grep -n '^[^#]*S05libra2-usbgadget' "${payload}/init" | head -1 | cut -d: -f1)"
init_s30="$(grep -n '^[^#]*S30libra2-usbnet' "${payload}/init" | head -1 | cut -d: -f1)"
if [ -n "${init_s05}" ]; then
	pass "/init starts S05libra2-usbgadget"
else
	fail "/init never starts S05libra2-usbgadget, so no gadget is built and there is no network"
fi
if [ -n "${init_s05}" ] && [ -n "${init_s30}" ] && [ "${init_s05}" -lt "${init_s30}" ]; then
	pass "and it starts it before S30libra2-usbnet"
else
	fail "/init configures the network before the gadget that provides it exists"
fi

# The payload's gadget is the network and no drive, and one file says so. It is
# read by the shipped S05 and by nothing else; there is no second gadget script
# in this project.
gadget_conf="${REPO}/mainline/phase2/gadget.conf"
gadget_init="${REPO}/mainline/rootfs/etc/init.d/S05libra2-usbgadget"
assert_file "the network-only drop-in is in the tree" "${gadget_conf}"
assert_file "and the shipped gadget builder it is read by" "${gadget_init}"
if grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}" 2>/dev/null; then
	pass "it empties USB_GADGET_STORAGE_FUNCTION, so no drive is offered"
else
	fail "${gadget_conf} does not empty USB_GADGET_STORAGE_FUNCTION: this payload would offer a computer a drive onto the borrowed card"
fi
if [ -f "${payload}/S05libra2-usbgadget" ]; then
	fail "there is a second gadget builder in ${payload}: this payload runs the shipped one, not a fork of it"
else
	pass "the payload has no gadget builder of its own to drift from the shipped one"
fi

heading "the addresses, before anything is built"

assert_ne "the kernel address is not the AOSP boot-in-place sentinel" \
	"$((0x10008000))" "$((FASTBOOT_KERNEL_ADDR))"

ram="$((WIFI_TEST_RAMDISK_ADDR))"
if [ "${ram}" -ge "$((FASTBOOT_DRAM_BASE))" ] && [ "${ram}" -lt "$((FASTBOOT_DRAM_END))" ]; then
	pass "the ramdisk address is inside DRAM"
else
	fail "the ramdisk address ${WIFI_TEST_RAMDISK_ADDR} is outside DRAM"
fi
if [ "${ram}" -lt "$((FASTBOOT_UBOOT_TEXT_BASE))" ]; then
	pass "the ramdisk address is below U-Boot's link address"
else
	fail "the ramdisk address is at or above ${FASTBOOT_UBOOT_TEXT_BASE}"
fi
if [ "${ram}" -gt "$((FASTBOOT_SECOND_ADDR))" ]; then
	pass "the ramdisk lands above the device tree"
else
	fail "the ramdisk at ${WIFI_TEST_RAMDISK_ADDR} is not above the device tree"
fi

# A non-zero ramdisk needs a non-zero address: do_boota() memmoves it there and
# passes "addr:size" to bootm. Zero would be the no-ramdisk path, which is what
# the phase 2 image uses and this one must not.
assert_ne "the ramdisk address is not zero" "0" "${ram}"

if [ "${#WIFI_TEST_CMDLINE}" -lt 512 ]; then
	pass "the command line fits the header field"
else
	fail "the command line is ${#WIFI_TEST_CMDLINE} bytes and the field holds 511"
fi
if [ "${#WIFI_TEST_IMAGE_NAME}" -lt 16 ]; then
	pass "the image name fits the header field"
else
	fail "the image name is ${#WIFI_TEST_IMAGE_NAME} bytes and the field holds 15"
fi

# This payload runs from RAM on a device we do not own. If its command line is
# ever the live one, it must not name a root filesystem to mount.
assert_not_contains "the command line names no root filesystem" \
	"${WIFI_TEST_CMDLINE}" "root=/dev/"
assert_contains "the command line is read-only if it is read at all" \
	"${WIFI_TEST_CMDLINE}" " ro"

heading "the built image"

if [ ! -f "${img}" ]; then
	missing "no ${img} - run ./mainline/phase2.sh wifi-test"
	finish
	exit
fi

assert_eq "the magic is ANDROID!" "ANDROID!" "$(str_at "${img}" "${OFF_MAGIC}" 8)"
page_size="$(le32_at "${img}" "${OFF_PAGE_SIZE}")"
assert_eq "the page size in the header" "$((FASTBOOT_PAGE_SIZE))" "${page_size}"
assert_eq "the kernel load address" "$((FASTBOOT_KERNEL_ADDR))" \
	"$(le32_at "${img}" "${OFF_KERNEL_ADDR}")"
assert_eq "the ramdisk load address" "$((WIFI_TEST_RAMDISK_ADDR))" \
	"$(le32_at "${img}" "${OFF_RAMDISK_ADDR}")"
assert_eq "the second-stage load address" "$((FASTBOOT_SECOND_ADDR))" \
	"$(le32_at "${img}" "${OFF_SECOND_ADDR}")"
assert_eq "the tags address" "$((FASTBOOT_TAGS_ADDR))" \
	"$(le32_at "${img}" "${OFF_TAGS_ADDR}")"
assert_eq "the image name" "${WIFI_TEST_IMAGE_NAME}" \
	"$(str_at "${img}" "${OFF_NAME}" 16)"
assert_eq "the command line" "${WIFI_TEST_CMDLINE}" \
	"$(str_at "${img}" "${OFF_CMDLINE}" 512)"

kernel_size="$(le32_at "${img}" "${OFF_KERNEL_SIZE}")"
ramdisk_size="$(le32_at "${img}" "${OFF_RAMDISK_SIZE}")"
second_size="$(le32_at "${img}" "${OFF_SECOND_SIZE}")"

# The stack under test has to be the stack we ship, byte for byte: the phase 2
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
	if cmp -s -i "${ramdisk_off}:0" -n "${ramdisk_size}" "${img}" "${initramfs}"; then
		pass "the ramdisk bytes are initramfs.cpio.gz, unmodified"
	else
		fail "the ramdisk section does not match ${initramfs}"
	fi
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

# do_boota() copies the kernel, the ramdisk and the device tree OUT of the
# downloaded image while it still lies at the download address. Anything it
# copies to has to be clear of what it is copying from.
for pair in "the kernel:${FASTBOOT_KERNEL_ADDR}" \
	"the device tree:${FASTBOOT_SECOND_ADDR}" \
	"the ramdisk:${WIFI_TEST_RAMDISK_ADDR}"; do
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

# THE LINE, and this payload is why it is a line. Round 8a-2 cut the live image
# back under FASTBOOT_UBOOT_TEXT_BASE because this image, which respects it,
# boots on the working unit (DEVIATIONS 229) and that one, which did not, stayed
# dark (287). The two payloads have to make the same claim in the same words or
# neither is a control for the other, so tests/76's three assertions are these
# three, against the same address.
end_of_download=$((FASTBOOT_LOAD_ADDR + size))
kernel_end=$((FASTBOOT_KERNEL_ADDR + kernel_size))
dtb_end=$((FASTBOOT_SECOND_ADDR + second_size))
ramdisk_end=$((WIFI_TEST_RAMDISK_ADDR + ramdisk_size))

if [ "${end_of_download}" -le "$((FASTBOOT_UBOOT_TEXT_BASE))" ]; then
	pass "the DOWNLOADED image (${size} bytes) ends below U-Boot's link address"
else
	fail "the DOWNLOADED image reaches ${end_of_download}, past ${FASTBOOT_UBOOT_TEXT_BASE}"
fi

if [ "${ramdisk_end}" -le "$((FASTBOOT_UBOOT_TEXT_BASE))" ]; then
	pass "the RESIDENT ramdisk (${ramdisk_size} bytes) ends below U-Boot's own text"
else
	fail "the ramdisk would reach into U-Boot at ${FASTBOOT_UBOOT_TEXT_BASE}"
fi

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
if [ "${highest}" -le "$((FASTBOOT_UBOOT_TEXT_BASE))" ]; then
	pass "the HIGHEST address this payload touches is ${highest_what}, below the line"
else
	fail "the highest address is ${highest} (${highest_what}), past ${FASTBOOT_UBOOT_TEXT_BASE}"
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

# has_entry NAME KIND MODE PATH
has_entry() {
	local name="$1" kind="$2" mode="$3" path="$4" row
	row="$(printf '%s\n' "${listing}" | awk -v p="${path}" '$5 == p {line = $0} END {print line}')"
	if [ -z "${row}" ]; then
		fail "${name}: ${path} is not in the image"
		return
	fi
	case "${row}" in
	"${kind}"*"${mode}"*) pass "${name}" ;;
	*) fail "${name}: ${path} is '${row}', wanted ${kind} ${mode}" ;;
	esac
}

has_entry "/init is there and executable" "file" "000755" "init"
has_entry "the gate ships as /sbin/hwcfg-gate" "file" "000755" "sbin/hwcfg-gate"
has_entry "the payload's own constants ship with it" "file" "000644" \
	"etc/libra2-linux/wifi-test.conf"
has_entry "the wifi test init script is there" "file" "000755" \
	"etc/init.d/S60libra2-wifi-test"
has_entry "the gadget builder ships, or there is no network at all" "file" "000755" \
	"etc/init.d/S05libra2-usbgadget"
has_entry "and the drop-in that makes this gadget network only" "file" "000644" \
	"etc/libra2-linux/gadget.conf"
has_entry "the usb lifeline is the p1 system's own" "file" "000755" \
	"etc/init.d/S30libra2-usbnet"
has_entry "dropbear's init script is there" "file" "000755" "etc/init.d/S50dropbear"
has_entry "dropbear itself is there" "file" "000755" "usr/sbin/dropbear"
has_entry "iw is there" "file" "000755" "usr/sbin/iw"
has_entry "wifi-listen is there" "file" "000755" "usr/sbin/wifi-listen"
# busybox is setuid root out of Buildroot, so its mode is not the plain 0755
# every other file here has. Presence is what matters: it is /bin/sh, and every
# init script in the payload is one of its applets.
if printf '%s\n' "${listing}" | awk '$5 == "bin/busybox" {found = 1} END {exit !found}'; then
	pass "busybox is there"
else
	fail "busybox is not in the image"
fi

# dropbear's checkfileperm() refuses a key whose file or directory is loose.
has_entry "/root is 0700" "dir" "000700" "root"
has_entry "/root/.ssh is 0700" "dir" "000700" "root/.ssh"
has_entry "authorized_keys is 0600" "file" "000600" "root/.ssh/authorized_keys"

# Without this node the kernel has no console to give init, and the payload
# would boot mute. It is built by tools/mkcpio.py, with no root on the builder.
has_entry "/dev/console is a character device" "char" "000600" "dev/console"
# Out of a file rather than a pipe, the DEVIATIONS 208 and 210 rule: under
# "set -o pipefail", a "printf ... | grep -q" whose match comes early kills
# printf with SIGPIPE and the whole pipeline reports 141. The same line in
# tests/76 passed on a 2,620 entry listing and failed on the 1,223 entry one
# round 8a-2 made, which is the worst possible way to find out.
lines="$(mktemp)"
printf '%s\n' "${listing}" >"${lines}"
if grep -q 'dev/console dev 5,1' "${lines}"; then
	pass "/dev/console is 5,1"
else
	fail "/dev/console has the wrong device numbers"
fi
rm -f "${lines}"

# rtw88 asks request_firmware() for exactly this path.
has_entry "the rtw88 firmware is where the driver asks for it" "file" "000644" \
	"lib/firmware/rtw88/rtw8723d_fw.bin"
has_entry "the regulatory database rides along" "file" "000644" \
	"lib/firmware/regulatory.db"
has_entry "so does its signature" "file" "000644" "lib/firmware/regulatory.db.p7s"

for ko in rtw88_8723ds rtw88_8723d rtw88_8723x rtw88_sdio rtw88_core; do
	path="lib/modules/7.1.10/kernel/drivers/net/wireless/realtek/rtw88/${ko}.ko"
	if printf '%s\n' "${listing}" | awk -v p="${path}" '$5 == p {found = 1} END {exit !found}'; then
		pass "${ko}.ko is in the image"
	else
		fail "${ko}.ko is not in the image"
	fi
done
if printf '%s\n' "${listing}" | awk '$5 ~ /modules\.dep$/ {found = 1} END {exit !found}'; then
	pass "modules.dep is there, so modprobe can resolve the chain"
else
	fail "no modules.dep: modprobe would find nothing"
fi

heading "no write path, read out of the image itself"

entry() { python3 "${mkcpio}" cat "${initramfs}" "$1" 2>/dev/null; }

# The scripts that actually run, taken from the image. A later cpio member
# overwrites an earlier one, so "cat" returns what the device would have.
runs="$(mktemp -d)"
trap 'rm -rf "${mutants}" "${runs}"' EXIT
for path in init sbin/hwcfg-gate etc/fstab etc/inittab \
	etc/init.d/S00libra2-logs etc/init.d/S01seedrng etc/init.d/S01syslogd \
	etc/init.d/S02klogd etc/init.d/S02sysctl etc/init.d/S05libra2-usbgadget \
	etc/init.d/S30libra2-usbnet \
	etc/init.d/S40libra2-wifi etc/init.d/S40network etc/init.d/S45libra2-power \
	etc/init.d/S50crond etc/init.d/S50dropbear etc/init.d/S60libra2-wifi-test \
	etc/init.d/S99libra2-splash etc/init.d/rcS; do
	entry "${path}" >"${runs}/$(basename "${path}")" 2>/dev/null || true
done

hits="$(grep -rlE 'mkfs|mkswap|swapon|swapoff' "${runs}" 2>/dev/null)"
if [ -z "${hits}" ]; then
	pass "nothing in the payload makes a filesystem or turns swap on"
else
	fail "these shipped scripts make a filesystem or touch swap: ${hits}"
fi

hits="$(grep -rlE '^[^#]*mount.*(mmcblk|LOG_PART)' "${runs}" 2>/dev/null)"
if [ -z "${hits}" ]; then
	pass "nothing in the payload mounts a card partition"
else
	fail "these shipped scripts mount a card partition: ${hits}"
fi

# shellcheck disable=SC2016  # the pattern is literal text, not an expansion
hits="$(grep -rn 'of=' "${runs}" 2>/dev/null | grep -v 'of="\${tmp}"')"
if [ -z "${hits}" ]; then
	pass "every dd in the payload writes to the gate's own file in /tmp"
else
	fail "a dd writes somewhere else: ${hits}"
fi

# Not a pipe into grep -q, and this one matters more than the console node: a
# SIGPIPE on the left of that pipe would make the pipeline fail, the "if" take
# the else branch, and a card partition in fstab read as a PASS. A safety check
# that fails open is worse than no safety check.
fstab_live="$(grep -vE '^[[:space:]]*#' "${runs}/fstab" || true)"
if grep -qE 'mmcblk|swap' <<<"${fstab_live}"; then
	fail "/etc/fstab names a card partition or a swap entry"
else
	pass "/etc/fstab is kernel filesystems and tmpfs, no card, no swap"
fi

if grep -qE '^[^#]*swap' "${runs}/inittab"; then
	fail "/etc/inittab still carries a swap line"
else
	pass "/etc/inittab has no swap line left, only the note saying why"
fi

# The scripts that could write to the card, suspend the link or drive the panel
# are replaced, not merely unused.
for name in S00libra2-logs S40libra2-wifi S45libra2-power S50crond S99libra2-splash; do
	if grep -q 'is a no-op in this payload' "${runs}/${name}" 2>/dev/null; then
		pass "${name} is replaced by the no-op"
	else
		fail "${name} in the image is not the no-op"
	fi
done

# The lifeline in the image is the shipped pair, not a fork: the gadget builder
# byte for byte, and the one line that makes the gadget this payload builds the
# network alone.
if entry etc/init.d/S05libra2-usbgadget | cmp -s - "${gadget_init}"; then
	pass "the S05libra2-usbgadget in the image is the shipped script, byte for byte"
else
	fail "the gadget builder in the image is not ${gadget_init}"
fi
if entry etc/libra2-linux/gadget.conf | cmp -s - "${gadget_conf}"; then
	pass "and the network-only drop-in is the one in the tree"
else
	fail "etc/libra2-linux/gadget.conf in the image is not ${gadget_conf}"
fi
# Out of a file, not a pipe: under "set -o pipefail" a "grep -q" that matches
# early kills the producer with SIGPIPE and the pipeline reports 141, which
# here would read as a payload that offers a drive when it does not.
entry etc/libra2-linux/gadget.conf >"${runs}/gadget.conf" 2>/dev/null || true
if grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${runs}/gadget.conf"; then
	pass "so the gadget this payload builds is the network and no drive"
else
	fail "the image's gadget.conf does not empty USB_GADGET_STORAGE_FUNCTION: a computer could be handed a drive onto the borrowed card"
fi

# The display stack has no business in this test, and neither has the light.
if grep -rlE 'mxc_epdc|fp9931|aw99703|fbink' "${runs}" >/dev/null 2>&1; then
	fail "a shipped script loads the display stack or the frontlight"
else
	pass "nothing in the payload loads the display stack or the frontlight"
fi

# The key that opens the device has to be the project's own.
if [ -f "${REPO}/mainline/rootfs/usr/share/libra2-linux/authorized_keys" ]; then
	want="$(grep -c '^ssh-' "${REPO}/mainline/rootfs/usr/share/libra2-linux/authorized_keys")"
	got="$(entry root/.ssh/authorized_keys | grep -c '^ssh-')"
	assert_eq "the baked key is the p1 image's key, all of it" "${want}" "${got}"
else
	missing "no baked authorized_keys in the tree to compare against"
fi

heading "the record that ships with it"

assert_file "the runbook is written" "${out}/RUNBOOK.md"
assert_file "the manifest is written" "${out}/MANIFEST.txt"
assert_file "the gate's bench transcript is written" "${out}/hwcfg-gate-dryrun.txt"
assert_file "the initramfs listing is written" "${out}/initramfs-listing.txt"

if [ -f "${out}/RUNBOOK.md" ]; then
	book="$(cat "${out}/RUNBOOK.md")"
	assert_contains "the runbook says how to enter fastboot" "${book}" \
		"the **TOP** page button"
	assert_contains "the runbook gives the boot command" "${book}" \
		"fastboot boot out/phase2/wifi-test/${WIFI_TEST_IMAGE_FILE}"
	assert_contains "the runbook says the way out is a power cycle" "${book}" \
		"power cycle"
	assert_contains "the runbook says the device is untouched" "${book}" \
		"stock firmware, untouched"
	assert_contains "the runbook gives the listening command" "${book}" "wifi-listen 30"
fi

if [ -f "${out}/hwcfg-gate-dryrun.txt" ]; then
	dry="$(cat "${out}/hwcfg-gate-dryrun.txt")"
	assert_contains "the transcript has the working unit in it" "${dry}" \
		"hwconfig-sector-working-unit.bin"
	assert_contains "the transcript has a refusal in it" "${dry}" "VERDICT: FAIL"
	assert_contains "the transcript has a pass in it" "${dry}" "VERDICT: PASS"
fi

finish

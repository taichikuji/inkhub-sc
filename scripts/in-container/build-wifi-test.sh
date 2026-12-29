#!/usr/bin/env bash
#
# Runs INSIDE the build container (docker/Dockerfile), and equally on the host:
# it needs python3, gzip and coreutils and NOTHING ELSE, and it never needs
# root. That is deliberate. The payload it builds carries root-owned files, a
# 0600 ssh key and a /dev/console device node, all of which come from
# tools/mkcpio.py's spec file rather than from the build host's filesystem.
#
# What it builds: out/phase2/wifi-test/, the RAM-bootable image that answers
# one question on a SECOND, HEALTHY Libra 2.
#
# The question. DEVIATIONS item 228 concluded that our development unit's WiFi
# silicon is dead, and proved it by transplanting a working sibling's efuse
# calibration in and watching the radio stay deaf. The one gap in that argument
# is that our kernel and our device tree have only ever run on the broken unit,
# so they have never been shown NOT to break WiFi on healthy hardware. This
# image closes that gap: the same kernel, the same device tree, the same rtw88,
# RAM-booted on a working device over fastboot, writing nothing to it.
#
# Everything it reads is an artefact of the round 2c phase 2 build
# (out/phase2/, built by build-phase2.sh) plus the round 1 rootfs
# (out/rootfs.tar). It builds no code: the point of the test is that the stack
# under it is the stack we ship, byte for byte.
#
# NOTHING HERE TOUCHES A DEVICE. Every path it writes is under out/phase2/.
set -euo pipefail

# The container's mount map (lib/docker.sh). Overridable so the same script
# runs on the host, which is possible precisely because it needs no root.
repo="${REPO_DIR:-/repo}"
out_root="${OUT_DIR:-/out}"

phase2="${out_root}/phase2"
out="${phase2}/wifi-test"
payload="${repo}/mainline/phase2/wifi-test"

die() {
	printf 'build-wifi-test: error: %s\n' "$*" >&2
	exit 1
}
say() { printf '==> %s\n' "$*"; }

# --- portable helpers --------------------------------------------------------
#
# stat(1) and sha256sum(1) differ between the container and a Mac. Size comes
# from wc, which is the same everywhere; the hash picks whichever tool is here
# and fails loud if neither is.
size_of() { wc -c <"$1" | tr -d ' '; }
sha256() {
	if command -v sha256sum >/dev/null 2>&1; then
		sha256sum "$1" | cut -d' ' -f1
	elif command -v shasum >/dev/null 2>&1; then
		shasum -a 256 "$1" | cut -d' ' -f1
	else
		die "no sha256sum and no shasum: this build cannot state what it made"
	fi
}

[ -d "${repo}" ] || die "no ${repo}. Set REPO_DIR if this is not the container."
[ -d "${out_root}" ] || die "no ${out_root}. Set OUT_DIR if this is not the container."

# shellcheck source=mainline/phase2/fastboot.conf
. "${repo}/mainline/phase2/fastboot.conf"
# shellcheck source=mainline/phase2/phase2.conf
. "${repo}/mainline/phase2/phase2.conf"
# shellcheck source=mainline/phase2/wifi-test.conf
. "${repo}/mainline/phase2/wifi-test.conf"
# shellcheck source=layout.conf
. "${repo}/layout.conf"

mkcpio="${repo}/tools/mkcpio.py"
mkbootimg="${repo}/tools/mkbootimg.py"
[ -f "${mkcpio}" ] || die "tools/mkcpio.py is missing"
[ -f "${mkbootimg}" ] || die "tools/mkbootimg.py is missing"
command -v python3 >/dev/null 2>&1 || die "python3 is not on PATH"

# ---------------------------------------------------------------------------
# 1. the inputs, every one of them already built
# ---------------------------------------------------------------------------
#
# The kernel and the device tree are taken from the PHASE 2 PACKAGE, not from
# out/mainline. Two reasons, and the second is the important one. First, the
# package is what phase 2 ships, so testing it tests what we ship. Second,
# out/mainline is rebuilt whenever anyone runs ./mainline/build.sh, and a
# device tree that changed between building this image and flying it would
# make the result unattributable.

fat="${phase2}/${PHASE2_FAT_DIR}"
kernel="${fat}/${PHASE2_KERNEL_FILE}"
dtb="${fat}/${PHASE2_DTB_FILE}"
rtw_fw="${fat}/rtw88/rtw8723d_fw.bin"
rtw_licence="${fat}/rtw88/LICENCE.rtlwifi_firmware.txt"
rootfs_tar="${out_root}/rootfs.tar"
authkeys="${repo}/mainline/rootfs/usr/share/libra2-linux/authorized_keys"
fw_stage="${WIFI_TEST_FW_DIR:-${phase2}/initramfs-build/fw}"
# The shipped gadget builder, and the one file that tells it this payload
# offers no drive. Round 13 turned CONFIG_USB_ETH off, so no kernel builds a
# gadget on its own any more: without this script in the payload there is no
# usb0 for S30libra2-usbnet to configure and no ssh on a borrowed device.
gadget_init="${repo}/mainline/rootfs/etc/init.d/S05libra2-usbgadget"
gadget_conf="${repo}/mainline/phase2/gadget.conf"

for f in "${kernel}" "${dtb}" "${rtw_fw}" "${rtw_licence}"; do
	[ -f "${f}" ] ||
		die "${f} is missing. Run ./mainline/phase2.sh build first: this image
is assembled from that package and never rebuilds any part of it."
done
[ -f "${rootfs_tar}" ] ||
	die "${rootfs_tar} is missing. Run ./build.sh rootfs first: the payload's
userspace is round 1's rootfs, not a new one."
[ -f "${authkeys}" ] ||
	die "${authkeys} is missing. That file is the key that opens the device;
without it the payload would boot unreachable."
for f in "${gadget_init}" "${gadget_conf}"; do
	[ -f "${f}" ] ||
		die "${f} is missing. This kernel builds no USB gadget of its own
(DEVIATIONS 359), so without it the payload comes up with no network at all."
done

# The regulatory database, the same two files and the same hashes the p1 image
# pins (scripts/in-container/build-p1-image.sh). cfg80211 is built with
# CONFIG_CFG80211_REQUIRE_SIGNED_REGDB, so the signature travels with it.
REGDB_SHA256=2fb33ca0074db573e05ef7dd50bb45b63c0ff98b7e852e1105ebad536fae8e6b
REGDB_P7S_SHA256=c941c08f51c93e46722293b85631604c3740d86c3de0c75f79aef50d2e919179
for pair in "regulatory.db ${REGDB_SHA256}" "regulatory.db.p7s ${REGDB_P7S_SHA256}"; do
	name="${pair%% *}"
	want="${pair##* }"
	[ -f "${fw_stage}/${name}" ] ||
		die "${fw_stage}/${name} is missing. It is the flown copy; set
WIFI_TEST_FW_DIR if it lives somewhere else on this machine."
	got="$(sha256 "${fw_stage}/${name}")"
	[ "${want}" = "${got}" ] || die "sha256 mismatch for ${name}
  expected ${want}
  got      ${got}"
done
say "regulatory database: both files present, both hashes match the p1 pin"

# Exactly one module set, and it must be the one built beside this kernel.
modtars=()
while IFS= read -r line; do
	modtars+=("${line}")
done < <(find "${phase2}" -maxdepth 1 -name 'modules-*.tar.gz' | sort)
[ "${#modtars[@]}" -eq 1 ] ||
	die "expected exactly one modules-*.tar.gz in ${phase2}, found ${#modtars[@]}"
modtar="${modtars[0]}"
release="$(basename "${modtar}")"
release="${release#modules-}"
release="${release%.tar.gz}"

# The kernel's own banner, read out of the compressed image. This is the check
# that the modules in the tarball belong to the kernel in the boot image: a
# vermagic mismatch is a payload that boots and then cannot load rtw88 at all,
# which would look exactly like the failure the test is trying to measure.
banner="$(python3 - "${kernel}" <<'PY'
import gzip, io, lzma, re, sys

raw = open(sys.argv[1], "rb").read()
candidates = []
for magic in (b"\x1f\x8b\x08", b"\xfd7zXZ\x00", b"\x5d\x00\x00"):
    start = 0
    while True:
        at = raw.find(magic, start)
        if at < 0:
            break
        candidates.append((magic, at))
        start = at + 1
        if len(candidates) > 8:
            break

for magic, at in candidates:
    blob = raw[at:]
    try:
        if magic.startswith(b"\x1f\x8b"):
            data = gzip.GzipFile(fileobj=io.BytesIO(blob)).read()
        elif magic.startswith(b"\xfd7"):
            data = lzma.LZMADecompressor(format=lzma.FORMAT_XZ).decompress(blob)
        else:
            data = lzma.LZMADecompressor(format=lzma.FORMAT_ALONE).decompress(blob)
    except Exception:
        continue
    found = re.search(rb"Linux version [^\x00\n]{10,200}", data)
    if found:
        print(found.group(0).decode("ascii", "replace"))
        raise SystemExit(0)

sys.stderr.write("could not read a Linux banner out of %s\n" % sys.argv[1])
raise SystemExit(1)
PY
)" || die "could not read the kernel banner out of ${kernel}"

case "${banner}" in
"Linux version ${release} "*)
	say "kernel banner: ${banner}"
	say "modules ${release} belong to this kernel"
	;;
*) die "the module set is ${release} but the kernel says:
  ${banner}
Loading rtw88 would fail on vermagic. Rebuild the phase 2 package so the two
come from one build." ;;
esac

# ---------------------------------------------------------------------------
# 2. the initramfs
# ---------------------------------------------------------------------------
#
# Three gzip members, concatenated, exactly as the field-proven ssh payload of
# docs/kernel-boot-experiments.md sections 15 and 16 was built. The kernel
# unpacks the members in order and a later entry wins, so the overlay is last
# and its no-ops replace the p1 system's init scripts.
#
# That payload was a field-session artefact with no committed builder
# (docs/standalone-boot.md section 3.1 puts the gap on the record). This is the
# builder, for this payload.

rm -rf "${out}"
mkdir -p "${out}"
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

say "base: ${rootfs_tar}"
python3 "${mkcpio}" from-tar "${rootfs_tar}" -o "${work}/base.cpio.gz"
say "modules: ${modtar}"
python3 "${mkcpio}" from-tar "${modtar}" -o "${work}/modules.cpio.gz"

# Every directory the two archives above already provide. tools/mkcpio.py
# checks the overlay's parents against this list and refuses to build an entry
# that would be silently dropped by the kernel's unpacker, which is the bug
# section 16 records losing a boot to.
python3 - "${rootfs_tar}" "${modtar}" >"${work}/provided.txt" <<'PY'
import sys, tarfile

for path in sys.argv[1:]:
    with tarfile.open(path) as tar:
        for member in tar:
            if member.isdir():
                name = member.name.lstrip("./").rstrip("/")
                if name:
                    print(name)
PY

# The scripts the base rootfs would run, pulled out here because two of them
# are inputs to the overlay and all of them are inputs to the no-write-path
# check in section 3.
scripts="${work}/scripts"
mkdir -p "${scripts}"
tar --extract --file "${rootfs_tar}" --directory "${scripts}" \
	./etc/init.d ./etc/fstab ./etc/inittab 2>/dev/null ||
	die "could not read the init scripts out of ${rootfs_tar}"

# /etc/inittab, with the two swap lines taken out. There is no swap entry in
# this fstab, so "swapon -a" does nothing on either the p1 system or this
# payload, but a payload that is going to claim it cannot write to a borrowed
# device should not carry the word at all. Generated from the base copy rather
# than committed, so it cannot drift from the rootfs it belongs to.
{
	echo "# Generated for the wifi test payload by"
	echo "# scripts/in-container/build-wifi-test.sh, from the round 1 rootfs's"
	echo "# own /etc/inittab, with the two lines that turn swap on and off"
	echo "# removed. There is no swap entry in /etc/fstab, so both were no-ops;"
	echo "# this payload runs on somebody else's device and does not carry them."
	grep -v 'swap' "${scripts}/etc/inittab"
} >"${work}/inittab"
removed="$(grep -c 'swap' "${scripts}/etc/inittab" || true)"
[ "${removed}" -eq 2 ] ||
	die "expected exactly 2 swap lines in the base /etc/inittab, found ${removed}.
Read the file before changing this number."
cp "${work}/inittab" "${scripts}/etc/inittab"
say "inittab: ${removed} swap lines removed, everything else verbatim"

spec="${work}/overlay.spec"
{
	echo "# Generated by scripts/in-container/build-wifi-test.sh."
	echo "# The overlay: what this payload adds to, and takes away from, the"
	echo "# round 1 rootfs. It is the last cpio member, so it wins."
	echo ""
	echo "# 1. the boot path"
	echo "init file mode=0755 src=${payload}/init"
	echo "sbin/hwcfg-gate file mode=0755 src=${payload}/hwcfg-gate"
	echo "etc/libra2-linux/wifi-test.conf file mode=0644 src=${repo}/mainline/phase2/wifi-test.conf"
	echo "etc/init.d/S60libra2-wifi-test file mode=0755 src=${payload}/S60libra2-wifi-test"
	echo "etc/inittab file mode=0644 src=${work}/inittab"
	echo ""
	echo "# 1b. the gadget, which no kernel builds for us any more, and the"
	echo "#     one line that makes this payload's gadget the network alone."
	echo "#     The SHIPPED script, byte for byte: a fork of the thing the"
	echo "#     lifeline depends on is a second thing to get wrong."
	echo "etc/init.d/S05libra2-usbgadget file mode=0755 src=${gadget_init}"
	echo "etc/libra2-linux/gadget.conf file mode=0644 src=${gadget_conf}"
	echo ""
	echo "# 2. the console the kernel hands init, built without root"
	echo "dev dir mode=0755"
	echo "dev/console char mode=0600 major=5 minor=1"
	echo ""
	echo "# 3. the key, and the modes dropbear insists on"
	echo "root dir mode=0700"
	echo "root/.ssh dir mode=0700"
	echo "root/.ssh/authorized_keys file mode=0600 src=${authkeys}"
	echo ""
	echo "# 4. firmware, where the drivers ask for it"
	echo "lib/firmware dir mode=0755"
	echo "lib/firmware/rtw88 dir mode=0755"
	echo "lib/firmware/rtw88/rtw8723d_fw.bin file mode=0644 src=${rtw_fw}"
	echo "lib/firmware/rtw88/LICENCE.rtlwifi_firmware.txt file mode=0644 src=${rtw_licence}"
	echo "lib/firmware/regulatory.db file mode=0644 src=${fw_stage}/regulatory.db"
	echo "lib/firmware/regulatory.db.p7s file mode=0644 src=${fw_stage}/regulatory.db.p7s"
	echo ""
	echo "# 5. the no-ops. MANIFEST.txt says why each one is here."
	for name in S00libra2-logs S40libra2-wifi S45libra2-power S50crond S99libra2-splash; do
		echo "etc/init.d/${name} file mode=0755 src=${payload}/no-op"
	done
} >"${spec}"

say "overlay: $(grep -c '^[^#]' "${spec}" | tr -d ' ') entries"
python3 "${mkcpio}" from-spec "${spec}" --provided "${work}/provided.txt" \
	-o "${work}/overlay.cpio.gz"

initramfs="${out}/${WIFI_TEST_INITRAMFS_FILE}"
cat "${work}/base.cpio.gz" "${work}/modules.cpio.gz" "${work}/overlay.cpio.gz" \
	>"${initramfs}"
say "initramfs: $(size_of "${initramfs}") bytes, three gzip members"

# Read it back the way the kernel would, and assert what has to be in it. A
# build that cannot list its own payload is not shippable.
python3 "${mkcpio}" list "${initramfs}" >"${out}/initramfs-listing.txt"
entries="$(wc -l <"${out}/initramfs-listing.txt" | tr -d ' ')"
say "listing: ${entries} entries"

# Column 5 is the path. A symlink or a device node carries a trailing note
# after it, so the names are pulled out rather than matched inside the line.
awk '{print $5}' "${out}/initramfs-listing.txt" >"${work}/names.txt"

required=(
	"init"
	"sbin/hwcfg-gate"
	"etc/libra2-linux/wifi-test.conf"
	"etc/libra2-linux/gadget.conf"
	"etc/init.d/S05libra2-usbgadget"
	"etc/init.d/S30libra2-usbnet"
	"etc/init.d/S50dropbear"
	"etc/init.d/S60libra2-wifi-test"
	"usr/sbin/dropbear"
	"usr/sbin/iw"
	"usr/sbin/wifi-listen"
	"root/.ssh/authorized_keys"
	"dev/console"
	"lib/firmware/rtw88/rtw8723d_fw.bin"
	"lib/firmware/regulatory.db"
	"lib/modules/${release}/kernel/drivers/net/wireless/realtek/rtw88/rtw88_8723ds.ko"
	"lib/modules/${release}/kernel/drivers/net/wireless/realtek/rtw88/rtw88_core.ko"
	"lib/modules/${release}/kernel/drivers/net/wireless/realtek/rtw88/rtw88_sdio.ko"
	"lib/modules/${release}/modules.dep"
	"bin/busybox"
)
for path in "${required[@]}"; do
	grep -qx "${path}" "${work}/names.txt" ||
		die "the assembled initramfs has no ${path}"
done
say "every required path is in the image"

# The gate has to be the first thing the payload runs. Asserted against the
# file, not against intent: /init must call it before it starts anything.
#
# Lines that START a service, not lines that talk about one: the comments in
# /init name these scripts too, and a check that cannot tell a sentence from a
# command would move the moment somebody explained the code.
gate_line="$(grep -n '^[^#]*hwcfg-gate' "${payload}/init" | head -1 | cut -d: -f1)"
first_service="$(grep -n '^[^#]*\(S05libra2-usbgadget\|S30libra2-usbnet\|S50dropbear\|exec /sbin/init\)' "${payload}/init" | head -1 | cut -d: -f1)"
[ -n "${gate_line}" ] || die "/init never runs hwcfg-gate"
[ -n "${first_service}" ] || die "/init starts nothing at all"
[ "${gate_line}" -lt "${first_service}" ] ||
	die "/init starts something before it runs the gate"
say "the gate runs before anything else /init starts"

# And the gadget is built before the network is configured on it. Round 13
# turned CONFIG_USB_ETH off, so usb0 does not exist until S05 has bound the
# gadget: S30 first would find no interface, wait its ten seconds and give up,
# and the borrowed device would come up with no ssh at all.
s05_line="$(grep -n '^[^#]*S05libra2-usbgadget' "${payload}/init" | head -1 | cut -d: -f1)"
s30_line="$(grep -n '^[^#]*S30libra2-usbnet' "${payload}/init" | head -1 | cut -d: -f1)"
[ -n "${s05_line}" ] ||
	die "/init never starts S05libra2-usbgadget, so no gadget is built and
this payload has no network and no ssh at all"
[ -n "${s30_line}" ] || die "/init never starts S30libra2-usbnet"
[ "${s05_line}" -lt "${s30_line}" ] ||
	die "/init starts S30libra2-usbnet before S05libra2-usbgadget, so usb0
does not exist yet when the network is configured on it"
say "the gadget is built before the network is configured on it"

# The gadget builder in the image is the SHIPPED script, not a copy that has
# drifted, and the one line that makes this payload's gadget network only is
# the file that says so. Read out of the assembled archive rather than out of
# the spec, because the spec is the intent.
for pair in "etc/init.d/S05libra2-usbgadget:${gadget_init}" \
	"etc/libra2-linux/gadget.conf:${gadget_conf}"; do
	inside="${pair%%:*}"
	source_file="${pair##*:}"
	python3 "${mkcpio}" cat "${initramfs}" "${inside}" >"${work}/from-image.bin"
	cmp -s "${source_file}" "${work}/from-image.bin" ||
		die "${inside} in this image is not ${source_file}"
done
grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}" ||
	die "${gadget_conf} no longer empties USB_GADGET_STORAGE_FUNCTION, so this
payload would offer a computer a drive it could write the borrowed card
through. That is the one thing this image says it cannot do."
say "the gadget builder is the shipped script, and this payload's gadget is network only"

# ---------------------------------------------------------------------------
# 3. no write path
# ---------------------------------------------------------------------------
#
# The claim this payload has to be able to make is that nothing in it can write
# to the borrowed device's eMMC. This is where it is checked rather than
# asserted: every script that actually runs is read, and anything that mounts
# the card, writes a block device, makes a filesystem or turns on swap is a
# build failure.

# The overlay's no-ops replace these, so the base copies never run.
for name in S00libra2-logs S40libra2-wifi S45libra2-power S50crond S99libra2-splash; do
	rm -f "${scripts}/etc/init.d/${name}"
done
cp "${payload}/init" "${scripts}/init"
cp "${payload}/hwcfg-gate" "${scripts}/hwcfg-gate"
cp "${payload}/S60libra2-wifi-test" "${scripts}/etc/init.d/S60libra2-wifi-test"
# The gadget builder runs on the borrowed device too, so it is read by the
# rules below like everything else the payload runs.
cp "${gadget_init}" "${scripts}/etc/init.d/S05libra2-usbgadget"

refuse() {
	printf '%s\n' "$2" >&2
	die "$1"
}

# Rule A. The verbs that make a filesystem or turn on swap have no business in
# this payload at all, in any form.
hits="$(grep -rnE 'mkfs|mkswap|swapon|swapoff' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs makes a filesystem or
touches swap. Both are out." "${hits}"

# Rule B. Nothing may mount a card partition. LOG_PART is layout.conf's name
# for /dev/mmcblk0p3, which is what S00libra2-logs used to mount.
hits="$(grep -rnE '^[^#]*mount.*(mmcblk|LOG_PART)' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs mounts a card
partition." "${hits}"

# Rule C. Every dd in the payload writes to the gate's own temporary file and
# nowhere else. dd is the only tool here that can address a block device.
# shellcheck disable=SC2016  # the pattern is literal text, not an expansion
hits="$(grep -rn 'of=' "${scripts}" | grep -v 'of="\${tmp}"' || true)"
[ -z "${hits}" ] || refuse "a dd in this payload writes somewhere other than
the gate's temporary file." "${hits}"
# shellcheck disable=SC2016  # likewise: this is the line as written, verbatim
grep -q 'tmp="\${TMPDIR:-/tmp}/hwcfg-gate' "${scripts}/hwcfg-gate" ||
	die "the gate's temporary file is no longer under /tmp, so rule C above no
longer proves what it says it proves"

# Rule D. No redirection into a device node.
hits="$(grep -rnE '>>?[[:space:]]*"?/dev/(mmcblk|sd)' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs redirects output into a
storage device node." "${hits}"

say "no write path: no mkfs, no swap, no card mount, no dd out of /tmp, no"
say "  redirection into a device node"

# The one thing that does read the card, stated positively rather than as an
# absence. dd with skip= and no mount: raw sectors, and only these two.
readers="$(grep -rl 'HWCFG_DEV' "${scripts}" | sed "s|${scripts}/||" | tr '\n' ' ')"
say "reads the card: ${readers:-nothing}, read only, ${WIFI_TEST_HWCFG_SECTORS} sectors at sector ${WIFI_TEST_HWCFG_SECTOR}"

# fstab decides what "mount -a" does. Nothing in it may be a card partition,
# and there may be no swap line at all.
if grep -vE '^[[:space:]]*#' "${scripts}/etc/fstab" | grep -qE 'mmcblk|swap'; then
	die "/etc/fstab names a card partition or a swap entry; mount -a would act on it"
fi
say "fstab: kernel filesystems and tmpfs only, and no swap line"

# ---------------------------------------------------------------------------
# 4. the boot image
# ---------------------------------------------------------------------------

image="${out}/${WIFI_TEST_IMAGE_FILE}"
python3 "${mkbootimg}" \
	--kernel "${kernel}" \
	--ramdisk "${initramfs}" \
	--second "${dtb}" \
	--cmdline "${WIFI_TEST_CMDLINE}" \
	--name "${WIFI_TEST_IMAGE_NAME}" \
	--page-size "${FASTBOOT_PAGE_SIZE}" \
	--kernel-addr "${FASTBOOT_KERNEL_ADDR}" \
	--ramdisk-addr "${WIFI_TEST_RAMDISK_ADDR}" \
	--second-addr "${FASTBOOT_SECOND_ADDR}" \
	--tags-addr "${FASTBOOT_TAGS_ADDR}" \
	-o "${image}"

imgsize="$(size_of "${image}")"

# Where everything lands, checked here and not only in the tests, because a
# build that cannot state this is not shippable. do_boota() copies out of the
# downloaded image while it still sits at FASTBOOT_LOAD_ADDR, so nothing it
# copies TO may overlap what it is copying FROM.
end_of_download=$((FASTBOOT_LOAD_ADDR + imgsize))
[ "${end_of_download}" -le "$((FASTBOOT_KERNEL_ADDR))" ] ||
	die "the image is ${imgsize} bytes, so it reaches ${end_of_download}, past
$((FASTBOOT_KERNEL_ADDR)) where its own kernel is loaded"
[ "${end_of_download}" -le "$((WIFI_TEST_RAMDISK_ADDR))" ] ||
	die "the image reaches past ${WIFI_TEST_RAMDISK_ADDR}, where its own ramdisk
is copied to"
[ "${imgsize}" -le "$((FASTBOOT_BUF_SIZE))" ] ||
	die "cb_download() refuses anything over $((FASTBOOT_BUF_SIZE))"

ramdisk_end=$((WIFI_TEST_RAMDISK_ADDR + $(size_of "${initramfs}")))
[ "${ramdisk_end}" -le "$((FASTBOOT_UBOOT_TEXT_BASE))" ] ||
	die "the ramdisk would reach ${ramdisk_end}, into U-Boot's own text at
$((FASTBOOT_UBOOT_TEXT_BASE))"
kernel_end=$((FASTBOOT_KERNEL_ADDR + $(size_of "${kernel}")))
[ "${kernel_end}" -le "$((FASTBOOT_SECOND_ADDR))" ] ||
	die "the kernel would reach ${kernel_end}, over the device tree at
$((FASTBOOT_SECOND_ADDR))"
dtb_end=$((FASTBOOT_SECOND_ADDR + $(size_of "${dtb}")))

# THE SAME THREE FACTS THE LIVE IMAGE NOW STATES, in the same words.
#
# This payload is the control for DEVIATIONS 287: it boots on the working unit
# and the live image did not, and the only difference in the map was that the
# live image went above U-Boot's link address. A control that does not say out
# loud what it respects is not much of a control, so it says it. The two checks
# above already covered the download and the ramdisk one at a time; this makes
# the boundary itself the subject and adds the one number neither of them is.
highest=${end_of_download}
highest_what="the end of the downloaded image"
for pair in "the end of the kernel:${kernel_end}" \
	"the end of the device tree:${dtb_end}" \
	"the end of the unpacked ramdisk:${ramdisk_end}"; do
	if [ "${pair##*:}" -gt "${highest}" ]; then
		highest="${pair##*:}"
		highest_what="${pair%%:*}"
	fi
done
[ "${end_of_download}" -le "$((FASTBOOT_UBOOT_TEXT_BASE))" ] ||
	die "the DOWNLOADED image reaches ${end_of_download}, past
$((FASTBOOT_UBOOT_TEXT_BASE))"
[ "${highest}" -le "$((FASTBOOT_UBOOT_TEXT_BASE))" ] ||
	die "the highest address this payload touches is ${highest} (${highest_what}),
past $((FASTBOOT_UBOOT_TEXT_BASE))"

say "image: ${imgsize} bytes"
say "  kernel  ${FASTBOOT_KERNEL_ADDR}  ($(size_of "${kernel}") bytes), ending $(printf '0x%08X' "${kernel_end}")"
say "  ramdisk ${WIFI_TEST_RAMDISK_ADDR}  ($(size_of "${initramfs}") bytes), ending $(printf '0x%08X' "${ramdisk_end}")"
say "  dtb     ${FASTBOOT_SECOND_ADDR}  ($(size_of "${dtb}") bytes), ending $(printf '0x%08X' "${dtb_end}")"
say "  download ends $(printf '0x%08X' "${end_of_download}")"
say "  highest address touched: $(printf '0x%08X' "${highest}") (${highest_what})"
say "  the line: ${FASTBOOT_UBOOT_TEXT_BASE}, U-Boot's link address, respected"

# ---------------------------------------------------------------------------
# 5. the bench dry run of the gate
# ---------------------------------------------------------------------------
#
# The gate is the one part of this payload that decides whether the session
# happens at all, so it is exercised here, on the bench, against the two real
# captured records and against two mutated copies. It has to pass on both real
# ones and refuse both mutants. This transcript ships with the image.

dry="${out}/hwcfg-gate-dryrun.txt"
ours="${repo}/backups/recon/hwconfig-sector.bin"
theirs="${repo}/backups/recon/hwconfig-sector-working-unit.bin"
{
	echo "hwcfg-gate, run on the bench against captured records"
	echo "===================================================="
	echo ""
	echo "Neither file is a device. Both were read off real units with dd."
	echo ""
} >"${dry}"

run_gate() {
	label="$1"
	file="$2"
	expect="$3"
	{
		echo "--- ${label}"
		echo "    ${file}"
	} >>"${dry}"
	set +e
	WIFI_TEST_CONF="${repo}/mainline/phase2/wifi-test.conf" \
		sh "${payload}/hwcfg-gate" --file "${file}" >>"${dry}" 2>&1
	status=$?
	set -e
	echo "    exit status ${status}, expected ${expect}" >>"${dry}"
	echo "" >>"${dry}"
	[ "${status}" -eq "${expect}" ] ||
		die "the gate answered ${status} for ${label}, expected ${expect}"
}

if [ -f "${ours}" ] && [ -f "${theirs}" ]; then
	python3 - "${ours}" "${work}" <<'PY'
import sys
raw = bytearray(open(sys.argv[1], "rb").read())
work = sys.argv[2]
bad = bytearray(raw)
bad[16] = 49          # a bPCB that means E60K00, a different board entirely
open(work + "/bad-bpcb.bin", "wb").write(bad)
bad = bytearray(raw)
bad[60] = 1           # bPMIC 1 is the Ricoh RC5T619, not this board's part
open(work + "/bad-bpmic.bin", "wb").write(bad)
PY
	run_gate "our development unit" "${ours}" 0
	run_gate "the working unit, borrowed for this test" "${theirs}" 0
	run_gate "our unit with byte 16 (bPCB) set to 49" "${work}/bad-bpcb.bin" 1
	run_gate "our unit with byte 60 (bPMIC) set to 1" "${work}/bad-bpmic.bin" 1
	say "gate dry run: passes both real records, refuses both mutants"
else
	die "backups/recon/hwconfig-sector.bin and
backups/recon/hwconfig-sector-working-unit.bin are both needed: the gate is
not shippable without a transcript of it running against the real records."
fi

# ---------------------------------------------------------------------------
# 6. the runbook
# ---------------------------------------------------------------------------
#
# Written by the build so its numbers are this image's numbers. The device it
# describes is not ours; the tone is set accordingly.

img_sha="$(sha256 "${image}")"

cat >"${out}/RUNBOOK.md" <<RUNBOOK
# WiFi test on the working Libra 2

This boots our kernel from RAM on a borrowed, healthy device and asks its radio
whether it hears anything. **Nothing is written to that device.** No flash, no
partition, no environment block, not one sector. The way out is a power cycle,
after which it boots its own stock firmware exactly as it did before, because
nothing was changed to boot it this way in the first place.

The image is \`${WIFI_TEST_IMAGE_FILE}\`, ${imgsize} bytes,
sha256 \`${img_sha}\`.

## What it answers

Our own unit's WiFi is dead, and DEVIATIONS item 228 proved that by
transplanting a working sibling's calibration into it and watching it stay
deaf. The gap in that argument: our kernel and our device tree have only ever
run on the broken unit. So this runs the same stack on a working one. If the
radio hears, our stack is exonerated and the dead-silicon verdict stands. If it
does not hear, the verdict is ours to re-open.

## 0. Before you start

- Cable **directly into the host**. Not through a hub: the bootloader's gadget
  does not survive one (docs/kernel-boot-experiments.md section 11).
- \`fastboot\` on the host: \`android-tools-fastboot\` on Debian and Ubuntu,
  \`android-tools\` on Arch and Fedora. The image has to be on the machine
  that runs it; every field session so far has used the Linux host.
- The private key at \`~/.ssh/libra2_ed25519\`. Its public half is baked into
  the payload.
- Do not hold power together with a page key. That is Kobo's factory-restore
  gesture and it is destructive (docs/fastboot-entry.md section 2.4).

## 1. Into fastboot

1. Power the device fully off.
2. Hold the **TOP** page button.
3. Short-press power, and keep holding the top button through the first seconds.

\`\`\`sh
fastboot devices              # one line: <serial> Android Fastboot
fastboot getvar max-download-size   # expect 0x19000000
\`\`\`

If nothing enumerates within about 40 seconds, power cycle and try again. A
failed enumeration burns nothing. The first enumeration after entry is
unreliable in general; retry on silence.

## 2. Boot it

\`\`\`sh
fastboot boot out/phase2/wifi-test/${WIFI_TEST_IMAGE_FILE}
\`\`\`

The host prints \`Sending 'boot.img' ($((imgsize / 1024)) KB) OKAY\` then
\`Booting OKAY\`. On a serial console, which this device does not have attached,
success reads:

\`\`\`
Starting download of ${imgsize} bytes
downloading of ${imgsize} bytes finished
Booting kernel @ 0x80800000 ...
kernel @ 82000000 ($(size_of "${kernel}"))
ramdisk @ 84000000 ($(size_of "${initramfs}"))
fdt @ 83000000 ($(size_of "${dtb}"))
## Booting Android Image at 0x80800000 ...
Starting kernel ...
\`\`\`

Without a console, success is the fastboot gadget disappearing and this
appearing on the host a few seconds later:

\`\`\`
usb 1-1: Product: RNDIS/Ethernet Gadget
usb 1-1: Manufacturer: Linux ${release} with 2184000.usb
\`\`\`

The screen will not change. That is expected: this payload never touches the
panel.

## 3. Confirm the gate passed

The payload reads the board revision before it starts anything else, and stops
if it is not the revision our device tree was derived from.

\`\`\`sh
ssh -i ~/.ssh/libra2_ed25519 root@${USB_NET_ADDR:-192.168.2.2}
cat ${WIFI_TEST_REPORT}
\`\`\`

The first block has to end with:

\`\`\`
hwcfg-gate: bPCB  (byte ${WIFI_TEST_HWCFG_BPCB_OFFSET}) = ${WIFI_TEST_EXPECT_BPCB}, this payload expects ${WIFI_TEST_EXPECT_BPCB}
hwcfg-gate: bPMIC (byte ${WIFI_TEST_HWCFG_BPMIC_OFFSET}) = ${WIFI_TEST_EXPECT_BPMIC}, this payload expects ${WIFI_TEST_EXPECT_BPMIC}
hwcfg-gate: VERDICT: PASS. ...
\`\`\`

If it says FAIL, ssh still answers and the report says why, but nothing else
started. Power the device off; nothing has been written to it.

The same lines are in \`dmesg\` as well, so \`dmesg | grep hwcfg-gate\` works if
the file is ever in doubt.

If ssh does not answer at all: the host may not have taken the DHCP lease. Give
the host interface \`192.168.2.1/24\` by hand and try again.

## 4. Read the rest of the report

The same file continues with the kernel banner, whether rtw88 bound and to
what, the MAC, and rtw88's dmesg lines. The MAC is the reading that matters
first:

| MAC | Meaning |
| --- | --- |
| \`${WIFI_TEST_MAC_FACTORY_PREFIX}:...\` | a factory address, so the efuse read correctly |
| \`${WIFI_TEST_MAC_REALTEK_PREFIX}:...\` | the Realtek default: the efuse did not read |
| anything else | random, so the efuse did not read |

On our own unit the efuse reads under rtw88 and the MAC is factory. That part
was never the fault.

The report is a file in RAM, and so is anything \`wifi-listen\` logs: the
partition those normally go to is never mounted here.

## 5. Ask the radio the question

\`\`\`sh
wifi-listen 30
\`\`\`

It puts \`wlan0\` into monitor mode, which is the only interface type that keeps
mac80211 from parking the hardware in idle power save, then sits on channels 1,
6 and 11 for thirty seconds each. Per channel it prints frames received, the
delta on the host controller's interrupt count, and rtw88's CCA and false-alarm
counters.

How to read it, decided in advance (docs/kernel-boot-experiments.md section 36):

| What it prints | What it means |
| --- | --- |
| frames > 0 on any channel | **the radio hears.** Our kernel, our device tree and rtw88 are fine on healthy hardware, and item 228's dead-silicon verdict on our unit stands |
| frames 0, CCA climbing | the baseband hears, nothing reaches the driver: the SDIO in-band interrupt, not the radio |
| frames 0, CCA 0, every channel, full dwell | this working unit is deaf under our stack too, and the verdict is ours to re-open, not the silicon's |

Take the whole file away with you:

\`\`\`sh
scp -i ~/.ssh/libra2_ed25519 root@${USB_NET_ADDR:-192.168.2.2}:${WIFI_TEST_REPORT} .
\`\`\`

## 6. The way out

Hold power until it goes off, then power on normally.

**The device returns to its own stock firmware, untouched.** Nothing in this
procedure wrote a byte to it: the payload lives entirely in RAM, the only thing
it reads off the eMMC is two sectors of the hwconfig record, and no filesystem
on the card is ever mounted. There is nothing to undo and nothing to restore.

## Why the screen stays blank, on purpose

Across the 512 bytes both records share, the two units differ in exactly one
byte: offset 56, ours 114 and the working unit's 125. That is the panel's VCOM
calibration high byte, set per individual e-ink panel at the factory, and it is
not a revision field.

Driving another unit's panel with our VCOM would be wrong even on an identical
board, so this payload never loads the display stack, never loads the
frontlight driver, and never changes a regulator. A blank screen is the design.
RUNBOOK

say "runbook: ${out}/RUNBOOK.md"

# ---------------------------------------------------------------------------
# 7. the record
# ---------------------------------------------------------------------------

initramfs_sha="$(sha256 "${initramfs}")"

{
	echo "libra2-linux wifi test image"
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "version:          $(tr -d '\n' <"${repo}/VERSION")"
	echo ""
	echo "WHAT THIS IS FOR"
	echo "  Our unit's WiFi is dead (DEVIATIONS item 228). Our kernel and"
	echo "  device tree have only ever run on that unit, so nothing yet rules"
	echo "  out that OUR STACK breaks WiFi on healthy hardware. This image"
	echo "  RAM-boots the same stack on a second, working Libra 2 over"
	echo "  fastboot and asks the radio whether it hears. It writes nothing to"
	echo "  that device, at any point, and the way out is a power cycle."
	echo ""
	echo "  RUNBOOK.md, beside this file, is the procedure."
	echo ""
	echo "THE PAYLOAD"
	echo "  image:          ${WIFI_TEST_IMAGE_FILE}"
	echo "  size:           ${imgsize} bytes"
	echo "  sha256:         ${img_sha}"
	echo "  initramfs:      ${WIFI_TEST_INITRAMFS_FILE}"
	echo "  size:           $(size_of "${initramfs}") bytes"
	echo "  sha256:         ${initramfs_sha}"
	echo "  entries:        ${entries}"
	echo ""
	echo "THE STACK UNDER TEST, taken from the phase 2 package unchanged"
	echo "  kernel:         ${PHASE2_KERNEL_FILE} ($(size_of "${kernel}") bytes)"
	echo "  sha256:         $(sha256 "${kernel}")"
	echo "  banner:         ${banner}"
	echo "  device tree:    ${PHASE2_DTB_FILE} ($(size_of "${dtb}") bytes)"
	echo "  sha256:         $(sha256 "${dtb}")"
	echo "  modules:        $(basename "${modtar}") (release ${release})"
	echo "  sha256:         $(sha256 "${modtar}")"
	echo "  rtw88 firmware: rtw88/rtw8723d_fw.bin ($(size_of "${rtw_fw}") bytes)"
	echo "  sha256:         $(sha256 "${rtw_fw}")"
	echo ""
	echo "THE ADDRESSES, from mainline/phase2/fastboot.conf and wifi-test.conf"
	echo "  downloaded to:  ${FASTBOOT_LOAD_ADDR}, ${imgsize} bytes, ending $(printf '0x%08X' "${end_of_download}")"
	echo "  kernel:         ${FASTBOOT_KERNEL_ADDR}, ending $(printf '0x%08X' "${kernel_end}")"
	echo "  ramdisk:        ${WIFI_TEST_RAMDISK_ADDR}, ending $(printf '0x%08X' "${ramdisk_end}")"
	echo "  device tree:    ${FASTBOOT_SECOND_ADDR}, ending $(printf '0x%08X' "${dtb_end}")"
	echo "  highest:        $(printf '0x%08X' "${highest}"), which is ${highest_what}"
	echo "  the line:       ${FASTBOOT_UBOOT_TEXT_BASE}, U-Boot's link address"
	echo "  tags:           ${FASTBOOT_TAGS_ADDR}"
	echo ""
	echo "  WHY THE LINE IS WORTH STATING HERE. This payload is the control for"
	echo "  DEVIATIONS 287: it comes up on the working unit, and the first live"
	echo "  image, which was the only RAM-boot payload this project had ever"
	echo "  placed ABOVE ${FASTBOOT_UBOOT_TEXT_BASE}, did not. Round 8a-2 cut the live"
	echo "  image back under the same line, so the two payloads now differ in"
	echo "  what they carry and not in where they sit. If Live still fails,"
	echo "  boot this one first: it separates the loader from the kernel."
	echo "  cmdline:        ${WIFI_TEST_CMDLINE}"
	echo "                  (read only if bootargs is empty when bootm runs,"
	echo "                   which on the key-entry route it is not)"
	echo ""
	echo "THE SAFETY GATE"
	echo "  /init runs /sbin/hwcfg-gate before it starts anything at all. The"
	echo "  gate reads sector ${WIFI_TEST_HWCFG_SECTOR} of ${WIFI_TEST_HWCFG_DEV}, ${WIFI_TEST_HWCFG_SECTORS} sectors, with dd and"
	echo "  skip=: raw sectors, no mount, no write. It decodes byte"
	echo "  ${WIFI_TEST_HWCFG_BPCB_OFFSET} (bPCB) and byte ${WIFI_TEST_HWCFG_BPMIC_OFFSET} (bPMIC) and requires"
	echo "  bPCB=${WIFI_TEST_EXPECT_BPCB}, bPMIC=${WIFI_TEST_EXPECT_BPMIC}. On anything else it prints the values,"
	echo "  starts the USB link so the refusal can be read, and stops."
	echo "  hwcfg-gate-dryrun.txt is that gate running against both real"
	echo "  captured records and two mutated copies."
	echo ""
	echo "  WHAT THE GATE CANNOT DO, said plainly. It runs in userspace, so by"
	echo "  the time it reads the record the kernel has already applied the"
	echo "  device tree and probed what the tree describes, the PMIC included."
	echo "  A gate that could act before that would have to be a different"
	echo "  device tree, not a script. What this one buys is that the test goes"
	echo "  no further on an unexpected board: no radio, no display, no"
	echo "  regulator changes, and a refusal the operator can read."
	echo ""
	echo "WHAT THE PAYLOAD REPLACES, and why"
	echo "  S00libra2-logs    mounts the FAT partition read-write. No card"
	echo "                    writes on a borrowed device, so: no-op."
	echo "  S40libra2-wifi    production bring-up, wpa_supplicant, e-ink status."
	echo "                    S60libra2-wifi-test does the one thing tested."
	echo "  S45libra2-power   can suspend, which drops the USB gadget, which is"
	echo "                    the only link. No-op."
	echo "  S50crond          nothing in a one-session test needs a scheduler."
	echo "  S99libra2-splash  draws to the panel. Not this session's panel."
	echo ""
	echo "  Kept, because they are the lifeline: S30libra2-usbnet (usb0 at"
	echo "  ${USB_NET_ADDR:-192.168.2.2}) and S50dropbear, both exactly as the p1 rootfs"
	echo "  runs them, with the same baked public key."
	echo ""
	echo "WHAT THE PAYLOAD ADDS TO THE ROUND 1 ROOTFS FOR THE LIFELINE"
	echo "  S05libra2-usbgadget  the shipped gadget builder, byte for byte."
	echo "                    Round 13 turned CONFIG_USB_ETH off, so this"
	echo "                    kernel brings up no gadget by itself: usb0 does"
	echo "                    not exist until this script has built the gadget"
	echo "                    out of configfs and bound it to the controller."
	echo "                    /init runs it before S30libra2-usbnet, and rc.d"
	echo "                    runs the same two in the same order."
	echo "  gadget.conf       the one line that makes THIS gadget the network"
	echo "                    and nothing else. On an installed device the"
	echo "                    same script also builds a drive, with an empty"
	echo "                    removable LUN, so the card can be handed to a"
	echo "                    computer. This payload mounts nothing off the"
	echo "                    card and offers no drive, so there is no way for"
	echo "                    a computer to write to the borrowed device at"
	echo "                    all. libra2-usb, if anybody runs it, looks for"
	echo "                    the storage function, does not find it, and says"
	echo "                    so."
	echo ""
	echo "WHAT IS NOT IN THE PAYLOAD'S PATH"
	echo "  Checked by this build against every script that actually runs, and"
	echo "  again by tests/72-wifi-test-image.sh:"
	echo "    no mkfs and nothing that turns swap on, anywhere;"
	echo "    no mount of an mmcblk device or of LOG_PART;"
	echo "    every dd writes to the gate's own file under /tmp, which is RAM;"
	echo "    no redirection into a storage device node;"
	echo "    /etc/fstab names kernel filesystems and tmpfs, and nothing else;"
	echo "    /etc/inittab is the rootfs's own, with the two swap lines cut."
	echo "  The one read of the card is the gate's: ${WIFI_TEST_HWCFG_SECTORS} sectors at sector"
	echo "  ${WIFI_TEST_HWCFG_SECTOR}, with dd and skip=, no mount."
	echo "  The display stack, the frontlight and the PMIC regulators are never"
	echo "  loaded or touched: the modules are carried, and nothing loads them."
	echo ""
	echo "REBUILDING"
	echo "  ./mainline/phase2.sh wifi-test"
	echo "  Note the order: ./mainline/phase2.sh build wipes out/phase2/ apart"
	echo "  from bench/, this directory included, so build the package first and"
	echo "  this image second."
	echo ""
	echo "Contents:"
	find "${out}" -type f | sed "s|${out}/|  |" | sort
} >"${out}/MANIFEST.txt"

say "wifi test package assembled in ${out}"
say "  NOTHING HAS BEEN BOOTED, FLASHED OR WRITTEN. Read ${out}/RUNBOOK.md."

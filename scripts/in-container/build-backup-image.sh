#!/usr/bin/env bash
#
# Runs INSIDE the build container (docker/Dockerfile), and equally on the host:
# it needs python3, tar, gzip and coreutils and NOTHING ELSE, and it never
# needs root. The payload it builds carries root-owned files, a 0600 ssh key
# and a /dev/console device node, all of which come from tools/mkcpio.py's spec
# file rather than from the build host's filesystem.
#
# What it builds: out/phase2/backup/, the backup pass. A RAM-bootable image
# that is the FIRST step of a browser install.
#
# WHAT IT IS FOR. Every install route in this project takes a backup before it
# writes, except the browser, which could not: fastboot has no read command at
# all (DEVIATIONS 308), so a page cannot copy one byte off a device. This
# payload is booted from RAM before the install writes anything. The device
# copies its own boot region, its stock system and its recovery partition into
# one folder on its own books partition, checks every byte of what it wrote,
# takes the two Realtek Bluetooth blobs off the stock system while they are
# still there, and says Backup complete on the glass.
#
# IT IS NOT BUILT PER RELEASE, and that is the difference from the finisher.
# The finisher carries the sha256 of the three artefacts a release publishes,
# so it can only be built once they are final; this payload carries no hash of
# anything, checks nothing against a release, and copies whatever the device
# in front of it has. So tools/release.sh stages it the way it stages Live: if
# the image is there, it is published.
#
# What it is assembled from, and nothing else:
#   out/rootfs.tar             the round 1 rootfs, the same base the wifi test
#                              payload and the finisher use, which is the one
#                              RAM-boot payload this project has watched come
#                              up (DEVIATIONS 229)
#   out/phase2/modules-*.tar.gz  the module set built beside that kernel
#   out/phase2/libra2-linux/   the phase 2 kernel and device tree
#   mainline/phase2/backup/    /init, the copier, the RAM-boot gate
#   mainline/phase2/wifi-test/hwcfg-gate   the SAME board gate, not a second one
#   installer/harvest-bt-firmware.sh       the SAME harvest, not a second one
#   mainline/rootfs/           the shipped display bring-up and the two
#                              per-unit readers it calls, byte for byte
#
# It builds no code. Everything in this payload that touches a stranger's
# hardware is a file that already runs on this project's own devices.
#
# NOTHING HERE TOUCHES A DEVICE. Every path it writes is under out/phase2.
set -euo pipefail

repo="${REPO_DIR:-/repo}"
out_root="${OUT_DIR:-/out}"

phase2="${out_root}/phase2"
out="${phase2}/backup"
payload="${repo}/mainline/phase2/backup"
gate_payload="${repo}/mainline/phase2/wifi-test"
shipped="${repo}/mainline/rootfs"
harvest="${repo}/installer/harvest-bt-firmware.sh"
font_harvest="${repo}/installer/harvest-kobo-fonts.sh"

die() {
	printf 'build-backup-image: error: %s\n' "$*" >&2
	exit 1
}
say() { printf '==> %s\n' "$*"; }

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
mib() { printf '%d.%d' $(($1 / 1048576)) $((($1 % 1048576) * 10 / 1048576)); }

[ -d "${repo}" ] || die "no ${repo}. Set REPO_DIR if this is not the container."
[ -d "${out_root}" ] || die "no ${out_root}. Set OUT_DIR if this is not the container."

# shellcheck source=mainline/phase2/fastboot.conf
. "${repo}/mainline/phase2/fastboot.conf"
# shellcheck source=mainline/phase2/phase2.conf
. "${repo}/mainline/phase2/phase2.conf"
# shellcheck source=mainline/phase2/backup.conf
. "${repo}/mainline/phase2/backup.conf"
# shellcheck source=layout.conf
. "${repo}/layout.conf"

mkcpio="${repo}/tools/mkcpio.py"
mkbootimg="${repo}/tools/mkbootimg.py"
for f in "${mkcpio}" "${mkbootimg}"; do
	[ -f "${f}" ] || die "${f} is missing"
done
command -v python3 >/dev/null 2>&1 || die "python3 is not on PATH"

# ---------------------------------------------------------------------------
# 1. the inputs, every one of them already built
# ---------------------------------------------------------------------------

fat="${phase2}/${PHASE2_FAT_DIR}"
kernel="${fat}/${PHASE2_KERNEL_FILE}"
dtb="${fat}/${PHASE2_DTB_FILE}"
rootfs_tar="${out_root}/rootfs.tar"
authkeys="${repo}/mainline/rootfs/usr/share/libra2-linux/authorized_keys"

for f in "${kernel}" "${dtb}"; do
	[ -f "${f}" ] ||
		die "${f} is missing. Run ./mainline/phase2.sh build first: this image
is assembled from that package and never rebuilds any part of it."
done
[ -f "${rootfs_tar}" ] ||
	die "${rootfs_tar} is missing. Run ./build.sh rootfs first: this payload's
userspace is the shipped rootfs, not a new one."
[ -f "${authkeys}" ] ||
	die "${authkeys} is missing. That file is the key that opens the device;
without it a session that goes wrong would be unreachable."

# THE WAVEFORM, which this payload may not carry and does not need to.
# DEVIATIONS 316 and 321: p1 ships no epdc.fw, Live ships none, the finisher
# ships none, and this ships none either. It reads the borrowed device's own
# off its raw slot at boot, into this initramfs, which is RAM.
for f in "${shipped}/usr/sbin/libra2-waveform" \
	"${shipped}/etc/libra2-linux/waveform.conf" \
	"${shipped}/usr/sbin/libra2-vcom" \
	"${shipped}/etc/libra2-linux/hwconfig.conf" \
	"${shipped}/etc/init.d/S20libra2-display"; do
	[ -f "${f}" ] ||
		die "${f} is missing from the shipped tree. This payload drives a
panel and it may only do that with that panel's own VCOM and its own waveform
(DEVIATIONS 277 and 321)."
done

for f in "${payload}/init" "${payload}/libra2-backup" "${payload}/ram-boot-gate" \
	"${payload}/RUNBOOK.md" "${gate_payload}/hwcfg-gate" "${harvest}" \
	"${font_harvest}" \
	"${repo}/mainline/phase2/wifi-test.conf" \
	"${repo}/mainline/phase2/backup.conf" "${repo}/layout.conf"; do
	[ -f "${f}" ] || die "${f} is missing"
done

# The shipped gadget builder, and the one file that tells it this payload
# offers no drive. Round 13 turned CONFIG_USB_ETH off, so no kernel builds a
# gadget on its own any more: without this script this payload copies a
# stranger's whole device with nobody able to look at the session.
gadget_init="${shipped}/etc/init.d/S05libra2-usbgadget"
gadget_conf="${repo}/mainline/phase2/gadget.conf"
for f in "${gadget_init}" "${gadget_conf}"; do
	[ -f "${f}" ] ||
		die "${f} is missing. This kernel builds no USB gadget of its own
(DEVIATIONS 359), so without it this payload has no network and no ssh."
done

# THE RAMDISK IS GZIP BECAUSE THE KERNEL CAN READ NOTHING ELSE, the same check
# build-finish-image.sh and build-live-image.sh make and for the same reason:
# this kernel is built CONFIG_RD_GZIP=y with every other initramfs
# decompressor off, so an xz cpio would be a kernel panic with no rootfs
# rather than a smaller ramdisk.
kernel_config="${out_root}/mainline/kernel.config"
case "${BACKUP_RAMDISK_COMPRESSION}" in
gzip) : ;;
*) die "BACKUP_RAMDISK_COMPRESSION is '${BACKUP_RAMDISK_COMPRESSION}' and
tools/mkcpio.py emits nothing else. Read the note beside that constant." ;;
esac
if [ -f "${kernel_config}" ]; then
	grep -q '^CONFIG_RD_GZIP=y' "${kernel_config}" ||
		die "${kernel_config} does not set CONFIG_RD_GZIP=y, so the kernel this
image carries cannot unpack the ramdisk this image carries."
	say "kernel decompressors: RD_GZIP is on, and the ramdisk is gzip"
fi

# Exactly one module set, and it must be the one built beside this kernel.
modtars=()
while IFS= read -r modline; do
	modtars+=("${modline}")
done < <(find "${phase2}" -maxdepth 1 -name 'modules-*.tar.gz' | sort)
[ "${#modtars[@]}" -eq 1 ] ||
	die "expected exactly one modules-*.tar.gz in ${phase2}, found ${#modtars[@]}"
modtar="${modtars[0]}"
release="$(basename "${modtar}")"
release="${release#modules-}"
release="${release%.tar.gz}"

# The kernel's own banner, read out of the compressed image, against the module
# set. A vermagic mismatch here is a payload that boots and then cannot load
# the display stack, which on a device mid-backup looks like a broken product.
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
The display stack would fail to load on vermagic. Rebuild so the kernel, the
phase 2 package and the module set come from one build." ;;
esac

rm -rf "${out}"
mkdir -p "${out}"
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

# Public recovery payloads must not grant the development key access.
# The final overlay also disables password login, even with an old base tar.
if [ "${P1_RELEASE_BUILD:-0}" = 1 ]; then
    authkeys="${work}/empty-authorized-keys"
    : >"${authkeys}"
fi
if [ -n "${P1_BENCH_PUBLIC_KEY:-}" ]; then
    authkeys="${P1_BENCH_PUBLIC_KEY}"
    [ -s "${authkeys}" ] || die "missing explicit bench public key"
fi

# ---------------------------------------------------------------------------
# 2. the geometry this payload expects, against the document it came from
# ---------------------------------------------------------------------------
#
# The card is the authority at run time: the payload reads the MBR and takes
# the three partitions out of it. These constants are the cross-check, and
# they are the numbers docs/boot-chain.md section 7 measured on the
# development unit. Asserted here so an edit to one of them has to be an edit
# somebody meant to make.
boot_chain="${repo}/docs/boot-chain.md"
if [ -f "${boot_chain}" ]; then
	for pair in "${BACKUP_EXPECT_P1_START}:p1 at sector" \
		"${BACKUP_EXPECT_P1_SECTORS}:sectors" \
		"${BACKUP_EXPECT_P2_START}:p2 at" \
		"${BACKUP_EXPECT_P3_START}:p3 at"; do
		value="${pair%%:*}"
		grep -q "${value}" "${boot_chain}" ||
			die "backup.conf expects ${value} and docs/boot-chain.md does not
mention it. The payload's cross-check and the measurement it came from have
parted company."
	done
	say "the expected geometry is the one docs/boot-chain.md measured"
fi

head_bytes=$((BACKUP_EXPECT_P1_START * 512))
p1_bytes=$((BACKUP_EXPECT_P1_SECTORS * 512))
p2_bytes=$((BACKUP_EXPECT_P2_SECTORS * 512))
total_bytes=$((head_bytes + p1_bytes + p2_bytes))
say "what a pass copies: $(mib "${head_bytes}") + $(mib "${p1_bytes}") + $(mib "${p2_bytes}") MiB = $(mib "${total_bytes}") MiB"

# ---------------------------------------------------------------------------
# 3. the initramfs
# ---------------------------------------------------------------------------
#
# Three gzip members, concatenated, the shape the field-proven ssh payload of
# docs/kernel-boot-experiments.md sections 15 and 16 was built in and the one
# the wifi test payload and the finisher use. The kernel unpacks them in order
# and a later entry wins, so the overlay is last.

say "base: ${rootfs_tar}"
python3 "${mkcpio}" from-tar "${rootfs_tar}" -o "${work}/base.cpio.gz"
say "modules: ${modtar}"
python3 "${mkcpio}" from-tar "${modtar}" -o "${work}/modules.cpio.gz"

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

# The scripts this payload will actually run, in one directory, because
# section 4's write list reads the same bytes the device would.
scripts="${work}/scripts"
mkdir -p "${scripts}/etc/init.d"
tar --extract --file "${rootfs_tar}" --directory "${work}" \
	./etc/init.d ./etc/fstab ./etc/inittab 2>/dev/null ||
	die "could not read the init scripts out of ${rootfs_tar}"
cp "${work}/etc/fstab" "${scripts}/etc/fstab"
for name in S30libra2-usbnet S50dropbear; do
	[ -f "${work}/etc/init.d/${name}" ] ||
		die "${rootfs_tar} has no etc/init.d/${name}, and this payload's
lifeline is that script rather than a second implementation of it"
	cp "${work}/etc/init.d/${name}" "${scripts}/etc/init.d/${name}"
done
cp "${payload}/init" "${scripts}/init"
cp "${payload}/libra2-backup" "${scripts}/libra2-backup"
cp "${payload}/ram-boot-gate" "${scripts}/ram-boot-gate"
cp "${gate_payload}/hwcfg-gate" "${scripts}/hwcfg-gate"
cp "${harvest}" "${scripts}/harvest-bt-firmware.sh"
cp "${font_harvest}" "${scripts}/harvest-kobo-fonts.sh"
cp "${shipped}/etc/init.d/S20libra2-display" "${scripts}/etc/init.d/S20libra2-display"
cp "${gadget_init}" "${scripts}/etc/init.d/S05libra2-usbgadget"
cp "${shipped}/usr/sbin/libra2-vcom" "${scripts}/libra2-vcom"
cp "${shipped}/usr/sbin/libra2-waveform" "${scripts}/libra2-waveform"

# --- round 18c: the input helper, because the ending is a key --------------
#
# The backup pass now ends the way stock does: the reader holds the power
# button, the PMIC classifies the hold as its MID PUSH, and the payload draws
# "Powered off." and powers the device down cleanly with the card unmounted.
# The mid push arrives as KEY_POWER2 on the power-key node (mainline patch
# 0031), and libra2-input is the one evdev reader in this project - the shell
# side never parses binary structs.
#
# It is not in out/rootfs.tar: Buildroot does not build it, build-p1-image.sh
# cross-compiles it into the p1 staging tree. So it is cross-compiled here
# from the same source, with the same flags, exactly as that script does, and
# tests/43 exercises that source on the bench compiler.
helper_src="${repo}/mainline/src/libra2-input/libra2-input.c"
[ -f "${helper_src}" ] || die "missing ${helper_src}. Without it this payload
cannot hear the reader's hold, and the ending it draws promises a page it
could not draw."
command -v arm-linux-gnueabihf-gcc >/dev/null 2>&1 ||
	die "no arm-linux-gnueabihf-gcc in the container - rebuild the docker image"
input_helper="${work}/libra2-input"
arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -O2 -static \
	-o "${input_helper}" "${helper_src}" ||
	die "libra2-input would not cross-compile"
chmod 0755 "${input_helper}"
say "libra2-input cross-compiled ($(size_of "${input_helper}") bytes, static)"

# --- round 45b: the inflater the font harvest cannot work without ------------
#
# The reading faces on a stock Kobo are not files a font program can open:
# forty of the forty-five are a QTD container with a zlib stream in it, and
# this payload's busybox has nothing that reads one, any more than the stock
# one does. So the harvest calls qtd-inflate, and the payload carries it.
#
# Cross-compiled here, from the same source and with the same flags the
# installer payload uses, exactly as libra2-input above is.
qtd_src="${repo}/mainline/src/qtd-inflate"
[ -f "${qtd_src}/qtd-inflate.c" ] || die "missing ${qtd_src}/qtd-inflate.c. Without it the
font harvest can take nothing off a stock device, because every face on one is
inside a container this payload could not open."
qtd_helper="${work}/qtd-inflate"
arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -O2 -static \
	-o "${qtd_helper}" "${qtd_src}/qtd-inflate.c" "${qtd_src}/puff.c" ||
	die "qtd-inflate would not cross-compile"
chmod 0755 "${qtd_helper}"
say "qtd-inflate cross-compiled ($(size_of "${qtd_helper}") bytes, static)"

spec="${work}/overlay.spec"
{
	echo "# Generated by scripts/in-container/build-backup-image.sh."
	echo "# The overlay: what the backup pass adds to the shipped rootfs. It"
	echo "# is the last cpio member, so it wins."
	echo ""
	echo "# 1. the boot path and the two gates"
	echo "init file mode=0755 src=${payload}/init"
	echo "sbin/ram-storage-clock file mode=0755 src=${repo}/mainline/phase2/ram-storage-clock"
	echo "sbin/ram-boot-gate file mode=0755 src=${payload}/ram-boot-gate"
	echo "sbin/hwcfg-gate file mode=0755 src=${gate_payload}/hwcfg-gate"
	echo "etc/libra2-linux/wifi-test.conf file mode=0644 src=${repo}/mainline/phase2/wifi-test.conf"
	echo "etc/libra2-linux/backup.conf file mode=0644 src=${repo}/mainline/phase2/backup.conf"
	echo "etc/libra2-linux/layout.conf file mode=0644 src=${repo}/layout.conf"
	echo ""
	echo "# 1b. the gadget, which no kernel builds for us any more, and the"
	echo "#     one line that makes this payload's gadget the network alone."
	echo "etc/init.d/S05libra2-usbgadget file mode=0755 src=${gadget_init}"
	echo "etc/libra2-linux/gadget.conf file mode=0644 src=${gadget_conf}"
	echo ""
	echo "# 2. the copier, and the two harvests it runs against the stock"
	echo "#    system before that system is replaced. Both are the"
	echo "#    INSTALLER'S own scripts, byte for byte. The firmware one knows"
	echo "#    Kobo's names for the Realtek pair, btrtl's names for them, and"
	echo "#    the list of versions somebody has looked at, and it refuses an"
	echo "#    unknown hash. The font one takes the reading faces this device"
	echo "#    was sold with, which are its owner's and are licensed with it."
	echo "sbin/libra2-backup file mode=0755 src=${payload}/libra2-backup"
	echo "${BACKUP_FIRMWARE_HARVEST#/} file mode=0755 src=${harvest}"
	echo "${BACKUP_FONT_HARVEST#/} file mode=0755 src=${font_harvest}"
	echo ""
	echo "# 2b. the evdev reader the ending waits on. The reader's hold"
	echo "#     crosses the PMIC's mid threshold at about four seconds and"
	echo "#     arrives as KEY_POWER2; this is what hears it, and without it"
	echo "#     the payload says so and leaves the hold to the chip's own cut."
	echo "usr/bin/libra2-input file mode=0755 src=${input_helper}"
	echo ""
	echo "# 2c. the inflater the font harvest calls. Every reading face on a"
	echo "#     stock Kobo is inside a container with a zlib stream in it, and"
	echo "#     no busybox has anything that reads one, so without this the"
	echo "#     harvest above would take nothing at all."
	echo "usr/bin/qtd-inflate file mode=0755 src=${qtd_helper}"
	echo ""
	echo "# 3. the SHIPPED display bring-up and the two per-unit readers it"
	echo "#    calls, byte for byte. Not a fork: this payload drives somebody"
	echo "#    else's panel and it does it with the sequence the installed"
	echo "#    system uses."
	echo "etc/init.d/S20libra2-display file mode=0755 src=${shipped}/etc/init.d/S20libra2-display"
	echo "usr/sbin/libra2-vcom file mode=0755 src=${shipped}/usr/sbin/libra2-vcom"
	echo "usr/sbin/libra2-waveform file mode=0755 src=${shipped}/usr/sbin/libra2-waveform"
	echo "etc/libra2-linux/hwconfig.conf file mode=0644 src=${shipped}/etc/libra2-linux/hwconfig.conf"
	echo "etc/libra2-linux/waveform.conf file mode=0644 src=${shipped}/etc/libra2-linux/waveform.conf"
	echo ""
	echo "# 4. the console the kernel hands init, built without root"
	echo "dev dir mode=0755"
	echo "dev/console char mode=0600 major=5 minor=1"
	echo ""
	echo "# 5. the key, and the modes dropbear insists on"
	echo "root dir mode=0700"
	echo "root/.ssh dir mode=0700"
	echo "root/.ssh/authorized_keys file mode=0600 src=${authkeys}"
	echo "etc/default/dropbear file mode=0644 src=${shipped}/etc/default/dropbear"
	echo ""
	echo "# 6. where the two mounts go"
	echo "${BACKUP_ROOTFS_MOUNT#/} dir mode=0755"
	echo "${LOG_MOUNTPOINT#/} dir mode=0755"
} >"${spec}"

say "overlay: $(grep -c '^[^#]' "${spec}" | tr -d ' ') entries"
python3 "${mkcpio}" from-spec "${spec}" --provided "${work}/provided.txt" \
	-o "${work}/overlay.cpio.gz"

initramfs="${out}/${BACKUP_INITRAMFS_FILE}"
cat "${work}/base.cpio.gz" "${work}/modules.cpio.gz" "${work}/overlay.cpio.gz" \
	>"${initramfs}"
initramfs_size="$(size_of "${initramfs}")"
say "initramfs: ${initramfs_size} bytes ($(mib "${initramfs_size}") MiB), three gzip members"

python3 "${mkcpio}" list "${initramfs}" >"${out}/initramfs-listing.txt"
entries="$(wc -l <"${out}/initramfs-listing.txt" | tr -d ' ')"
say "listing: ${entries} entries"

awk '{print $5}' "${out}/initramfs-listing.txt" >"${work}/names.txt"

# The payload's own files, and EVERY TOOL IT CALLS BY NAME. The tool list is
# not decoration: this payload copies 700 MB and checks it, and a missing
# md5sum would be a backup nobody had verified, discovered on the glass.
required=(
	"init"
	"sbin/ram-boot-gate"
	"sbin/hwcfg-gate"
	"sbin/libra2-backup"
	"${BACKUP_FIRMWARE_HARVEST#/}"
	"${BACKUP_FONT_HARVEST#/}"
	"etc/libra2-linux/wifi-test.conf"
	"etc/libra2-linux/backup.conf"
	"etc/libra2-linux/layout.conf"
	"etc/libra2-linux/hwconfig.conf"
	"etc/libra2-linux/waveform.conf"
	"etc/libra2-linux/gadget.conf"
	"etc/init.d/S05libra2-usbgadget"
	"etc/init.d/S20libra2-display"
	"etc/init.d/S30libra2-usbnet"
	"etc/init.d/S50dropbear"
	"usr/sbin/libra2-vcom"
	"usr/sbin/libra2-waveform"
	"usr/bin/fbink"
	"usr/bin/libra2-input"
	"usr/sbin/dropbear"
	"usr/share/libra2-linux/os-name"
	"root/.ssh/authorized_keys"
	"dev/console"
	"bin/busybox"
	"bin/dd"
	"bin/df"
	"bin/mount"
	"bin/umount"
	"bin/sync"
	"bin/date"
	"sbin/poweroff"
	"usr/bin/md5sum"
	"usr/bin/sha256sum"
	"usr/bin/od"
	"usr/bin/tee"
	"usr/bin/awk"
	"usr/bin/cut"
	"lib/modules/${release}/modules.dep"
)
for path in "${required[@]}"; do
	grep -qx "${path}" "${work}/names.txt" ||
		die "the assembled initramfs has no ${path}"
done
say "every required path is in the image, tools included"

# The kernel has to be able to mount what this payload mounts. vfat for the
# books partition it writes into, ext4 for the stock system it reads the
# Bluetooth blobs off. Either one missing is a payload that comes up, draws a
# refusal and copies nothing.
if [ -f "${kernel_config}" ]; then
	for opt in CONFIG_VFAT_FS CONFIG_EXT4_FS; do
		grep -qE "^${opt}=[ym]" "${kernel_config}" ||
			die "${kernel_config} does not set ${opt}, so this payload cannot
mount the partition it writes into or the one it reads."
	done
	say "the kernel can mount vfat and ext4, which is both of this payload's mounts"
fi

# And the one path that must NOT be in it. DEVIATIONS 316 and 321: no image
# this project publishes carries E Ink's waveform, and this one is published
# beside the release.
if grep -qx 'lib/firmware/imx/epdc/epdc.fw' "${work}/names.txt"; then
	die "this image carries lib/firmware/imx/epdc/epdc.fw. That is E Ink's
per-panel waveform and it is not ours to hand out. The payload reads the
borrowed device's own off its raw slot at boot instead."
fi
say "and no E Ink waveform is in it: it reads the device's own at boot"

# The gate, the harvest, the display bring-up and the two readers have to be
# the SHIPPED files, not copies that have drifted. Checked out of the
# assembled archive rather than out of the spec, because the spec is intent.
for pair in "sbin/hwcfg-gate:${gate_payload}/hwcfg-gate" \
	"${BACKUP_FIRMWARE_HARVEST#/}:${harvest}" \
	"${BACKUP_FONT_HARVEST#/}:${font_harvest}" \
	"etc/init.d/S20libra2-display:${shipped}/etc/init.d/S20libra2-display" \
	"etc/init.d/S05libra2-usbgadget:${gadget_init}" \
	"etc/libra2-linux/gadget.conf:${gadget_conf}" \
	"usr/sbin/libra2-vcom:${shipped}/usr/sbin/libra2-vcom" \
	"usr/sbin/libra2-waveform:${shipped}/usr/sbin/libra2-waveform"; do
	inside="${pair%%:*}"
	source_file="${pair##*:}"
	python3 "${mkcpio}" cat "${initramfs}" "${inside}" >"${work}/from-image.bin"
	cmp -s "${source_file}" "${work}/from-image.bin" ||
		die "${inside} in this image is not ${source_file}"
done
say "the board gate, the harvest, the gadget builder, the display bring-up and the two readers are the shipped files"

grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}" ||
	die "${gadget_conf} no longer empties USB_GADGET_STORAGE_FUNCTION, so this
payload would offer a computer a drive onto the very card it is copying."
say "and this payload's gadget is the network alone, with no drive on it"

# The two gates come first, in that order, asserted against /init's own text
# rather than against intent. The RAM gate is first of all: everything after
# it is written for a root filesystem in RAM.
ram_line="$(grep -n 'BACKUP_RAM_GATE' "${payload}/init" | grep -v '^[0-9]*:#' | tail -1 | cut -d: -f1)"
gate_line="$(grep -n 'BACKUP_HWCFG_GATE' "${payload}/init" | grep -v '^[0-9]*:#' | tail -1 | cut -d: -f1)"
first_service="$(grep -n '^[^#]*\(S05libra2-usbgadget\|S30libra2-usbnet\|S50dropbear\|S20libra2-display\|libra2-backup$\)' "${payload}/init" | head -1 | cut -d: -f1)"
[ -n "${ram_line}" ] || die "/init never runs the RAM-boot gate"
[ -n "${gate_line}" ] || die "/init never runs the board gate"
[ -n "${first_service}" ] || die "/init starts nothing at all"
[ "${ram_line}" -lt "${gate_line}" ] ||
	die "/init runs the board gate before the RAM-boot gate"
[ "${gate_line}" -lt "${first_service}" ] ||
	die "/init starts something before it runs the gates"
say "the RAM-boot gate runs first, then the board gate, then anything else"

# And the gadget is built before the network is configured on it. Round 13
# turned CONFIG_USB_ETH off, so usb0 does not exist until S05 has bound the
# gadget: S30 first would find no interface and give up, and this payload
# would copy a stranger's device with no way to look at the session.
s05_line="$(grep -n '^[^#]*S05libra2-usbgadget' "${payload}/init" | head -1 | cut -d: -f1)"
s30_line="$(grep -n '^[^#]*S30libra2-usbnet' "${payload}/init" | head -1 | cut -d: -f1)"
[ -n "${s05_line}" ] || die "/init never starts S05libra2-usbgadget"
[ -n "${s30_line}" ] || die "/init never starts S30libra2-usbnet"
[ "${s05_line}" -lt "${s30_line}" ] ||
	die "/init starts S30libra2-usbnet before S05libra2-usbgadget, so usb0 does
not exist yet when the network is configured on it"
say "the gadget is built before the network is configured on it"

# ---------------------------------------------------------------------------
# 4. the write list
# ---------------------------------------------------------------------------
#
# Live's claim is that nothing in it can write to the borrowed device. This
# payload cannot make that claim: it writes 700 MB. What it has instead is a
# LIST two items long, stated in backup.conf, and checked here against the
# bytes of every script the payload runs:
#
#   1. files inside one new folder on the FAT partition;
#   2. temporary files under /tmp, which is a tmpfs, which is RAM.
#
# NO DEVICE NODE IS WRITTEN ANYWHERE. That is the strongest thing this build
# can check and it is checked three ways below.

refuse() {
	printf '%s\n' "$2" >&2
	die "$1"
}

# Rule A. Making a filesystem or turning on swap has no business in this
# payload in any form. It writes files into a filesystem that already exists
# and it creates nothing else.
hits="$(grep -rnE 'mkfs|mkswap|swapon|swapoff' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs makes a filesystem or
touches swap. Both are out." "${hits}"

# Rule B. Every dd that WRITES goes to a temporary file, and there is no
# exception, because this payload has no business writing a raw device at all.
# The allowlist is written out one entry per line with what it is, because a
# regular expression full of shell variable names is exactly the kind of check
# that quietly stops matching anything.
#
#   of="${tmp}"           the board gate's and libra2-vcom's sector reads
#   of="${hdr}" / "${wbf}"   libra2-waveform reading its record and its slot
#   of="${rp_mbr}"        libra2-backup reading the partition table
#   of="${cs_tmp}"        libra2-backup reading the hwconfig record
# shellcheck disable=SC2016  # the patterns are literal text, not expansions
allowed='of="\$\{tmp\}"|of="\$\{hdr\}"|of="\$\{wbf\}"|of="\$\{rp_mbr\}"|of="\$\{cs_tmp\}"'
hits="$(grep -rn 'of=' "${scripts}" | grep -vE "${allowed}" || true)"
[ -z "${hits}" ] || refuse "a dd in this payload writes to something that is
not on the write list in mainline/phase2/backup.conf." "${hits}"

# And the two names of this payload's own are temporary files under /tmp, not
# names that happen to look like it.
# shellcheck disable=SC2016  # the assignments as written
for assign in 'rp_mbr="${work}/' 'cs_tmp="${work}/'; do
	grep -qF "${assign}" "${scripts}/libra2-backup" ||
		die "libra2-backup no longer assigns ${assign}..., so a name on the dd
allowlist is no longer a file under /tmp."
done

# Rule C. No redirection into a storage device node, anywhere, and no tee into
# one either. tee is how the copy is written, so it gets its own check.
hits="$(grep -rnE '>>?[[:space:]]*"?/dev/(mmcblk|sd)' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs redirects output into a
storage device node." "${hits}"
# shellcheck disable=SC2016  # the tee call as written
tees="$(grep -rn 'tee ' "${scripts}" | grep -v 'tee "${cp_dest}"' || true)"
[ -z "${tees}" ] || refuse "there is a tee in this payload that is not the one
that writes the copy." "${tees}"

# Rule D. Every redirection in the copier goes to the folder it made, to the
# report, to a temporary file, to the one /proc knob it uses, or to the one
# sysfs knob round 18c added. Anything else is a write nobody listed.
#
# THE SYSFS KNOB, stated rather than waved through: the copier raises the
# frontlight before the page that asks the reader to hold the power button,
# because on E Ink nothing goes dark and the light going out is the only cue
# the hardware gives. It is the cool channel's brightness file and nothing
# else. It is not storage, it is not the card, and it survives exactly as long
# as the device is on; the write list in backup.conf is about what this
# payload leaves behind, and this leaves nothing behind.
bad="$(grep -nE '(^|[^0-9])>>?[[:space:]]*"' "${scripts}/libra2-backup" |
	grep -vE '>>?"\$\{(BACKUP_REPORT|folder|hf_dir|work)\}' |
	grep -vE '>>?"\$\{FRONTLIGHT_COOL_NODE\}"' |
	grep -vE '^[0-9]+:[[:space:]]*#' || true)"
[ -z "${bad}" ] || refuse "a redirection in libra2-backup goes somewhere that
is not the backup folder, the report, a temporary file or the frontlight." "${bad}"
# And the frontlight knob is the cool channel under /sys, named, not a path
# that happens to be in a variable of that name.
grep -qF 'FRONTLIGHT_COOL_NODE=/sys/class/backlight/' "${scripts}/libra2-backup" ||
	die "libra2-backup no longer sets FRONTLIGHT_COOL_NODE to a path under
/sys/class/backlight, so the one redirection Rule D allows outside the backup
folder is no longer the frontlight."

# Rule E. The mounts. Two of them, both in libra2-backup, both named in
# backup.conf, and the system one is READ ONLY.
mounts="$(grep -rnE '(^|[;&|[:space:]])mount[[:space:]]' "${scripts}" |
	grep -E 'mmcblk|LOG_PART|\$\{part1\}' |
	grep -vE '^[^:]*:[0-9]+:[[:space:]]*#' |
	grep -vE '(say|echo|printf|logger)[[:space:]]' || true)"
[ -n "${mounts}" ] || refuse "no script in this payload mounts the card, so
there is nowhere for the backup to go. That is not this payload." "(nothing)"
bad="$(printf '%s\n' "${mounts}" | grep -v '/libra2-backup:' || true)"
[ -z "${bad}" ] || refuse "a card mount happens somewhere other than the
copier, which is the one script that states its mounts." "${bad}"
# shellcheck disable=SC2016  # the mounts as written, matched literally
for verb in 'mount -t vfat -o "${BACKUP_MOUNT_OPTIONS}" "${LOG_PART}"' \
	'mount -t ext4 -o ro "${part1}"'; do
	grep -qF "${verb}" "${scripts}/libra2-backup" ||
		die "libra2-backup no longer carries the mount '${verb}', so the write
list in backup.conf and the code have parted company."
done
# The system partition is the one the install is about to overwrite. It is
# mounted to read two files off it and it may never be mounted any other way.
# shellcheck disable=SC2016  # likewise
bad="$(grep -n 'mount -t ext4' "${scripts}/libra2-backup" | grep -v '\-o ro' || true)"
[ -z "${bad}" ] || refuse "the system partition is mounted writable
somewhere." "${bad}"
umounts="$(grep -c 'umount' "${scripts}/libra2-backup" || true)"
[ "${umounts}" -ge 2 ] ||
	die "libra2-backup mounts two card partitions and unmounts ${umounts}"

# Rule F. /etc/fstab decides what "mount -a" does, and /init runs it. Nothing
# in it may be a card partition, and there may be no swap line at all.
if grep -vE '^[[:space:]]*#' "${scripts}/etc/fstab" | grep -qE 'mmcblk|swap'; then
	die "/etc/fstab names a card partition or a swap entry; mount -a would act on it"
fi

# Rule G. It never reboots, and it powers off exactly once: as the answer to
# the reader's own hold on the power button.
#
# ROUND 18C SPLIT THIS RULE IN TWO, and the half that matters is unchanged. A
# REBOOT is still out, absolutely, in every script this payload runs: there is
# no way back into fastboot from a running kernel on this device, so a payload
# that restarted the device would put the reader in front of Kobo's own system
# with no door back into the install.
#
# A POWER OFF is the opposite of that. The reader holds the button, the PMIC
# classifies the hold as its mid push about four seconds in, and libra2-backup
# answers it by drawing "Powered off.", unmounting the card and going down
# cleanly instead of letting the rail cut at about ten seconds in the middle
# of whatever the card was doing. That call is allowed in the copier and
# nowhere else, it is 'poweroff -f' because PID 1 here is /init and not
# busybox init, and there may be only one of it.
reboots="$(grep -rnE '(^|[;&|[:space:]])(reboot|halt)([[:space:]]|$)' \
	"${scripts}/init" "${scripts}/libra2-backup" "${scripts}/ram-boot-gate" |
	grep -vE ':[0-9]+:[[:space:]]*#' | grep -v 'power-cycle' || true)"
[ -z "${reboots}" ] || refuse "this payload reboots the device, and it must
not: there is no way back into fastboot from a running kernel on this device,
so the reader's own power cycle is the install's only door." "${reboots}"

offs="$(grep -rnE '(^|[;&|[:space:]])poweroff([[:space:]]|$)' \
	"${scripts}/init" "${scripts}/libra2-backup" "${scripts}/ram-boot-gate" |
	grep -vE ':[0-9]+:[[:space:]]*#' || true)"
stray="$(printf '%s\n' "${offs}" | grep -v '^$' | grep -v '/libra2-backup:' || true)"
[ -z "${stray}" ] || refuse "a script other than the copier powers this device
off. The copier is the only one that knows the card is unmounted and the whole
run is on it." "${stray}"
calls="$(grep -cE '(^|[;&|[:space:]])poweroff -f$' "${scripts}/libra2-backup" || true)"
[ "${calls}" = "1" ] ||
	die "libra2-backup has ${calls} 'poweroff -f' calls and there may be
exactly one, at the end, after the card is unmounted."
tail -n 1 "${scripts}/libra2-backup" | grep -qE '^poweroff -f$' ||
	die "the last line of libra2-backup is not 'poweroff -f'. The power off is
the end of this payload and nothing may run after it."

say "write list: files in one folder on the FAT partition, and temporary files"
say "  in RAM. No device node is written, no filesystem is made, the system"
say "  partition is mounted read only, nothing reboots, and the one power off"
say "  is the copier's answer to the reader's own hold."

# ---------------------------------------------------------------------------
# 5. the boot image, and the memory map it has to fit
# ---------------------------------------------------------------------------

image="${out}/${BACKUP_IMAGE_FILE}"
python3 "${mkbootimg}" \
	--kernel "${kernel}" \
	--ramdisk "${initramfs}" \
	--second "${dtb}" \
	--cmdline "${BACKUP_CMDLINE}" \
	--name "${BACKUP_IMAGE_NAME}" \
	--page-size "${FASTBOOT_PAGE_SIZE}" \
	--kernel-addr "${FASTBOOT_KERNEL_ADDR}" \
	--ramdisk-addr "${BACKUP_RAMDISK_ADDR}" \
	--second-addr "${FASTBOOT_SECOND_ADDR}" \
	--tags-addr "${FASTBOOT_TAGS_ADDR}" \
	-o "${image}"

imgsize="$(size_of "${image}")"
kernel_size="$(size_of "${kernel}")"
dtb_size="$(size_of "${dtb}")"
end_of_download=$((FASTBOOT_LOAD_ADDR + imgsize))
kernel_end=$((FASTBOOT_KERNEL_ADDR + kernel_size))
dtb_end=$((FASTBOOT_SECOND_ADDR + dtb_size))
ramdisk_end=$((BACKUP_RAMDISK_ADDR + initramfs_size))

# THE LINE, and it may not drift the way Live's did (DEVIATIONS 287).
[ "$((BACKUP_CEILING))" -eq "$((FASTBOOT_UBOOT_TEXT_BASE))" ] ||
	die "BACKUP_CEILING is ${BACKUP_CEILING} and FASTBOOT_UBOOT_TEXT_BASE is
${FASTBOOT_UBOOT_TEXT_BASE}. They may not differ without a boot that proves it."

# do_boota() and bootm copy out of the downloaded image while it still sits at
# FASTBOOT_LOAD_ADDR, so nothing they copy TO may overlap what they copy FROM.
for pair in "the kernel:${FASTBOOT_KERNEL_ADDR}" \
	"the device tree:${FASTBOOT_SECOND_ADDR}" \
	"the ramdisk:${BACKUP_RAMDISK_ADDR}"; do
	what="${pair%%:*}"
	addr="${pair##*:}"
	[ "${end_of_download}" -le "$((addr))" ] ||
		die "the image is ${imgsize} bytes, so the download reaches $(printf '0x%08X' "${end_of_download}"),
past ${addr} where ${what} is copied to. Nothing here is optional, so the
answer is a smaller base, not a higher address."
done

[ "${imgsize}" -le "$((FASTBOOT_BUF_SIZE))" ] ||
	die "cb_download() refuses anything over $((FASTBOOT_BUF_SIZE))"
[ "${kernel_end}" -le "$((FASTBOOT_SECOND_ADDR))" ] ||
	die "the kernel would reach $(printf '0x%08X' "${kernel_end}"), over the device tree"
[ "${dtb_end}" -le "$((BACKUP_RAMDISK_ADDR))" ] ||
	die "the device tree would reach $(printf '0x%08X' "${dtb_end}"), over the ramdisk"

[ "${end_of_download}" -le "$((BACKUP_CEILING))" ] ||
	die "the DOWNLOADED image is ${imgsize} bytes and reaches $(printf '0x%08X' "${end_of_download}"), past ${BACKUP_CEILING}"
[ "${ramdisk_end}" -le "$((BACKUP_CEILING))" ] ||
	die "the RESIDENT ramdisk is ${initramfs_size} bytes at ${BACKUP_RAMDISK_ADDR} and
reaches $(printf '0x%08X' "${ramdisk_end}"), past ${BACKUP_CEILING}"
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
[ "${highest}" -le "$((BACKUP_CEILING))" ] ||
	die "the highest address this payload touches is $(printf '0x%08X' "${highest}") (${highest_what}), past ${BACKUP_CEILING}"

# And inside the memory the KERNEL is given, which is tighter than the DRAM
# the bootloader sees: the NTX command line says mem=509M.
mem509_end=$((0x80000000 + 509 * 1024 * 1024))
[ "${highest}" -le "${mem509_end}" ] ||
	die "the payload reaches $(printf '0x%08X' "${highest}"), past mem=509M where the
kernel cannot see it"

headroom_image=$((FASTBOOT_KERNEL_ADDR - end_of_download))
headroom_ramdisk=$((BACKUP_CEILING - ramdisk_end))

say "image: ${imgsize} bytes ($(mib "${imgsize}") MiB)"
say "  downloaded to ${FASTBOOT_LOAD_ADDR}, ending $(printf '0x%08X' "${end_of_download}")"
say "  kernel  ${FASTBOOT_KERNEL_ADDR}  (${kernel_size} bytes), ending $(printf '0x%08X' "${kernel_end}")"
say "  dtb     ${FASTBOOT_SECOND_ADDR}  (${dtb_size} bytes), ending $(printf '0x%08X' "${dtb_end}")"
say "  ramdisk ${BACKUP_RAMDISK_ADDR}  (${initramfs_size} bytes), ending $(printf '0x%08X' "${ramdisk_end}")"
say "  highest address touched: $(printf '0x%08X' "${highest}") (${highest_what})"
say "  the line: ${BACKUP_CEILING}, with $(mib "${headroom_image}") MiB spare below the kernel"
say "  and $(mib "${headroom_ramdisk}") MiB spare above the ramdisk"

# ---------------------------------------------------------------------------
# 6. the runbook, written for the device's owner
# ---------------------------------------------------------------------------
#
# It lives in the tree, at mainline/phase2/backup/RUNBOOK.md, and this fills in
# the numbers, exactly as build-live-image.sh does for Live's. Literal string
# replacement in python rather than sed, because a sha256 and a path in the
# same pass through sed is a delimiter waiting to be met, and the build
# REFUSES if any @PLACEHOLDER@ survives.

img_sha="$(sha256 "${image}")"
initramfs_sha="$(sha256 "${initramfs}")"
os_name_file="${repo}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"
os_name="$(tr -d '\r\n' <"${os_name_file}" 2>/dev/null)"
[ -n "${os_name}" ] || die "no product name at ${os_name_file}"

python3 - "${payload}/RUNBOOK.md" "${out}/RUNBOOK.md" <<PY_RUNBOOK
import re, sys

src, dst = sys.argv[1], sys.argv[2]
values = {
    "OS_NAME": "${os_name}",
    "IMAGE_FILE": "${BACKUP_IMAGE_FILE}",
    "IMAGE_BYTES": "${imgsize}",
    "IMAGE_MIB": "$(mib "${imgsize}")",
    "IMAGE_KB": "$((imgsize / 1024))",
    "IMAGE_SHA256": "${img_sha}",
    "HEAD_MIB": "$((head_bytes / 1048576))",
    "P1_MIB": "$((p1_bytes / 1048576))",
    "P2_MIB": "$((p2_bytes / 1048576))",
    "TOTAL_MB": "$((total_bytes / 1000000))",
    "USB_NET_ADDR": "${USB_NET_ADDR:-192.168.2.2}",
    "LOG_MOUNTPOINT": "${LOG_MOUNTPOINT}",
    "LOG_SUBDIR": "${LOG_SUBDIR}",
    "BACKUP_SUBDIR": "${BACKUP_SUBDIR}",
    "BACKUP_REPORT": "${BACKUP_REPORT}",
}

text = open(src).read()

# The template's own comment block explains the substitution to whoever edits
# it; the shipped runbook is for an owner and does not carry build machinery.
text = re.sub(r"^<!--.*?-->\n\n", "", text, count=1, flags=re.S)

for key, value in values.items():
    text = text.replace("@%s@" % key, value)

left = sorted(set(re.findall(r"@[A-Z][A-Z0-9_]*@", text)))
if left:
    sys.stderr.write(
        "build-backup-image: the runbook template still has %s after "
        "substitution.\nEvery placeholder needs a value in "
        "build-backup-image.sh section 6.\n" % ", ".join(left)
    )
    raise SystemExit(1)

open(dst, "w").write(text)
PY_RUNBOOK

say "runbook: ${out}/RUNBOOK.md"

# ---------------------------------------------------------------------------
# 7. the record
# ---------------------------------------------------------------------------

{
	echo "${os_name} install, the backup pass"
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "version:          $(tr -d '\n' <"${repo}/VERSION")"
	echo ""
	echo "WHAT THIS IS"
	echo "  The backup pass. A RAM-booted payload the browser installer sends"
	echo "  BEFORE it writes anything. The device copies its own boot region,"
	echo "  its stock system and its recovery partition into one folder on"
	echo "  its own books partition, checks every byte back off the card, and"
	echo "  takes the two Realtek Bluetooth blobs off the stock system while"
	echo "  they are still there."
	echo ""
	echo "  It exists because fastboot has no read command at all"
	echo "  (DEVIATIONS 308), so the browser route was the only route in this"
	echo "  project that could not take a backup first."
	echo ""
	echo "  It never reboots the device, and it must not: there is no way"
	echo "  into fastboot from a running kernel on this device, because"
	echo "  check_fastboot() calls run_command(\"fastboot\", 0) with argc == 1"
	echo "  and cmd/fastboot.c:86 answers with a usage message"
	echo "  (docs/fastboot-entry.md section 2.7). So the reader powers the"
	echo "  device off and repeats the button sequence for the install, and"
	echo "  the page says exactly when."
	echo ""
	echo "THE PAYLOAD"
	echo "  image:          ${BACKUP_IMAGE_FILE}"
	echo "  size:           ${imgsize} bytes ($(mib "${imgsize}") MiB)"
	echo "  sha256:         ${img_sha}"
	echo "  initramfs:      ${BACKUP_INITRAMFS_FILE}"
	echo "  size:           ${initramfs_size} bytes ($(mib "${initramfs_size}") MiB)"
	echo "  sha256:         ${initramfs_sha}"
	echo "  entries:        ${entries}"
	echo ""
	echo "  It carries no hash of any release artefact and checks nothing"
	echo "  against one, so unlike the finisher it is not built per release."
	echo ""
	echo "WHAT IT COPIES, and how much of it"
	echo "  the head        sector 0 to $((BACKUP_EXPECT_P1_START - 1)), $((head_bytes / 1048576)) MiB: the MBR, the serial"
	echo "                  number block, u-boot.imx, the hwconfig record, the"
	echo "                  NTX firmware slot, the device tree and the header"
	echo "                  sector the loader reads on every boot, the"
	echo "                  environment block, the kernel slot, THIS PANEL'S"
	echo "                  OWN E INK WAVEFORM and the boot logo. Copied whole"
	echo "                  rather than slot by slot, so no slot can be left"
	echo "                  out of it by an edit nobody propagated."
	echo "  the system      the whole of p1, $((p1_bytes / 1048576)) MiB. This is what the install"
	echo "                  overwrites."
	echo "  the recovery    the whole of p2, $((p2_bytes / 1048576)) MiB. The install never writes it"
	echo "                  and the factory restore rebuilds the device from"
	echo "                  it, so this is the one region a reader does not"
	echo "                  need a copy of. It is copied anyway: it is the"
	echo "                  net, and a net nobody has a copy of is a net you"
	echo "                  find out about once."
	echo "  total           $((total_bytes / 1000000)) MB, checked by reading it back off the card"
	echo "                  after the page cache is dropped."
	echo ""
	echo "  The card is the authority on its own geometry: the payload reads"
	echo "  the MBR and takes the three partitions out of it. The numbers"
	echo "  above are backup.conf's cross-check, which is what"
	echo "  docs/boot-chain.md section 7 measured, and a device whose table"
	echo "  says something else is refused rather than half copied."
	echo ""
	echo "WHAT IT WRITES, in full"
	echo "  1. files inside one new folder,"
	echo "     ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/${BACKUP_SUBDIR}/<date>-<serial>/,"
	echo "     on the FAT partition, mounted read-write;"
	echo "  2. the two Bluetooth blobs and their checksums under"
	echo "     ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/${BT_FIRMWARE_SUBDIR}/${BT_FIRMWARE_DIR##*/}/,"
	echo "     which is where S47libra2-bluetooth looks for them at boot;"
	echo "  3. temporary files under /tmp, which is a tmpfs, which is RAM."
	echo ""
	echo "  NO DEVICE NODE IS WRITTEN. Checked by this build against every"
	echo "  script the payload runs, and again by tests/8N-backup-image.sh:"
	echo "  every dd that writes goes to a named temporary file, nothing"
	echo "  redirects into a storage device node, the one tee is the one that"
	echo "  writes the copy, no mkfs, nothing that touches swap, and no card"
	echo "  partition in /etc/fstab. The system partition is mounted READ"
	echo "  ONLY."
	echo ""
	echo "THE TWO GATES"
	echo "  /init runs the RAM-boot gate first, before anything at all."
	echo "  Everything in this payload is written for a root filesystem in"
	echo "  RAM, and it reads /proc/cmdline and /proc/mounts to be sure it"
	echo "  has one: a stock card boot carries root=/dev/mmcblk0p1 and a"
	echo "  fastboot RAM boot carries no root= at all, both measured. Its"
	echo "  refusal starts NOTHING, not even ssh, because on that path the"
	echo "  filesystem these scripts run from is on the card."
	echo ""
	echo "  Then ${BACKUP_HWCFG_GATE}, and it is the SAME script the wifi"
	echo "  test payload, Live and the finisher use, byte for byte, reading"
	echo "  the same expected bytes out of ${BACKUP_HWCFG_CONF}."
	echo "  There is one board gate in this project, not four. A refused"
	echo "  session starts the USB network and ssh and NOTHING else, and does"
	echo "  not draw on the panel: bringing the panel up means raising the"
	echo "  EPD PMIC's rails on a board whose bytes we do not recognise,"
	echo "  which is the thing the gate exists to prevent. DEVIATIONS 335."
	echo ""
	echo "  It also refuses if hwconfig bSysPartType does not read"
	echo "  ${BACKUP_EXPECT_SYSPARTTYPE}, because the two plausible values disagree about which"
	echo "  partition is the rootfs and which is the recovery filesystem, and"
	echo "  a backup with those two labelled the wrong way round is a restore"
	echo "  that puts the recovery filesystem where the system goes."
	echo ""
	echo "BLUETOOTH, and what this payload changes about it"
	echo "  btrtl asks for rtl_bt/${BT_FIRMWARE_FW} and"
	echo "  rtl_bt/${BT_FIRMWARE_CONFIG}, and NEITHER IS IN"
	echo "  LINUX-FIRMWARE. Every Libra 2 has its own copy on its own stock"
	echo "  system under Kobo's names, and until this round a browser install"
	echo "  overwrote that system from outside with nothing running, so there"
	echo "  was no moment at which anything could take a copy. This payload"
	echo "  IS that moment. It runs installer/harvest-bt-firmware.sh, byte"
	echo "  for byte, which checks both blobs against the list of versions"
	echo "  somebody has looked at and refuses an unknown hash rather than"
	echo "  installing it with a warning, and it leaves the pair on the card"
	echo "  where S47libra2-bluetooth picks them up on the first boot of the"
	echo "  installed system."
	echo ""
	echo "THE LIFELINE"
	echo "  /init starts three scripts, in this order, on both paths past the"
	echo "  board gate:"
	echo "    S05libra2-usbgadget  builds the USB gadget out of configfs and"
	echo "                      binds it. The shipped script, byte for byte."
	echo "    S30libra2-usbnet  gives usb0 ${USB_NET_ADDR:-192.168.2.2} and leases the host its"
	echo "                      address, exactly as the p1 rootfs runs it."
	echo "    S50dropbear       ssh, with the same baked public key."
	echo ""
	echo "  THE GADGET HERE IS THE NETWORK AND NO DRIVE. A payload copying a"
	echo "  card has no business offering a computer a way to write to it."
	echo ""
	echo "THE SYSTEM INSIDE IT"
	echo "  base:           ${rootfs_tar}"
	echo "  modules:        ${release}, from ${modtar}"
	echo "  kernel:         ${PHASE2_KERNEL_FILE} (${kernel_size} bytes)"
	echo "  banner:         ${banner}"
	echo "  device tree:    ${PHASE2_DTB_FILE} (${dtb_size} bytes)"
	echo "  no E Ink waveform is in this image. It reads the borrowed"
	echo "  device's own off its raw slot at boot, into the initramfs, which"
	echo "  is RAM (DEVIATIONS 316 and 321)."
	echo ""
	echo "THE ADDRESSES, from mainline/phase2/fastboot.conf and backup.conf"
	echo "  downloaded to:  ${FASTBOOT_LOAD_ADDR}, ${imgsize} bytes, ending $(printf '0x%08X' "${end_of_download}")"
	echo "  kernel:         ${FASTBOOT_KERNEL_ADDR}, ending $(printf '0x%08X' "${kernel_end}")"
	echo "  device tree:    ${FASTBOOT_SECOND_ADDR}, ending $(printf '0x%08X' "${dtb_end}")"
	echo "  ramdisk:        ${BACKUP_RAMDISK_ADDR}, ending $(printf '0x%08X' "${ramdisk_end}")"
	echo "  highest:        $(printf '0x%08X' "${highest}"), which is ${highest_what}"
	echo "  ceiling:        ${BACKUP_CEILING}, FASTBOOT_UBOOT_TEXT_BASE"
	echo "  spare:          $(mib "${headroom_image}") MiB between the download and the kernel,"
	echo "                  $(mib "${headroom_ramdisk}") MiB between the ramdisk and the line"
	echo "  cmdline:        ${BACKUP_CMDLINE}"
	echo ""
	echo "  This is the WIFI TEST payload's map, the same one the finisher"
	echo "  uses, and deliberately: it is the only one that has been flown"
	echo "  and come up on this device class (DEVIATIONS 229)."
	echo ""
	echo "REBUILDING"
	echo "  ./mainline/phase2.sh backup"
	echo "  It reads out/rootfs.tar and the phase 2 package, so ./build.sh"
	echo "  rootfs, ./mainline/build.sh and ./mainline/phase2.sh build all"
	echo "  have to have run first. Note the order: ./mainline/phase2.sh"
	echo "  build wipes out/phase2 apart from bench/, this directory"
	echo "  included."
	echo ""
	echo "Contents:"
	find "${out}" -type f | sed "s|${out}/|  |" | sort
} >"${out}/MANIFEST.txt"

say "the backup pass is assembled in ${out}"
say "  NOTHING HAS BEEN BOOTED, FLASHED OR WRITTEN. Read ${out}/MANIFEST.txt."

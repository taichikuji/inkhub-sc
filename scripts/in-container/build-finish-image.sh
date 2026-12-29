#!/usr/bin/env bash
#
# Runs INSIDE the build container (docker/Dockerfile), and equally on the host:
# it needs python3, tar, gzip and coreutils and NOTHING ELSE, and it never
# needs root. The payload it builds carries root-owned files, a 0600 ssh key
# and a /dev/console device node, all of which come from tools/mkcpio.py's spec
# file rather than from the build host's filesystem.
#
# What it builds: out/phase2/finish/, the finisher. A RAM-bootable image that
# is the last step of a browser install.
#
# WHAT IT IS FOR. The browser installer writes the system, the kernel and the
# device tree body over fastboot and can read none of them back, because this
# bootloader has no read command at all, and it cannot write the sector the
# loader checks on every boot to find the device tree, because no fastboot
# target covers it (DEVIATIONS 308). This payload is booted from RAM straight
# after those three writes. It carries the sha256 and the exact length of each
# of them, reads all three back off the card, writes that one sector only if
# every one matched, puts this panel's own waveform into the system it has
# just checked, and says on the glass whether the device is ready.
#
# IT IS BUILT PER RELEASE, and that is not a convenience: the hashes it checks
# against are the hashes of the artefacts the release publishes, so
# tools/release.sh builds it LAST, after the p1 image, the kernel and the
# device tree are final. The three sources are named by
# FINISH_SOURCE_ROOTFS, FINISH_SOURCE_KERNEL and FINISH_SOURCE_DTB, which
# default to the same files release.sh stages as webp1, webkernel and webdtb.
#
# What it is assembled from, and nothing else:
#   out/rootfs.tar             the round 1 rootfs, the same base the wifi test
#                              payload uses, which is the one RAM-boot payload
#                              this project has watched come up (DEVIATIONS 229)
#   out/phase2/modules-*.tar.gz  the module set built beside that kernel
#   out/phase2/libra2-linux/   the phase 2 kernel and device tree
#   mainline/phase2/finish/    /init, the finisher, the header sector port
#   mainline/phase2/wifi-test/hwcfg-gate   the SAME gate, not a second one
#   mainline/rootfs/           the shipped display bring-up and the two
#                              per-unit readers it calls, byte for byte
#
# It builds no code. The display bring-up in this payload is the p1 system's
# own script and the two helpers it calls are the p1 system's own helpers,
# because a fork of the sequence that drives somebody else's panel is a second
# thing to get wrong on glass that cannot be replaced.
#
# NOTHING HERE TOUCHES A DEVICE. Every path it writes is under out/phase2.
set -euo pipefail

repo="${REPO_DIR:-/repo}"
out_root="${OUT_DIR:-/out}"

phase2="${out_root}/phase2"
out="${phase2}/finish"
payload="${repo}/mainline/phase2/finish"
gate_payload="${repo}/mainline/phase2/wifi-test"
shipped="${repo}/mainline/rootfs"

die() {
	printf 'build-finish-image: error: %s\n' "$*" >&2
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
# shellcheck source=mainline/phase2/finish.conf
. "${repo}/mainline/phase2/finish.conf"
# shellcheck source=layout.conf
. "${repo}/layout.conf"

mkcpio="${repo}/tools/mkcpio.py"
mkbootimg="${repo}/tools/mkbootimg.py"
ntx_tool="${repo}/tools/ntx-bin-header.py"
for f in "${mkcpio}" "${mkbootimg}" "${ntx_tool}"; do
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

# THE THREE PAYLOADS THIS IMAGE CHECKS AGAINST.
#
# They are the files tools/release.sh publishes as webp1, webkernel and
# webdtb, which are the bytes the browser sends. The kernel is the BARE
# zImage, never kernel-slot.img: that carries the header sector at 2047 in
# front of the body and the fastboot kernel target starts at 2048, so the slot
# image would land shifted by 512 bytes and the finisher would be checking the
# wrong thing against the wrong hash.
source_rootfs="${FINISH_SOURCE_ROOTFS:-${out_root}/p1-mainline.ext4}"
source_kernel="${FINISH_SOURCE_KERNEL:-${out_root}/mainline/zImage}"
source_dtb="${FINISH_SOURCE_DTB:-${out_root}/mainline/imx6sll-kobo-libra2.dtb}"
# AND THERE IS NO FOURTH. Round 25 put a copy of the reader's card image
# inside this payload so that a browser install had one; round 25c takes it
# out again, and the arithmetic is the whole reason. This image is downloaded
# into the bootloader's buffer at FASTBOOT_LOAD_ADDR and the kernel is copied
# to FASTBOOT_KERNEL_ADDR, which leaves about 24 MiB for everything: 32 MB of
# compressed ext4 in here made a 46 MiB image that overran the kernel's
# address and could not be built, let alone booted.
#
# So the OS installs without an app image on any route, and a reader adds the
# apps they want (docs/plans/round-25b-optional-apps.md). Nothing here writes
# to the FAT partition, and the two sentences this payload used to say about a
# reading app are gone with the file they described.

for f in "${source_rootfs}" "${source_kernel}" "${source_dtb}"; do
	[ -f "${f}" ] ||
		die "${f} is missing, and this image is nothing without it: the
finisher checks what the browser wrote against the sha256 of these three
files. Build them, or point FINISH_SOURCE_ROOTFS, FINISH_SOURCE_KERNEL and
FINISH_SOURCE_DTB at the release's own copies."
done

# The kernel this payload BOOTS has to be the kernel it CHECKS, and likewise
# the device tree. They come from two directories that are written by two
# different scripts, so a build that ran them at different times would produce
# a finisher checking a slot against a kernel it is not itself running. That
# is not a fatal condition on the device, but it is one nobody could explain
# from the panel, so it is refused here where the two files are side by side.
[ "$(sha256 "${kernel}")" = "$(sha256 "${source_kernel}")" ] ||
	die "${kernel} and ${source_kernel} are different files.
The finisher would boot one kernel and check the slot against another. Rebuild
so the phase 2 package and out/mainline come from one build."
[ "$(sha256 "${dtb}")" = "$(sha256 "${source_dtb}")" ] ||
	die "${dtb} and ${source_dtb} are different files.
Rebuild so the phase 2 package and out/mainline come from one build."
say "the kernel and the device tree this payload boots are the ones it checks"

# The system image has to be the one out/p1-manifest.txt describes, for the
# reason build-live-image.sh gives at more length: the staging tree and the
# image live in a shared volume and several builders are in this tree at once.
# Here the consequence is sharper than a wrong live image. A finisher carrying
# the hash of a p1 nobody published would refuse every install and say the
# system did not match, on a device that had just been written correctly.
p1_manifest="${out_root}/p1-manifest.txt"
if [ -f "${p1_manifest}" ] && [ "${source_rootfs}" = "${out_root}/p1-mainline.ext4" ]; then
	man_sha="$(sed -n 's/^# sha256 \([0-9a-f]*\)$/\1/p' "${p1_manifest}" | head -1)"
	if [ -n "${man_sha}" ]; then
		[ "${man_sha}" = "$(sha256 "${source_rootfs}")" ] ||
			die "${source_rootfs} does not match the sha256 its own manifest
records. Something wrote to the image after it was built, and this payload
would carry the hash of bytes nobody is going to send. Rebuild it."
		say "the system image matches the sha256 in ${p1_manifest}"
	fi
fi

# THE WAVEFORM, which this payload may not carry and does not need to.
# DEVIATIONS 316 and 321: p1 ships no epdc.fw, Live ships none, and this ships
# none either. It reads the borrowed device's own off its raw slot at boot,
# into this initramfs, which is RAM.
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

for f in "${payload}/init" "${payload}/libra2-finish" "${payload}/ntx-header" \
	"${gate_payload}/hwcfg-gate" "${repo}/mainline/phase2/wifi-test.conf" \
	"${repo}/mainline/phase2/finish.conf" "${repo}/layout.conf"; do
	[ -f "${f}" ] || die "${f} is missing"
done

# The shipped gadget builder, and the one file that tells it this payload
# offers no drive. Round 13 turned CONFIG_USB_ETH off, so no kernel builds a
# gadget on its own any more: without this script the finisher writes the
# sector that decides how the machine boots with nobody able to look at it
# afterwards.
gadget_init="${shipped}/etc/init.d/S05libra2-usbgadget"
gadget_conf="${repo}/mainline/phase2/gadget.conf"
for f in "${gadget_init}" "${gadget_conf}"; do
	[ -f "${f}" ] ||
		die "${f} is missing. This kernel builds no USB gadget of its own
(DEVIATIONS 359), so without it this payload has no network and no ssh."
done

# THE RAMDISK IS GZIP BECAUSE THE KERNEL CAN READ NOTHING ELSE, the same check
# build-live-image.sh makes and for the same reason: this kernel is built
# CONFIG_RD_GZIP=y with every other initramfs decompressor off, so an xz cpio
# would be a kernel panic with no rootfs rather than a smaller ramdisk.
kernel_config="${out_root}/mainline/kernel.config"
case "${FINISH_RAMDISK_COMPRESSION}" in
gzip) : ;;
*) die "FINISH_RAMDISK_COMPRESSION is '${FINISH_RAMDISK_COMPRESSION}' and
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
# the display stack, which on a device mid-install looks like a broken product.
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
# 2. the hashes this payload checks against
# ---------------------------------------------------------------------------
#
# Written into the image as a conf file rather than substituted into the
# script, so that what the payload checks can be read out of the built image
# by anybody, and so tests/82 can compare the file against the artefacts
# rather than against this build's log.

rootfs_bytes="$(size_of "${source_rootfs}")"
rootfs_sha="$(sha256 "${source_rootfs}")"
kernel_bytes="$(size_of "${source_kernel}")"
kernel_sha="$(sha256 "${source_kernel}")"
dtb_bytes="$(size_of "${source_dtb}")"
dtb_sha="$(sha256 "${source_dtb}")"

# The two slots that have a hard ceiling. Both are already asserted by
# tools/release.sh and by tests/56, and they are asserted again here because a
# finisher that passes its read-back on a truncated kernel would report an
# install that cannot boot.
window=$(( $((KERNEL_LOADER_WINDOW)) - $((KERNEL_LOADER_MARGIN)) ))
[ "${kernel_bytes}" -le "${window}" ] ||
	die "the kernel is ${kernel_bytes} bytes and the stock loader reads ${window}.
A finisher would report a good install on a device that boots a truncated kernel."
dtb_capacity=$(( $((UBOOT_ENV_OFFSET)) - $((DTB_OFFSET)) ))
[ "${dtb_bytes}" -le "${dtb_capacity}" ] ||
	die "the device tree is ${dtb_bytes} bytes and its slot holds ${dtb_capacity}"

payload_conf="${work}/finish-payload.conf"
{
	echo "# libra2-linux: what the finisher in this image checks the card"
	echo "# against. GENERATED by scripts/in-container/build-finish-image.sh;"
	echo "# every release has its own, because the finisher is built last,"
	echo "# from that release's own artefacts."
	echo "#"
	echo "# Read on the device by /sbin/libra2-finish, as"
	echo "# ${FINISH_PAYLOAD_CONF}. Plain KEY=VALUE, no bashisms: busybox ash"
	echo "# sources this file."
	echo "#"
	echo "# The lengths are the payloads' OWN lengths, not their slots'. The"
	echo "# system partition is one sector longer than the image written into"
	echo "# it and the two raw slots are far longer than what they carry, so a"
	echo "# read-back that hashed a whole slot would never match anything."
	echo ""
	echo "# ${source_rootfs}"
	echo "FINISH_ROOTFS_BYTES=${rootfs_bytes}"
	echo "FINISH_ROOTFS_SHA256=${rootfs_sha}"
	echo ""
	echo "# ${source_kernel}, the BARE zImage, from sector $(( $((KERNEL_OFFSET)) / 512 ))"
	echo "FINISH_KERNEL_BYTES=${kernel_bytes}"
	echo "FINISH_KERNEL_SHA256=${kernel_sha}"
	echo ""
	echo "# ${source_dtb}, the body only, from sector $(( $((DTB_OFFSET)) / 512 ))"
	echo "FINISH_DTB_BYTES=${dtb_bytes}"
	echo "FINISH_DTB_SHA256=${dtb_sha}"
	echo ""
	echo "# Three payloads and no fourth. This image carries no app image of"
	echo "# any kind (round 25c): it is downloaded whole into the bootloader's"
	echo "# buffer below the address the kernel is copied to, and an app image"
	echo "# in here overran that address. Apps are the reader's own choice and"
	echo "# they go on the card, never through this."
} >"${payload_conf}"

say "checks against: system ${rootfs_bytes} bytes, kernel ${kernel_bytes}, device tree ${dtb_bytes}"

# ---------------------------------------------------------------------------
# 3. the header sector port, proved against the tool before it ships
# ---------------------------------------------------------------------------
#
# mainline/phase2/finish/ntx-header is the shell port of
# "tools/ntx-bin-header.py wrap", and the sector it builds is the one the
# loader checks on every boot. The port is compared with the tool HERE, over
# the device tree this release actually flies, so a port that has drifted
# cannot be built into an image at all. tests/82 does it again independently.

python3 "${ntx_tool}" wrap "${source_dtb}" "${work}/hdr-from-tool.bin" >/dev/null ||
	die "tools/ntx-bin-header.py could not build the header sector"
sh "${payload}/ntx-header" "${dtb_bytes}" "${work}/hdr-from-payload.bin" 2>/dev/null ||
	die "${payload}/ntx-header could not build the header sector"
cmp -s "${work}/hdr-from-tool.bin" "${work}/hdr-from-payload.bin" ||
	die "the header sector this payload builds is not the one
tools/ntx-bin-header.py builds for the same device tree. The port has drifted
and the sector it would write is the one the loader reads on every boot."
python3 "${ntx_tool}" verify "${work}/hdr-from-payload.bin" "${source_dtb}" >/dev/null ||
	die "the payload's header sector does not describe the device tree"
say "the header sector port is byte-for-byte the tool's, over this release's own device tree"

# ---------------------------------------------------------------------------
# 4. the initramfs
# ---------------------------------------------------------------------------
#
# Three gzip members, concatenated, the shape the field-proven ssh payload of
# docs/kernel-boot-experiments.md sections 15 and 16 was built in and the one
# the wifi test payload uses. The kernel unpacks them in order and a later
# entry wins, so the overlay is last.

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
# section 5's write list reads the same bytes the device would.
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
cp "${payload}/libra2-finish" "${scripts}/libra2-finish"
cp "${payload}/ntx-header" "${scripts}/ntx-header"
cp "${gate_payload}/hwcfg-gate" "${scripts}/hwcfg-gate"
cp "${shipped}/etc/init.d/S20libra2-display" "${scripts}/etc/init.d/S20libra2-display"
cp "${gadget_init}" "${scripts}/etc/init.d/S05libra2-usbgadget"
cp "${shipped}/usr/sbin/libra2-vcom" "${scripts}/libra2-vcom"
cp "${shipped}/usr/sbin/libra2-waveform" "${scripts}/libra2-waveform"

spec="${work}/overlay.spec"
{
	echo "# Generated by scripts/in-container/build-finish-image.sh."
	echo "# The overlay: what the finisher adds to the shipped rootfs. It is"
	echo "# the last cpio member, so it wins."
	echo ""
	echo "# 1. the boot path"
	echo "init file mode=0755 src=${payload}/init"
	echo "sbin/ram-storage-clock file mode=0755 src=${repo}/mainline/phase2/ram-storage-clock"
	echo "sbin/hwcfg-gate file mode=0755 src=${gate_payload}/hwcfg-gate"
	echo "etc/libra2-linux/wifi-test.conf file mode=0644 src=${repo}/mainline/phase2/wifi-test.conf"
	echo "etc/libra2-linux/finish.conf file mode=0644 src=${repo}/mainline/phase2/finish.conf"
	echo "etc/libra2-linux/layout.conf file mode=0644 src=${repo}/layout.conf"
	echo "etc/libra2-linux/${FINISH_PAYLOAD_CONF##*/} file mode=0644 src=${payload_conf}"
	echo ""
	echo "# 1b. the gadget, which no kernel builds for us any more, and the"
	echo "#     one line that makes this payload's gadget the network alone."
	echo "#     The SHIPPED script, byte for byte: the lifeline of a payload"
	echo "#     that writes is the last place for a fork."
	echo "etc/init.d/S05libra2-usbgadget file mode=0755 src=${gadget_init}"
	echo "etc/libra2-linux/gadget.conf file mode=0644 src=${gadget_conf}"
	echo ""
	echo "# 2. the finisher and the sector it writes"
	echo "sbin/libra2-finish file mode=0755 src=${payload}/libra2-finish"
	echo "sbin/ntx-header file mode=0755 src=${payload}/ntx-header"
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
	echo "${FINISH_ROOTFS_MOUNT#/} dir mode=0755"
	echo "${LOG_MOUNTPOINT#/} dir mode=0755"
} >"${spec}"

say "overlay: $(grep -c '^[^#]' "${spec}" | tr -d ' ') entries"
python3 "${mkcpio}" from-spec "${spec}" --provided "${work}/provided.txt" \
	-o "${work}/overlay.cpio.gz"

initramfs="${out}/${FINISH_INITRAMFS_FILE}"
cat "${work}/base.cpio.gz" "${work}/modules.cpio.gz" "${work}/overlay.cpio.gz" \
	>"${initramfs}"
initramfs_size="$(size_of "${initramfs}")"
say "initramfs: ${initramfs_size} bytes ($(mib "${initramfs_size}") MiB), three gzip members"

python3 "${mkcpio}" list "${initramfs}" >"${out}/initramfs-listing.txt"
entries="$(wc -l <"${out}/initramfs-listing.txt" | tr -d ' ')"
say "listing: ${entries} entries"

awk '{print $5}' "${out}/initramfs-listing.txt" >"${work}/names.txt"

required=(
	"init"
	"sbin/hwcfg-gate"
	"sbin/libra2-finish"
	"sbin/ntx-header"
	"etc/libra2-linux/wifi-test.conf"
	"etc/libra2-linux/finish.conf"
	"etc/libra2-linux/layout.conf"
	"etc/libra2-linux/${FINISH_PAYLOAD_CONF##*/}"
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
	"usr/bin/sha256sum"
	"usr/sbin/dropbear"
	"usr/share/libra2-linux/os-name"
	"root/.ssh/authorized_keys"
	"dev/console"
	"bin/busybox"
	"lib/modules/${release}/modules.dep"
)
for path in "${required[@]}"; do
	grep -qx "${path}" "${work}/names.txt" ||
		die "the assembled initramfs has no ${path}"
done
say "every required path is in the image"

# And the one path that must NOT be in it. DEVIATIONS 316 and 321: no image
# this project publishes carries E Ink's waveform, and this one is published
# beside the release.
if grep -qx 'lib/firmware/imx/epdc/epdc.fw' "${work}/names.txt"; then
	die "this image carries lib/firmware/imx/epdc/epdc.fw. That is E Ink's
per-panel waveform and it is not ours to hand out. The payload reads the
borrowed device's own off its raw slot at boot instead."
fi
say "and no E Ink waveform is in it: it reads the device's own at boot"

# AND NO APP IMAGE, WHICH IS ROUND 25C'S WHOLE POINT AND IS CHECKED HERE
# RATHER THAN LEFT TO THE SIZE ARITHMETIC BELOW. That arithmetic would catch a
# 32 MB one and say nothing useful about why; a small one it would not catch
# at all, and this payload would be putting a file on somebody's card that no
# release document describes.
stowaway="$(grep -E '\.img(\.[a-z0-9]+)?$' "${work}/names.txt" || true)"
[ -z "${stowaway}" ] ||
	die "this image carries an app image: ${stowaway}. The finisher installs
the system and nothing else; app images go on the card and a reader chooses
them (docs/plans/round-25b-optional-apps.md)."
say "and no app image is in it: this payload installs the system and nothing else"

# The gate, the display bring-up and the two readers have to be the SHIPPED
# files, not copies that have drifted. Checked out of the assembled archive
# rather than out of the spec, because the spec is the intent.
for pair in "sbin/hwcfg-gate:${gate_payload}/hwcfg-gate" \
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
say "the gate, the gadget builder, the display bring-up and the two per-unit readers are the shipped files"

grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}" ||
	die "${gadget_conf} no longer empties USB_GADGET_STORAGE_FUNCTION, so this
payload would offer a computer a drive onto the card of a device it is in the
middle of checking. That is not on the write list."
say "and this payload's gadget is the network alone, with no drive on it"

# The gate has to be the first thing the payload runs, asserted against
# /init's own text rather than against intent.
gate_line="$(grep -n 'FINISH_HWCFG_GATE' "${payload}/init" | grep -v '^[0-9]*:#' | tail -1 | cut -d: -f1)"
first_service="$(grep -n '^[^#]*\(S05libra2-usbgadget\|S30libra2-usbnet\|S50dropbear\|S20libra2-display\|libra2-finish$\)' "${payload}/init" | head -1 | cut -d: -f1)"
[ -n "${gate_line}" ] || die "/init never runs the gate"
[ -n "${first_service}" ] || die "/init starts nothing at all"
[ "${gate_line}" -lt "${first_service}" ] ||
	die "/init starts something before it runs the gate"
say "the gate runs before anything else /init starts"

# And the gadget is built before the network is configured on it. Round 13
# turned CONFIG_USB_ETH off, so usb0 does not exist until S05 has bound the
# gadget: S30 first would find no interface, wait its ten seconds and give up,
# and a payload that writes the boot sector would do it unreachable. This init
# never hands over to rc.d, so the order in the lifeline is the only order
# there is.
s05_line="$(grep -n '^[^#]*S05libra2-usbgadget' "${payload}/init" | head -1 | cut -d: -f1)"
s30_line="$(grep -n '^[^#]*S30libra2-usbnet' "${payload}/init" | head -1 | cut -d: -f1)"
[ -n "${s05_line}" ] ||
	die "/init never starts S05libra2-usbgadget, so no gadget is built and this
payload writes the boot sector with no ssh on the cable"
[ -n "${s30_line}" ] || die "/init never starts S30libra2-usbnet"
[ "${s05_line}" -lt "${s30_line}" ] ||
	die "/init starts S30libra2-usbnet before S05libra2-usbgadget, so usb0 does
not exist yet when the network is configured on it"
say "the gadget is built before the network is configured on it"

# ---------------------------------------------------------------------------
# 5. the write list
# ---------------------------------------------------------------------------
#
# Live's claim is that nothing in it can write to the borrowed device. This
# payload cannot make that claim and must not pretend to: writing is its job.
# What it has instead is a LIST, four items long, stated in finish.conf and
# checked here against the bytes of every script the payload runs.

refuse() {
	printf '%s\n' "$2" >&2
	die "$1"
}

# Rule A. Making a filesystem or turning on swap has no business in this
# payload in any form. It writes into filesystems that already exist and it
# writes one raw sector; it never creates either.
hits="$(grep -rnE 'mkfs|mkswap|swapon|swapoff' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs makes a filesystem or
touches swap. Both are out, install or no install." "${hits}"

# Rule B. Every dd that WRITES goes to one of the names on the list. The
# allowlist is written out one entry per line with what it is, because a
# regular expression full of shell variable names is exactly the kind of check
# that quietly stops matching anything.
#
#   of="${out}"          ntx-header, building the header sector as a file
#   of="${tmp}"          the gate's and libra2-vcom's sector reads
#   of="${hdr}" / "${wbf}"  libra2-waveform reading its record and head
#   of="${cs_tmp}"       libra2-finish reading the hwconfig record
#   of="${work}/         libra2-finish's own temporaries, under /tmp
#   of="${disk}"         THE ONE WRITE TO THE CARD, the header sector
# shellcheck disable=SC2016  # the patterns are literal text, not expansions
allowed='of="\$\{out\}"|of="\$\{tmp\}"|of="\$\{hdr\}"|of="\$\{wbf\}"|of="\$\{cs_tmp\}"|of="\$\{work\}/|of="\$\{disk\}"'
hits="$(grep -rn 'of=' "${scripts}" | grep -vE "${allowed}" || true)"
[ -z "${hits}" ] || refuse "a dd in this payload writes to something that is
not on the write list in mainline/phase2/finish.conf." "${hits}"

# Rule C. The card write is the header sector and nothing else. Two dd
# invocations, the zeroing and the write, both at the derived header sector
# and both one sector long.
# shellcheck disable=SC2016  # the pattern is the line as written, not an expansion
disk_writes="$(grep -c 'of="${disk}"' "${scripts}/libra2-finish" || true)"
[ "${disk_writes}" = "2" ] ||
	die "libra2-finish has ${disk_writes} writes to the card device and it may
have exactly two: the zeroing of the header sector and the header sector."
# shellcheck disable=SC2016  # likewise: the lines as written
bad="$(grep -n 'of="${disk}"' "${scripts}/libra2-finish" |
	grep -v 'seek="${DTB_HEADER_SECTOR}"' || true)"
[ -z "${bad}" ] || refuse "a write to the card device is not at the derived
header sector." "${bad}"
# shellcheck disable=SC2016  # likewise
bad="$(grep -n 'of="${disk}"' "${scripts}/libra2-finish" | grep -v 'count=1' || true)"
[ -z "${bad}" ] || refuse "a write to the card device is more than one
sector." "${bad}"

# Rule D. No redirection into a storage device node, anywhere.
hits="$(grep -rnE '>>?[[:space:]]*"?/dev/(mmcblk|sd)' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs redirects output into a
storage device node." "${hits}"

# Rule E. The mounts. Two of them touch the card, both in libra2-finish, both
# named in finish.conf, and both are unmounted again.
mounts="$(grep -rnE '(^|[;&|[:space:]])mount[[:space:]]' "${scripts}" |
	grep -E 'mmcblk|LOG_PART|\$\{rootfs\}' |
	grep -vE '^[^:]*:[0-9]+:[[:space:]]*#' |
	grep -vE '(say|echo|printf|logger)[[:space:]]' || true)"
[ -n "${mounts}" ] || refuse "no script in this payload mounts the card, so
the waveform could not be put in place and the report could not survive the
power cycle. That is not this payload." "(nothing)"
bad="$(printf '%s\n' "${mounts}" | grep -v '/libra2-finish:' || true)"
[ -z "${bad}" ] || refuse "a card mount happens somewhere other than the
finisher, which is the one script that states its mounts." "${bad}"
# shellcheck disable=SC2016  # the mounts as written, matched literally
for verb in 'mount -t vfat -o rw "${LOG_PART}"' 'mount -t ext4 -o rw "${rootfs}"'; do
	grep -qF "${verb}" "${scripts}/libra2-finish" ||
		die "libra2-finish no longer carries the mount '${verb}', so the write
list in finish.conf and the code have parted company."
done
umounts="$(grep -c 'umount' "${scripts}/libra2-finish" || true)"
[ "${umounts}" -ge 2 ] ||
	die "libra2-finish mounts two card partitions and unmounts ${umounts}"

# Rule F. /etc/fstab decides what "mount -a" does, and /init runs it. Nothing
# in it may be a card partition, and there may be no swap line at all.
if grep -vE '^[[:space:]]*#' "${scripts}/etc/fstab" | grep -qE 'mmcblk|swap'; then
	die "/etc/fstab names a card partition or a swap entry; mount -a would act on it"
fi

say "write list: one sector on the card at $(( $((DTB_OFFSET)) / 512 - 1 )), the waveform"
say "  inside the system, the report on the FAT partition, and temporary files"
say "  in RAM. No filesystem is made and nothing else on the card is written."

# ---------------------------------------------------------------------------
# 6. the boot image, and the memory map it has to fit
# ---------------------------------------------------------------------------

image="${out}/${FINISH_IMAGE_FILE}"
python3 "${mkbootimg}" \
	--kernel "${kernel}" \
	--ramdisk "${initramfs}" \
	--second "${dtb}" \
	--cmdline "${FINISH_CMDLINE}" \
	--name "${FINISH_IMAGE_NAME}" \
	--page-size "${FASTBOOT_PAGE_SIZE}" \
	--kernel-addr "${FASTBOOT_KERNEL_ADDR}" \
	--ramdisk-addr "${FINISH_RAMDISK_ADDR}" \
	--second-addr "${FASTBOOT_SECOND_ADDR}" \
	--tags-addr "${FASTBOOT_TAGS_ADDR}" \
	-o "${image}"

imgsize="$(size_of "${image}")"
kernel_size="$(size_of "${kernel}")"
dtb_size="$(size_of "${dtb}")"
end_of_download=$((FASTBOOT_LOAD_ADDR + imgsize))
kernel_end=$((FASTBOOT_KERNEL_ADDR + kernel_size))
dtb_end=$((FASTBOOT_SECOND_ADDR + dtb_size))
ramdisk_end=$((FINISH_RAMDISK_ADDR + initramfs_size))

# THE LINE, and it may not drift the way Live's did (DEVIATIONS 287).
[ "$((FINISH_CEILING))" -eq "$((FASTBOOT_UBOOT_TEXT_BASE))" ] ||
	die "FINISH_CEILING is ${FINISH_CEILING} and FASTBOOT_UBOOT_TEXT_BASE is
${FASTBOOT_UBOOT_TEXT_BASE}. They may not differ without a boot that proves it."

# do_boota() and bootm copy out of the downloaded image while it still sits at
# FASTBOOT_LOAD_ADDR, so nothing they copy TO may overlap what they copy FROM.
for pair in "the kernel:${FASTBOOT_KERNEL_ADDR}" \
	"the device tree:${FASTBOOT_SECOND_ADDR}" \
	"the ramdisk:${FINISH_RAMDISK_ADDR}"; do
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
[ "${dtb_end}" -le "$((FINISH_RAMDISK_ADDR))" ] ||
	die "the device tree would reach $(printf '0x%08X' "${dtb_end}"), over the ramdisk"

# The same three assertions round 8a-2 asked of Live, against the same line,
# because this payload is in RAM in three ways at once.
[ "${end_of_download}" -le "$((FINISH_CEILING))" ] ||
	die "the DOWNLOADED image is ${imgsize} bytes and reaches $(printf '0x%08X' "${end_of_download}"), past ${FINISH_CEILING}"
[ "${ramdisk_end}" -le "$((FINISH_CEILING))" ] ||
	die "the RESIDENT ramdisk is ${initramfs_size} bytes at ${FINISH_RAMDISK_ADDR} and
reaches $(printf '0x%08X' "${ramdisk_end}"), past ${FINISH_CEILING}"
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
[ "${highest}" -le "$((FINISH_CEILING))" ] ||
	die "the highest address this payload touches is $(printf '0x%08X' "${highest}") (${highest_what}), past ${FINISH_CEILING}"

# And inside the memory the KERNEL is given, which is tighter than the DRAM
# the bootloader sees: the NTX command line says mem=509M.
mem509_end=$((0x80000000 + 509 * 1024 * 1024))
[ "${highest}" -le "${mem509_end}" ] ||
	die "the payload reaches $(printf '0x%08X' "${highest}"), past mem=509M where the
kernel cannot see it"

headroom_image=$((FASTBOOT_KERNEL_ADDR - end_of_download))
headroom_ramdisk=$((FINISH_CEILING - ramdisk_end))

say "image: ${imgsize} bytes ($(mib "${imgsize}") MiB)"
say "  downloaded to ${FASTBOOT_LOAD_ADDR}, ending $(printf '0x%08X' "${end_of_download}")"
say "  kernel  ${FASTBOOT_KERNEL_ADDR}  (${kernel_size} bytes), ending $(printf '0x%08X' "${kernel_end}")"
say "  dtb     ${FASTBOOT_SECOND_ADDR}  (${dtb_size} bytes), ending $(printf '0x%08X' "${dtb_end}")"
say "  ramdisk ${FINISH_RAMDISK_ADDR}  (${initramfs_size} bytes), ending $(printf '0x%08X' "${ramdisk_end}")"
say "  highest address touched: $(printf '0x%08X' "${highest}") (${highest_what})"
say "  the line: ${FINISH_CEILING}, with $(mib "${headroom_image}") MiB spare below the kernel"
say "  and $(mib "${headroom_ramdisk}") MiB spare above the ramdisk"

# ---------------------------------------------------------------------------
# 7. the record
# ---------------------------------------------------------------------------

img_sha="$(sha256 "${image}")"
initramfs_sha="$(sha256 "${initramfs}")"
os_name_file="${repo}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"
os_name="$(tr -d '\r\n' <"${os_name_file}" 2>/dev/null)"
[ -n "${os_name}" ] || die "no product name at ${os_name_file}"

cp "${payload_conf}" "${out}/finish-payload.conf"

{
	echo "${os_name} install, the last step"
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "version:          $(tr -d '\n' <"${repo}/VERSION")"
	echo ""
	echo "WHAT THIS IS"
	echo "  The finisher. A RAM-booted payload the browser installer sends"
	echo "  after it has written the system, the kernel and the device tree"
	echo "  body over fastboot. It does the two things that channel cannot:"
	echo "  it reads all three back, because fastboot has no read command at"
	echo "  all, and it writes the one sector the loader checks on every boot,"
	echo "  which is in no fastboot target (DEVIATIONS 308)."
	echo ""
	echo "  It writes that sector ONLY if all three read-backs match. On any"
	echo "  mismatch it writes nothing, which leaves the device booting its"
	echo "  own kernel and device tree with the factory restore intact, and"
	echo "  it says so on the panel and on the card."
	echo ""
	echo "  It never reboots the device. The power cycle is the reader's."
	echo ""
	echo "THE PAYLOAD"
	echo "  image:          ${FINISH_IMAGE_FILE}"
	echo "  size:           ${imgsize} bytes ($(mib "${imgsize}") MiB)"
	echo "  sha256:         ${img_sha}"
	echo "  initramfs:      ${FINISH_INITRAMFS_FILE}"
	echo "  size:           ${initramfs_size} bytes ($(mib "${initramfs_size}") MiB)"
	echo "  sha256:         ${initramfs_sha}"
	echo "  entries:        ${entries}"
	echo ""
	echo "WHAT IT CHECKS THE CARD AGAINST, which is why it is built per release"
	echo "  the system     ${source_rootfs}"
	echo "                 ${rootfs_bytes} bytes, sha256 ${rootfs_sha}"
	echo "  the kernel     ${source_kernel}"
	echo "                 ${kernel_bytes} bytes, sha256 ${kernel_sha}"
	echo "                 read back from sector $(( $((KERNEL_OFFSET)) / 512 )), and it is the BARE zImage"
	echo "  the tree       ${source_dtb}"
	echo "                 ${dtb_bytes} bytes, sha256 ${dtb_sha}"
	echo "                 read back from sector $(( $((DTB_OFFSET)) / 512 ))"
	echo ""
	echo "  Those numbers are in the image as finish-payload.conf, beside this"
	echo "  file as well, so what it checks can be read without unpacking it."
	echo ""
	echo "WHAT IT WRITES, in full"
	echo "  1. sector $(( $((DTB_OFFSET)) / 512 - 1 )) of ${TARGET_DISK}, the device tree header"
	echo "     sector, zeroed and then written and then read back, and only"
	echo "     after all three read-backs matched;"
	echo "  2. this panel's own waveform, into the system it has just checked,"
	echo "     through /usr/sbin/libra2-waveform, which verifies what it wrote"
	echo "     against the slot before it renames;"
	echo "  3. the report, on the FAT partition, so the words on the glass"
	echo "     survive the power cycle;"
	echo "  4. temporary files under /tmp, which is a tmpfs, which is RAM."
	echo ""
	echo "  Checked by this build against every script the payload runs, and"
	echo "  again by tests/82-finish-image.sh: no mkfs, nothing that touches"
	echo "  swap, no redirection into a storage device node, exactly two dd"
	echo "  writes to the card device and both of them one sector at the"
	echo "  derived header sector, and no card partition in /etc/fstab."
	echo ""
	echo "THE SAFETY GATE"
	echo "  /init runs ${FINISH_HWCFG_GATE} before it starts anything, and it is"
	echo "  the SAME script the wifi test payload and Live use, byte for byte,"
	echo "  reading the same expected bytes out of ${FINISH_HWCFG_CONF}."
	echo "  There is one gate in this project, not three."
	echo ""
	echo "  A refused session starts the USB network and ssh and NOTHING"
	echo "  else. It does not draw on the panel: bringing the panel up means"
	echo "  raising the EPD PMIC's rails on a board whose bytes we do not"
	echo "  recognise, which is the thing the gate exists to prevent."
	echo "  DEVIATIONS 335."
	echo ""
	echo "  It also refuses if the storage layout is not the one this flow is"
	echo "  built on: hwconfig bSysPartType must read ${FINISH_EXPECT_SYSPARTTYPE}, because the two"
	echo "  plausible values disagree about which partition is the rootfs and"
	echo "  which is the recovery filesystem (layout.conf's own header)."
	echo ""
	echo "THE LIFELINE, and what round 13 changed about it"
	echo "  /init starts three scripts, in this order, on both paths:"
	echo "    S05libra2-usbgadget  builds the USB gadget out of configfs and"
	echo "                      binds it to the controller. It is the shipped"
	echo "                      script, byte for byte. Round 13 turned"
	echo "                      CONFIG_USB_ETH off (DEVIATIONS 359), so this"
	echo "                      kernel brings up no gadget by itself and usb0"
	echo "                      does not exist until this has run."
	echo "    S30libra2-usbnet  gives usb0 ${USB_NET_ADDR:-192.168.2.2} and leases the host its"
	echo "                      address, exactly as the p1 rootfs runs it."
	echo "    S50dropbear       ssh, with the same baked public key."
	echo ""
	echo "  THE GADGET HERE IS THE NETWORK AND NO DRIVE."
	echo "  etc/libra2-linux/gadget.conf, which ships in this payload and on"
	echo "  no installed device, empties USB_GADGET_STORAGE_FUNCTION, and S05"
	echo "  reads it. An installed device builds a drive as well, with an"
	echo "  empty removable LUN, so the card can be handed to a computer. A"
	echo "  payload mid-install has no business offering a computer a way to"
	echo "  write to the partitions it is checking, and what it writes is the"
	echo "  four items above and nothing else."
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
	echo "THE ADDRESSES, from mainline/phase2/fastboot.conf and finish.conf"
	echo "  downloaded to:  ${FASTBOOT_LOAD_ADDR}, ${imgsize} bytes, ending $(printf '0x%08X' "${end_of_download}")"
	echo "  kernel:         ${FASTBOOT_KERNEL_ADDR}, ending $(printf '0x%08X' "${kernel_end}")"
	echo "  device tree:    ${FASTBOOT_SECOND_ADDR}, ending $(printf '0x%08X' "${dtb_end}")"
	echo "  ramdisk:        ${FINISH_RAMDISK_ADDR}, ending $(printf '0x%08X' "${ramdisk_end}")"
	echo "  highest:        $(printf '0x%08X' "${highest}"), which is ${highest_what}"
	echo "  ceiling:        ${FINISH_CEILING}, FASTBOOT_UBOOT_TEXT_BASE"
	echo "  spare:          $(mib "${headroom_image}") MiB between the download and the kernel,"
	echo "                  $(mib "${headroom_ramdisk}") MiB between the ramdisk and the line"
	echo "  cmdline:        ${FINISH_CMDLINE}"
	echo ""
	echo "  This is the WIFI TEST payload's map, not Live's, and deliberately:"
	echo "  it is the only one that has been flown and come up on this device"
	echo "  class (DEVIATIONS 229). A payload that writes the boot gate is the"
	echo "  last place to try a new memory map."
	echo ""
	echo "BLUETOOTH, said here because the payload says it to the reader"
	echo "  btrtl asks for rtl_bt/rtl8723ds_fw.bin and"
	echo "  rtl_bt/rtl8723ds_config.bin and NEITHER IS IN LINUX-FIRMWARE."
	echo "  Upstream's rtl_bt carries the USB part's rtl8723d_fw.bin and a"
	echo "  config that is a symlink to another chip's, and nothing for the"
	echo "  UART 8723DS. So this payload cannot ship them and cannot harvest"
	echo "  them either: the stock rootfs they live on has already been"
	echo "  overwritten by the time it runs. It says so on the panel."
	echo "  DEVIATIONS 335."
	echo ""
	echo "REBUILDING"
	echo "  ./mainline/phase2.sh finish"
	echo "  It reads out/rootfs.tar, the phase 2 package and the three"
	echo "  artefacts a release publishes, so ./build.sh rootfs,"
	echo "  ./mainline/build.sh, ./mainline/mkp1.sh and"
	echo "  ./mainline/phase2.sh build all have to have run first. Note the"
	echo "  order: ./mainline/phase2.sh build wipes out/phase2 apart from"
	echo "  bench/, this directory included."
	echo ""
	echo "  tools/release.sh builds it LAST, because these hashes are the"
	echo "  release's own."
	echo ""
	echo "Contents:"
	find "${out}" -type f | sed "s|${out}/|  |" | sort
} >"${out}/MANIFEST.txt"

say "the finisher is assembled in ${out}"
say "  NOTHING HAS BEEN BOOTED, FLASHED OR WRITTEN. Read ${out}/MANIFEST.txt."

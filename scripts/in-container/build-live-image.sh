#!/usr/bin/env bash
#
# Runs INSIDE the build container (docker/Dockerfile), and equally on the host
# if the p1 staging tree is reachable: it needs python3, tar, gzip and
# coreutils and NOTHING ELSE.
#
# What it builds: out/phase2/live/, the live image. The whole operating system
# as a RAM-bootable image: the launcher, the terminal, the display stack, the
# frontlight, WiFi, Bluetooth, the weather cell, and the reader's own books
# mounted read only. One fastboot command, no installation, and a power cycle
# puts the device back on its own firmware with nothing written to it.
#
# This is the try-before-you-install path, and it is built as a product feature
# rather than a bench trick: it ships a runbook written for the device's owner,
# it states its own memory budget, and every claim it makes about not writing
# to the device is checked here and again in tests/76.
#
# ROUND 8a-2 CUT IT DOWN TO FIT UNDER 0x87800000. The first Live image was the
# only RAM-boot payload this project has ever placed above U-Boot's link
# address, and it stayed dark on the working unit that boots the wifi test
# image (DEVIATIONS 287 and 229). The variable is removed rather than argued:
# this build drops the paths mainline/phase2/live.conf's LIVE_OMITTED_PATHS
# names and asserts the downloaded copy, the unpacked copy and the highest
# address the payload touches all end below the line. The reasoning for each
# cut is in live.conf beside the list.
#
# ROUND 25d REWROTE THE LIST, because the tree under it changed shape: the
# reader is an image on the card now, and p1 grew a dictionary, six reading
# faces, a file manager, a file server and an mDNS responder. The build refused
# at 50,731,008 bytes on chain r44 and the cut is what answers it. The KOReader
# tile that used to be put back went with the same round: the sentence under it
# promised that an install brings the reader, and since round 25b an install
# does not.
#
# What it is assembled from, and nothing else:
#   /build/p1-staging          the p1 image's own staging tree, minus the
#                              declared omissions and byte for byte otherwise
#   out/phase2/libra2-linux/   the phase 2 kernel and device tree
#   mainline/phase2/live/      /init, the one replaced init script and the
#                              runbook template
#   mainline/phase2/wifi-test/hwcfg-gate   the SAME gate, not a second one
#
# It builds no code and it rebuilds no part of the system. The point of a live
# image is that it is the shipped system, so anything it had to build itself
# would be a thing the installed device does not have.
#
# NOTHING HERE TOUCHES A DEVICE. Every path it writes is under out/phase2/live.
set -euo pipefail

# The container's mount map (lib/docker.sh). Overridable so the same script
# runs on the host.
repo="${REPO_DIR:-/repo}"
out_root="${OUT_DIR:-/out}"
staging="${LIVE_STAGING_DIR:-/build/p1-staging}"

phase2="${out_root}/phase2"
out="${phase2}/live"
payload="${repo}/mainline/phase2/live"
gate_payload="${repo}/mainline/phase2/wifi-test"

die() {
	printf 'build-live-image: error: %s\n' "$*" >&2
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
# mib BYTES - a one-decimal MiB figure, for the human-readable lines. Integer
# arithmetic only: there is no bc in the container.
mib() { printf '%d.%d' $(($1 / 1048576)) $((($1 % 1048576) * 10 / 1048576)); }

[ -d "${repo}" ] || die "no ${repo}. Set REPO_DIR if this is not the container."
[ -d "${out_root}" ] || die "no ${out_root}. Set OUT_DIR if this is not the container."

# shellcheck source=mainline/phase2/fastboot.conf
. "${repo}/mainline/phase2/fastboot.conf"
# shellcheck source=mainline/phase2/phase2.conf
. "${repo}/mainline/phase2/phase2.conf"
# shellcheck source=mainline/phase2/live.conf
. "${repo}/mainline/phase2/live.conf"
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

fat="${phase2}/${PHASE2_FAT_DIR}"
kernel="${fat}/${PHASE2_KERNEL_FILE}"
dtb="${fat}/${PHASE2_DTB_FILE}"

for f in "${kernel}" "${dtb}"; do
	[ -f "${f}" ] ||
		die "${f} is missing. Run ./mainline/phase2.sh build first: this image
is assembled from that package and never rebuilds any part of it."
done

[ -d "${staging}" ] ||
	die "${staging} is missing. That is the p1 image's own staging tree and it
is what this image IS. Run ./mainline/mkp1.sh first."
[ -x "${staging}/sbin/init" ] || [ -L "${staging}/sbin/init" ] ||
	die "${staging} has no /sbin/init: that is not a p1 staging tree"

for f in "${payload}/init" "${payload}/S00libra2-logs" \
	"${payload}/RUNBOOK.md" \
	"${gate_payload}/hwcfg-gate" "${repo}/mainline/phase2/wifi-test.conf" \
	"${repo}/mainline/phase2/live.conf"; do
	[ -f "${f}" ] || die "${f} is missing"
done

# AND THERE IS NO APPS OVERLAY, which round 25d is where this became true. The
# payload used to put a KOReader tile back over the hole the cut left, saying
# the reader came with the card install; round 25b made that image optional, so
# the sentence is not true of an install any more. A directory left behind here
# would draw a tile nothing stands behind, so its absence is checked rather
# than assumed.
[ ! -d "${payload}/apps" ] ||
	die "${payload}/apps is back. The live image puts no app directory over the
staging tree any more: the tile that used to live there promised that an
install brings KOReader, and since round 25b a fresh install does not. Read
the note beside LIVE_OMITTED_PATHS in mainline/phase2/live.conf."

# THE RAMDISK IS GZIP BECAUSE THE KERNEL CAN READ NOTHING ELSE.
#
# Round 8a-2 was asked to price xz against gzip. The price is not a ratio: this
# kernel is built with CONFIG_RD_GZIP=y and every other initramfs decompressor
# off, CONFIG_RD_XZ and CONFIG_XZ_DEC included, so an xz cpio would not be a
# smaller ramdisk, it would be a kernel that panics with no rootfs. Turning
# RD_XZ on means a new kernel, which would also stop the wifi test image being
# the same kernel as this one and end its usefulness as a control.
#
# Checked against the config the kernel was actually built with, not against
# the fragment, because the fragment is the intent and the config is the fact.
kernel_config="${out_root}/mainline/kernel.config"
case "${LIVE_RAMDISK_COMPRESSION}" in
gzip) : ;;
*) die "LIVE_RAMDISK_COMPRESSION is '${LIVE_RAMDISK_COMPRESSION}'. This script
builds a gzip cpio and tools/mkcpio.py emits nothing else; changing the format
means changing the kernel config too. Read the note beside that constant." ;;
esac
if [ -f "${kernel_config}" ]; then
	grep -q '^CONFIG_RD_GZIP=y' "${kernel_config}" ||
		die "${kernel_config} does not set CONFIG_RD_GZIP=y, so the kernel this
image carries cannot unpack the ramdisk this image carries. It would panic with
no rootfs. Rebuild the kernel or change the format on both sides at once."
	say "kernel decompressors: RD_GZIP is on, and the ramdisk is gzip"
	if grep -q '^CONFIG_RD_XZ=y' "${kernel_config}"; then
		say "  RD_XZ is on in this kernel as well, so xz is now available to price"
	fi
else
	say "no ${kernel_config}, so the kernel's own decompressor set could not be"
	say "  read. The ramdisk is still gzip and tests/76 asserts its magic; what"
	say "  cannot be checked without that file is whether the kernel agrees."
fi

# The staging tree has to carry round 8a's VCOM half, or this image would drive
# a borrowed panel at whatever the PMIC register happened to hold. The three
# files are the userspace half; the kernel half is patch 0019, checked by its
# module parameter below.
for f in "${staging}/usr/sbin/libra2-vcom" \
	"${staging}/etc/libra2-linux/hwconfig.conf" \
	"${staging}/etc/init.d/S20libra2-display"; do
	[ -f "${f}" ] ||
		die "${f} is missing from the staging tree. This image drives a
borrowed device's panel, and it may only do that with that panel's own VCOM
(DEVIATIONS 277). Rebuild p1: ./mainline/mkp1.sh"
done
grep -q 'vcom_uv=' "${staging}/etc/init.d/S20libra2-display" ||
	die "the staging tree's S20libra2-display does not pass vcom_uv to the
display module. It would bring the panel up on somebody else's calibration.
Rebuild p1 from a tree that has round 8a's rootfs half."
say "staging tree carries the per-panel VCOM path"

# And round 11a's waveform half, which matters MORE here than it does on an
# installed device. This payload drives somebody else's panel, and until now it
# carried the development unit's own E Ink waveform into every live session
# (DEVIATIONS 308 named it, 321 fixed it). It now carries none at all and reads
# the borrowed device's own off its raw slot at boot, into the ramdisk, which is
# RAM: a live session writes the waveform to tmpfs and the power cycle takes it
# away with everything else. Nothing on the borrowed eMMC is written.
for f in "${staging}/usr/sbin/libra2-waveform" \
	"${staging}/etc/libra2-linux/waveform.conf"; do
	[ -f "${f}" ] ||
		die "${f} is missing from the staging tree. This image ships no E Ink
waveform (DEVIATIONS 321) and without that helper it has no way to read the
borrowed panel's own, so the display would never come up. Rebuild p1:
./mainline/mkp1.sh"
done
[ ! -e "${staging}/lib/firmware/imx/epdc/epdc.fw" ] ||
	die "the staging tree still carries lib/firmware/imx/epdc/epdc.fw. That is
E Ink's per-panel waveform and this payload may not hand it out any more than
p1 may (DEVIATIONS 316 and 321). Rebuild p1 from a round 11a tree."
say "staging tree carries no waveform, and the helper that reads the device's own"

# And round 13's gadget half, which for this payload is the lifeline itself.
# CONFIG_USB_ETH is off (DEVIATIONS 359), so this kernel brings up no gadget of
# its own: usb0 exists because S05libra2-usbgadget built it out of configfs,
# and a staging tree without that script is a live session with no network and
# no ssh, which on a refused gate is the whole of what the payload can say.
gadget_init="${staging}/etc/init.d/S05libra2-usbgadget"
gadget_conf="${repo}/mainline/phase2/gadget.conf"
[ -f "${gadget_init}" ] ||
	die "${gadget_init} is missing from the staging tree. This kernel builds no
USB gadget by itself, so a live session would come up with no network and no
ssh at all. Rebuild p1 from a round 13 tree: ./mainline/mkp1.sh"
[ -f "${gadget_conf}" ] ||
	die "${gadget_conf} is missing. It is the one line that makes this
payload's gadget the network alone, with no drive onto a card this session
mounts read only."
# And it has to be the CURRENT one. The gadget builder in this image comes out
# of the staging tree, so a staging tree older than the script is a live image
# whose gadget is not the gadget this payload says it builds: an older S05
# knows nothing of the drop-in beside it and would build the drive anyway, on a
# device that was only lent. Compared rather than assumed, because the two
# copies are a rebuild apart and nothing else in this build would notice.
cmp -s "${repo}/mainline/rootfs/etc/init.d/S05libra2-usbgadget" "${gadget_init}" ||
	die "${gadget_init} is not
${repo}/mainline/rootfs/etc/init.d/S05libra2-usbgadget. The staging tree is
older than the gadget builder, so this image would carry a gadget that ignores
the drop-in beside it and offers a computer a drive onto the reader's own card.
Rebuild p1 first: ./mainline/mkp1.sh, then ./mainline/phase2.sh live"
say "staging tree carries the gadget builder the lifeline now depends on"

# The product's own name, read out of the one file in this project that holds
# it. Nothing in the tree may spell it out (tests/36 enforces that, so a rename
# cannot go stale), and the runbook this build writes is for a device's owner,
# who should see the product's name and not a build constant. out/ is not part
# of the tree, so this is where the two meet.
os_name="$(head -1 "${staging}/usr/share/libra2-linux/os-name" 2>/dev/null | tr -d '\r\n')"
[ -n "${os_name}" ] ||
	die "${staging}/usr/share/libra2-linux/os-name is missing or empty, so this
build cannot name the product it is packaging."
say "product name, from the staging tree: ${os_name}"

# The kernel's own banner, read out of the compressed image, against the
# module set inside the staging tree. A vermagic mismatch here is a live image
# that boots and then cannot load the display stack, which on a borrowed
# device looks exactly like a broken product.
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

releases=""
for d in "${staging}"/lib/modules/*/; do
	[ -d "${d}" ] || continue
	releases="${releases} $(basename "${d}")"
done
release="$(printf '%s' "${releases}" | tr -s ' ' | sed 's/^ //')"
case "${release}" in
*" "*) die "the staging tree has more than one module release:${releases}" ;;
"") die "the staging tree has no /lib/modules/<release> at all" ;;
esac

case "${banner}" in
"Linux version ${release} "*)
	say "kernel banner: ${banner}"
	say "the staging tree's modules (${release}) belong to this kernel"
	;;
*) die "the staging tree's modules are ${release} but the kernel says:
  ${banner}
The display stack would fail to load on vermagic. Rebuild so the kernel, the
phase 2 package and the p1 staging tree come from one build." ;;
esac

rm -rf "${out}"
mkdir -p "${out}"
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

# THE STAGING TREE HAS TO BE THE ONE out/p1-mainline.ext4 WAS BUILT FROM.
#
# This image's whole claim is "what boots here is what an installed device
# runs". The staging tree is a scratch directory in a shared Docker volume, so
# that claim survives exactly as long as nobody rebuilds p1 in between, and on
# a project with several builders in the tree at once, somebody will. It
# happened while this script was being written: the live image was assembled
# from a tree 24 MB different from the p1 image sitting in out/, and nothing
# said so.
#
# out/p1-manifest.txt lists every path the p1 image contains, and mkp1.sh
# writes it in the same run that builds the staging tree. If the two disagree,
# the image and the tree are from different builds and this refuses rather
# than shipping a live image that is not the system it says it is.
p1_manifest="${out_root}/p1-manifest.txt"
if [ -f "${p1_manifest}" ]; then
	grep '^\./' "${p1_manifest}" | sed 's|^\./||' | grep -v '^$' | sort >"${work}/p1-paths.txt"
	(cd "${staging}" && find . -mindepth 1 | sed 's|^\./||' | sort) >"${work}/staging-paths.txt"
	if ! cmp -s "${work}/p1-paths.txt" "${work}/staging-paths.txt"; then
		printf 'build-live-image: the staging tree and %s disagree:\n' "${p1_manifest}" >&2
		diff "${work}/p1-paths.txt" "${work}/staging-paths.txt" | head -20 >&2
		die "${staging} is not the tree ${out_root}/p1-mainline.ext4 was built
from, so this image would not be the system it claims to be. Run
./mainline/mkp1.sh and build this again from its output."
	fi
	say "staging tree matches ${p1_manifest}: $(wc -l <"${work}/p1-paths.txt" | tr -d ' ') paths"
else
	die "no ${p1_manifest}. This image is assembled from the p1 staging tree
and has nothing to check it against. Run ./mainline/mkp1.sh first."
fi

# ---------------------------------------------------------------------------
# 2. the initramfs
# ---------------------------------------------------------------------------
#
# Two gzip members, concatenated. The kernel unpacks them in order and a later
# entry wins, so the overlay is last and its /init and its S00libra2-logs
# replace what the base member provides.
#
# The base member is the p1 staging tree ITSELF, converted rather than rebuilt:
# tar preserves the ownership, the modes and the device nodes, and
# tools/mkcpio.py's from-tar turns that into the one cpio format the kernel
# unpacker reads. What boots here is what is on an installed device.

say "base: ${staging} (the p1 image's own staging tree, minus the omissions)"

# THE OMISSIONS, resolved against the tree rather than against intent.
#
# LIVE_OMITTED_PATHS holds shell glob patterns. They are expanded HERE, inside
# the staging tree, with the shell's own globbing, and a pattern that matches
# nothing is a build failure: a cut that the rootfs has already made would
# otherwise sit in live.conf for months looking like it was still doing work.
#
# The expansion runs in a subshell that cds into the tree so a pattern can
# never reach outside it, and every result is checked to be a relative path
# under it before anything is excluded.
omitted_list="${work}/omitted.txt"
: >"${omitted_list}"
# Globbing off for the word split, so the patterns reach the loop as written
# instead of being expanded against the build directory on the way in. It goes
# back on inside the subshell below, which is where the tree is.
set -f
for pattern in ${LIVE_OMITTED_PATHS}; do
	case "${pattern}" in
	/* | *..*)
		die "LIVE_OMITTED_PATHS has '${pattern}'. Patterns are relative to the
staging tree's root and may not climb out of it." ;;
	esac
	matches="$(set +f; cd "${staging}" && for m in ${pattern}; do
		[ -e "${m}" ] || [ -L "${m}" ] || continue
		printf '%s\n' "${m}"
	done)"
	if [ -z "${matches}" ]; then
		# p1 deliberately supports builds without the alternative radio driver.
		# Its absent extra directory is not a moved or silently retained path.
		if [ "${pattern}" = 'lib/modules/*/extra' ]; then
			say "optional radio-driver directory absent; nothing to omit"
			continue
		fi
		die "LIVE_OMITTED_PATHS names '${pattern}' and nothing in ${staging}
matches it. Either the rootfs has already dropped it, in which case take the
line out of mainline/phase2/live.conf, or the path has moved and this build
would have shipped the thing it says it cut."
	fi
	printf '%s\n' "${matches}" >>"${omitted_list}"
done
set +f
sort -o "${omitted_list}" "${omitted_list}"

# They have to be disjoint, because the tree size below is the whole tree less
# the size of each one and a nested pair would be subtracted twice.
while IFS= read -r a; do
	while IFS= read -r b; do
		[ "${a}" = "${b}" ] && continue
		case "${b}" in
		"${a}"/*) die "the omission '${b}' is inside '${a}'. The two overlap, so
the size arithmetic below would count the inner one twice. Drop one of them." ;;
		esac
	done <"${omitted_list}"
done <"${omitted_list}"

# The tree the device will actually hold in RAM: the whole staging tree less
# each omitted path, measured the same way (du -sb, apparent bytes) so the two
# numbers are subtractable.
tree_full_bytes="$(du -sb "${staging}" 2>/dev/null | cut -f1)"
[ -n "${tree_full_bytes}" ] || tree_full_bytes=0
omitted_bytes=0
omitted_count=0
while IFS= read -r path; do
	n="$(du -sb --apparent-size "${staging}/${path}" 2>/dev/null | cut -f1)"
	[ -n "${n}" ] || n=0
	omitted_bytes=$((omitted_bytes + n))
	omitted_count=$((omitted_count + 1))
done <"${omitted_list}"
tree_bytes=$((tree_full_bytes - omitted_bytes))
[ "${tree_bytes}" -gt 0 ] ||
	die "the omissions come to ${omitted_bytes} bytes against a ${tree_full_bytes}
byte tree, which cannot be right. Read ${omitted_list}."

say "omitted: ${omitted_count} paths, ${omitted_bytes} bytes ($(mib "${omitted_bytes}") MiB)"
say "  tree: ${tree_full_bytes} -> ${tree_bytes} bytes ($(mib "${tree_bytes}") MiB)"

# tar takes them out. --exclude patterns are anchored with the ./ tar itself
# writes, so each one removes exactly the path it named and its contents.
tar_excludes=()
while IFS= read -r path; do
	tar_excludes+=("--exclude=./${path}")
done <"${omitted_list}"
tar --create --file "${work}/base.tar" --directory "${staging}" \
	"${tar_excludes[@]}" .

# And the archive is checked, not trusted: nothing under an omitted path may
# have survived into the base member.
python3 - "${work}/base.tar" "${omitted_list}" <<'PY_CHECK'
import sys, tarfile

omitted = [l.strip() for l in open(sys.argv[2]) if l.strip()]
strays = []
with tarfile.open(sys.argv[1]) as tar:
    for member in tar:
        name = member.name
        if name.startswith("./"):
            name = name[2:]
        name = name.rstrip("/")
        for o in omitted:
            if name == o or name.startswith(o + "/"):
                strays.append(name)
if strays:
    sys.stderr.write("build-live-image: these omitted paths are still in the base archive:\n")
    for s in strays[:20]:
        sys.stderr.write("  %s\n" % s)
    raise SystemExit(1)
PY_CHECK
say "the base archive carries none of the ${omitted_count} omitted paths"

python3 "${mkcpio}" from-tar "${work}/base.tar" -o "${work}/base.cpio.gz"

# Every directory the base archive already provides, so mkcpio can refuse an
# overlay entry whose parent is missing. That is the section 16 bug: the
# kernel SILENTLY DROPS an entry whose parent directory is not in the archive.
python3 - "${work}/base.tar" >"${work}/provided.txt" <<'PY'
import sys, tarfile

for path in sys.argv[1:]:
    with tarfile.open(path) as tar:
        for member in tar:
            if member.isdir():
                name = member.name.lstrip("./").rstrip("/")
                if name:
                    print(name)
PY

# The scripts the system will actually run, pulled out of the staging tree so
# section 3's no-write-path check reads the same bytes the device would.
scripts="${work}/scripts"
mkdir -p "${scripts}/etc/init.d"
cp -a "${staging}/etc/init.d/." "${scripts}/etc/init.d/"
cp -a "${staging}/etc/fstab" "${scripts}/etc/fstab"
cp -a "${staging}/etc/inittab" "${scripts}/etc/inittab"

# /etc/inittab with the two swap lines taken out, exactly as the wifi test
# payload does it and for the same reason: there is no swap entry in this
# fstab so both were no-ops, and a payload that claims it cannot write to a
# borrowed device should not carry the word at all.
{
	echo "# Generated for the live image by"
	echo "# scripts/in-container/build-live-image.sh, from the p1 system's own"
	echo "# /etc/inittab, with the two lines that turn swap on and off removed."
	echo "# There is no swap entry in /etc/fstab, so both were no-ops; this"
	echo "# payload runs on somebody else's device and does not carry them."
	grep -v 'swap' "${scripts}/etc/inittab"
} >"${work}/inittab"
removed="$(grep -c 'swap' "${scripts}/etc/inittab" || true)"
[ "${removed}" -eq 2 ] ||
	die "expected exactly 2 swap lines in the p1 /etc/inittab, found ${removed}.
Read the file before changing this number."
cp "${work}/inittab" "${scripts}/etc/inittab"
say "inittab: ${removed} swap lines removed, everything else verbatim"

spec="${work}/overlay.spec"
{
	echo "# Generated by scripts/in-container/build-live-image.sh."
	echo "# The overlay: what the live image adds to, and takes away from, the p1"
	echo "# staging tree. It is the last cpio member, so it wins."
	echo ""
	echo "# 1. the boot path"
	echo "init file mode=0755 src=${payload}/init"
	echo "sbin/hwcfg-gate file mode=0755 src=${gate_payload}/hwcfg-gate"
	echo "etc/libra2-linux/wifi-test.conf file mode=0644 src=${repo}/mainline/phase2/wifi-test.conf"
	echo "etc/libra2-linux/live.conf file mode=0644 src=${repo}/mainline/phase2/live.conf"
	echo "etc/inittab file mode=0644 src=${work}/inittab"
	echo ""
	echo "# 1b. the one line that makes THIS gadget the network alone. The"
	echo "#     gadget builder itself is the staging tree's own S05, which the"
	echo "#     base member already carries; this is what tells it that a"
	echo "#     session with the card mounted read only has no drive to offer."
	echo "etc/libra2-linux/gadget.conf file mode=0644 src=${gadget_conf}"
	echo ""
	echo "# 2. the console the kernel hands init, built without root"
	echo "dev dir mode=0755"
	echo "dev/console char mode=0600 major=5 minor=1"
	echo ""
	echo "# 3. the one replaced script: the FAT partition goes on READ ONLY"
	for name in ${LIVE_REPLACED_SCRIPTS}; do
		echo "etc/init.d/${name} file mode=0755 src=${payload}/${name}"
	done
	echo ""
	echo "# 4. NOTHING STANDS IN FOR WHAT WAS CUT. There used to be a KOReader"
	echo "#    tile here, saying the reader came with the card install; round"
	echo "#    25b made that image optional, so it does not. What a live"
	echo "#    session shows in My Apps is what is really in the payload."
} >"${spec}"

say "overlay: $(grep -c '^[^#]' "${spec}" | tr -d ' ') entries"
python3 "${mkcpio}" from-spec "${spec}" --provided "${work}/provided.txt" \
	-o "${work}/overlay.cpio.gz"

initramfs="${out}/${LIVE_INITRAMFS_FILE}"
cat "${work}/base.cpio.gz" "${work}/overlay.cpio.gz" >"${initramfs}"
initramfs_size="$(size_of "${initramfs}")"
say "initramfs: ${initramfs_size} bytes ($(mib "${initramfs_size}") MiB), two gzip members"

python3 "${mkcpio}" list "${initramfs}" >"${out}/initramfs-listing.txt"
entries="$(wc -l <"${out}/initramfs-listing.txt" | tr -d ' ')"
say "listing: ${entries} entries"

awk '{print $5}' "${out}/initramfs-listing.txt" >"${work}/names.txt"

# What a live system has to have. Not a sample: each of these is a thing the
# owner will look for in the first minute.
required=(
	"init"
	"sbin/hwcfg-gate"
	"etc/libra2-linux/wifi-test.conf"
	"etc/libra2-linux/live.conf"
	"etc/libra2-linux/hwconfig.conf"
	"etc/libra2-linux/layout.conf"
	"etc/libra2-linux/gadget.conf"
	"usr/share/libra2-linux/os-name"
	"etc/init.d/S00libra2-logs"
	"etc/init.d/S05libra2-usbgadget"
	"etc/init.d/S20libra2-display"
	"etc/init.d/S30libra2-usbnet"
	"etc/init.d/S40libra2-wifi"
	"etc/init.d/S50dropbear"
	"usr/sbin/libra2-vcom"
	"usr/bin/libra2-launcher2"
	"usr/sbin/libra2-session"
	"usr/bin/libra2-input"
	"apps/reader/app.conf"
	"apps/reader/libra2-reader"
	"usr/sbin/libra2-share-wifi"
	"usr/sbin/libra2-mdns"
	"usr/sbin/libra2-resolve"
	"dev/console"
	"bin/busybox"
	"sbin/init"
	"lib/modules/${release}/modules.dep"
)
for path in "${required[@]}"; do
	grep -qx "${path}" "${work}/names.txt" ||
		die "the assembled initramfs has no ${path}"
done
say "every required path is in the image"

# And every omitted path is out of it, read back out of the assembled archive
# rather than assumed from the tar. The overlay writes apps/koreader/ back, so
# the check is per omitted path and it allows exactly the overlay's own
# entries: the tile may return, the 97 MB reader may not.
overlay_back="${work}/overlay-back.txt"
grep -E '^[^#]' "${spec}" | awk '{print $1}' | sort -u >"${overlay_back}"
strays=""
while IFS= read -r path; do
	hits="$(grep -E "^${path}(/|$)" "${work}/names.txt" || true)"
	[ -n "${hits}" ] || continue
	while IFS= read -r hit; do
		[ -n "${hit}" ] || continue
		grep -qx "${hit}" "${overlay_back}" || strays="${strays}
  ${hit}"
	done <<-EOF
		${hits}
	EOF
done <"${omitted_list}"
[ -z "${strays}" ] ||
	die "the assembled image still carries omitted paths that the overlay did
not deliberately put back:${strays}"
say "and none of the ${omitted_count} omitted paths survived into it, apart"
say "  from the $(wc -l <"${overlay_back}" | tr -d ' ') entries the overlay puts back by name"

# NO TILE STANDS FOR AN APP THAT IS NOT HERE, read out of the assembled
# archive rather than off the spec. A tile whose app is absent is a tap that
# does nothing and a line under a name that has to promise something; round 25b
# took the only sentence that tile could honestly say, so the tile went with it.
if grep -qE '^apps/koreader(/|$)' "${work}/names.txt"; then
	die "this image carries apps/koreader. The reader is an image on the CARD
since round 25 and is optional since round 25b, so a tile here would promise a
reader that an install does not bring. Read the note beside LIVE_OMITTED_PATHS
in mainline/phase2/live.conf."
fi
say "no tile in this image stands for an app that is not in it"

# And the reader that IS here can lay a book out. libra2-reader/src/fonts.rs makes the
# font tree a requirement rather than a preference: a tree it knows no family
# in makes book::Settings::read return an error and the reader exit, so a live
# image with the faces cut whole is a live image where no book opens. Gelasio
# is kept for exactly that and this is the check that says so.
reader_face=""
for family in Gelasio Literata SourceSerif4 CrimsonPro ZillaSlab Cabin; do
	if grep -qE "^usr/share/fonts/reader/${family}/" "${work}/names.txt"; then
		reader_face="${family}"
		break
	fi
done
[ -n "${reader_face}" ] ||
	die "this image carries no family under usr/share/fonts/reader, so the
system reader would exit rather than open a book (libra2-reader/src/fonts.rs,
book::Settings::read). Keep at least one family in the tree: take it out of
LIVE_OMITTED_PATHS in mainline/phase2/live.conf."
say "the reader has a face to set a book in: ${reader_face}"

# The gate has to be the first thing the payload runs, asserted against the
# file rather than against intent.
gate_line="$(grep -n 'LIVE_HWCFG_GATE' "${payload}/init" | grep -v '^.*#' | tail -1 | cut -d: -f1)"
first_service="$(grep -n '^[^#]*\(S05libra2-usbgadget\|S30libra2-usbnet\|S50dropbear\|exec /sbin/init\)' "${payload}/init" | head -1 | cut -d: -f1)"
[ -n "${gate_line}" ] || die "/init never runs the gate"
[ -n "${first_service}" ] || die "/init starts nothing at all"
[ "${gate_line}" -lt "${first_service}" ] ||
	die "/init starts something before it runs the gate"
say "the gate runs before anything else /init starts"

# And on the refusal path the gadget is built before the network is configured
# on it. Round 13 turned CONFIG_USB_ETH off, so usb0 does not exist until S05
# has bound the gadget: S30 first would find no interface, wait its ten
# seconds and give up, and a refused session could not be read at all. On the
# pass path rc.d runs the same two scripts in the same order, because S05
# sorts before S30.
s05_line="$(grep -n '^[^#]*S05libra2-usbgadget' "${payload}/init" | head -1 | cut -d: -f1)"
s30_line="$(grep -n '^[^#]*S30libra2-usbnet' "${payload}/init" | head -1 | cut -d: -f1)"
[ -n "${s05_line}" ] ||
	die "/init never starts S05libra2-usbgadget, so a refused live session has
no gadget, no network and no way to say what it refused"
[ -n "${s30_line}" ] || die "/init never starts S30libra2-usbnet"
[ "${s05_line}" -lt "${s30_line}" ] ||
	die "/init starts S30libra2-usbnet before S05libra2-usbgadget, so usb0 does
not exist yet when the network is configured on it"
say "the gadget is built before the network is configured on it"

# The gadget builder in the image is the staging tree's own, and the drop-in
# beside it is the one that makes this payload's gadget network only. Read out
# of the assembled archive rather than out of the spec.
for pair in "etc/init.d/S05libra2-usbgadget:${gadget_init}" \
	"etc/libra2-linux/gadget.conf:${gadget_conf}"; do
	inside="${pair%%:*}"
	source_file="${pair##*:}"
	cmp -s "${source_file}" <(python3 "${mkcpio}" cat "${initramfs}" "${inside}") ||
		die "${inside} in this image is not ${source_file}"
done
grep -q '^USB_GADGET_STORAGE_FUNCTION=$' "${gadget_conf}" ||
	die "${gadget_conf} no longer empties USB_GADGET_STORAGE_FUNCTION, so a
live session would offer a computer a drive onto the card it mounts read only.
That is a write path into a borrowed device and this payload has none."
say "the gadget builder is the shipped script, and Live's gadget is network only"

# And it has to be the SAME gate, not a fork of it.
cmp -s "${gate_payload}/hwcfg-gate" \
	<(python3 "${mkcpio}" cat "${initramfs}" sbin/hwcfg-gate) ||
	die "the gate in this image is not mainline/phase2/wifi-test/hwcfg-gate"
say "the gate is the wifi test payload's gate, byte for byte"

# ---------------------------------------------------------------------------
# 3. no write path
# ---------------------------------------------------------------------------
#
# The claim the live image has to be able to make is that nothing in it can write
# to the borrowed device's eMMC. It is a bigger claim than the wifi test's,
# because this payload runs the whole system, so it is checked harder: every
# init script that the system will actually run is read, with the overlay's
# replacement in place, and anything that mounts the card read-write, writes a
# block device, makes a filesystem or turns on swap is a build failure.
#
# The one mount that IS allowed is the FAT partition, read only, and it is
# checked positively rather than excused.

cp "${payload}/init" "${scripts}/init"
cp "${gate_payload}/hwcfg-gate" "${scripts}/hwcfg-gate"
for name in ${LIVE_REPLACED_SCRIPTS}; do
	cp "${payload}/${name}" "${scripts}/etc/init.d/${name}"
done

refuse() {
	printf '%s\n' "$2" >&2
	die "$1"
}

# Rule A. Making a filesystem or turning on swap has no business in this
# payload at all, in any form.
hits="$(grep -rnE 'mkfs|mkswap|swapon|swapoff' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs makes a filesystem or
touches swap. Both are out." "${hits}"

# Rule B. Every mount of a card partition must carry the read-only option.
# LOG_PART is layout.conf's name for /dev/mmcblk0p3.
# A mount INVOCATION, not the word: a line whose "mount" is a command, that
# names a card partition, and that is not a message about one. The refusal
# path in the live S00libra2-logs says the words "could not mount ${LOG_PART}"
# out loud, and a check that cannot tell a sentence from a syscall would
# either flag that or be quietly disabled.
mounts="$(grep -rnE '(^|[;&|[:space:]])mount[[:space:]]' "${scripts}" |
	grep -E 'mmcblk|LOG_PART' |
	grep -vE '^[^:]*:[0-9]+:[[:space:]]*#' |
	grep -vE '(say|echo|printf|logger)[[:space:]]' || true)"
[ -n "${mounts}" ] || refuse "no script in this payload mounts the card at
all, so the reader would see no books. That is not this image." "(nothing)"
bad="$(printf '%s\n' "${mounts}" | grep -v 'MOUNT_OPTIONS' || true)"
[ -z "${bad}" ] || refuse "a card mount in this payload does not go through
the read-only option set from live.conf." "${bad}"
case "${LIVE_FAT_MOUNT_OPTIONS}" in
ro | ro,*) : ;;
*) die "LIVE_FAT_MOUNT_OPTIONS is '${LIVE_FAT_MOUNT_OPTIONS}' and does not start with ro" ;;
esac
say "the card is mounted once, with ${LIVE_FAT_MOUNT_OPTIONS}"

# Rule C. No dd may write anywhere but a temporary file in RAM. dd is the only
# tool in this payload that can address a block device directly, and the two
# scripts that use it are the gate and the VCOM decoder, both of which read.
# shellcheck disable=SC2016  # the patterns are literal text, not expansions
hits="$(grep -rn 'of=' "${scripts}" "${staging}/usr/sbin/libra2-vcom" |
	grep -v 'of="\${tmp}"' || true)"
[ -z "${hits}" ] || refuse "a dd in this payload writes somewhere other than a
temporary file." "${hits}"
# shellcheck disable=SC2016  # likewise: these are the lines as written
grep -q 'tmp="\${TMPDIR:-/tmp}/hwcfg-gate' "${scripts}/hwcfg-gate" ||
	die "the gate's temporary file is no longer under /tmp, so rule C above no
longer proves what it says it proves"
# shellcheck disable=SC2016  # likewise: this is the line as written, verbatim
grep -q 'tmp="\${TMPDIR:-/tmp}/libra2-vcom' "${staging}/usr/sbin/libra2-vcom" ||
	die "the VCOM decoder's temporary file is no longer under /tmp, so rule C
above no longer proves what it says it proves"

# Rule D. No redirection into a device node.
hits="$(grep -rnE '>>?[[:space:]]*"?/dev/(mmcblk|sd)' "${scripts}" || true)"
[ -z "${hits}" ] || refuse "a script this payload runs redirects output into a
storage device node." "${hits}"

# Rule E. /etc/fstab decides what "mount -a" does, and mount -a runs. Nothing
# in it may be a card partition, and there may be no swap line at all.
if grep -vE '^[[:space:]]*#' "${scripts}/etc/fstab" | grep -qE 'mmcblk|swap'; then
	die "/etc/fstab names a card partition or a swap entry; mount -a would act on it"
fi

say "no write path: no mkfs, no swap, no read-write card mount, no dd out of"
say "  /tmp, no redirection into a device node, no card partition in fstab"

readers="$(grep -rl 'HWCFG_DEV' "${scripts}" "${staging}/usr/sbin/libra2-vcom" |
	sed "s|${scripts}/||;s|${staging}/||" | tr '\n' ' ')"
say "reads the card raw: ${readers:-nothing}, read only, two sectors at 1024"

# ---------------------------------------------------------------------------
# 4. the boot image, and the memory map it has to fit
# ---------------------------------------------------------------------------

image="${out}/${LIVE_IMAGE_FILE}"
python3 "${mkbootimg}" \
	--kernel "${kernel}" \
	--ramdisk "${initramfs}" \
	--second "${dtb}" \
	--cmdline "${LIVE_CMDLINE}" \
	--name "${LIVE_IMAGE_NAME}" \
	--page-size "${FASTBOOT_PAGE_SIZE}" \
	--kernel-addr "${LIVE_KERNEL_ADDR}" \
	--ramdisk-addr "${LIVE_RAMDISK_ADDR}" \
	--second-addr "${LIVE_SECOND_ADDR}" \
	--tags-addr "${FASTBOOT_TAGS_ADDR}" \
	-o "${image}"

imgsize="$(size_of "${image}")"
kernel_size="$(size_of "${kernel}")"
dtb_size="$(size_of "${dtb}")"
end_of_download=$((FASTBOOT_LOAD_ADDR + imgsize))
kernel_end=$((LIVE_KERNEL_ADDR + kernel_size))
dtb_end=$((LIVE_SECOND_ADDR + dtb_size))
ramdisk_end=$((LIVE_RAMDISK_ADDR + initramfs_size))

# THE LINE. Round 8a placed this payload above it and the payload stayed dark
# (DEVIATIONS 287); the wifi test image, which is below it, boots on the same
# unit (DEVIATIONS 229). So the ceiling is that image's ceiling now, and the
# build says so out loud rather than letting a constant drift back up.
[ "$((LIVE_CEILING))" -eq "$((FASTBOOT_UBOOT_TEXT_BASE))" ] ||
	die "LIVE_CEILING is ${LIVE_CEILING} and FASTBOOT_UBOOT_TEXT_BASE is
${FASTBOOT_UBOOT_TEXT_BASE}. Round 8a-2 exists because those two were allowed to
differ. If they are to differ again, it needs a boot that proves it, not a
constant."

# do_boota() and bootm copy out of the downloaded image while it still sits at
# FASTBOOT_LOAD_ADDR, so nothing they copy TO may overlap what they copy FROM.
# The bootloader enforces this for the ramdisk and the device tree itself, by
# refusing the boot; this is the same rule, checked before anybody flies it.
for pair in "the kernel:${LIVE_KERNEL_ADDR}" \
	"the device tree:${LIVE_SECOND_ADDR}" \
	"the ramdisk:${LIVE_RAMDISK_ADDR}"; do
	what="${pair%%:*}"
	addr="${pair##*:}"
	[ "${end_of_download}" -le "$((addr))" ] ||
		die "the image is ${imgsize} bytes, so the download reaches $(printf '0x%08X' "${end_of_download}"),
past ${addr} where ${what} is copied to"
	[ "$((addr))" -ge "$((LIVE_DECOMP_CEILING))" ] ||
		die "${what} is placed at ${addr}, inside the region the zImage
decompressor writes (up to ${LIVE_DECOMP_CEILING})"
done

[ "${imgsize}" -le "$((FASTBOOT_BUF_SIZE))" ] ||
	die "cb_download() refuses anything over $((FASTBOOT_BUF_SIZE))"

[ "${kernel_end}" -le "$((LIVE_SECOND_ADDR))" ] ||
	die "the kernel would reach $(printf '0x%08X' "${kernel_end}"), over the device tree"
[ "${dtb_end}" -le "$((LIVE_RAMDISK_ADDR))" ] ||
	die "the device tree would reach $(printf '0x%08X' "${dtb_end}"), over the ramdisk"

# THE THREE ASSERTIONS ROUND 8a-2 WAS ASKED FOR, by name, each against the same
# boundary. They are three because the payload is in RAM in three ways at once
# and only the third of them is a single number.
#
#   1. THE DOWNLOAD. The whole file, at 0x80800000, before anything is moved.
[ "${end_of_download}" -le "$((LIVE_CEILING))" ] ||
	die "the DOWNLOADED image is ${imgsize} bytes and reaches $(printf '0x%08X' "${end_of_download}"),
past ${LIVE_CEILING}. Cut more from LIVE_OMITTED_PATHS or split the payload
(mainline/phase2/live/SECOND-STAGE.md); do not move the line."
#   2. THE RESIDENT COPY. The unpacked-to ramdisk, which is the copy the kernel
#      keeps and the one the old image could not fit.
[ "${ramdisk_end}" -le "$((LIVE_CEILING))" ] ||
	die "the RESIDENT ramdisk is ${initramfs_size} bytes at ${LIVE_RAMDISK_ADDR} and
reaches $(printf '0x%08X' "${ramdisk_end}"), past ${LIVE_CEILING}. Cut more from
LIVE_OMITTED_PATHS or split the payload; do not move the line."
#   3. THE HIGHEST ADDRESS the payload touches at all, whichever of the four it
#      turns out to be. Computed rather than assumed, so a future rearrangement
#      of the map cannot quietly put something above the line that none of the
#      named checks happened to cover.
highest=${end_of_download}
highest_what="the end of the downloaded image"
for pair in "the end of the kernel:${kernel_end}" \
	"the end of the device tree:${dtb_end}" \
	"the end of the unpacked ramdisk:${ramdisk_end}"; do
	what="${pair%%:*}"
	addr="${pair##*:}"
	if [ "${addr}" -gt "${highest}" ]; then
		highest="${addr}"
		highest_what="${what}"
	fi
done
[ "${highest}" -le "$((LIVE_CEILING))" ] ||
	die "the highest address this payload touches is $(printf '0x%08X' "${highest}") (${highest_what}),
past ${LIVE_CEILING}"

# And inside the memory the KERNEL is given, which is a tighter bound than the
# DRAM the bootloader sees: the NTX command line says mem=509M.
mem509_end=$((0x80000000 + 509 * 1024 * 1024))
[ "${highest}" -le "${mem509_end}" ] ||
	die "the payload reaches $(printf '0x%08X' "${highest}"), past mem=509M where the
kernel cannot see it"

headroom_image=$((LIVE_KERNEL_ADDR - end_of_download))
headroom_ramdisk=$((LIVE_CEILING - ramdisk_end))

say "image: ${imgsize} bytes ($(mib "${imgsize}") MiB)"
say "  downloaded to ${FASTBOOT_LOAD_ADDR}, ending $(printf '0x%08X' "${end_of_download}")"
say "  kernel  ${LIVE_KERNEL_ADDR}  (${kernel_size} bytes), ending $(printf '0x%08X' "${kernel_end}")"
say "  dtb     ${LIVE_SECOND_ADDR}  (${dtb_size} bytes), ending $(printf '0x%08X' "${dtb_end}")"
say "  ramdisk ${LIVE_RAMDISK_ADDR}  (${initramfs_size} bytes), ending $(printf '0x%08X' "${ramdisk_end}")"
say "  highest address touched: $(printf '0x%08X' "${highest}") (${highest_what})"
say "  the line: ${LIVE_CEILING}, with $(mib "${headroom_image}") MiB spare below the kernel"
say "  and $(mib "${headroom_ramdisk}") MiB spare above the ramdisk"

# ---------------------------------------------------------------------------
# 5. the memory budget, stated rather than hoped
# ---------------------------------------------------------------------------
#
# The measured baseline is the installed p1 system's own /proc/meminfo, read
# off the dev unit (out/fastfetch-facts/proc/meminfo): MemTotal 503,752 kB and
# MemAvailable 411,972 kB with the launcher up. That is what the kernel has
# left out of the 509 MiB the NTX command line gives it.
#
# The live image spends the unpacked tree out of that, permanently: initramfs
# pages are ramfs, so they are neither reclaimable nor swappable. The
# compressed ramdisk is freed after the unpack (free_initrd_mem), so it is a
# transient cost during boot rather than a standing one.

P1_MEMTOTAL_KB=503752
P1_MEMAVAILABLE_KB=411972
tree_kb=$((tree_bytes / 1024))
initramfs_kb=$((initramfs_size / 1024))
live_available_kb=$((P1_MEMAVAILABLE_KB - tree_kb))
live_trough_kb=$((live_available_kb - initramfs_kb))

[ "${live_available_kb}" -gt 0 ] ||
	die "the unpacked tree is ${tree_kb} kB and the installed system only has
${P1_MEMAVAILABLE_KB} kB available: this image cannot fit in RAM"

say "memory: tree ${tree_kb} kB unpacked, ramdisk ${initramfs_kb} kB transient"
say "  about $((live_available_kb / 1024)) MiB available to apps, against $((P1_MEMAVAILABLE_KB / 1024)) MiB installed"

# ---------------------------------------------------------------------------
# 5b. how long the unpack takes, from a real boot rather than from a feeling
# ---------------------------------------------------------------------------
#
# The runbook has to tell the owner when a dark screen means hold power, and
# the first thing that happens after "Booting OKAY" is the kernel unpacking
# this ramdisk. That is measurable and it has been measured, on this exact
# device class, by the one RAM-boot payload that has come up:
# docs/wifi-dead-silicon/ramboot-working-unit-report-and-dmesg.txt, the item
# 229 boot on the working unit.
#
#   [    0.092846] Trying to unpack rootfs image as initramfs...
#   [    0.605039] Freeing initrd memory: 6696K
#
# 6,856,704 compressed bytes in 512 ms, before cpufreq is up, on the same SoC
# at the same point in the same kernel's boot. Everything else in the runbook's
# clock is a budget with room in it; this row is a reading.
UNPACK_REF_BYTES=6856704
UNPACK_REF_MS=512
unpack_ms=$((initramfs_size * UNPACK_REF_MS / UNPACK_REF_BYTES))
unpack_seconds=$(((unpack_ms + 999) / 1000))
[ "${unpack_seconds}" -ge 1 ] || unpack_seconds=1
say "unpack: about ${unpack_ms} ms for ${initramfs_size} bytes, at the ${UNPACK_REF_BYTES}"
say "  bytes in ${UNPACK_REF_MS} ms this device class was measured at (DEVIATIONS 229)"

# ---------------------------------------------------------------------------
# 6. the runbook, written for the device's owner
# ---------------------------------------------------------------------------
#
# It lives in the tree, at mainline/phase2/live/RUNBOOK.md, and this fills in
# the numbers. It used to be a heredoc here, which meant the only copy of the
# procedure an owner follows was inside a build script, reviewable only by
# reading bash. Now the prose is a file that can be read and edited as prose,
# and the numbers in it cannot be stale because they are substituted from the
# image that was just built.
#
# Literal string replacement, in python rather than sed, because a sha256 and a
# path in the same pass through sed is a delimiter waiting to be met. The build
# REFUSES if any @PLACEHOLDER@ survives, so a placeholder that is renamed in
# the template and not here fails the build instead of shipping to an owner.

img_sha="$(sha256 "${image}")"

python3 - "${payload}/RUNBOOK.md" "${out}/RUNBOOK.md" <<PY_RUNBOOK
import re, sys

src, dst = sys.argv[1], sys.argv[2]
values = {
    "OS_NAME": "${os_name}",
    "IMAGE_FILE": "${LIVE_IMAGE_FILE}",
    "IMAGE_BYTES": "${imgsize}",
    "IMAGE_MIB": "$(mib "${imgsize}")",
    "IMAGE_KB": "$((imgsize / 1024))",
    "IMAGE_SHA256": "${img_sha}",
    "RAMDISK_MIB": "$(mib "${initramfs_size}")",
    "TREE_MIB": "$(mib "${tree_bytes}")",
    "UNPACK_SECONDS": "${unpack_seconds}",
    "USB_NET_ADDR": "${USB_NET_ADDR:-192.168.2.2}",
    "LIVE_REPORT": "${LIVE_REPORT}",
    "LOG_MOUNTPOINT": "${LOG_MOUNTPOINT}",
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
        "build-live-image: the runbook template still has %s after substitution.\n"
        "Every placeholder needs a value in build-live-image.sh section 6.\n"
        % ", ".join(left)
    )
    raise SystemExit(1)

open(dst, "w").write(text)
PY_RUNBOOK

say "runbook: ${out}/RUNBOOK.md"

# ---------------------------------------------------------------------------
# 7. the record
# ---------------------------------------------------------------------------

initramfs_sha="$(sha256 "${initramfs}")"

{
	echo "${os_name} Live"
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "version:          $(tr -d '\n' <"${repo}/VERSION")"
	echo ""
	echo "WHAT THIS IS"
	echo "  The whole ${os_name} system, RAM-booted over fastboot on a device it"
	echo "  has never been installed on. The launcher, the terminal, the display"
	echo "  stack, the frontlight, WiFi, Bluetooth, the weather cell, and the"
	echo "  reader's own books mounted read only. It is the try-before-you-"
	echo "  install path, and the way out is a power cycle."
	echo ""
	echo "  NOT EVERYTHING AN INSTALLED DEVICE HAS. THE CUTS section below is"
	echo "  the list and mainline/phase2/live.conf carries the argument for"
	echo "  each one; the short version is that a five-minute try does not"
	echo "  reach a 21 MB dictionary, six typefaces, a file manager over a"
	echo "  read-only card, a file server with nowhere to put an upload, or a"
	echo "  name on the network for either of those to answer to."
	echo ""
	echo "  KOReader is not here and no tile says it is. The reader is an"
	echo "  image on the CARD since round 25 and an optional one since round"
	echo "  25b, so it is added from Settings > Add apps after an install"
	echo "  rather than arriving with one. The system reader IS here, with a"
	echo "  face to set a book in, so a book from the card opens."
	echo ""
	echo "  RUNBOOK.md, beside this file, is the procedure, written for the"
	echo "  device's owner rather than for a bench."
	echo ""
	echo "THE PAYLOAD"
	echo "  image:          ${LIVE_IMAGE_FILE}"
	echo "  size:           ${imgsize} bytes ($(mib "${imgsize}") MiB)"
	echo "  sha256:         ${img_sha}"
	echo "  initramfs:      ${LIVE_INITRAMFS_FILE}"
	echo "  size:           ${initramfs_size} bytes ($(mib "${initramfs_size}") MiB)"
	echo "  sha256:         ${initramfs_sha}"
	echo "  entries:        ${entries}"
	echo "  unpacked:       ${tree_bytes} bytes ($(mib "${tree_bytes}") MiB)"
	echo "  compression:    ${LIVE_RAMDISK_COMPRESSION}, and it is not a preference:"
	echo "                  this kernel is built CONFIG_RD_GZIP=y with every"
	echo "                  other initramfs decompressor off, RD_XZ and XZ_DEC"
	echo "                  included. An xz cpio would be a kernel panic with"
	echo "                  no rootfs, not a smaller ramdisk. Turning RD_XZ on"
	echo "                  means a new kernel, which would also stop the wifi"
	echo "                  test image being the same kernel as this one and"
	echo "                  end its usefulness as a control for item 287."
	echo "  unpack:         about ${unpack_ms} ms on the device, from the"
	echo "                  ${UNPACK_REF_BYTES} bytes in ${UNPACK_REF_MS} ms this device class"
	echo "                  was measured at on the item 229 boot"
	echo ""
	echo "THE CUTS, rewritten by round 25d"
	echo "  The p1 staging tree is ${tree_full_bytes} bytes ($(mib "${tree_full_bytes}") MiB). This image"
	echo "  carries all of it except ${omitted_count} paths, ${omitted_bytes} bytes ($(mib "${omitted_bytes}") MiB):"
	echo ""
	sed 's|^|    |' "${omitted_list}"
	echo ""
	echo "  Every one of them is argued in mainline/phase2/live.conf beside"
	echo "  LIVE_OMITTED_PATHS. In one line each: the WordNet dictionary is"
	echo "  21 MB and a five-minute try does not look words up; five of the six"
	echo "  reading faces go and Gelasio stays, because a tree with no family"
	echo "  in it is a reader that will not open a book; the Files app manages"
	echo "  a card this session mounts READ ONLY, so every verb in it would"
	echo "  refuse; the file server has nowhere to put an upload for the same"
	echo "  reason; the mDNS responder is the name the file server would have"
	echo "  answered to; e2fsprogs and dosfstools make and repair filesystems,"
	echo "  which is the one thing this payload must never do to a borrowed"
	echo "  device; nothing in this tree runs rsync; and the out-of-tree radio"
	echo "  driver must never be loaded beside the in-tree one that is loaded"
	echo "  at boot. The last of them, lib/ld-linux-armhf.so.3, is 45 bytes"
	echo "  and is on the list only because it points at a bundled glibc that"
	echo "  lives on the card: tests/76 found that, and the check that found"
	echo "  it stayed."
	echo ""
	echo "  Said plainly rather than overclaimed: busybox is still the shell"
	echo "  and still carries its own mkfs.vfat, mkswap and dd applets. Cutting"
	echo "  e2fsprogs means this payload cannot, not that the machine cannot."
	echo ""
	echo "  WHAT EACH CUT LEAVES BEHIND TO SAY SO, because an absence nobody"
	echo "  explains reads as a fault:"
	echo "    the dictionary   the reader says so on stderr at start and at"
	echo "                     every lookup, and opens no panel"
	echo "    the file server  Connect over Wi-Fi keeps its row, in ink, and"
	echo "                     libra2-share-wifi says this device has no file"
	echo "                     server on it"
	echo "    the responder    libra2-mdns and libra2-resolve stay, at a few"
	echo "                     kilobytes each, and both refuse in a sentence"
	echo "    KOReader         nothing. There is no tile, because the only"
	echo "                     line a tile could carry stopped being true when"
	echo "                     round 25b made the app image optional. The"
	echo "                     runbook says where the reader comes from."
	echo ""
	echo "  PUT BACK BY THE OVERLAY: nothing under an omitted path. The"
	echo "  overlay is /init, the gate, the constants, the console node, the"
	echo "  one replaced init script and the network-only gadget drop-in."
	echo ""
	echo "THE SYSTEM INSIDE IT, taken from the p1 staging tree unchanged apart"
	echo "from the cuts above"
	echo "  staging tree:   ${staging}"
	echo "  kernel:         ${PHASE2_KERNEL_FILE} (${kernel_size} bytes)"
	echo "  sha256:         $(sha256 "${kernel}")"
	echo "  banner:         ${banner}"
	echo "  device tree:    ${PHASE2_DTB_FILE} (${dtb_size} bytes)"
	echo "  sha256:         $(sha256 "${dtb}")"
	echo "  modules:        ${release}, from inside the staging tree"
	echo ""
	echo "THE MEMORY BUDGET"
	echo "  Measured baseline, the installed system's own /proc/meminfo on the"
	echo "  dev unit (out/fastfetch-facts/proc/meminfo):"
	echo "    MemTotal      ${P1_MEMTOTAL_KB} kB   (of the 509 MiB the NTX cmdline gives)"
	echo "    MemAvailable  ${P1_MEMAVAILABLE_KB} kB   with the launcher up"
	echo ""
	echo "  The live image spends the unpacked tree out of that and does not get"
	echo "  it back: initramfs pages are ramfs, so they are neither"
	echo "  reclaimable nor swappable."
	echo "    unpacked tree            ${tree_kb} kB, permanent"
	echo "    compressed ramdisk       ${initramfs_kb} kB, freed after the unpack"
	echo ""
	echo "    available to apps        about ${live_available_kb} kB ($((live_available_kb / 1024)) MiB)"
	echo "    low-water mark at boot   about ${live_trough_kb} kB ($((live_trough_kb / 1024)) MiB)"
	echo ""
	echo "  So the launcher, the terminal and the Bluetooth userland share"
	echo "  about $((live_available_kb / 1024)) MiB, against $((P1_MEMAVAILABLE_KB / 1024)) MiB on an installed device. The cuts"
	echo "  bought most of that back: the tree they came out of would have left"
	echo "  about $(((P1_MEMAVAILABLE_KB - tree_full_bytes / 1024) / 1024)) MiB. The number to watch in a session is"
	echo "  MemAvailable."
	echo ""
	echo "THE ADDRESSES, from mainline/phase2/fastboot.conf and live.conf"
	echo "  downloaded to:  ${FASTBOOT_LOAD_ADDR}, ${imgsize} bytes, ending $(printf '0x%08X' "${end_of_download}")"
	echo "  kernel:         ${LIVE_KERNEL_ADDR}, ending $(printf '0x%08X' "${kernel_end}")"
	echo "  device tree:    ${LIVE_SECOND_ADDR}, ending $(printf '0x%08X' "${dtb_end}")"
	echo "  ramdisk:        ${LIVE_RAMDISK_ADDR}, ending $(printf '0x%08X' "${ramdisk_end}")"
	echo "  highest:        $(printf '0x%08X' "${highest}"), which is ${highest_what}"
	echo "  ceiling:        ${LIVE_CEILING}, FASTBOOT_UBOOT_TEXT_BASE, the address"
	echo "                  U-Boot is linked for and the line every RAM-boot"
	echo "                  payload this project has seen come up respects"
	echo "  spare:          $(mib "${headroom_image}") MiB between the download and the kernel,"
	echo "                  $(mib "${headroom_ramdisk}") MiB between the ramdisk and the line"
	echo "  tags:           ${FASTBOOT_TAGS_ADDR}"
	echo "  cmdline:        ${LIVE_CMDLINE}"
	echo "                  (read only if bootargs is empty when bootm runs,"
	echo "                   which on the key-entry route it is not)"
	echo ""
	echo "  THIS IMAGE NOW MAKES NO ASSUMPTION THE WIFI TEST DOES NOT."
	echo "  That is the whole of round 8a-2. Round 8a placed this payload above"
	echo "  ${FASTBOOT_UBOOT_TEXT_BASE} and argued from CONFIG_FASTBOOT_BUF_SIZE that the"
	echo "  span to 0x99800000 was free once U-Boot had relocated. The first"
	echo "  boot on the working unit stayed dark (DEVIATIONS 287). That does"
	echo "  not prove the argument wrong, because a kernel panic before the USB"
	echo "  gadget looks the same from outside and the console pads are inside"
	echo "  a case the owner will not open. So the variable was removed instead"
	echo "  of defended: the payload was cut until it fits under the line."
	echo ""
	echo "  Three things are asserted against that line, by this build and"
	echo "  again by tests/76-live-image.sh:"
	echo "    the DOWNLOAD    ends $(printf '0x%08X' "${end_of_download}"), $(mib "$((LIVE_CEILING - end_of_download))") MiB below the line and"
	echo "                    $(mib "${headroom_image}") MiB below the kernel address, which is the one that binds"
	echo "    the RESIDENT    copy of the ramdisk ends $(printf '0x%08X' "${ramdisk_end}"),"
	echo "                    $(mib "${headroom_ramdisk}") MiB below the line"
	echo "    the HIGHEST     address touched at all is $(printf '0x%08X' "${highest}"),"
	echo "                    which is ${highest_what}"
	echo ""
	echo "  If the tree grows back past the budget, the next move is another"
	echo "  cut or the second stage over USB (live/SECOND-STAGE.md). It is not"
	echo "  a higher line: this image and the wifi test image have to fail and"
	echo "  succeed for the same reasons or neither is a control for the other."
	echo ""
	echo "THE SAFETY GATE"
	echo "  /init runs ${LIVE_HWCFG_GATE} before it starts anything at all, and it"
	echo "  is the SAME script the wifi test payload uses, byte for byte,"
	echo "  reading the same expected bytes out of ${LIVE_HWCFG_CONF}."
	echo "  There is one gate in this project, not two."
	echo ""
	echo "  This payload needs it more than that one did. The wifi test never"
	echo "  touched the panel; this one drives the EPD PMIC's rails, the panel"
	echo "  and the frontlight, and programmes the panel's own VCOM out of the"
	echo "  borrowed unit's own hwconfig record (DEVIATIONS 277). On a board"
	echo "  whose bytes we do not recognise, none of that runs: ssh comes up so"
	echo "  the refusal can be read, and nothing else does."
	echo ""
	echo "WHAT THE PAYLOAD REPLACES, and why"
	echo "  S00libra2-logs    the installed one mounts the FAT partition"
	echo "                    READ-WRITE and writes a boot log, two templates"
	echo "                    and a marker file to it. This one mounts the same"
	echo "                    partition READ ONLY and writes nothing."
	echo ""
	echo "  That is the whole replacement list. Everything else in the p1"
	echo "  system that is still in this image runs exactly as it does when"
	echo "  installed; what is not in this image is THE CUTS, above, and"
	echo "  nothing in between the two was modified."
	echo ""
	echo "WHAT THE PAYLOAD ADDS, which is one line of configuration"
	echo "  etc/libra2-linux/gadget.conf, which no installed device has. It"
	echo "  empties USB_GADGET_STORAGE_FUNCTION, and the shipped"
	echo "  S05libra2-usbgadget reads it: this session's USB gadget is the"
	echo "  network and NO DRIVE."
	echo ""
	echo "  An installed device builds both, the drive with an empty removable"
	echo "  LUN, so the card can be handed to a computer (DEVIATIONS 359). A"
	echo "  live session has the card mounted READ ONLY, so a drive would be a"
	echo "  way for a computer to write to a device that was only lent, past"
	echo "  every check this build makes over scripts. The row is offered no"
	echo "  more: libra2-usb looks for the storage function, does not find it,"
	echo "  and says this device cannot show a drive to a computer."
	echo ""
	echo "  S05libra2-usbgadget itself is the staging tree's own, byte for"
	echo "  byte, and it is now what the lifeline rests on: CONFIG_USB_ETH is"
	echo "  off in this kernel, so usb0 does not exist until that script has"
	echo "  built the gadget and bound it. /init starts it before"
	echo "  S30libra2-usbnet on the refusal path, and rc.d runs the same two"
	echo "  in the same order on the pass path."
	echo ""
	echo "WHAT IS NOT IN THE PAYLOAD'S PATH"
	echo "  Checked by this build against every init script the system runs,"
	echo "  and again by tests/76-live-image.sh:"
	echo "    no mkfs and nothing that turns swap on, anywhere;"
	echo "    every mount of a card partition goes through ${LIVE_FAT_MOUNT_OPTIONS};"
	echo "    every dd writes to a temporary file under /tmp, which is RAM;"
	echo "    no redirection into a storage device node;"
	echo "    /etc/fstab names kernel filesystems and tmpfs, and nothing else;"
	echo "    /etc/inittab is the p1 system's own, with the two swap lines cut."
	echo "  The card is read raw in exactly two places, both two sectors at"
	echo "  sector 1024 with dd and skip=: the board gate and the VCOM decoder."
	echo ""
	echo "REBUILDING"
	echo "  ./mainline/phase2.sh live"
	echo "  It reads /build/p1-staging, so ./mainline/mkp1.sh has to have run"
	echo "  from the same tree first, and ./mainline/phase2.sh build before"
	echo "  that for the kernel and the device tree. Note the order:"
	echo "  ./mainline/phase2.sh build wipes out/phase2/ apart from bench/,"
	echo "  this directory included."
	echo ""
	echo "Contents:"
	find "${out}" -type f | sed "s|${out}/|  |" | sort
} >"${out}/MANIFEST.txt"

say "${os_name} Live assembled in ${out}"
say "  NOTHING HAS BEEN BOOTED, FLASHED OR WRITTEN. Read ${out}/RUNBOOK.md."

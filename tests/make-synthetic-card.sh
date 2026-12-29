#!/usr/bin/env bash
#
# tests/make-synthetic-card.sh - build a fake Kobo card image to test against.
#
# Runs INSIDE the container, as root. Produces an image with everything the
# installer's preflight reads off a real device:
#   - an MBR with three primary partitions
#   - a device serial string at 0x200
#   - an NTX hwconfig block at 0x80000, with a bSysPartType you choose
#   - a populated /lib/modules in the rootfs partition
#
# usage: make-synthetic-card.sh <output.img> [bSysPartType] [kernel-release] [module-layout]
#
# The default bSysPartType is 2 (TYPE3: rootfs p1, recoveryfs p2, vfat p3).
# Pass 1 for TYPE2 (rootfs p2, recoveryfs p1) to check that the installer
# notices the roles have swapped.
#
# module-layout, which decides what the fake rootfs keeps where:
#   stock   (default) what a real Libra 2 has: FOUR EMPTY /lib/modules version
#           directories and the real modules at /drivers/mx6sll-ntx/... This is
#           the trap that made an earlier extract-modules.sh report "no
#           modules" against a good backup, so it is the default here.
#   legacy  modules under /lib/modules/<release>/, the layout the first version
#           of the extractor assumed. Kept so the fallback stays covered.
#   empty   empty /lib/modules version directories and nothing else at all.
#           A graft against this must fail hard, not quietly produce a rootfs.
set -euo pipefail

img="${1:?usage: make-synthetic-card.sh <output.img> [bSysPartType] [release] [layout]}"
syspart="${2:-2}"
release="${3:-4.1.15-00868-g58a2758be07}"
layout="${4:-stock}"

# shellcheck source=/dev/null
. /repo/layout.conf

# Small on purpose: these tests run on every commit.
p1_start=38912
p1_mib=16
p2_mib=8
p3_mib=8

p1_sectors=$((p1_mib * 2048))
p2_start=$((p1_start + p1_sectors))
p2_sectors=$((p2_mib * 2048))
p3_start=$((p2_start + p2_sectors))
p3_sectors=$((p3_mib * 2048))
total=$((p3_start + p3_sectors))

rm -f "${img}"
truncate -s $((total * 512)) "${img}"

# --- serial number at 0x200, the way _load_ntx_sn reads it -----------------
printf 'SN-N418000000000001' |
	dd of="${img}" bs=1 seek=$((SERIAL_OFFSET)) conv=notrunc status=none

# --- hwconfig block at 0x80000 ---------------------------------------------
python3 - "${img}" "$((HWCONFIG_OFFSET))" "${syspart}" <<'PY'
import struct, sys
path, off, syspart = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
block = bytearray(110)
block[0:10] = b"HW CONFIG "        # cMagicNameA
block[10:15] = b"v3.0\x00"          # cVersionNameA
block[15] = 69                      # bHWConfigSize
block[16] = 101                     # bPCB      (E70K14)
block[35] = 2                       # bRootFsType   2 = ext4
block[36] = syspart                 # bSysPartType
block[47] = 15                      # bDisplayResolution 15 = 1264x1680
block[58] = 1                       # bPCB_LVL
block[60] = 3                       # bPMIC     3 = ROHM
with open(path, "r+b") as f:
    f.seek(off)
    f.write(block)
PY

# --- MBR --------------------------------------------------------------------
python3 - "${img}" \
	"${p1_start}" "${p1_sectors}" \
	"${p2_start}" "${p2_sectors}" \
	"${p3_start}" "${p3_sectors}" <<'PY'
import struct, sys
path = sys.argv[1]
vals = [int(v) for v in sys.argv[2:]]
parts = [(vals[0], vals[1], 0x83), (vals[2], vals[3], 0x83), (vals[4], vals[5], 0x0C)]
with open(path, "r+b") as f:
    for i, (start, count, ptype) in enumerate(parts):
        f.seek(0x1BE + 16 * i)
        f.write(struct.pack("<B3sB3sII", 0, b"\xff\xff\xff", ptype,
                            b"\xff\xff\xff", start, count))
    f.seek(0x1FE)
    f.write(b"\x55\xaa")
PY

work="$(mktemp -d /build/synthcard.XXXXXX)"
trap 'rm -rf "${work}"' EXIT

# --- partition 1: an ext4 "rootfs" -----------------------------------------
mkdir -p "${work}/root/etc" "${work}/root/bin"
printf 'synthetic stock rootfs\n' >"${work}/root/etc/issue"

# fake_module PATH NAME VERMAGIC
# Real Kobo modules carry "vermagic=<release> ..." and an EMPTY "depends=".
# Both matter: the vermagic is the only reliable way to learn which kernel a
# stock module set is for when every /lib/modules directory is empty, and the
# empty depends= is why modprobe alone cannot bring up the gadget stack.
fake_module() {
	mkdir -p "$(dirname "$1")"
	{
		printf 'not a real module, %s\n' "$2"
		printf 'vermagic=%s SMP preempt mod_unload modversions ARMv7 p2v8 \n' "$3"
		printf 'depends=\n'
		printf 'name=%s\n' "$2"
	} >"$1"
}

case "${layout}" in
stock | empty)
	# The trap: four version directories, every one of them empty, exactly as
	# a stock Libra 2 ships.
	for v in 4.1.15-00834-g21ff604d66a 4.1.15-00866-g3a75628c73c \
		4.1.15-00867-gf1ef3c8 "${release}"; do
		mkdir -p "${work}/root/lib/modules/${v}"
	done
	;;
esac

case "${layout}" in
stock)
	# Where the modules really are.
	gad="${work}/root/drivers/mx6sll-ntx/usb/gadget"
	for m in configfs libcomposite u_ether usb_f_ecm usb_f_ecm_subset \
		usb_f_rndis g_ether g_mass_storage usb_f_mass_storage; do
		fake_module "${gad}/${m}.ko" "${m}" "${release}"
	done
	fake_module "${work}/root/drivers/mx6sll-ntx/wifi/8723ds.ko" 8723ds "${release}"
	fake_module "${work}/root/drivers/mx6sll-ntx/wifi/sdio_wifi_pwr.ko" \
		sdio_wifi_pwr "${release}"
	mkdir -p "${work}/root/drivers/mx6sll-ntx/misc"
	# Leftovers for a completely different kernel, which must never be offered
	# to depmod for the running one.
	fake_module "${work}/root/drivers/freescale/wifi/ar6000.ko" ar6000 \
		"2.6.35.3-568-g4cf53cf"
	;;
legacy)
	kmod="${work}/root/lib/modules/${release}/kernel/drivers/usb/gadget"
	for m in g_ether usb_f_ecm libcomposite g_mass_storage; do
		fake_module "${kmod}/${m}.ko" "${m}" "${release}"
	done
	printf 'kernel/drivers/usb/gadget/g_ether.ko:\n' \
		>"${work}/root/lib/modules/${release}/modules.dep"
	;;
empty) ;;
*)
	echo "unknown module layout: ${layout}" >&2
	exit 1
	;;
esac

truncate -s $((p1_sectors * 512)) "${work}/p1.img"
mke2fs -q -t ext4 -b 1024 -L stockroot \
	-O "${ROOTFS_EXT4_FEATURES}" -E lazy_itable_init=0,lazy_journal_init=0 \
	-d "${work}/root" -F "${work}/p1.img" $((p1_sectors * 512 / 1024))
dd if="${work}/p1.img" of="${img}" bs=512 seek="${p1_start}" conv=notrunc status=none

# --- partition 2: an ext4 "recoveryfs" --------------------------------------
mkdir -p "${work}/rec"
printf 'synthetic recovery filesystem - never write here\n' >"${work}/rec/RECOVERY"
truncate -s $((p2_sectors * 512)) "${work}/p2.img"
mke2fs -q -t ext4 -b 1024 -L recoveryfs \
	-O "${ROOTFS_EXT4_FEATURES}" -E lazy_itable_init=0,lazy_journal_init=0 \
	-d "${work}/rec" -F "${work}/p2.img" $((p2_sectors * 512 / 1024))
dd if="${work}/p2.img" of="${img}" bs=512 seek="${p2_start}" conv=notrunc status=none

# --- partition 3: the user-visible FAT --------------------------------------
truncate -s $((p3_sectors * 512)) "${work}/p3.img"
mkfs.vfat -F 12 -n KOBOEREADER "${work}/p3.img" >/dev/null
dd if="${work}/p3.img" of="${img}" bs=512 seek="${p3_start}" conv=notrunc status=none

printf 'synthetic card: %s (%s MiB, bSysPartType=%s, layout=%s, release=%s)\n' \
	"${img}" "$((total / 2048))" "${syspart}" "${layout}" "${release}" >&2

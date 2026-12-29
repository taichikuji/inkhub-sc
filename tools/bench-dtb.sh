#!/bin/sh
# Push the device tree in out/mainline/ straight onto the unit on the cable,
# the way the updater writes it, no image and no OTA.
#
#   tools/bench-dtb.sh [--dry-run] [--restart] [DTB]
#
# DTB defaults to out/mainline/imx6sll-kobo-libra2.dtb; a staged run's copy
# (out/rNN/mainline/imx6sll-kobo-libra2.dtb) is how a previous tree goes
# back on.
#
# THE DTB SLOT IS NOT THE KERNEL SLOT. tools/release.sh ships the tree as two
# payloads, dtb.bin (the raw DTB body, no header) and dtb-hdr.bin (the
# 512-byte NTX header sector from tools/ntx-bin-header.py), and
# /usr/sbin/libra2-update writes them as two dd's in a fixed order: zero the
# header sector, write the body at DTB_OFFSET / 512 and read it back, then
# write the header one sector below and read it back. The header is the gate
# the stock loader checks on every boot (load_ntxdtb, ntx_comm.c:1566-1589:
# no magic, no DTB, "WARN: Cannot load the DT", and the device stops clean),
# so it goes last, and an interruption anywhere below it leaves a device that
# stops rather than one that boots garbage. This script does exactly that,
# with the sectors the device's own layout.conf names.
#
# The slot holds (UBOOT_ENV_OFFSET - DTB_OFFSET) bytes, 250 sectors, 128000 B
# on this layout; a body larger than that is refused before anything is
# touched, the same check release.sh and libra2-update make.
#
# BEFORE THE WRITE the whole slot as it is now, header sector plus the 250
# body sectors (251 sectors, 128512 B from sector 1285), is copied to the
# card at
#   /mnt/onboard/libra2-linux/backup-kernel/dtb-slot-before-<stamp>.img
# and that copy is hashed against a second read of the slot before the write
# starts. TO PUT THE OLD TREE BACK, on the device:
#   dd if=/mnt/onboard/libra2-linux/backup-kernel/dtb-slot-before-<stamp>.img \
#      of=/dev/mmcblk0 bs=512 seek=1285 conv=fsync,notrunc; sync
#   dd if=/dev/mmcblk0 bs=512 skip=1285 count=251 2>/dev/null | sha256sum
# and the hash must equal the backup file's (sha256sum the .img), then
# reboot. Sector 1285 is DTB_OFFSET / 512 - 1; recompute it from
# /etc/libra2-linux/layout.conf if the layout ever moves.
#
# A write that fails its read-back leaves the RUNNING system up: nothing
# here touches the live kernel or the mounted root, only the slot. So the
# restore dd above is done over the same ssh, before any reboot, and this
# script never restarts the device after a failed write.
#
# The device is NOT restarted unless --restart is given; the new tree takes
# effect at the next boot either way. Bench only, and a wrong device tree is
# a device that does not boot, so the dry run prints every number, reads the
# slot as it is, and writes nothing.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
host="${LIBRA2_HOST:-root@192.168.2.2}"
opts="-i $key -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=10"
dry=no; restart=no
while [ $# -gt 0 ]; do
	case "$1" in
	--dry-run) dry=yes; shift ;;
	--restart) restart=yes; shift ;;
	--) shift; break ;;
	-*) printf 'bench-dtb: unknown option %s\n' "$1"; exit 1 ;;
	*) break ;;
	esac
done
dtb="${1:-$here/out/mainline/imx6sll-kobo-libra2.dtb}"
disk=/dev/mmcblk0
backup_dir=/mnt/onboard/libra2-linux/backup-kernel
say() { printf 'bench-dtb: %s\n' "$*"; }

[ -s "$dtb" ] || { say "no $dtb"; exit 1; }
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT

# The body has to be a flattened device tree whose own totalsize word is the
# file's size: a truncated or half-written .dtb fails here, not at bootz.
python3 - "$dtb" <<'PY' || exit 1
import struct, sys
p = sys.argv[1]
d = open(p, "rb").read()
if d[:4] != b"\xd0\x0d\xfe\xed":
    sys.exit("bench-dtb: %s does not start with the FDT magic d00dfeed" % p)
total = struct.unpack(">I", d[4:8])[0]
if total != len(d):
    sys.exit("bench-dtb: %s says totalsize %d but is %d bytes" % (p, total, len(d)))
PY
python3 "$here/tools/ntx-bin-header.py" wrap "$dtb" "$work/dtb-hdr.bin" >/dev/null
python3 "$here/tools/ntx-bin-header.py" verify "$work/dtb-hdr.bin" "$dtb" >/dev/null
cp "$dtb" "$work/dtb.bin"
size=$(wc -c <"$work/dtb.bin" | tr -d ' ')
sum=$(shasum -a 256 "$work/dtb.bin" | cut -d' ' -f1)
hsum=$(shasum -a 256 "$work/dtb-hdr.bin" | cut -d' ' -f1)
say "dtb.bin $size B sha256 $sum"
say "dtb-hdr.bin 512 B sha256 $hsum (NTX header, size word $size)"

# shellcheck disable=SC2086
layout=$(ssh $opts "$host" 'for k in DTB_OFFSET UBOOT_ENV_OFFSET; do sed -n "s/^$k=//p" /etc/libra2-linux/layout.conf | awk "{print \$1}"; done; grep BUILD_NUMBER /etc/libra2-linux-release; uname -r')
doff=$(printf '%s\n' "$layout" | sed -n 1p); eoff=$(printf '%s\n' "$layout" | sed -n 2p)
rel=$(printf '%s\n' "$layout" | sed -n 3p); krel=$(printf '%s\n' "$layout" | sed -n 4p)
[ -n "$doff" ] || { say "the device names no DTB_OFFSET"; exit 1; }
[ -n "$eoff" ] || { say "the device names no UBOOT_ENV_OFFSET"; exit 1; }
body=$(( $((doff)) / 512 ))
hdr=$(( body - 1 ))
slot_sectors=$(( ( $((eoff)) - $((doff)) ) / 512 ))
capacity=$(( slot_sectors * 512 ))
save_sectors=$(( slot_sectors + 1 ))
save_bytes=$(( save_sectors * 512 ))
body_sectors=$(( (size + 511) / 512 ))
say "device: $rel kernel $krel"
say "DTB body sector $body (DTB_OFFSET $doff), header sector $hdr, slot $slot_sectors sectors = $capacity B (up to UBOOT_ENV_OFFSET $eoff)"
say "the tree needs $body_sectors sectors, the slot allows $slot_sectors"
[ "$size" -le "$capacity" ] || { say "the device tree does not fit the slot"; exit 1; }

# What is in the slot now: the header's magic and size word, and the hash of
# as many body bytes as that word says, so a dry run can tell whether this
# tree is already on the device.
# shellcheck disable=SC2086,SC2029
now=$(ssh $opts "$host" "dd if=$disk bs=512 skip=$hdr count=1 2>/dev/null | tail -c 16 | od -An -tx1 -v | tr -d ' \n'")
magic=$(printf '%s' "$now" | cut -c1-8)
b0=$(printf '%s' "$now" | cut -c17-18); b1=$(printf '%s' "$now" | cut -c19-20)
b2=$(printf '%s' "$now" | cut -c21-22); b3=$(printf '%s' "$now" | cut -c23-24)
if [ "$magic" = "fff5afff" ]; then
	cur=$(( 0x$b3$b2$b1$b0 ))
	# shellcheck disable=SC2086,SC2029
	cursum=$(ssh $opts "$host" "dd if=$disk bs=512 skip=$body count=$(( (cur + 511) / 512 )) 2>/dev/null | head -c $cur | sha256sum | cut -d' ' -f1")
	say "in the slot now: header magic ok, size word $cur, body sha256 $cursum"
	[ "$cursum" = "$sum" ] && say "that is this very tree; a write would change nothing"
else
	say "in the slot now: NO NTX magic at sector $hdr (last 16 bytes $now); the device would not boot as it stands"
fi

stamp=$(date +%Y%m%d-%H%M)
backup="$backup_dir/dtb-slot-before-$stamp.img"
say "backup: $save_sectors sectors ($save_bytes B) from sector $hdr to $backup"
say "recipe: 1) dd if=$disk bs=512 skip=$hdr count=$save_sectors of=$backup, hash it against a second read"
say "        2) dd if=/dev/zero of=$disk bs=512 seek=$hdr count=1 conv=fsync,notrunc   (the gate off)"
say "        3) dd if=dtb.bin of=$disk bs=512 seek=$body conv=fsync,notrunc; read $size B back from $body, sha256 must be $sum"
say "        4) dd if=dtb-hdr.bin of=$disk bs=512 seek=$hdr conv=fsync,notrunc; read 512 B back from $hdr, sha256 must be $hsum"
say "restore: dd if=$backup of=$disk bs=512 seek=$hdr conv=fsync,notrunc; sync; read $save_sectors sectors back from $hdr and compare with the file"
if [ "$dry" = yes ]; then say "dry run, nothing written"; exit 0; fi

# 1. The slot as it is, onto the card, and proven to be a faithful copy.
# shellcheck disable=SC2086,SC2029
saved=$(ssh $opts "$host" "set -e; mkdir -p $backup_dir; sync; dd if=$disk bs=512 skip=$hdr count=$save_sectors of=$backup conv=fsync 2>/dev/null; sync; wc -c <$backup | tr -d ' '; sha256sum $backup | cut -d' ' -f1; dd if=$disk bs=512 skip=$hdr count=$save_sectors 2>/dev/null | sha256sum | cut -d' ' -f1")
saved_bytes=$(printf '%s\n' "$saved" | sed -n 1p)
saved_sum=$(printf '%s\n' "$saved" | sed -n 2p)
again_sum=$(printf '%s\n' "$saved" | sed -n 3p)
[ "$saved_bytes" = "$save_bytes" ] || { say "the backup is $saved_bytes B, not $save_bytes; nothing written, stopping"; exit 1; }
[ "$saved_sum" = "$again_sum" ] || { say "the backup does not match a second read of the slot ($saved_sum vs $again_sum); nothing written, stopping"; exit 1; }
say "backup written: $backup ($saved_bytes B, sha256 $saved_sum)"

# shellcheck disable=SC2086
scp -O $opts -q "$work/dtb.bin" "$work/dtb-hdr.bin" "$host:/tmp/"

# 2 and 3. Gate off, body in, body read back. With the header zeroed a device
# left here stops at "WARN: Cannot load the DT" and nothing runs.
# shellcheck disable=SC2086,SC2029
got=$(ssh $opts "$host" "set -e; sync; dd if=/dev/zero of=$disk bs=512 seek=$hdr count=1 conv=fsync,notrunc 2>/dev/null; sync; dd if=/tmp/dtb.bin of=$disk bs=512 seek=$body conv=fsync,notrunc 2>/dev/null; sync; blockdev --flushbufs $disk 2>/dev/null || true; echo 3 >/proc/sys/vm/drop_caches; dd if=$disk bs=512 skip=$body count=$body_sectors 2>/dev/null | head -c $size | sha256sum | cut -d' ' -f1")
[ "$got" = "$sum" ] || {
	say "BODY READ-BACK MISMATCH: wrote $sum, read $got."
	say "The header sector $hdr is zero, so the device would stop cleanly at boot; do not restart it."
	say "Write the body again, or put the old slot back: dd if=$backup of=$disk bs=512 seek=$hdr conv=fsync,notrunc; sync"
	exit 2
}
say "device tree body written and read back"

# 4. The gate, last.
# shellcheck disable=SC2086,SC2029
hgot=$(ssh $opts "$host" "set -e; dd if=/tmp/dtb-hdr.bin of=$disk bs=512 seek=$hdr conv=fsync,notrunc 2>/dev/null; sync; blockdev --flushbufs $disk 2>/dev/null || true; echo 3 >/proc/sys/vm/drop_caches; dd if=$disk bs=512 skip=$hdr count=1 2>/dev/null | sha256sum | cut -d' ' -f1; rm -f /tmp/dtb.bin /tmp/dtb-hdr.bin; sync")
[ "$hgot" = "$hsum" ] || {
	say "HEADER READ-BACK MISMATCH: wrote $hsum, read $hgot."
	say "The gate is not valid, so the device would stop cleanly at boot; do not restart it."
	say "Write the header again, or put the old slot back: dd if=$backup of=$disk bs=512 seek=$hdr conv=fsync,notrunc; sync"
	exit 2
}
say "device tree header written and read back; the new tree is what the loader will read at the next boot"

if [ "$restart" = yes ]; then
	say "restarting the device"
	# shellcheck disable=SC2086
	ssh $opts "$host" 'sync; reboot' || true
else
	say "not restarted (no --restart); the running kernel still has the old tree until a reboot"
fi

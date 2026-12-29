#!/bin/sh
# Push the kernel in out/mainline/ straight onto the unit on the cable, the
# way the updater writes it, no image and no OTA.
#
#   tools/bench-kernel.sh [--dry-run] [KERNEL_DIR]
#
# KERNEL_DIR holds zImage and modules/ and defaults to out/mainline; a staged
# run's copy (out/rNN/mainline) is how a previous kernel goes back on.
#
# The slot image is the NTX header sector plus the zImage, exactly what
# tools/release.sh puts in a bundle as kernel-slot.img. It goes to the kernel
# slot sector the device's own layout.conf names (KERNEL_OFFSET / 512, less
# one for the header), is read back and compared, and the kernel modules are
# unpacked over /lib/modules. The DTB is untouched: push it through a release
# when it changes. The device restarts at the end. Bench only, and a wrong
# kernel is a device that does not boot, so the dry run prints every number
# and writes nothing.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
host="${LIBRA2_HOST:-root@192.168.2.2}"
opts="-i $key -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=10"
dry=no; [ "${1:-}" = "--dry-run" ] && { dry=yes; shift; }
kdir="${1:-$here/out/mainline}"
say() { printf 'bench-kernel: %s\n' "$*"; }

z="$kdir/zImage"; mods="$kdir/modules"
[ -s "$z" ] || { say "no $z"; exit 1; }
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
python3 "$here/tools/ntx-bin-header.py" wrap "$z" "$work/kernel-hdr.bin" >/dev/null
cat "$work/kernel-hdr.bin" "$z" > "$work/kernel-slot.img"
size=$(wc -c <"$work/kernel-slot.img" | tr -d ' ')
sum=$(shasum -a 256 "$work/kernel-slot.img" | cut -d' ' -f1)
say "kernel-slot.img $size B sha256 $sum"

# shellcheck disable=SC2086
layout=$(ssh $opts "$host" 'for k in KERNEL_OFFSET KERNEL_LOADER_WINDOW KERNEL_LOADER_MARGIN; do sed -n "s/^$k=//p" /etc/libra2-linux/layout.conf | awk "{print \$1}"; done; grep BUILD_NUMBER /etc/libra2-linux-release; uname -r')
koff=$(printf '%s\n' "$layout" | sed -n 1p); lwin=$(printf '%s\n' "$layout" | sed -n 2p); lmar=$(printf '%s\n' "$layout" | sed -n 3p)
rel=$(printf '%s\n' "$layout" | sed -n 4p); krel=$(printf '%s\n' "$layout" | sed -n 5p)
[ -n "$koff" ] || { say "the device names no KERNEL_OFFSET"; exit 1; }
slot=$(( $((koff)) / 512 - 1 ))
say "device: $rel kernel $krel, kernel slot sector $slot (KERNEL_OFFSET $koff)"
# The stock loader reads a fixed window; tools/release.sh applies the same
# rule to the zImage, and so does this.
if [ -z "$lwin" ] || [ -z "$lmar" ]; then say "the device names no KERNEL_LOADER_WINDOW or MARGIN"; exit 1; fi
window=$(( $((lwin)) - $((lmar)) ))
zsize=$(wc -c <"$z" | tr -d ' ')
say "zImage $zsize B, the loader window allows $window"
[ "$zsize" -le "$window" ] || { say "the zImage does not fit the loader's window"; exit 1; }
if [ "$dry" = yes ]; then say "dry run, nothing written"; exit 0; fi

(cd "$mods/.." && tar czf "$work/modules.tgz" modules)
# shellcheck disable=SC2086
scp -O $opts -q "$work/kernel-slot.img" "$work/modules.tgz" "$host:/tmp/"
# shellcheck disable=SC2086,SC2029
got=$(ssh $opts "$host" "set -e; sync; dd if=/tmp/kernel-slot.img of=/dev/mmcblk0 bs=512 seek=$slot conv=fsync 2>/dev/null; sync; echo 3 >/proc/sys/vm/drop_caches; dd if=/dev/mmcblk0 bs=512 skip=$slot count=$(( (size + 511) / 512 )) 2>/dev/null | head -c $size | sha256sum | cut -d' ' -f1")
[ "$got" = "$sum" ] || { say "READ-BACK MISMATCH: wrote $sum, read $got. Do not restart the device; write the kernel again."; exit 2; }
say "kernel written and read back"
# shellcheck disable=SC2086,SC2029
ssh $opts "$host" "set -e; cd /tmp && rm -rf mods && mkdir mods && gunzip -c modules.tgz | tar xf - -C mods && d=\$(ls -d mods/modules/lib/modules/* 2>/dev/null | head -1); if [ -n \"\$d\" ]; then rm -rf /lib/modules/\$(basename \$d) && cp -a \$d /lib/modules/; echo \"modules: \$(basename \$d)\"; else echo 'modules: none in the tarball'; fi; rm -rf mods modules.tgz kernel-slot.img; sync"
say "restarting the device"
# shellcheck disable=SC2086
ssh $opts "$host" 'sync; reboot' || true

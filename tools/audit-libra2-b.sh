#!/bin/sh
# Inspect a verified private OS archive with the existing InkHub decoders.
# The transient head, waveform, firmware and build products stay local.
set -eu
umask 077
repo=$(cd "$(dirname "$0")/.." && pwd)
root=$repo/mainline/rootfs
folder=${1:?path to private system archive}
python3 "$repo/mainline/phase2/try-b/stock.py" verify "$folder"
test -f "$folder/head.gz"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export TMPDIR="$work"
gzip -dc "$folder/head.gz" >"$work/head"
dd if="$work/head" bs=512 count=2 skip=1024 of="$work/hw" 2>/dev/null
sh "$root/usr/sbin/libra2-vcom" --conf "$root/etc/libra2-linux/hwconfig.conf" \
    --file "$work/hw" >/dev/null
sh "$root/usr/sbin/libra2-waveform" --conf "$root/etc/libra2-linux/waveform.conf" \
    --file "$work/head" --dest "$work/epdc.fw"
rustc --edition 2021 "$repo/tools/libra2-b-light.rs" -o "$work/light"
"$work/light" <"$work/head"
sh "$repo/installer/harvest-bt-firmware.sh" --layout "$repo/layout.conf" \
    --from-image "$folder/p1.gz" --to "$work/rtl_bt"
echo 'Archive calibration and firmware checks passed. Hardware acceptance is separate.'

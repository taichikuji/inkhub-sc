#!/bin/bash
# Export only the integrated path from a fresh bundle.sh build. No owner files.
set -euo pipefail
export LC_ALL=C
source_dir=$(realpath "$1")
dest=$(realpath -m "$2")
test ! -e "$dest"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
name=libra2-b-session-ro
mkdir "$work/$name"
cd "$source_dir"
sha256sum --quiet -c SHA256SUMS
cp LICENSE NOTICE SESSION.md armhf.lock air.lock audio.lock firmware.lock \
    backup.conf fastboot.conf prepare.sh boot-ram.sh inspect_stock.py profile_b.py \
    stock.py mkbootimg.py mkcpio.py session.py touch.config zImage.touch \
    imx6sll-kobo-libra2-b-ui.dtb integrated.cpio.xz reader.tar.gz "$work/$name"
mkdir "$work/$name/notices"
while read -r hash file; do
    case "$file" in notices/*) cp "$file" "$work/$name/notices/" ;; esac
done < SHA256SUMS
cd "$work/$name"
sha256sum *.* LICENSE NOTICE notices/* >SHA256SUMS
cd ..
tar --format=gnu --sort=name --mtime=@0 --owner=0 --group=0 --mode='u+rwX,go-rwx' -cf - "$name" |
    gzip -n >"$work/package"
mv "$work/package" "$dest"
sha256sum "$dest"

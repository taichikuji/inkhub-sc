#!/usr/bin/env bash
set -euo pipefail
. /repo/mainline/rclone.lock
mkdir -p /out/cloud /out/downloads
archive="rclone-v${RCLONE_VERSION}-linux-arm-v7.zip"
zip="/out/downloads/$archive"
if [ ! -f "$zip" ]; then
    curl --fail --location --retry 3 "https://downloads.rclone.org/v${RCLONE_VERSION}/$archive" -o "$zip.part"
    mv "$zip.part" "$zip"
fi
printf '%s  %s\n' "$RCLONE_SHA256" "$zip" | sha256sum -c -
root=$(mktemp -d /tmp/inkhub-cloud.XXXXXX)
trap 'rm -rf "$root"' EXIT
unzip -q "$zip" -d "$root/unpack"
cp "$root/unpack/rclone-v${RCLONE_VERSION}-linux-arm-v7/rclone" /out/cloud/rclone
unzip -p "$zip" "rclone-v${RCLONE_VERSION}-linux-arm-v7/README.txt" > /out/cloud/README-rclone.txt
curl --fail --location --retry 3 "https://raw.githubusercontent.com/rclone/rclone/v${RCLONE_VERSION}/COPYING" -o /out/cloud/COPYING
chmod 755 /out/cloud/rclone
file /out/cloud/rclone | grep -q 'statically linked'
mkdir "$root/image"
cp -a /repo/mainline/apps/cloud/. "$root/image/"
rm "$root/image/payload.conf"
cp /out/cloud/rclone /out/cloud/COPYING /out/cloud/README-rclone.txt "$root/image/"
printf 'APP_NAME=cloud\nAPP_TITLE=Cloud folder\nAPP_UPSTREAM=%s\nAPP_STAMP=1\nAPP_VERSION=%s\nAPP_LICENCE=MIT\n' "$RCLONE_VERSION" "$RCLONE_VERSION" > "$root/image/app-version"
size=$(du -sk "$root/image" | cut -f1)
rm -f /out/cloud.img
mke2fs -q -t ext4 -b 1024 -N 256 -m 0 -L cloud -O '^has_journal' -E lazy_itable_init=0 -d "$root/image" -F /out/cloud.img $((size+size/8+512))
sha256sum /out/cloud/rclone /out/cloud.img > /out/cloud/SHA256SUMS

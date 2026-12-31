#!/bin/bash
# Takes a pristine pinned kernel archive and a NEW work directory.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
pin=$(awk '$1=="kernel" {print $2}' "$repo/mainline/sources.lock")
archive=$(realpath "$1")
mkdir "$2"
cd "$2"
test "$(gzip -dc "$archive" | git get-tar-commit-id || :)" = "$pin"
tar -xzf "$archive" --strip-components=1
while read -r p rest; do
    case "$p" in ''|'#'*) continue;; esac
    # 0062 references suspend-only gSleep_Mode_Suspend from shutdown.
    # The USB kernel has no suspend tier. Leave gpio-keys upstream here.
    case "$p" in 0062-*) continue;; esac
    patch -p1 --silent < "$repo/mainline/patches/$p"
done < "$repo/mainline/patches/series"
cp "$repo"/mainline/dts/imx6sll-kobo-libra2{,-b}.dts arch/arm/boot/dts/nxp/imx/
export ARCH=arm CROSS_COMPILE=${CROSS_COMPILE:-arm-linux-gnueabihf-}
export KBUILD_BUILD_TIMESTAMP='1970-01-01 00:00:00 UTC' KBUILD_BUILD_USER=inkhub KBUILD_BUILD_HOST=try KBUILD_BUILD_VERSION=1
scripts/kconfig/merge_config.sh -m arch/arm/configs/kobo_defconfig "$repo"/mainline/config/libra2{,-b-try}.fragment
make olddefconfig
make -j"${JOBS:-3}" nxp/imx/imx6sll-kobo-libra2{,-b}.dtb zImage
python3 "$repo/tests/libra2-b/profiles.py" "$PWD"

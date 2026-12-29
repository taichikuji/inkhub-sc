#!/usr/bin/env bash
# Cached beta assembly. Only radio/power helpers are rebuilt, not firmware,
# kernel, reader engine or UI applications. Never touches a device.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
build=${1:?build number required}
revision=${2:?source revision required}
[[ "$build" =~ ^[0-9]+$ && "$revision" =~ ^[0-9a-f]{40}(-dirty)?$ ]] || exit 2
release_version="$(tr -d '\n' < VERSION)"
[[ "$release_version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([_+-][A-Za-z0-9._-]+)?$ ]] || exit 2
commit_label="${revision:0:8}"
[[ "$revision" != *-dirty ]] || commit_label+="-dirty"
package_out="$(pwd)/out/beta-kobo-package"
test -d "$package_out"
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
LIBRA2_OUT_DIR="$package_out" in_container --root \
    --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" \
    --env "P1_RELEASE_BUILD=1" --env "P1_BUILD_NUMBER=$build" \
    --env "P1_BENCH_PUBLIC_KEY=${P1_BENCH_PUBLIC_KEY:-}" \
    --env "P1_TEST_FEED_URL=${P1_TEST_FEED_URL:-}" \
    --env "P1_COMMIT=$commit_label" --env "INKHUB_RELEASE_VERSION=$release_version" \
    --env "P1_FW_DIR=/out/firmware" -- bash -ec '
 set -euo pipefail
 fresh=/repo/out/beta-runtime/armv7-unknown-linux-gnueabihf
 (cd "$fresh"; sha256sum -c SHA256SUMS)
 for app in launcher2 reader files calculator notes stats localsend pomodoro listen \
            chess sudoku minesweeper solitaire 2048 blocks fiveletters; do
  test -s "$fresh/libra2-$app"
  file "$fresh/libra2-$app" | grep -q "ELF 32-bit.*ARM.*statically linked"
  mkdir -p "/out/$app"
  cp "$fresh/libra2-$app" "/out/$app/"
 done
 mkdir -p /out/calibre
 cp "$fresh/libra2-calibred" /out/calibre/
 # These used to be silently optional. They are required for this beta.
 for required in rootfs.tar mainline/zImage mainline/imx6sll-kobo-libra2.dtb \
  listen/audio/ffmpeg listen/audio/ffprobe cloud/rclone cloud/COPYING \
  gnuchess/gnuchess gnuchess/smallbook.bin gnuchess/gnuchess.ini \
  dl/koreader/app-tree/.libra2-payload firmware/regulatory.db firmware/regulatory.db.p7s \
  firmware/rtw88/rtw8723d_fw.bin firmware/rtw88/LICENCE.rtlwifi_firmware.txt \
  crengine/share/crengine-ng/epub.css; do test -s "/out/$required"; done
 test -s /build/reader/src/wordnet/index.noun
 test -s /build/tools/bin/dufs
 test -d /build/reader/fonts/fallback
 # Three C files, using the existing Buildroot compiler; no Buildroot build.
 bash /repo/scripts/in-container/build-powerd-bench.sh "+release.${P1_BUILD_NUMBER}"
 # The cached rootfs predates shared rotation fixes. Rebuild only this small
 # daemon with the existing musl toolchain, not the Buildroot image.
 orient=/repo/br2-external/package/libra2-orientd/src
 mkdir -p /out/orientd
 /build/buildroot/host/bin/arm-buildroot-linux-musleabihf-gcc \
  -std=gnu99 -Wall -Wextra -O2 -static -s \
  -DLIBRA2_ORIENTD_VERSION=\"${INKHUB_RELEASE_VERSION}\" \
  "$orient/orientd.c" "$orient/orientd_core.c" "$orient/orientd_sysfs.c" \
  -lm -o /out/orientd/libra2-orientd
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 cd /repo/mainline/src/libra2-launcher2
 cargo test --offline --locked --profile fast -j1 -p libra2-radiod --bin libra2-radiod
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-radiod
 mkdir -p /out/radio
 cp /remarkable-target/armv7-unknown-linux-gnueabihf/fast/libra2-radiod /out/radio/
 bash /repo/scripts/in-container/build-p1-image.sh
 audit_args=()
 if [ -n "${P1_BENCH_PUBLIC_KEY:-}" ]; then audit_args+=(--bench-public-key "$P1_BENCH_PUBLIC_KEY"); fi
 python3 /repo/tools/beta-payload-audit.py kobo-libra2 /build/p1-staging "$fresh" --card-apps /build/p1-card-apps "${audit_args[@]}"
 e2fsck -fn /out/p1-mainline.ext4
 # All three RAM payloads use the same cached, tested kernel and module set.
 mkdir -p /out/phase2/libra2-linux
 cp /out/mainline/zImage /out/phase2/libra2-linux/zImage-mainline
 cp /out/mainline/imx6sll-kobo-libra2.dtb /out/phase2/libra2-linux/
 tar -czf /out/phase2/modules-7.1.10.tar.gz -C /out/mainline/modules .
 bash /repo/scripts/in-container/build-live-image.sh
 bash /repo/scripts/in-container/build-backup-image.sh
 bash /repo/scripts/in-container/build-finish-image.sh
 '

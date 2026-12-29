#!/usr/bin/env bash
set -euo pipefail
export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
cd /repo/mainline/src/libra2-launcher2
mkdir -p /out/localsend
cargo test --locked -j1 -p libra2-localsend > /out/localsend/tests.log 2>&1
cargo build --locked --release -j1 -p libra2-localsend --target armv7-unknown-linux-gnueabihf
cp target/armv7-unknown-linux-gnueabihf/release/libra2-localsend /out/localsend/
file /out/localsend/libra2-localsend | grep -q 'statically linked'
root=$(mktemp -d /tmp/inkhub-localsend-image.XXXXXX)
trap 'rm -rf "$root"' EXIT
cp -a /repo/mainline/apps/localsend/. "$root/"
rm "$root/payload.conf"
cp /out/localsend/libra2-localsend "$root/"
printf 'APP_NAME=localsend\nAPP_TITLE=LocalSend\nAPP_UPSTREAM=1.18.2\nAPP_STAMP=1\nAPP_VERSION=1.0.0\nAPP_LICENCE=GPL-3.0-or-later\n' > "$root/app-version"
size=$(du -sk "$root" | cut -f1)
inodes=$(find "$root" | wc -l)
rm -f /out/localsend.img
mke2fs -q -t ext4 -b 1024 -N $((inodes+128)) -m 0 -L localsend -O '^has_journal' -E lazy_itable_init=0 -d "$root" -F /out/localsend.img $((size+size/8+512))
sha256sum /out/localsend/libra2-localsend /out/localsend.img > /out/localsend/SHA256SUMS

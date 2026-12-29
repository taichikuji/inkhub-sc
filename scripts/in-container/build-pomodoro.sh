#!/usr/bin/env bash
set -euo pipefail
export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
cd /repo/mainline/src/libra2-launcher2
mkdir -p /out/pomodoro
cargo test --locked -j1 -p libra2-pomodoro > /out/pomodoro/tests.log 2>&1
cargo build --locked --release -j1 -p libra2-pomodoro --target armv7-unknown-linux-gnueabihf
cp target/armv7-unknown-linux-gnueabihf/release/libra2-pomodoro /out/pomodoro/
file /out/pomodoro/libra2-pomodoro | grep -q 'statically linked'
root=$(mktemp -d /tmp/inkhub-pomodoro-image.XXXXXX)
trap 'rm -rf "$root"' EXIT
cp -a /repo/mainline/apps/pomodoro/. "$root/"
rm "$root/payload.conf"
cp /out/pomodoro/libra2-pomodoro "$root/"
printf 'APP_NAME=pomodoro\nAPP_TITLE=Pomodoro\nAPP_UPSTREAM=1.0.0\nAPP_STAMP=1\nAPP_VERSION=1.0.0\nAPP_LICENCE=GPL-2.0-or-later\n' > "$root/app-version"
size=$(du -sk "$root" | cut -f1)
inodes=$(find "$root" | wc -l)
rm -f /out/pomodoro.img
mke2fs -q -t ext4 -b 1024 -N $((inodes+128)) -m 0 -L pomodoro -O '^has_journal' -E lazy_itable_init=0 -d "$root" -F /out/pomodoro.img $((size+size/8+512))
sha256sum /out/pomodoro/libra2-pomodoro /out/pomodoro.img > /out/pomodoro/SHA256SUMS

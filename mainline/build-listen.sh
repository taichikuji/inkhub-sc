#!/usr/bin/env bash
# Build on the Max with OrbStack. No device writes.
set -euo pipefail
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
. "$here/lib/common.sh"
. "$here/lib/docker.sh"
"$here/mainline/build-listen-audio.sh"
# Expand these variables inside the build container.
# shellcheck disable=SC2016
in_container --root --mount libra2-cargo:/cargo -- bash -c '
set -euo pipefail
export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
cp -n /usr/local/cargo/config.toml /cargo/config.toml 2>/dev/null || true
cd /repo/mainline/src/libra2-launcher2
cargo test --offline --locked -j1 -p libra2-listen > /out/listen/cargo-test.txt 2>&1
cargo build --release --locked -j1 -p libra2-listen --target armv7-unknown-linux-gnueabihf
bin=target/armv7-unknown-linux-gnueabihf/release/libra2-listen
file "$bin" | grep -q "statically linked"
cp "$bin" /out/listen/libra2-listen
sha256sum /out/listen/libra2-listen /out/listen/audio/ffmpeg /out/listen/audio/ffprobe > /out/listen/SHA256SUMS
'

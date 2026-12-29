#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
mkdir -p mainline/src/libra2-launcher2/target out/remarkable1
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_TARGET_DIR=/remarkable-target
 cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p inkhub-packages
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p inkhub-packages
 cp /remarkable-target/armv7-unknown-linux-gnueabihf/fast/inkhub-packages /repo/out/remarkable1/package-worker
 test -x /build/buildroot/target/usr/bin/minisign
 cp /build/buildroot/target/usr/bin/minisign /repo/out/remarkable1/minisign
'

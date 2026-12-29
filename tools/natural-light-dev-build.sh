#!/usr/bin/env bash
# Shared light scheduling tests plus the two Kobo consumers, cached fast only.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-target
 cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-ui --lib natural::tests
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --bin libra2-launcher2
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-reader --features reader --bin libra2-reader
 mkdir -p /out/natural-light-dev
 cp /remarkable-target/armv7-unknown-linux-gnueabihf/fast/libra2-launcher2 /remarkable-target/armv7-unknown-linux-gnueabihf/fast/libra2-reader /out/natural-light-dev/
'

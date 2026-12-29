#!/usr/bin/env bash
# Cached app-only build for both architectures, with rendered touch checks.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 for target in armv7-unknown-linux-gnueabihf aarch64-unknown-linux-gnu; do
   cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-blocks --lib
   cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-blocks --bin libra2-blocks --example export-preview
   mkdir -p /out/blocks-dev/"$target"
   cp /remarkable-target/"$target"/fast/libra2-blocks /out/blocks-dev/"$target"/
 done
 /remarkable-target/aarch64-unknown-linux-gnu/fast/examples/export-preview /out/blocks-dev/preview
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-reader --lib device_orientation_tests
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-ui --lib natural::tests -- --nocapture
'

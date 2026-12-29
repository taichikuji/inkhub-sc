#!/usr/bin/env bash
# Incremental session-only build and device-information tests, both architectures.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 touch libra2-launcher/examples/remarkable-session.rs
 for spec in armv7-unknown-linux-gnueabihf:remarkable2 aarch64-unknown-linux-gnu:paper-pure; do
   target=${spec%:*}; feature=${spec#*:}
   cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session device::tests
   cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session
   mkdir -p /out/remarkable-device-info/$target
   cp /remarkable-target/$target/fast/examples/remarkable-session /out/remarkable-device-info/$target/
 done
'

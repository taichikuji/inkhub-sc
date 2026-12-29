#!/usr/bin/env bash
# Only the cached Kobo launcher target. No engine, reader or system build.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 set -euo pipefail
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 # qemu-user reports a missing executable through the child rather than
 # spawn(ENOENT); keep that host-only process assertion out of this ARM run.
 cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --lib update::tests -- --skip a_helper_that_is_not_on_this_system_is_an_error_rather_than_a_hang
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --bin libra2-launcher2
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --example update-overlay-proof
 mkdir -p /out/update-overlay
 qemu-arm-static /remarkable-target/armv7-unknown-linux-gnueabihf/fast/examples/update-overlay-proof /out/update-overlay/long-notes.pgm
 cp /remarkable-target/armv7-unknown-linux-gnueabihf/fast/libra2-launcher2 /out/update-overlay/
 cd /out/update-overlay
 sha256sum libra2-launcher2 > SHA256SUMS
'

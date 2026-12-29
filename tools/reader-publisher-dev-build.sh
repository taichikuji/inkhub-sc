#!/usr/bin/env bash
# Only changed Reader/UI tests and Reader binaries; never a full payload build.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-native
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-ui --lib typography::tests
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-ui --lib grey::tests
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-ui --lib fuse::tests
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-reader --features reader --lib
 INKHUB_TEST_FONTS=/repo/mainline/src/libra2-launcher2/libra2-ui/fonts INKHUB_TEST_ENGINE_DATA="$CRENGINE_PREFIX/share/crengine-ng" cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-reader --features reader --lib publisher_single_image_geometry -- --ignored --test-threads=1
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-reader --test reader-pure
 cargo build --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-reader --features reader --bin libra2-reader
 cp /remarkable-target/aarch64-unknown-linux-gnu/fast/libra2-reader /out/paper-pure/libra2-reader
 export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-target
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-reader --features reader --bin libra2-reader
 cp /remarkable-target/armv7-unknown-linux-gnueabihf/fast/libra2-reader /out/remarkable2/libra2-reader
 '

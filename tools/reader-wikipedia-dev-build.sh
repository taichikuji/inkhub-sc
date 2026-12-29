#!/usr/bin/env bash
# Reader-only incremental build, using cached engine and dependency artifacts.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 for target in aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf; do
  mode=native; out=paper-pure
  if test "$target" = armv7-unknown-linux-gnueabihf; then mode=target; out=remarkable2; fi
  export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-$mode
  cargo test --offline --locked --profile fast -j1 --target "$target" -p inkhub-platform --lib reader_network_helper
  cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --lib wikipedia
  cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --lib select::tests
  cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --lib dict::tests
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --features reader --bin libra2-reader
  cp "/remarkable-target/$target/fast/libra2-reader" "/out/$out/libra2-reader"
 done
'

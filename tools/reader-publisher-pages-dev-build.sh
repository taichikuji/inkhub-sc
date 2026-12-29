#!/usr/bin/env bash
# Targeted Reader tests and cached development binaries, no engine rebuild.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-native
 for filter in bands::tests settings::tests; do
  cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-ui --lib "$filter"
 done
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-reader --features reader --lib publisher_pages
 for target in aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf; do
  mode=native; if [[ "$target" == armv7* ]]; then mode=target; fi
  export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-$mode
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --features reader --bin libra2-reader
  mkdir -p "/out/publisher-pages/$target"
  cp "/remarkable-target/$target/fast/libra2-reader" "/out/publisher-pages/$target/"
 done
'

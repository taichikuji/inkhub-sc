#!/usr/bin/env bash
# Cached launcher/session builds only. No firmware, Reader or engine rebuild.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-native
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-launcher --lib developer::tests
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-launcher --lib search::tests
 for target in armv7-unknown-linux-gnueabihf aarch64-unknown-linux-gnu; do
  mode=native; feature=paper-pure
  if [[ "$target" == armv7* ]]; then mode=target; feature=remarkable2; fi
  export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-$mode
  mkdir -p "/out/developer-access/$target"
  if [[ "$target" == armv7* ]]; then
   cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --bin libra2-launcher2
   cp "/remarkable-target/$target/fast/libra2-launcher2" "/out/developer-access/$target/"
  fi
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session
  cp "/remarkable-target/$target/fast/examples/remarkable-session" "/out/developer-access/$target/"
 done
'

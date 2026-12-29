#!/usr/bin/env bash
# Settings search tests and the shared session only, in the cached fast profile.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 for spec in armv7-unknown-linux-gnueabihf:remarkable2:remarkable2 aarch64-unknown-linux-gnu:paper-pure:paper-pure; do
  target=${spec%%:*}; tail=${spec#*:}; feature=${tail%%:*}; output=${tail#*:}
  cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --lib search::tests -- --test-threads=1
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session
  mkdir -p "/out/$output"
  cp "/remarkable-target/$target/fast/examples/remarkable-session" "/out/$output/"
 done
'

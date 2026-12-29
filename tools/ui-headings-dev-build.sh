#!/usr/bin/env bash
# Targeted cached UI checks and visual fixtures. No firmware or engine build.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-native
 for filter in settings::tests prefs::tests geom::tests; do
  cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-ui --lib "$filter"
 done
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-launcher --lib search::tests
 cargo build --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-preview --features harness --bin preview
 /remarkable-target/aarch64-unknown-linux-gnu/fast/preview /out/ui-headings-preview --section-headings
'

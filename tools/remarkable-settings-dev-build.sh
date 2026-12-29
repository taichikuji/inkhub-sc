#!/usr/bin/env bash
# Only the shared reMarkable session, on its two cached architectures.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 # Remote rsync timestamps can precede cached artifacts. Invalidate only this
 # example, never the dependency tree, and check the important policy literal.
 touch libra2-launcher/examples/remarkable-session.rs
 for spec in armv7-unknown-linux-gnueabihf:remarkable2 aarch64-unknown-linux-gnu:paper-pure; do
   target=${spec%:*}; feature=${spec#*:}
   cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session ota::tests
   cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session
   grep -aFq /usr/lib/inkhub-stock-updates-blocked /remarkable-target/$target/fast/examples/remarkable-session
   mkdir -p /out/remarkable-settings-dev/$target
   cp /remarkable-target/$target/fast/examples/remarkable-session /out/remarkable-settings-dev/$target/
 done
'

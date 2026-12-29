#!/usr/bin/env bash
# Targeted development iteration: SDK/transport tests and the two owners only.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p inkhub-platform --lib
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf --features paper-pure -p inkhub-platform-linux --lib paper_pure
    for example in remarkable-session remarkable-boot-chooser; do
        cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf --features remarkable2 -p libra2-launcher --example "$example" -- --test-threads=1
        cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf --features remarkable2 -p libra2-launcher --example "$example"
        cp "/remarkable-target/armv7-unknown-linux-gnueabihf/fast/examples/$example" /out/remarkable2/
    done
'

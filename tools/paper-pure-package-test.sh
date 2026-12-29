#!/usr/bin/env bash
# Only package and SDK tests, on the new and existing userspace architectures.
# Does not build the session, stage a worker, or touch any tablet.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
mkdir -p mainline/src/libra2-launcher2/target
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
    export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    for target in aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf; do
        cargo test --offline --locked --profile fast -j1 --target "$target" \
            -p inkhub-packages -p inkhub-platform
    done
'

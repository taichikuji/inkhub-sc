#!/usr/bin/env bash
# Development launcher only. No OS image, release profile or workspace build.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
docker() {
    if [[ "$1" == run ]]; then shift; command docker run --memory=12g --memory-swap=12g "$@"
    else command docker "$@"; fi
}
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --bin libra2-launcher2
    mkdir -p /out/launcher2
    cp /remarkable-target/armv7-unknown-linux-gnueabihf/fast/libra2-launcher2 /out/launcher2/
'

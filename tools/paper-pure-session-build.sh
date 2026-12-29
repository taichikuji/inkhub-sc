#!/usr/bin/env bash
# The shared session, built for Paper Pure. No other applications or engine rebuild.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
docker() {
    if [[ "$1" == run ]]; then
        shift
        command docker run --memory=12g --memory-swap=12g "$@"
    else
        command docker "$@"
    fi
}
mkdir -p mainline/src/libra2-launcher2/target
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    mkdir -p /out/paper-pure
    cc -O2 -static -o /out/paper-pure/libra2-orientd \
        /repo/br2-external/package/libra2-orientd/src/orientd.c \
        /repo/br2-external/package/libra2-orientd/src/orientd_core.c \
        /repo/br2-external/package/libra2-orientd/src/orientd_sysfs.c -lm
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
    export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu \
        -p inkhub-platform -p inkhub-platform-linux --features paper-pure --lib
    cargo build --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu \
        -p libra2-launcher --features paper-pure --example remarkable-session
    mkdir -p /out/paper-pure
    cp /remarkable-target/aarch64-unknown-linux-gnu/fast/examples/remarkable-session /out/paper-pure/
    sha256sum /out/paper-pure/remarkable-session
'

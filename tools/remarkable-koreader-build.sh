#!/usr/bin/env bash
# Build only the KOReader SDK binding, for both userspace architectures.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
docker() {
    if [[ "$1" == run ]]; then
        shift
        command docker run --memory=12g --memory-swap=12g "$@"
    else command docker "$@"; fi
}
mkdir -p mainline/src/libra2-launcher2/target
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    # The image defaults ARMv7 applications to static glibc. This artifact is
    # a shared Lua FFI library, so only this target invocation is dynamic.
    export QEMU_LD_PREFIX=/usr/arm-linux-gnueabihf
    for target in aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf; do
        if test "$target" = armv7-unknown-linux-gnueabihf; then
            export RUSTFLAGS="-C target-feature=-crt-static"
        else unset RUSTFLAGS; fi
        cargo test --offline --locked --profile fast -j1 --target "$target" -p inkhub-koreader --lib
        cargo build --offline --locked --profile fast -j1 --target "$target" -p inkhub-koreader --lib
        mkdir -p "/out/koreader/$target"
        cp "/remarkable-target/$target/fast/libinkhub_koreader.so" "/out/koreader/$target/"
    done
'

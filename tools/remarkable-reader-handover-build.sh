#!/usr/bin/env bash
# Only the shim/version regression and native reader. Never rebuild the engine.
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
    base=/remarkable-target/engine-shim
    python3 /repo/mainline/src/crengine-shim/test/make-anchor-book.py "$base/anchors.epub"
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    for target in aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf; do
        mode=native; runner=()
        if test "$target" = armv7-unknown-linux-gnueabihf; then mode=target; runner=(qemu-arm-static); fi
        prefix="$base/prefix-$mode"
        test -f "$prefix/lib/libcrengine-ng.a"
        cp /repo/mainline/src/crengine-shim/crengine_shim.h "$prefix/include/"
        cmake --build "$base/build-$mode" --target crengine_shim crengine_anchor_position_test -j2
        cp "$base/build-$mode/libcrengine_shim.a" "$prefix/lib/"
        "${runner[@]}" "$base/build-$mode/test/crengine_anchor_position_test" /repo/mainline/src/libra2-launcher2/libra2-ui/fonts "$base/anchors.epub"
        cd /repo/mainline/src/libra2-launcher2
        export CRENGINE_PREFIX="$prefix"
        cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --lib
        cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --features reader --bin libra2-reader
        mkdir -p "/out/koreader/$target"
        cp "/remarkable-target/$target/fast/libra2-reader" "/out/koreader/$target/"
    done
'

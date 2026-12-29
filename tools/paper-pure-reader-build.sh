#!/usr/bin/env bash
# Only the reader and its native shim; reuse the cached aarch64 engine.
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
    base=/remarkable-target/engine-shim
    prefix="$base/prefix-native"
    test -f "$prefix/lib/libcrengine-ng.a"
    cmake -S /repo/mainline/src/crengine-shim -B "$base/build-native" -G Ninja \
        -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_PREFIX_PATH="$prefix" \
        -DCMAKE_INSTALL_LIBDIR=lib -DCRE_SHIM_BUILD_TEST=ON \
        -DCRE_SHIM_ENGINE_SOURCE=/build/reader/src/crengine-ng/crengine
    cmake --build "$base/build-native" -j2
    cmake --install "$base/build-native"
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
    export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target CRENGINE_PREFIX="$prefix"
    cargo build --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu \
        -p libra2-reader --features reader --bin libra2-reader
    mkdir -p /out/paper-pure
    cp /remarkable-target/aarch64-unknown-linux-gnu/fast/libra2-reader /out/paper-pure/
    sha256sum /out/paper-pure/libra2-reader
'

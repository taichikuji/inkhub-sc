#!/usr/bin/env bash
# Build and test the current shim without changing the shared engine prefixes.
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
    mkdir -p "$base"
    python3 /repo/mainline/src/crengine-shim/test/make-anchor-book.py "$base/anchors.epub"
    for mode in native target; do
        prefix="$base/prefix-$mode"
        mkdir -p "$prefix"
        cp -a /build/reader/prefix-$mode/. "$prefix/"
        opts=()
        if [[ "$mode" == target ]]; then
            export CRE_STAGE_PREFIX="$prefix"
            opts+=(-DCMAKE_TOOLCHAIN_FILE=/repo/mainline/reader/toolchain-armv7-gnueabihf.cmake -DCRE_STAGE_PREFIX="$prefix")
        fi
        cmake -S /repo/mainline/src/crengine-shim -B "$base/build-$mode" -G Ninja \
            -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_PREFIX_PATH="$prefix" \
            -DCMAKE_INSTALL_LIBDIR=lib -DCRE_SHIM_BUILD_TEST=ON \
            -DCRE_SHIM_ENGINE_SOURCE=/build/reader/src/crengine-ng/crengine "${opts[@]}"
        cmake --build "$base/build-$mode" -j2
        cmake --install "$base/build-$mode"
        runner=()
        if [[ "$mode" == target ]]; then runner=(qemu-arm-static); fi
        "${runner[@]}" "$prefix/bin/crengine_anchor_position_test" /repo/mainline/src/libra2-launcher2/libra2-ui/fonts "$base/anchors.epub"
        for test in image_dimensions stylesheet_text selector_candidates css_compat has_type prose_alignment table_fit semantic_list_breaks; do
            "${runner[@]}" "$prefix/bin/crengine_${test}_test" /repo/mainline/src/libra2-launcher2/libra2-ui/fonts
        done
    done
'

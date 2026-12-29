#!/usr/bin/env bash
# Cached Kobo launcher and Reader only, not a firmware or dependency build.
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck disable=SC1091
source lib/common.sh
# shellcheck disable=SC1091
source lib/docker.sh
docker() {
    if [[ "$1" == run ]]; then
        shift
        command docker run --memory=12g --memory-swap=12g "$@"
    else
        command docker "$@"
    fi
}
revision="${INKHUB_SOURCE_REVISION:-$(git rev-parse HEAD)}"
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
# The quoted program expands its variables inside the container.
# shellcheck disable=SC2016
in_container --root --env "INKHUB_SOURCE_REVISION=$revision" \
    --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    set -euo pipefail
    export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-target
    test -f "$CRENGINE_PREFIX/lib/libcrengine_shim.a"
    # Refuse a stale cached paginator. This script never rebuilds the engine.
    for patchfile in /repo/mainline/src/crengine-shim/patches/0035-*.patch /repo/mainline/src/crengine-shim/patches/0036-*.patch; do
        git -C /build/reader/src/crengine-ng apply --reverse --check "$patchfile"
    done
    cmp "$CRENGINE_PREFIX/lib/libcrengine-ng.a" /build/reader/build/crengine-ng-target/crengine/libcrengine-ng.a
    cmp "$CRENGINE_PREFIX/lib/libcrengine_shim.a" /remarkable-target/engine-shim/build-target/libcrengine_shim.a
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --bin libra2-launcher2
    cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-reader --features reader --bin libra2-reader
    mkdir -p /out/kobo-runtime-latest
    for name in libra2-launcher2 libra2-reader; do
        bin="/remarkable-target/armv7-unknown-linux-gnueabihf/fast/$name"
        file "$bin" | grep -q "ELF 32-bit.*ARM.*statically linked"
        cp "$bin" "/out/kobo-runtime-latest/$name"
    done
    cd /out/kobo-runtime-latest
    sha256sum libra2-launcher2 libra2-reader > SHA256SUMS
    {
        echo "Source: $INKHUB_SOURCE_REVISION (working-tree source)"
        echo "Profile: fast; ARMv7; static; launcher and Reader only"
        date -u +"Built: %Y-%m-%dT%H:%M:%SZ"
        sha256sum "$CRENGINE_PREFIX/lib/libcrengine-ng.a" "$CRENGINE_PREFIX/lib/libcrengine_shim.a"
    } > PROVENANCE.txt
    cat SHA256SUMS
'

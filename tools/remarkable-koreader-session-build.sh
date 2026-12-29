#!/usr/bin/env bash
# Only the shared session's targeted tests and binary, on both architectures.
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
    for target in aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf; do
        if test "$target" = aarch64-unknown-linux-gnu; then feature=paper-pure; else feature=remarkable2; fi
        cargo test --offline --locked --profile fast -j1 --target "$target" --features "$feature" \
            -p libra2-launcher --example remarkable-session -- --test-threads=1
        cargo build --offline --locked --profile fast -j1 --target "$target" --features "$feature" \
            -p libra2-launcher --example remarkable-session
        mkdir -p "/out/koreader/$target"
        cp "/remarkable-target/$target/fast/examples/remarkable-session" "/out/koreader/$target/"
        cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-files --lib
        cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-files --bin libra2-files
        cp "/remarkable-target/$target/fast/libra2-files" "/out/koreader/$target/"
        if test "$target" = aarch64-unknown-linux-gnu; then
            mkdir -p /out/paper-pure
            cp "/out/koreader/$target/remarkable-session" "/out/koreader/$target/libra2-files" /out/paper-pure/
        fi
    done
'

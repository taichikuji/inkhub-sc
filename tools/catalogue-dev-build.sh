#!/usr/bin/env bash
# Only catalogue tests and the shared launcher session, using cached fast builds.
set -euo pipefail
mode=${1:-tests-and-build}
case "$mode" in tests-and-build|build-only) ;; *) exit 2;; esac
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    for spec in armv7-unknown-linux-gnueabihf:remarkable2:remarkable2 aarch64-unknown-linux-gnu:paper-pure:paper-pure; do
        target=${spec%%:*}; tail=${spec#*:}; feature=${tail%%:*}; output=${tail#*:}
        if [ "$1" != build-only ]; then
            cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --lib opds::tests -- --test-threads=1
            cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session catalogues::tests -- --test-threads=1
        fi
        cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session
        mkdir -p "/out/$output"
        cp "/remarkable-target/$target/fast/examples/remarkable-session" "/out/$output/"
    done
' catalogue-dev "$mode"

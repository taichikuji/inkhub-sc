#!/usr/bin/env bash
# Run the port's shared hardware and app regressions in the Max checkout.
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
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
    export CARGO_INCREMENTAL=0 CRENGINE_PREFIX=/build/reader/prefix-target
    export CARGO_TARGET_DIR=/remarkable-target
    for filter in input:: fb:: appsleep:: hold:: prefs::; do
        cargo test --offline --locked --profile fast -j1 \
            --target armv7-unknown-linux-gnueabihf -p libra2-ui --lib "$filter"
    done
    cargo test --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf -p libra2-reader --lib thumbargs::
    cargo test --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf -p libra2-launcher --lib artwork::
    # AND THE POWER PAGE, which belongs to both tablets since round 7:
    # src/power.rs composes the two timer rows and the power-key band that
    # examples/remarkable/timers.rs publishes from the daemon, and no gate
    # in this loop ran its tests. NO APOSTROPHES in this block.
    cargo test --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf -p libra2-launcher --lib power::
    # AND THE CLOUD FOLDER PATHS, which belong to this port as much as to
    # the Kobo since round 5: cloud::Paths is what keeps a tablet off the
    # Kobo card and out of /var/lib/libra2, and nothing else in this loop
    # ran the launcher tests for it. NO APOSTROPHES: this whole block is
    # one single-quoted string in the outer shell.
    cargo test --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf -p libra2-launcher --lib cloud::
    cargo test --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf \
        -p libra2-launcher --example remarkable-session
    cargo test --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf --lib \
        -p libra2-calculator -p libra2-blocks -p libra2-2048 -p libra2-sudoku \
        -p libra2-minesweeper -p libra2-solitaire -p libra2-pomodoro -p libra2-stats \
        -p libra2-files -p libra2-chess -p libra2-fiveletters -p libra2-notes \
        -p libra2-listen -p libra2-localsend
'

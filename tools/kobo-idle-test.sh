#!/usr/bin/env bash
# Targeted transparent-idle tests and actual consumer type checks.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 bash /repo/tests/powerd/build.sh /repo /tmp/powerd-idle-tests
 /tmp/powerd-idle-tests/test_core
 /tmp/powerd-idle-tests/test_deadline
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0
 export CARGO_TARGET_DIR=/remarkable-target CRENGINE_PREFIX=/build/reader/prefix-target
 cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-ui --lib idlework::
 cargo check --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-reader --features reader --lib
 cargo check --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --lib
'

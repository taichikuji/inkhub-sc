#!/usr/bin/env bash
set -euo pipefail
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=/dev/null
. "$here/lib/common.sh"
# shellcheck source=/dev/null
. "$here/lib/docker.sh"
# Variables in this script are expanded inside the existing build container.
# shellcheck disable=SC2016
in_container --root --mount libra2-cargo:/cargo -- bash -c '
set -e
export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
cd /repo/mainline/src/libra2-launcher2
cargo test --locked -p libra2-radiod
cargo build --locked --release -p libra2-radiod --target armv7-unknown-linux-gnueabihf
mkdir -p /out/radio
cp target/armv7-unknown-linux-gnueabihf/release/libra2-radiod /out/radio/
'

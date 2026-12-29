#!/usr/bin/env bash
# Only changed rotation consumers; no image, engine or release rebuild.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 for target in armv7-unknown-linux-gnueabihf aarch64-unknown-linux-gnu; do
   cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-ui --lib orient::tests
   cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --lib device_orientation_tests
   for app in blocks calculator 2048 chess fiveletters notes sudoku localsend pomodoro solitaire minesweeper listen; do
     # Listen is a Kobo capability, not a reMarkable payload.
     if [ "$app" = listen ] && [ "$target" = aarch64-unknown-linux-gnu ]; then continue; fi
     cargo test --offline --locked --profile fast -j1 --target "$target" -p libra2-$app --lib
     cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-$app --bin libra2-$app
     mkdir -p /out/rotation-dev/"$target"
     cp /remarkable-target/"$target"/fast/libra2-$app /out/rotation-dev/"$target"/
   done
 done
'

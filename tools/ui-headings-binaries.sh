#!/usr/bin/env bash
# Incremental UI binaries only, using existing engines and the fast profile.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 python3 /repo/mainline/src/crengine-shim/test/make-anchor-book.py /remarkable-target/engine-shim/anchors.epub
 for spec in armv7-unknown-linux-gnueabihf:target:remarkable2 aarch64-unknown-linux-gnu:native:paper-pure; do
  target=${spec%%:*}; rest=${spec#*:}; mode=${rest%%:*}; feature=${rest#*:}
  export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-$mode
  test -f "$CRENGINE_PREFIX/lib/libcrengine_shim.a"
  # Refresh only the small API bridge, never the engine or its dependencies.
  cp /repo/mainline/src/crengine-shim/crengine_shim.h "$CRENGINE_PREFIX/include/"
  cmake --build "/remarkable-target/engine-shim/build-$mode" --target crengine_shim crengine_anchor_position_test -j1
  cp "/remarkable-target/engine-shim/build-$mode/libcrengine_shim.a" "$CRENGINE_PREFIX/lib/"
  runner=(); if [[ "$mode" == target ]]; then runner=(qemu-arm-static); fi
  "${runner[@]}" "/remarkable-target/engine-shim/build-$mode/test/crengine_anchor_position_test" /repo/mainline/src/libra2-launcher2/libra2-ui/fonts /remarkable-target/engine-shim/anchors.epub
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --features reader --bin libra2-reader
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-stats --bin libra2-stats
  mkdir -p "/out/ui-headings/$target"
  cp "/remarkable-target/$target/fast/examples/remarkable-session" "/out/ui-headings/$target/"
  cp "/remarkable-target/$target/fast/libra2-reader" "/remarkable-target/$target/fast/libra2-stats" "/out/ui-headings/$target/"
 done
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --bin libra2-launcher2
 cp /remarkable-target/armv7-unknown-linux-gnueabihf/fast/libra2-launcher2 /out/ui-headings/armv7-unknown-linux-gnueabihf/
'

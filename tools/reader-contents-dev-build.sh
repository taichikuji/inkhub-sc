#!/usr/bin/env bash
# Incremental shim/test and Reader only. No engine dependency or payload rebuild.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 base=/remarkable-target/engine-shim
 engine=/build/reader/src/crengine-ng
 for patchfile in /repo/mainline/src/crengine-shim/patches/0035-*.patch /repo/mainline/src/crengine-shim/patches/0036-*.patch; do
  if git -C "$engine" apply --check "$patchfile" 2>/dev/null; then
   git -C "$engine" apply "$patchfile"
  else
   git -C "$engine" apply --reverse --check "$patchfile"
  fi
 done
 for mode in native target; do
  prefix="$base/prefix-$mode"
  cmake --build "/build/reader/build/crengine-ng-$mode" --target crengine-ng_static -j1
  cp "/build/reader/build/crengine-ng-$mode/crengine/libcrengine-ng.a" "$prefix/lib/"
  cmake --build "$base/build-$mode" --target crengine_shim crengine_semantic_list_breaks_test crengine_css_compat_test crengine_prose_alignment_test crengine_image_dimensions_test crengine_table_fit_test -j1
  cp "$base/build-$mode/libcrengine_shim.a" "$prefix/lib/"
  runner=(); if [[ "$mode" == target ]]; then runner=(qemu-arm-static); fi
  "${runner[@]}" "$base/build-$mode/test/crengine_semantic_list_breaks_test" /repo/mainline/src/libra2-launcher2/libra2-ui/fonts
  for test in css_compat prose_alignment image_dimensions table_fit; do
   "${runner[@]}" "$base/build-$mode/test/crengine_${test}_test" /repo/mainline/src/libra2-launcher2/libra2-ui/fonts
  done
 done
 # Keep canonical cached prefixes consistent with their incrementally built
 # source, so a later shim-only build cannot restore the older paginator.
 for mode in native target; do
  cp "$base/prefix-$mode/lib/libcrengine-ng.a" "/build/reader/prefix-$mode/lib/"
  cp "$base/prefix-$mode/lib/libcrengine_shim.a" "/build/reader/prefix-$mode/lib/"
 done
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 export CRENGINE_PREFIX="$base/prefix-native"
 cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-reader --features reader --lib
 cargo build --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p libra2-reader --features reader --bin libra2-reader
 cp /remarkable-target/aarch64-unknown-linux-gnu/fast/libra2-reader /out/paper-pure/libra2-reader
 export CRENGINE_PREFIX="$base/prefix-target"
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-reader --features reader --bin libra2-reader
 cp /remarkable-target/armv7-unknown-linux-gnueabihf/fast/libra2-reader /out/remarkable2/libra2-reader
 '

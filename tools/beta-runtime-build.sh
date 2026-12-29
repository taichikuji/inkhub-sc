#!/usr/bin/env bash
# Cached application targets for the four-device beta. No kernel, rootfs,
# engine/dependency rebuild, firmware assembly, installation or publication.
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
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 set -euo pipefail
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 apps=(libra2-calculator libra2-blocks libra2-2048 libra2-sudoku
       libra2-minesweeper libra2-solitaire libra2-pomodoro libra2-stats
       libra2-files libra2-notes libra2-chess libra2-fiveletters
       libra2-localsend libra2-calibred)
 packages=(); for app in "${apps[@]}"; do packages+=(-p "$app"); done
 for target in armv7-unknown-linux-gnueabihf aarch64-unknown-linux-gnu; do
  mode=native; feature=paper-pure
  if [[ "$target" == armv7* ]]; then mode=target; feature=remarkable2; fi
  export CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-$mode
  test -s "$CRENGINE_PREFIX/lib/libcrengine_shim.a"
  dest="/out/beta-runtime/$target"; mkdir -p "$dest"
  if [[ "$target" == armv7* ]]; then
   cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --bin libra2-launcher2
   cp "/remarkable-target/$target/fast/libra2-launcher2" "$dest/"
   cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-listen --bin libra2-listen
   cp "/remarkable-target/$target/fast/libra2-listen" "$dest/"
  fi
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session
  cp "/remarkable-target/$target/fast/examples/remarkable-session" "$dest/"
  cargo build --offline --locked --profile fast -j1 --target "$target" -p libra2-reader --features reader --bin libra2-reader
  cp "/remarkable-target/$target/fast/libra2-reader" "$dest/"
  cargo build --offline --locked --profile fast -j1 --target "$target" --bins "${packages[@]}"
  for app in "${apps[@]}"; do cp "/remarkable-target/$target/fast/$app" "$dest/"; done
  (cd "$dest"; sha256sum libra2-* remarkable-session > SHA256SUMS)
 done
'

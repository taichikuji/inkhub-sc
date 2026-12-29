#!/usr/bin/env bash
# Cached helper targets for release assembly, not firmware or engine builds.
set -euo pipefail
cd "$(dirname "$0")/.."
bash tools/remarkable-startup-build.sh
bash tools/paper-pure-power-build.sh
source lib/common.sh
source lib/docker.sh
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
 set -euo pipefail
 src=/repo/br2-external/package/libra2-orientd/src
 gcc -O2 -static -s "$src/orientd.c" "$src/orientd_core.c" "$src/orientd_sysfs.c" -lm -o /out/paper-pure/libra2-orientd
 cd /repo/mainline/src/libra2-launcher2
 export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
 for target in armv7-unknown-linux-gnueabihf aarch64-unknown-linux-gnu; do
  cargo build --offline --locked --profile fast -j1 --target "$target" -p inkhub-packages
  dest=/out/remarkable1
  if [[ "$target" == aarch64* ]]; then dest=/out/paper-pure/package-assets; fi
  cp "/remarkable-target/$target/fast/inkhub-packages" "$dest/package-worker"
 done
 cd /out/paper-pure/package-assets
 sha256sum minisign package-worker LICENCE-minisign LICENCE-libsodium > SHA256SUMS
 cd /repo/mainline/src/libra2-launcher2
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p inkhub-platform-linux --bin remarkable-touch-capture
 cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --features remarkable2 --example remarkable-boot-chooser
'
bash tools/remarkable-koreader-build.sh

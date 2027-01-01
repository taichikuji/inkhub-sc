#!/bin/bash
# Keep Cargo's ARM toolchain separate from the pinned kernel build.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../src/libra2-launcher2"
target=armv7-unknown-linux-gnueabihf
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$PWD/target"}
export CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_LINKER=${CROSS_COMPILE:-arm-linux-gnueabihf-}gcc
export CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS="${CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS:--C target-feature=+crt-static}"
if [ "${1:-}" != table-only ]; then
    export CARGO_PROFILE_RELEASE_OPT_LEVEL=1 CARGO_PROFILE_RELEASE_DEBUG=0
    export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=128
    cargo build -j"${JOBS:-2}" --locked --release --target "$target" -p libra2-launcher --bin libra2-launcher2
fi
dest=$CARGO_TARGET_DIR/$target/release
mkdir -p "$dest"
rustc --edition 2021 --target "$target" -C linker="$CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_LINKER" \
    $CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS -C opt-level=s -C strip=symbols \
    "$here/light-table.rs" -o "$dest/light-table"
echo "Light binaries in $dest"

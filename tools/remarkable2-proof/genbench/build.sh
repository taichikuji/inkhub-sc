#!/usr/bin/env bash
# Builds genbench inside the libra2-linux build container (mounted /rm2 =
# ~/build/rm2-src on the Max): once on the pinned stable 1.98.0 (scalar
# strip encoder) and once on the proof's nightly with +neon, the same flags
# as remarkable2-pattern. Products in /rm2/genbench/out/.
set -euo pipefail
export PATH=/usr/local/cargo/bin:$PATH
export CARGO_HOME=/rm2/cargo-home
export CARGO_INCREMENTAL=0
nightly="${RM2_NIGHTLY:-nightly-2026-09-10}"
target=armv7-unknown-linux-gnueabihf
cd /rm2/genbench
mkdir -p out
test -f /rm2/proof-build/swtcon/Cargo.toml || { echo "no patched crate at /rm2/proof-build/swtcon" >&2; exit 1; }

echo "==> stable"
CARGO_TARGET_DIR=/rm2/genbench/target-stable cargo build --release --target "$target" 2>&1 | grep -v '^ *Compiling' || true
test -f "target-stable/$target/release/genbench"
cp "target-stable/$target/release/genbench" out/genbench-scalar

echo "==> $nightly +neon"
export RUSTUP_HOME=/rm2/rustup-nightly
RUSTUP_TOOLCHAIN="$nightly" rustc --version
RUSTUP_TOOLCHAIN="$nightly" CARGO_TARGET_DIR=/rm2/genbench/target-nightly \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS="-C target-feature=+crt-static,+neon -C target-cpu=cortex-a7 -C relocation-model=static" \
    cargo build --release --target "$target" 2>&1 | grep -v '^ *Compiling' || true
test -f "target-nightly/$target/release/genbench"
cp "target-nightly/$target/release/genbench" out/genbench-neon
export RUSTUP_HOME=/usr/local/rustup

file out/genbench-scalar out/genbench-neon
n=$(arm-linux-gnueabihf-objdump -d out/genbench-neon | grep -c -E '\bv(ld1|shl|and|add|st1)\.' || true)
echo "NEON instructions in genbench-neon: $n"
(cd out && sha256sum genbench-scalar genbench-neon)
echo "==> done"

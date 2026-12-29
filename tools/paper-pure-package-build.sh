#!/usr/bin/env bash
# Only the native update worker and verifier, reusing pinned source/cache.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
mkdir -p mainline/src/libra2-launcher2/target
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    . /repo/mainline/paper-pure-minisign.lock
    mkdir -p /build/paper-pure-packages /out/paper-pure/package-assets
    cd /build/paper-pure-packages
    printf "%s  %s\n" "$MINISIGN_SHA256" "/dl/minisign/minisign-$MINISIGN_VERSION.tar.gz" \
        "$SODIUM_SHA256" "/dl/libsodium/libsodium-$SODIUM_VERSION.tar.gz" | sha256sum -c -
    if [ ! -d libsodium-$SODIUM_VERSION ]; then tar -xzf /dl/libsodium/libsodium-$SODIUM_VERSION.tar.gz; fi
    if [ ! -d minisign-$MINISIGN_VERSION ]; then tar -xzf /dl/minisign/minisign-$MINISIGN_VERSION.tar.gz; fi
    cd libsodium-$SODIUM_VERSION
    if [ ! -f Makefile ]; then ./configure --prefix=/build/paper-pure-packages/prefix --disable-shared --enable-static; fi
    make -j1
    make install
    cd ..
    cmake -S minisign-$MINISIGN_VERSION -B verifier -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_PREFIX_PATH=/build/paper-pure-packages/prefix
    cmake --build verifier --target minisign -j1
    install -m755 verifier/minisign /out/paper-pure/package-assets/minisign
    strip /out/paper-pure/package-assets/minisign
    install -m644 minisign-$MINISIGN_VERSION/LICENSE /out/paper-pure/package-assets/LICENCE-minisign
    install -m644 libsodium-$SODIUM_VERSION/LICENSE /out/paper-pure/package-assets/LICENCE-libsodium
    /out/paper-pure/package-assets/minisign -v
    readelf -d /out/paper-pure/package-assets/minisign | grep NEEDED
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    cargo test --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p inkhub-packages
    cargo build --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu -p inkhub-packages
    install -m755 /remarkable-target/aarch64-unknown-linux-gnu/fast/inkhub-packages /out/paper-pure/package-assets/package-worker
    cd /out/paper-pure/package-assets
    sha256sum minisign package-worker LICENCE-minisign LICENCE-libsodium > SHA256SUMS
'

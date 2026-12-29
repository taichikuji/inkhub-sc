#!/usr/bin/env bash
# Collect dependency/build inputs for private release review. No compilation.
# These archives are not a publication approval or a completeness assertion.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root --mount libra2-cargo:/cargo:ro -- bash -ec '
 set -euo pipefail
 dest=/out/releases/1.0.0_RC/source-inputs
 test ! -e "$dest"
 mkdir -p "$dest"
 test -s /build/buildroot/legal-info/manifest.csv
 tar -czf "$dest/buildroot-legal-info.tar.gz" -C /build/buildroot legal-info
 tar --exclude=.git -czf "$dest/buildroot-build-system.tar.gz" -C /usr/src buildroot
 tar --exclude=.git -czf "$dest/kernel-working-source.tar.gz" -C /build/mainline-src .
 cp /build/mainline/.config "$dest/kernel.config"
 tar --exclude=.git -czf "$dest/reader-working-source.tar.gz" -C /build/reader src
 tar -czf "$dest/reader-dependency-archives.tar.gz" -C /build/reader dl
 tar -czf "$dest/cargo-registry-archives.tar.gz" -C /cargo registry/cache
 (cd "$dest"; sha256sum *.tar.gz kernel.config > SHA256SUMS)
 du -sh "$dest"
'

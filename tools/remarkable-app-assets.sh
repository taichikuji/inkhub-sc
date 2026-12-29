#!/usr/bin/env bash
# Prepare game assets in the isolated reMarkable build, using pinned inputs.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
mkdir -p mainline/src/libra2-launcher2/target
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount "$target_dir:/remarkable-target" -- bash -ec '
    set -euo pipefail
    case "$1" in
        armv7) host=arm-linux-gnueabihf; cc=arm-linux-gnueabihf-gcc; cxx=arm-linux-gnueabihf-g++;
            strip=arm-linux-gnueabihf-strip; runner=(--runner qemu-arm-static); output=/out/remarkable-app-assets ;;
        aarch64) test "$(uname -m)" = aarch64; host=aarch64-linux-gnu; cc=gcc; cxx=g++;
            strip=strip; runner=(); output=/out/paper-pure/app-assets ;;
        *) exit 2 ;;
    esac
    read -r name version digest url < <(grep "^gnuchess " /repo/mainline/gnuchess.lock)
    archive="/build/gnuchess/gnuchess-$version.tar.gz"
    printf "%s  %s\n" "$digest" "$archive" | sha256sum -c -
    base=/remarkable-target/game-assets
    mkdir -p "$base" "$output/libra2-chess" "$output/libra2-fiveletters"
    work=$(mktemp -d "$base/build-XXXXXX")
    tar -xzf "$archive" -C "$work"
    cd "$work/gnuchess-$version"
    ./configure --host="$host" --build="$(./config.guess)" \
        --prefix=/home/root/inkhub-dev/app-assets/libra2-chess \
        --without-readline --disable-nls CC="$cc" CXX="$cxx" \
        CFLAGS="-O2 -static" CXXFLAGS="-O2 -static" LDFLAGS=-static \
        ac_cv_func_malloc_0_nonnull=yes ac_cv_func_realloc_0_nonnull=yes > "$work/build.log" 2>&1
    make -j2 >> "$work/build.log" 2>&1
    dest="$output/libra2-chess"
    install -m755 src/gnuchess "$dest/gnuchess"
    "$strip" "$dest/gnuchess"
    mkdir -p "$dest/share/gnuchess"
    install -m644 src/gnuchess.ini "$dest/share/gnuchess/gnuchess.ini"
    cp /repo/mainline/apps/chess/LICENCE* "$dest/"
    python3 /repo/tools/wordnet-five-letters.py --wordnet /build/reader/src/wordnet \
        --out "$output/libra2-fiveletters/words.txt"
    cp /repo/mainline/apps/fiveletters/LICENCE* "$output/libra2-fiveletters/"
    file "$dest/gnuchess"
    python3 /repo/tools/gnuchess-probe.py "${runner[@]}" "$dest/gnuchess"
    sha256sum "$dest/gnuchess" "$output/libra2-fiveletters/words.txt"
' remarkable-app-assets "${1:-armv7}"

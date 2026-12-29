#!/usr/bin/env bash
# Isolated ARM64 validation. Run the container with --network=none.
# Usage: release-clean-validate.sh SOURCE_ARCHIVE SOURCE_SHA256 DEPENDENCIES_DIR [--prepare-only]
# Dependencies: SHA256SUMS plus reader-dependency-archives.tar.gz,
# reader-font-fixtures.tar.gz, crengine-upstream.bundle and rust-vendor.tar.gz.
# /repo and /build must be empty, private writable directories. /inputs is read-only.
set -euo pipefail
[[ ${INKHUB_CLEAN_RELEASE_CONTAINER:-} == yes ]] || exit 2
[[ $# == 3 || ( $# == 4 && $4 == --prepare-only ) ]] || {
    echo 'Usage: release-clean-validate.sh SOURCE_ARCHIVE SOURCE_SHA256 DEPENDENCIES_DIR [--prepare-only]' >&2
    exit 2
}
source_archive=$1
source_sha=$2
deps=$(cd "$3" && pwd -P)
[[ $source_sha =~ ^[0-9a-f]{64}$ ]] || exit 2
printf '%s  %s\n' "$source_sha" "$source_archive" | sha256sum -c -
# Overrides are for prepare-only fixture tests. Actual engine scripts use /repo and /build.
repo=/repo
build_root=/build
if [[ ${4:-} == --prepare-only ]]; then
    repo=${INKHUB_CLEAN_TEST_REPO:-/repo}
    build_root=${INKHUB_CLEAN_TEST_BUILD:-/build}
else
    [[ $(uname -m) == aarch64 ]] || exit 2
fi
[[ $repo == /* && $build_root == /* && $repo != / && $build_root != / ]] || exit 2
for dir in "$repo" "$build_root"; do
    [[ ! -e $dir || ( -d $dir && -z $(ls -A "$dir") ) ]] || {
        echo "Refusing nonempty validation directory: $dir" >&2; exit 2;
    }
done
# Require one exact recorded checksum for every consumed dependency before extraction.
for name in reader-dependency-archives.tar.gz reader-font-fixtures.tar.gz crengine-upstream.bundle rust-vendor.tar.gz; do
    line=$(awk -v n="$name" '$2 == n {print}' "$deps/SHA256SUMS")
    [[ $(printf '%s\n' "$line" | wc -l) -eq 1 && -n $line ]] || exit 2
    (cd "$deps"; printf '%s\n' "$line" | sha256sum -c -)
done
mkdir -p "$repo" "$build_root/reader/src" "$build_root/cargo" "$build_root/source-deps"
tar -xzf "$source_archive" -C "$repo" --strip-components=1
tar -xzf "$deps/reader-dependency-archives.tar.gz" -C "$build_root/reader"
tar -xzf "$deps/reader-font-fixtures.tar.gz" -C "$build_root/reader"
tar -xzf "$deps/rust-vendor.tar.gz" -C "$build_root/source-deps"
while read -r kind name version digest url; do
    case "$kind" in
    tar)
        archive="$build_root/reader/dl/${url##*/}"
        printf '%s  %s\n' "$digest" "$archive" | sha256sum -c -
        mkdir -p "$build_root/reader/src/$name"
        tar -xf "$archive" -C "$build_root/reader/src/$name" --strip-components=1
        ;;
    font)
        font="$build_root/reader/fonts/$name/${url##*/}"
        printf '%s  %s\n' "$digest" "$font" | sha256sum -c -
        ;;
    esac
done < "$repo/mainline/reader/sources.lock"
read -r kind name version revision url < <(grep '^git ' "$repo/mainline/reader/sources.lock")
[[ $name == crengine-ng && $revision =~ ^[0-9a-f]{40}$ ]] || exit 2
git clone --no-hardlinks "$deps/crengine-upstream.bundle" "$build_root/reader/src/crengine-ng"
git -C "$build_root/reader/src/crengine-ng" checkout --detach "$revision"
[[ $(git -C "$build_root/reader/src/crengine-ng" rev-parse HEAD) == "$revision" ]] || exit 2
test -d "$build_root/source-deps/rust-vendor"
echo "RELEASE INPUTS VERIFIED: source_sha256=$source_sha engine=$revision"
[[ ${4:-} != --prepare-only ]] || exit 0

echo 'RELEASE VALIDATION: clean engine build'
bash /repo/scripts/in-container/build-crengine.sh
export CARGO_HOME=/build/cargo CARGO_TARGET_DIR=/build/rust-target CARGO_INCREMENTAL=0
export PATH=/usr/local/cargo/bin:$PATH
cp /usr/local/cargo/config.toml /build/cargo/config.toml
cd /repo/mainline/src/libra2-launcher2
build() {
    cargo --config 'source.crates-io.replace-with="release-vendor"' \
        --config 'source.release-vendor.directory="/build/source-deps/rust-vendor"' \
        build --offline --locked --profile fast -j1 "$@"
}
apps=(libra2-reader libra2-launcher libra2-calculator libra2-blocks libra2-2048
      libra2-sudoku libra2-minesweeper libra2-solitaire libra2-pomodoro
      libra2-stats libra2-files libra2-notes libra2-chess libra2-fiveletters
      libra2-localsend libra2-calibred libra2-listen inkhub-packages)
packages=()
for app in "${apps[@]}"; do packages+=(-p "$app"); done
for target in armv7-unknown-linux-gnueabihf aarch64-unknown-linux-gnu; do
    if [[ $target == armv7-* ]]; then
        export CRENGINE_PREFIX=/build/reader/prefix-target
        feature=remarkable2
    else
        export CRENGINE_PREFIX=/build/reader/prefix-native
        feature=paper-pure
    fi
    echo "RELEASE VALIDATION: clean $target application build"
    build --target "$target" "${packages[@]}" --bins --features libra2-reader/reader
    build --target "$target" -p libra2-launcher --features "$feature" --example remarkable-session
    if [[ $target == armv7-* ]]; then
        build --target "$target" -p libra2-launcher --features remarkable2 --example remarkable-boot-chooser
        build --target "$target" -p inkhub-platform-linux --bin remarkable-touch-capture
    fi
done
echo 'RELEASE VALIDATION: engine and both application architectures passed'

#!/usr/bin/env bash
# Explicit app targets only, sharing the cached fast aarch64 toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $# -gt 0 ]] || { echo 'Name the app packages to build' >&2; exit 2; }
for app in "$@"; do
    case "$app" in libra2-calculator|libra2-blocks|libra2-2048|libra2-sudoku|libra2-minesweeper|libra2-solitaire|libra2-pomodoro|libra2-stats|libra2-files|libra2-notes|libra2-chess|libra2-fiveletters|libra2-localsend|libra2-calibred) ;;
    *) echo "Not a supported app target: $app" >&2; exit 2 ;; esac
done
source lib/common.sh
source lib/docker.sh
docker() {
    if [[ "$1" == run ]]; then shift; command docker run --memory=12g --memory-swap=12g "$@"
    else command docker "$@"; fi
}
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
    export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/remarkable-target
    packages=()
    for app in "$@"; do packages+=(-p "$app"); done
    cargo build --offline --locked --profile fast -j1 --target aarch64-unknown-linux-gnu --bins "${packages[@]}"
    mkdir -p /out/paper-pure
    for app in "$@"; do
        cp "/remarkable-target/aarch64-unknown-linux-gnu/fast/$app" /out/paper-pure/
        sha256sum "/out/paper-pure/$app"
    done
' paper-pure-app-build "$@"

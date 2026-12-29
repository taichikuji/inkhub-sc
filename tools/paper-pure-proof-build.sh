#!/usr/bin/env bash
# Only the small Paper Pure probes, on Max's existing aarch64 build image.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
case "${1:-}" in ''|--bridge-only) ;; *) exit 2 ;; esac
in_container --root -- bash -ec '
    test "$(uname -m)" = aarch64
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y --no-install-recommends qt6-base-dev qt6-declarative-dev >/tmp/paper-pure-qt-install.log 2>&1 || {
        tail -n 60 /tmp/paper-pure-qt-install.log
        exit 1
    }
    mkdir -p /out/paper-pure
    if [ "$1" != --bridge-only ]; then
    g++ -O2 -Wall -Wextra -Werror -std=c++17 -fPIC \
        /repo/tools/paper-pure-display-proof.cpp \
        $(pkg-config --cflags --libs Qt6Quick Qt6Qml Qt6Gui Qt6Core) \
        -o /out/paper-pure/display-proof
    file /out/paper-pure/display-proof
    sha256sum /out/paper-pure/display-proof
    fi
    g++ -O2 -Wall -Wextra -Werror -std=c++17 -fPIC \
        /repo/tools/paper-pure-bridge.cpp \
        $(pkg-config --cflags --libs Qt6Quick Qt6Qml Qt6Gui Qt6Core) \
        -o /out/paper-pure/paper-pure-bridge
    file /out/paper-pure/paper-pure-bridge
    sha256sum /out/paper-pure/paper-pure-bridge
' paper-pure-proof-build "${1:-}"

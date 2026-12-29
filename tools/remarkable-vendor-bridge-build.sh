#!/usr/bin/env bash
# Only the shared Qt helper for ARMv7. No firmware libraries are packaged.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
    export DEBIAN_FRONTEND=noninteractive
    dpkg --add-architecture armhf
    apt-get update -qq
    apt-get install -y --no-install-recommends \
        g++-arm-linux-gnueabihf qt6-base-dev:armhf qt6-declarative-dev:armhf \
        >/tmp/remarkable-qt-install.log 2>&1 || {
        tail -n 60 /tmp/remarkable-qt-install.log; exit 1;
    }
    mkdir -p /out/remarkable2
    export PKG_CONFIG_LIBDIR=/usr/lib/arm-linux-gnueabihf/pkgconfig:/usr/share/pkgconfig
    arm-linux-gnueabihf-g++ -O2 -Wall -Wextra -Werror -std=c++17 -fPIC \
        /repo/tools/paper-pure-bridge.cpp \
        $(pkg-config --cflags --libs Qt6Quick Qt6Qml Qt6Gui Qt6Core) \
        -o /out/remarkable2/remarkable-vendor-bridge
    file /out/remarkable2/remarkable-vendor-bridge
    sha256sum /out/remarkable2/remarkable-vendor-bridge
'

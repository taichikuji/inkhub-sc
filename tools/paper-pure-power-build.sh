#!/usr/bin/env bash
# Build only the shared power daemon and request helper for aarch64.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
    test "$(uname -m)" = aarch64
    mkdir -p /out/paper-pure
    gcc -Wall -Wextra -Werror -O2 -static -s /repo/tools/remarkable-power-request.c \
        -o /out/paper-pure/remarkable-power-request
    powerd_src=/repo/br2-external/package/libra2-powerd/src
    version="$(sed -n "s/^LIBRA2_POWERD_VERSION = //p" /repo/br2-external/package/libra2-powerd/libra2-powerd.mk)+remarkable"
    work=$(mktemp -d)
    cp "$powerd_src"/* "$work/"
    make -C "$work" CC=gcc CFLAGS="-O2 -Werror" LDFLAGS=-static VERSION="$version"
    install -m755 "$work/libra2-powerd" /out/paper-pure/libra2-powerd
    /out/paper-pure/libra2-powerd -V
    gcc -std=gnu99 -Wall -Wextra -Werror -O2 -I "$powerd_src" \
        /repo/tests/powerd/test_core.c "$powerd_src/powerd_core.c" "$powerd_src/powerd_sysfs.c" -o "$work/test_core"
    "$work/test_core"
    gcc -std=gnu99 -Wall -Wextra -Werror -O2 -I "$powerd_src" \
        /repo/tests/powerd/test_native_input.c "$powerd_src/powerd_core.c" -o "$work/test_native"
    "$work/test_native"
    arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -Werror -O2 -static -I "$powerd_src" \
        /repo/tests/powerd/test_native_input.c "$powerd_src/powerd_core.c" -o "$work/test_native_armv7"
    qemu-arm-static "$work/test_native_armv7"
    sha256sum /out/paper-pure/libra2-powerd /out/paper-pure/remarkable-power-request
'

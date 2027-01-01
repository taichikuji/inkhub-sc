#!/bin/bash
# Apply only to a disposable copy of the prepared B USB kernel.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cd "$1"
export ARCH=arm CROSS_COMPILE=${CROSS_COMPILE:-arm-linux-gnueabihf-}
export KBUILD_BUILD_TIMESTAMP='1970-01-01 00:00:00 UTC' KBUILD_BUILD_USER=inkhub KBUILD_BUILD_HOST=try KBUILD_BUILD_VERSION=1
patch -p1 < "$here/observe.patch"
make -j"${JOBS:-3}" zImage
python3 "$here/../../../../tests/libra2-b/profiles.py" "$PWD"

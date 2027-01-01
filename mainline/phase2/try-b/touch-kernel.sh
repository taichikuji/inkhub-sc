#!/bin/bash
# Run only on a separate, disposable copy of the prepared kernel.sh tree.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$1"
export ARCH=arm CROSS_COMPILE=${CROSS_COMPILE:-arm-linux-gnueabihf-}
export KBUILD_BUILD_TIMESTAMP='1970-01-01 00:00:00 UTC' KBUILD_BUILD_USER=inkhub KBUILD_BUILD_HOST=try KBUILD_BUILD_VERSION=1
cp "$repo"/mainline/dts/imx6sll-kobo-libra2-b-{touch,power}.dts arch/arm/boot/dts/nxp/imx/
scripts/config --module I2C_IMX
make olddefconfig
grep -qx CONFIG_I2C_IMX=m .config
make -j"${JOBS:-3}" nxp/imx/imx6sll-kobo-libra2-b-{touch,power}.dtb zImage
make -j"${JOBS:-3}" modules_prepare
make -j"${JOBS:-3}" drivers/i2c/busses/i2c-imx.ko

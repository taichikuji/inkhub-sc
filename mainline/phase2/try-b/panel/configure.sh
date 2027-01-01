#!/bin/bash
# Takes the same prepared touch-kernel tree. No change to its Kconfig.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
cd "$1"
export ARCH=arm CROSS_COMPILE=${CROSS_COMPILE:-arm-linux-gnueabihf-}
export KBUILD_BUILD_TIMESTAMP='1970-01-01 00:00:00 UTC' KBUILD_BUILD_USER=inkhub KBUILD_BUILD_HOST=try KBUILD_BUILD_VERSION=1
grep -qx 'CONFIG_I2C_IMX=m' .config
grep -qx '# CONFIG_DRM is not set' .config
make -j"${JOBS:-3}" zImage
make -j"${JOBS:-3}" modules_prepare drivers/i2c/busses/i2c-imx.ko
dir=arch/arm/boot/dts/nxp/imx
cp "$repo/mainline/dts/imx6sll-kobo-libra2-b-"{panel,ui}.dts "$dir/"
make nxp/imx/imx6sll-kobo-libra2-b-{panel,ui}.dtb
mkdir -p libra-panel
cp "$here"/{Kbuild,sy7636-b.c,libra_panel.c,cycle.h,ui-fb.h} libra-panel/
python3 "$here/settings.py" >libra-panel/settings.h
make M="$PWD/libra-panel" modules
if grep -qx CONFIG_RTW88_8723DS=m .config; then
    cp "$repo/mainline/dts/imx6sll-kobo-libra2-b-"{air,integrated}.dts "$dir/"
    make nxp/imx/imx6sll-kobo-libra2-b-integrated.dtb
fi

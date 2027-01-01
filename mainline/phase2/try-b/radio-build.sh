#!/bin/bash
# Only a separate, disposable copy of the prepared kernel.sh tree.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
cd "$1"
export ARCH=arm CROSS_COMPILE=${CROSS_COMPILE:-arm-linux-gnueabihf-}
export KBUILD_BUILD_TIMESTAMP='1970-01-01 00:00:00 UTC' KBUILD_BUILD_USER=inkhub KBUILD_BUILD_HOST=try KBUILD_BUILD_VERSION=1
scripts/config -e WLAN -e WLAN_VENDOR_REALTEK -m RTW88 -m RTW88_8723DS \
    -e BT -m BT_HCIUART -e BT_HCIUART_SERDEV -e BT_HCIUART_RTL -e BT_HCIUART_3WIRE \
    -e OF_OVERLAY -e CRYPTO_ECDH -e CRYPTO_ECC -e CRYPTO_AES -e CRYPTO_CMAC -e CRYPTO_ECB -e CRYPTO_CRC32C
make olddefconfig
for option in RTW88_8723DS=m RTW88_SDIO=m BT_HCIUART=m BT_HCIUART_SERDEV=y BT_HCIUART_RTL=y BT_HCIUART_3WIRE=y BT_RTL=m OF_DYNAMIC=y; do
    grep -Fx "CONFIG_$option" .config
done
cp "$repo/mainline/dts/imx6sll-kobo-libra2-b-air.dts" arch/arm/boot/dts/nxp/imx/
make -j"${JOBS:-3}" nxp/imx/imx6sll-kobo-libra2-b-air.dtb zImage
make -j"${JOBS:-3}" modules
mkdir -p libra-air
cp "$here"/air/{Kbuild,libra_air.c} libra-air/
make M="$PWD/libra-air" modules

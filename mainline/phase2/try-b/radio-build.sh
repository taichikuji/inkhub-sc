#!/bin/bash
# Compile-only on a disposable copy of the prepared kernel.sh tree.
# Never use this tree for bundle.sh. No firmware or live radio DT.
set -euo pipefail
cd "$1"
export ARCH=arm CROSS_COMPILE=${CROSS_COMPILE:-arm-linux-gnueabihf-}
scripts/config -e WLAN -e WLAN_VENDOR_REALTEK -m RTW88 -m RTW88_8723DS \
    -m BT -m BT_HCIUART -e BT_HCIUART_SERDEV -e BT_HCIUART_RTL -e BT_HCIUART_3WIRE
make olddefconfig
for option in RTW88_8723DS=m RTW88_SDIO=m BT_HCIUART=m BT_HCIUART_SERDEV=y BT_HCIUART_RTL=y BT_HCIUART_3WIRE=y BT_RTL=m; do
    grep -Fx "CONFIG_$option" .config
done
make -j"${JOBS:-3}" modules_prepare
make -j"${JOBS:-3}" drivers/net/wireless/realtek/rtw88/ drivers/bluetooth/ net/bluetooth/
for object in drivers/net/wireless/realtek/rtw88/{rtw88_8723ds,rtw88_8723d,rtw88_sdio,rtw88_core} drivers/bluetooth/{hci_uart,btrtl} net/bluetooth/bluetooth; do
    test -s "$object.o"
done

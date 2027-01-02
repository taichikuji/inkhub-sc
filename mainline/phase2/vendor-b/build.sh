#!/bin/bash
# Compile only. This target intentionally has no boot image or flashing step.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
archive=$(realpath "$1")
echo "6f8c5693a47b11ff9bcf96401a576a410dd6b13bd7df7e3700e9feaee4363b38  $archive" | sha256sum -c -
mkdir -m 700 "$2"
cd "$2"
tar -xjf "$archive"
cd kernel
python3 -B "$here/prepare.py"
bash "$here/make.sh" imx_v7_kobo_defconfig
bash "$here/configure.sh"
bash "$here/make.sh" zImage imx6sll-e70k14b00.dtb
bash "$here/test.sh" .
sha256sum arch/arm/boot/{zImage,dts/imx6sll-e70k14b00.dtb}

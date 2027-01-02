#!/bin/sh
# SPDX-License-Identifier: GPL-2.0
# Execute only the GPL dispatch and mixer functions against a host mock.
set -eu
archive=${1:?Pass the Kobo imx6sll-libra2 kernel.tar.bz2}
test "$(sha256sum <"$archive" | cut -d' ' -f1)" = 6f8c5693a47b11ff9bcf96401a576a410dd6b13bd7df7e3700e9feaee4363b38
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
bl=kernel/drivers/video/backlight
tar -xjf "$archive" -C "$tmp" kernel/include/linux/platform_data/lm3630a_bl.h \
    kernel/arch/arm/mach-imx/ntx_firmware.h kernel/arch/arm/mach-imx/imx_ntx_io.c \
    "$bl/lm3630a_bl.c" "$bl/ntx_bl.c"
# Fixed line ranges are tied to the archive digest above. No source is installed.
io="$tmp/kernel/arch/arm/mach-imx/imx_ntx_io.c"
sed -n '100p;946p' "$io" >"$tmp/arg.h"
sed -n '1208,1216p' "$io" >"$tmp/dispatch.h"
sed -n '141,163p' "$tmp/kernel/arch/arm/mach-imx/ntx_firmware.h" >"$tmp/table.h"
sed -n '34,115p;148,209p;1113,1212p;1261,1383p;1461,1486p' "$tmp/$bl/lm3630a_bl.c" >"$tmp/mixer.h"
sed -n '98,140p' "$tmp/$bl/ntx_bl.c" >>"$tmp/mixer.h"
cc -std=c11 -O2 -I"$tmp/kernel/include/linux/platform_data" -I"$tmp" \
    "$(dirname "$0")/vendor-light.c" -o "$tmp/replay"
"$tmp/replay"

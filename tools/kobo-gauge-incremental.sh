#!/usr/bin/env bash
# Recompile the changed built-in gauge against the existing kernel objects.
# Never flashes, cleans the kernel tree, or changes the running battery bench.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
 set -euo pipefail
 patchfile=mainline/patches/0045-power-supply-bd71828-a-gauge-from-the-coulomb-counter.patch
 header=/build/mainline-src/drivers/power/supply/bd71828-gauge.h
 test -s /build/mainline/arch/arm/boot/zImage
 grep -qx CONFIG_CHARGER_BD71828=y /build/mainline/.config
 work=$(mktemp -d /build/gauge-incremental.XXXXXX)
 git -C /repo show "HEAD:$patchfile" > "$work/old.patch"
 for version in old new; do
  input="$work/old.patch"
  if [ "$version" = new ]; then input="/repo/$patchfile"; fi
  awk "/^\\+\\+\\+ b\\/drivers\\/power\\/supply\\/bd71828-gauge.h/{f=1; next} f && /^--- /{exit} f && /^@@/{next} f && /^\\+/{print substr(\$0,2)}" "$input" > "$work/$version.h"
  grep -q BD71828_GAUGE_H "$work/$version.h"
 done
 # Only the known old header or the already-updated header is acceptable.
 cmp -s "$header" "$work/old.h" || cmp "$header" "$work/new.h"
 cp "$header" "$work/before.h"
 cp /build/mainline/.config "$work/kernel.config"
 cp "$work/new.h" "$header"
 make -C /build/mainline-src O=/build/mainline ARCH=arm CROSS_COMPILE=arm-linux-gnueabi- -j2 zImage
 cmp "$work/kernel.config" /build/mainline/.config
 cmp "$header" "$work/new.h"
 dest=/out/release-0.9.1-kernel
 mkdir -p "$dest"
 cp /build/mainline/arch/arm/boot/zImage "$dest/zImage"
 cp "$header" "$dest/bd71828-gauge.h"
 cp /build/mainline/.config "$dest/kernel.config"
 sha256sum "$dest/zImage" "$dest/bd71828-gauge.h" "$dest/kernel.config"
 printf "Incremental built-in gauge; unchanged config; source backup: %s\n" "$work" > "$dest/PROVENANCE.txt"
'

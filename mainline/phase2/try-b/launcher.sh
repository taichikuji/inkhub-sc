#!/bin/bash
# Called from the bundle's disposable work directory. debugfs is read-only.
set -euo pipefail
cache=$1
out=$2
repo=$3
fetch() {
    local file=$cache/$1
    if [ ! -f "$file" ]; then
        gh api -H 'Accept: application/octet-stream' \
          "repos/juicecultus/inkhub-releases/releases/assets/$2" >"$file.part"
        echo "$3  $file.part" | sha256sum -c -
        mv "$file.part" "$file"
    fi
    echo "$3  $file" | sha256sum -c -
}
fetch p1.ext4.xz 587274335 022552cd4e4a70fa8599a645eb6b335ff9e6fd17b732e9c4d2be6aacaf78f0a2
fetch LICENSE.txt 587216864 a5c87579eae94763551028fce310636daf1223647439325f853c7a0123dfb553
fetch NOTICE.txt 587216899 f6bf04b2c1fe849a45ce748255a922fabe94b11af8adc1934d4709b2548ef829
xz -dc "$cache/p1.ext4.xz" >stock-release.ext4
debugfs -R 'dump /etc/libra2-linux-release release' stock-release.ext4
if [ -n "${4:-}" ]; then
    cp "$4/libra2-launcher2" launcher
    cp /usr/share/common-licenses/LGPL-2.1 "$out/notices/"
    info="InkHub 1.0.1 launcher rebuilt for E70K10B RAM Try with calibrated LM3630A support.
Modified source: https://github.com/taichikuji/inkhub-sc/tree/libra2-rev-b
ARM GNU/Linux static build with glibc (LGPL-2.1 or later). See build-light.sh for relinking."
else
    debugfs -R 'dump /usr/bin/libra2-launcher2 launcher' stock-release.ext4
    echo '88798623a5542d9618bf5010236a3d2b70c54e799e0d285905bd10ba6fbad612  launcher' | sha256sum -c -
    info="Unmodified /usr/bin/libra2-launcher2, InkHub 1.0.1 Kobo build 1195."
fi
grep -Fxq 'LIBRA2_LINUX_BUILD_NUMBER="1195"' release
cp "$cache"/{NOTICE,LICENSE}.txt /usr/share/common-licenses/{GPL-3,Apache-2.0} \
    "$repo"/mainline/src/libra2-launcher2/libra2-ui/fonts/*.txt "$out/notices/"
cat >"$out/notices/launcher.txt" <<TXT
$info
https://github.com/juicecultus/inkhub-releases/releases/tag/v1.0.1
Source: https://github.com/juicecultus/inkhub-releases/releases/download/v1.0.1/inkhub-1.0.1-source-2132019e.tar.gz
See NOTICE.txt, LICENSE.txt, GPL-3 and font notices. The RAM image carries the launcher
and version metadata only. No upstream system partition is included.
TXT

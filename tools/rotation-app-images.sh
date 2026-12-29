#!/usr/bin/env bash
# Reuse cached app assets; replace and verify only rotation consumers.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
 mkdir -p /out/rotation-dev/images
 for app in blocks calculator 2048 chess fiveletters notes sudoku localsend pomodoro solitaire minesweeper listen; do
   binary=/out/rotation-dev/armv7-unknown-linux-gnueabihf/libra2-$app
   image=/out/rotation-dev/images/$app.img
   test -s "$binary"
   cp /out/beta-kobo-package/$app.img "$image"
   # Leave enough room even if compiler output grew; shrink after verification.
   truncate -s +32M "$image"
   e2fsck -fy "$image"
   resize2fs "$image"
   debugfs -w -R "rm /libra2-$app" "$image"
   debugfs -w -R "write $binary /libra2-$app" "$image"
   debugfs -w -R "set_inode_field /libra2-$app mode 0100755" "$image"
   debugfs -R "dump /libra2-$app /out/rotation-dev/images/$app.verify" "$image"
   cmp "$binary" /out/rotation-dev/images/$app.verify
   e2fsck -fn "$image"
   resize2fs -M "$image"
 done
'

#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
check() { if ! "$@"; then echo "Minesweeper check failed: $*" >&2; exit 1; fi; }
check grep -qx 'category=Games' mainline/apps/minesweeper/app.conf
check grep -qx 'PAYLOAD_IMAGE=minesweeper.img' mainline/apps/minesweeper/payload.conf
check test -x mainline/apps/minesweeper/libra2-minesweeper-launch.sh
check test -x mainline/build-minesweeper.sh
check grep -q 'minesweeper' scripts/in-container/build-p1-image.sh
check grep -q '"minesweeper" => 14' mainline/src/libra2-launcher2/libra2-ui/src/apps.rs
check grep -q 'AppHeader' mainline/src/libra2-launcher2/libra2-ui/ui/minesweeper.slint
if grep -q 'StatusBar' mainline/src/libra2-launcher2/libra2-ui/ui/minesweeper.slint; then exit 1; fi
bash -n mainline/build-minesweeper.sh
sh -n mainline/apps/minesweeper/libra2-minesweeper-launch.sh
echo 'Minesweeper manifest, packaging, glyph and full-screen app contract passed'

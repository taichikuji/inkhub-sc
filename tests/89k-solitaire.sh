#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
check() { if ! "$@"; then echo "Solitaire check failed: $*" >&2; exit 1; fi; }
check grep -qx 'category=Games' mainline/apps/solitaire/app.conf
check grep -qx 'PAYLOAD_IMAGE=solitaire.img' mainline/apps/solitaire/payload.conf
check test -x mainline/apps/solitaire/libra2-solitaire-launch.sh
check test -x mainline/build-solitaire.sh
check grep -q 'solitaire' scripts/in-container/build-p1-image.sh
check grep -q '"solitaire" => 15' mainline/src/libra2-launcher2/libra2-ui/src/apps.rs
check grep -q 'AppHeader' mainline/src/libra2-launcher2/libra2-ui/ui/solitaire.slint
if grep -q 'StatusBar' mainline/src/libra2-launcher2/libra2-ui/ui/solitaire.slint; then exit 1; fi
bash -n mainline/build-solitaire.sh
sh -n mainline/apps/solitaire/libra2-solitaire-launch.sh
echo 'Solitaire manifest, packaging, glyph and full-screen app contract passed'

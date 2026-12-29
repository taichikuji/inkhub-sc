#!/usr/bin/env bash
# Minimal static audio decoder tools for Listen. Run on the Max via OrbStack.
set -euo pipefail
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
. "$here/lib/common.sh"
. "$here/lib/docker.sh"
in_container --root -- bash /repo/scripts/in-container/build-listen-audio.sh

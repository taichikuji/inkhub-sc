#!/usr/bin/env bash
# Run on the Max, using the existing shared OrbStack build lane.
set -euo pipefail
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
. "$here/lib/common.sh"
. "$here/lib/docker.sh"
in_container --root -- bash /repo/scripts/in-container/build-cloud.sh

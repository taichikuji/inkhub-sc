#!/usr/bin/env bash
# Build/test and package on the Max with its existing OrbStack environment.
set -euo pipefail
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
. "$here/lib/common.sh"
. "$here/lib/docker.sh"
in_container --root --mount libra2-cargo:/cargo -- bash /repo/scripts/in-container/build-localsend.sh

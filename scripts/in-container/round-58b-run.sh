#!/usr/bin/env bash
#
# Round 58b: run the three harnesses this round moved, in the build container.
#
# The host side. scripts/in-container/round-58b-harness.sh is the container
# side and says why the three are run together.
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

CARGO_VOLUME="${CARGO_VOLUME:-libra2-cargo}"

require_docker
require_container_image "${DOCKER_IMAGE}"
docker volume create "${CARGO_VOLUME}" >/dev/null

in_container --root --mount "${CARGO_VOLUME}:/cargo" -- \
	/repo/scripts/in-container/round-58b-harness.sh

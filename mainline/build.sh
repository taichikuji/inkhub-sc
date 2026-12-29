#!/usr/bin/env bash
#
# mainline/build.sh - build the experimental mainline kernel for the Libra 2.
#
# Separate from ./build.sh on purpose. The round-1 build produces the thing
# that is actually flashed; this one produces a kernel that phase 2 might try
# to boot once Fable has signed off docs/kernel-boot-experiments.md. Nothing
# here is written to the device, and nothing in ./build.sh depends on it.
#
# Usage:
#   ./mainline/build.sh              fetch if needed, then build
#   ./mainline/build.sh --clean      throw the build tree away and start over
#   ./mainline/build.sh --no-fetch   fail rather than fetch
#   ./mainline/build.sh --watchdog-diagnostic  isolated bench diagnostic build
#
# A full build is 20 to 40 minutes on a laptop the first time and a few
# minutes after that, because the source copy and the object tree both live in
# a Docker volume and survive between runs.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

clean=0
fetch=1
profile=normal

while [ $# -gt 0 ]; do
	case "$1" in
	--clean) clean=1 ;;
	--no-fetch) fetch=0 ;;
	--watchdog-diagnostic) profile=watchdog ;;
	-h | --help)
		sed -n '2,18p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

require_docker
if ! container_image_exists "${DOCKER_IMAGE}"; then
	log "building the ${DOCKER_IMAGE} image"
	docker build --tag "${DOCKER_IMAGE}" "${here}/docker"
fi

pinned="$(awk '$1 == "kernel" { print $2 }' "${here}/mainline/sources.lock")"
[ -n "${pinned}" ] || die "mainline/sources.lock names no kernel commit"

# safe.directory: the checkout is owned by root (fetch.sh runs as root so the
# volume is writable) and read here as the unprivileged builder, which git
# otherwise refuses to touch.
have="$(docker run --rm --volume "${VENDOR_VOLUME}:/vendor" "${DOCKER_IMAGE}" \
	sh -c "git -c safe.directory='*' -C /vendor/mainline rev-parse HEAD 2>/dev/null || true" |
	tr -d '\r\n')"

if [ "${have}" != "${pinned}" ]; then
	if [ "${fetch}" -eq 0 ]; then
		die "the checkout is at '${have:-nothing}' but sources.lock pins ${pinned}, and --no-fetch was given"
	fi
	log "fetching the pinned kernel tree"
	"${here}/mainline/fetch.sh"
fi

# bash 3.2 is what macOS ships, and under "set -u" it treats an empty array
# expansion as an unbound variable. Same trap host-entrypoints.sh exists for.
if [ "${clean}" -eq 1 ]; then
	log "--clean: the source copy and object tree will be rebuilt from scratch"
	in_container --env "LIBRA2_CLEAN=1" --env "LIBRA2_MAINLINE_PROFILE=${profile}" -- /repo/scripts/in-container/build-mainline.sh
else
	in_container --env "LIBRA2_MAINLINE_PROFILE=${profile}" -- /repo/scripts/in-container/build-mainline.sh
fi

if [ "${profile}" = watchdog ]; then
	log "diagnostic kernel built into out/mainline-watchdog/"
else
	log "mainline kernel built into out/mainline/"
fi
log "  NOT FLASHED. Phase 2 is gated on docs/kernel-boot-experiments.md section 7."

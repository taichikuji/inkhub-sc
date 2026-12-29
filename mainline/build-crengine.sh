#!/usr/bin/env bash
#
# mainline/build-crengine.sh - build the reading engine (reader round 1).
#
# crengine-ng and its eight dependencies, as static archives, twice: once
# cross built for armv7-unknown-linux-gnueabihf with static glibc, which is
# what the reader will carry, and once natively for the container host, which
# is what the headless test runs against. docs/reader/round-1-engine.md has
# the numbers and the reasons.
#
# Kept out of ./build.sh and out of the p1 image build for the same reason
# build-launcher2.sh is: those must run offline from a clean tree, and this one
# fetches from eight project hosts the first time it is run.
#
# Usage:
#   ./mainline/build-crengine.sh              fetch if needed, then build
#   ./mainline/build-crengine.sh --no-fetch   fail rather than fetch
#   ./mainline/build-crengine.sh --refetch    refetch the pinned sources first
#   ./mainline/build-crengine.sh --clean      throw the build trees and the
#                                             staging prefixes away first
#   ./mainline/build-crengine.sh --status     say what has been built
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

lock="${here}/mainline/reader/sources.lock"

fetch=1
refetch=0
clean=0
status_only=0

while [ $# -gt 0 ]; do
	case "$1" in
	--no-fetch) fetch=0 ;;
	--refetch) refetch=1 ;;
	--clean) clean=1 ;;
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,22p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

[ -f "${lock}" ] || die "missing ${lock}"

require_docker
require_container_image "${DOCKER_IMAGE}"

if [ "${status_only}" -eq 1 ]; then
	if [ -f "${here}/out/crengine/PROVENANCE.txt" ]; then
		sed 's/^/  /' "${here}/out/crengine/PROVENANCE.txt"
	else
		log "nothing built yet: no out/crengine/PROVENANCE.txt"
	fi
	docker volume create "${BUILD_VOLUME}" >/dev/null
	docker run --rm --volume "${BUILD_VOLUME}:/build" "${DOCKER_IMAGE}" \
		sh -c 'for p in /build/reader/prefix-target /build/reader/prefix-native; do
			if [ -d "${p}" ]; then
				printf "%s: %s archives\n" "${p}" \
					"$(find "${p}/lib" -maxdepth 1 -name "*.a" | wc -l)"
			else
				printf "%s: not built\n" "${p}"
			fi
		done'
	exit 0
fi

if [ "${refetch}" -eq 1 ]; then
	"${here}/mainline/reader/fetch.sh" --force
elif [ "${fetch}" -eq 1 ]; then
	"${here}/mainline/reader/fetch.sh"
else
	log "--no-fetch: the sources in the volume are taken as they are"
fi

if [ "${clean}" -eq 1 ]; then
	log "--clean: removing the build trees and both staging prefixes"
	docker volume create "${BUILD_VOLUME}" >/dev/null
	docker run --rm --env "LIBRA2_AS_ROOT=1" \
		--volume "${BUILD_VOLUME}:/build" "${DOCKER_IMAGE}" \
		sh -c 'rm -rf /build/reader/build /build/reader/prefix-target /build/reader/prefix-native /build/reader/test'
fi

log "building crengine-ng for armv7-unknown-linux-gnueabihf and for this container"
in_container --root -- /repo/scripts/in-container/build-crengine.sh

[ -d "${here}/out/crengine/lib" ] || die "the build produced no out/crengine/lib"
# -type f: libpng.a and liblinebreak.a are symlinks to the archive beside them,
# and counting a symlink as a second archive would overstate what was built.
count="$(find "${here}/out/crengine/lib" -maxdepth 1 -type f -name '*.a' | wc -l | tr -d ' ')"
[ "${count}" -gt 0 ] || die "the build produced no archives in out/crengine/lib"

log "done: ${count} static archives in out/crengine/lib"
log "  out/crengine/PROVENANCE.txt   versions, sizes, options"
log "  out/crengine/test/*.pgm       two pages, and one at the larger font size"
log "NOT FLASHED. Nothing here writes to the device."

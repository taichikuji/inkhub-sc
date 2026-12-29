#!/usr/bin/env bash
#
# mainline/fetch.sh - fetch the mainline-ish kernel tree round 2c builds.
#
# The tree is Andreas Kemnade's i.MX e-reader fork of Linux, pinned to the
# exact commit postmarketOS's linux-postmarketos-imx-ereader package ships.
# mainline/sources.lock says which commit and why.
#
# The checkout lives in the same Docker volume as Kobo's GPL sources, at
# /vendor/mainline. It is not on the host filesystem for the same reason
# fetch-sources.sh keeps Kobo's tree off it: a Linux kernel tree contains
# filenames that differ only by case, and macOS APFS is case-insensitive by
# default, so a checkout there would silently lose files.
#
# Usage:
#   ./mainline/fetch.sh              fetch (or verify) the pinned commit
#   ./mainline/fetch.sh --force      delete the checkout and fetch it again
#   ./mainline/fetch.sh --status     say what is in the volume, fetch nothing
#
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

lock="${here}/mainline/sources.lock"

force=0
status_only=0

while [ $# -gt 0 ]; do
	case "$1" in
	--force) force=1 ;;
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,20p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

[ -f "${lock}" ] || die "missing ${lock}"

name=""
commit=""
url=""
while read -r a b c; do
	case "${a}" in '' | \#*) continue ;; esac
	if [ -z "${b}" ] || [ -z "${c}" ]; then
		die "malformed record in ${lock}: ${a} ${b} ${c}"
	fi
	name="${a}"
	commit="${b}"
	url="${c}"
done <"${lock}"

[ -n "${commit}" ] || die "${lock} names no commit"
case "${commit}" in
[0-9a-f]*) [ "${#commit}" -eq 40 ] || die "commit must be a full 40 character sha1, got '${commit}'" ;;
*) die "commit must be a full 40 character sha1, got '${commit}'" ;;
esac

require_docker
require_container_image "${DOCKER_IMAGE}"
docker volume create "${VENDOR_VOLUME}" >/dev/null

if [ "${status_only}" -eq 1 ]; then
	docker run --rm --volume "${VENDOR_VOLUME}:/vendor" "${DOCKER_IMAGE}" \
		sh -c 'if [ -d /vendor/mainline/.git ]; then
			printf "checkout: /vendor/mainline\nHEAD:     %s\n" \
				"$(git -C /vendor/mainline rev-parse HEAD)"
			printf "version:  %s\n" \
				"$(make -s -C /vendor/mainline kernelversion 2>/dev/null || echo unknown)"
		else
			echo "no checkout in the volume yet"
		fi'
	exit 0
fi

log "pinned ${name}: ${commit}"
log "  from ${url}"

# A shallow single-commit fetch. GitHub allows fetching an arbitrary commit id
# this way, so the branch it happens to sit on does not matter and cannot move
# underneath us.
docker run --rm --init \
	--volume "${VENDOR_VOLUME}:/vendor" \
	--env "LIBRA2_AS_ROOT=1" \
	--env "MAINLINE_COMMIT=${commit}" \
	--env "MAINLINE_URL=${url}" \
	--env "MAINLINE_FORCE=${force}" \
	"${DOCKER_IMAGE}" bash -euo pipefail -c '
	dir=/vendor/mainline

	if [ "${MAINLINE_FORCE}" = "1" ]; then
		echo "==> removing ${dir} (--force)"
		rm -rf "${dir}"
	fi

	if [ -d "${dir}/.git" ]; then
		have="$(git -C "${dir}" rev-parse HEAD)"
		if [ "${have}" = "${MAINLINE_COMMIT}" ]; then
			echo "==> already at ${MAINLINE_COMMIT}"
			exit 0
		fi
		echo "==> checkout is at ${have}, wanted ${MAINLINE_COMMIT}; refetching"
		rm -rf "${dir}"
	fi

	mkdir -p "${dir}"
	git -C "${dir}" init --quiet
	git -C "${dir}" remote add origin "${MAINLINE_URL}"
	echo "==> fetching one commit (this pulls a few hundred MB)"
	git -C "${dir}" fetch --depth 1 --quiet origin "${MAINLINE_COMMIT}"
	git -C "${dir}" checkout --quiet FETCH_HEAD

	got="$(git -C "${dir}" rev-parse HEAD)"
	if [ "${got}" != "${MAINLINE_COMMIT}" ]; then
		echo "error: checked out ${got}, wanted ${MAINLINE_COMMIT}" >&2
		exit 1
	fi
	echo "==> HEAD is ${got}"
	echo "==> kernel version $(make -s -C "${dir}" kernelversion)"
'

log "mainline sources ready in docker volume ${VENDOR_VOLUME} at /vendor/mainline"

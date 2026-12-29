#!/usr/bin/env bash
#
# mainline/build-rtl8723ds.sh - fetch and cross-build the out-of-tree Realtek
# rtl8723ds driver for the mainline 7.1.10 kernel.
#
# Path (b) for the radio. This is the vendor-lineage driver round 2a proved on
# this exact board (commit 45bfc28: associated and took a DHCP lease in six
# seconds), rebuilt from source against our own kernel, because Kobo shipped
# only a prebuilt blob with vermagic 4.1.15. mainline/rtl8723ds.lock says which
# tree, which commit and why; mainline/patches-rtl8723ds/ carries the one
# defect fix the pinned commit needs.
#
# Kept out of mainline/build.sh and out of the p1 image build for the same
# reason build-launcher2.sh is: those must run offline from a clean tree, and
# this one clones from GitHub. It produces the artefact; mkp1.sh consumes it
# if it is there and says so plainly if it is not.
#
# The module rides ALONGSIDE rtw88_8723ds and never replaces it. Nothing here
# touches layout.conf: S40libra2-wifi still loads rtw88_8723ds at boot, and a
# field session picks the other one up by hand.
#
# Usage:
#   ./mainline/build-rtl8723ds.sh              fetch if needed, then build
#   ./mainline/build-rtl8723ds.sh --clean      throw the build tree away first
#   ./mainline/build-rtl8723ds.sh --force      refetch the pinned commit
#   ./mainline/build-rtl8723ds.sh --no-fetch   fail rather than fetch
#   ./mainline/build-rtl8723ds.sh --status     say what is in the volume
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

lock="${here}/mainline/rtl8723ds.lock"

clean=0
force=0
fetch=1
status_only=0

while [ $# -gt 0 ]; do
	case "$1" in
	--clean) clean=1 ;;
	--force) force=1 ;;
	--no-fetch) fetch=0 ;;
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,29p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

[ -f "${lock}" ] || die "missing ${lock}"

# One record, same reader and the same fail-loud rules as mainline/fetch.sh.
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

[ "${name}" = "rtl8723ds" ] || die "${lock} names '${name:-nothing}', not rtl8723ds"
case "${commit}" in
[0-9a-f]*) [ "${#commit}" -eq 40 ] || die "commit must be a full 40 character sha1, got '${commit}'" ;;
*) die "commit must be a full 40 character sha1, got '${commit}'" ;;
esac

require_docker
require_container_image "${DOCKER_IMAGE}"
docker volume create "${VENDOR_VOLUME}" >/dev/null

if [ "${status_only}" -eq 1 ]; then
	docker run --rm --volume "${VENDOR_VOLUME}:/vendor" "${DOCKER_IMAGE}" \
		sh -c 'if [ -d /vendor/rtl8723ds/.git ]; then
			printf "checkout: /vendor/rtl8723ds\nHEAD:     %s\n" \
				"$(git -c safe.directory="*" -C /vendor/rtl8723ds rev-parse HEAD)"
		else
			echo "no rtl8723ds checkout in the volume yet"
		fi'
	if [ -f "${here}/out/rtl8723ds/rtl8723ds.ko" ]; then
		log "built module:"
		sed 's/^/  /' "${here}/out/rtl8723ds/PROVENANCE.txt"
	else
		log "no built module in out/rtl8723ds yet"
	fi
	exit 0
fi

log "pinned ${name}: ${commit}"
log "  from ${url}"

# The checkout lives in the same Docker volume as the kernel tree, and off the
# host filesystem, for the reason mainline/fetch.sh records: this tree has
# filenames differing only by case (hal/btc/HalBtc8723b1Ant.c next to
# hal/btc/halbtc8723d1ant.c among them) and macOS APFS is case-insensitive by
# default, so a checkout there would silently lose files.
docker run --rm --init \
	--volume "${VENDOR_VOLUME}:/vendor" \
	--env "LIBRA2_AS_ROOT=1" \
	--env "RTL_COMMIT=${commit}" \
	--env "RTL_URL=${url}" \
	--env "RTL_FORCE=${force}" \
	--env "RTL_FETCH=${fetch}" \
	"${DOCKER_IMAGE}" bash -euo pipefail -c '
	dir=/vendor/rtl8723ds

	if [ "${RTL_FORCE}" = "1" ]; then
		echo "==> removing ${dir} (--force)"
		rm -rf "${dir}"
	fi

	if [ -d "${dir}/.git" ]; then
		have="$(git -c safe.directory="*" -C "${dir}" rev-parse HEAD)"
		if [ "${have}" = "${RTL_COMMIT}" ]; then
			echo "==> already at ${RTL_COMMIT}"
			exit 0
		fi
		echo "==> checkout is at ${have}, wanted ${RTL_COMMIT}"
		[ "${RTL_FETCH}" = "1" ] || { echo "error: --no-fetch was given" >&2; exit 1; }
		echo "==> refetching"
		rm -rf "${dir}"
	elif [ "${RTL_FETCH}" != "1" ]; then
		echo "error: no checkout at ${dir} and --no-fetch was given" >&2
		exit 1
	fi

	mkdir -p "${dir}"
	git -C "${dir}" init --quiet
	git -C "${dir}" remote add origin "${RTL_URL}"
	echo "==> fetching one commit (~13 MB)"
	git -C "${dir}" fetch --depth 1 --quiet origin "${RTL_COMMIT}"
	git -C "${dir}" checkout --quiet FETCH_HEAD

	got="$(git -C "${dir}" rev-parse HEAD)"
	if [ "${got}" != "${RTL_COMMIT}" ]; then
		echo "error: checked out ${got}, wanted ${RTL_COMMIT}" >&2
		exit 1
	fi
	echo "==> HEAD is ${got}"
'

# bash 3.2 is what macOS ships and it has no safe empty-array expansion under
# "set -u", so the two calls are spelled out rather than built up.
if [ "${clean}" -eq 1 ]; then
	log "--clean: the patched working copy will be rebuilt from scratch"
	in_container --env "LIBRA2_CLEAN=1" -- /repo/scripts/in-container/build-rtl8723ds.sh
else
	in_container -- /repo/scripts/in-container/build-rtl8723ds.sh
fi

log "done:"
log "  out/rtl8723ds/rtl8723ds.ko      path (b), the vendor-lineage driver"
log "  out/rtl8723ds/PROVENANCE.txt    commit, patches, vermagic, cflags"
log "./mainline/mkp1.sh grafts it into the image ALONGSIDE rtw88_8723ds."
log "NOT FLASHED. Nothing here writes to the device."

#!/usr/bin/env bash
#
# fetch-sources.sh - download and unpack the Kobo Libra 2 GPL sources.
#
# Downloads the tarballs listed in sources.lock into vendor/dl/, verifies their
# SHA-256, and unpacks them into the Docker volume that the build containers
# mount at /vendor.
#
# Why a Docker volume and not the host checkout: the Linux kernel tree contains
# filenames that differ only by case (for example
# include/uapi/linux/netfilter/xt_MARK.h and xt_mark.h). macOS APFS is
# case-insensitive by default, so unpacking the kernel tarball onto the host
# silently loses files. See DEVIATIONS.md, item 1.
#
# Usage:
#   ./fetch-sources.sh                 download + verify + unpack into the volume
#   ./fetch-sources.sh --no-extract    download + verify only
#   ./fetch-sources.sh --extract-to D  unpack into directory D instead of the
#                                      volume (refuses if D is case-insensitive)
#   ./fetch-sources.sh --relock        record the hash of whatever was fetched
#   ./fetch-sources.sh --force         re-download even if the file is present
#
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"

lock="${here}/sources.lock"
dldir="${here}/vendor/dl"

no_extract=0
extract_to=""
relock=0
force=0

while [ $# -gt 0 ]; do
	case "$1" in
	--no-extract) no_extract=1 ;;
	--extract-to)
		shift
		[ $# -gt 0 ] || die "--extract-to needs a directory"
		extract_to="$1"
		;;
	--relock) relock=1 ;;
	--force) force=1 ;;
	-h | --help)
		sed -n '2,26p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

[ -f "${lock}" ] || die "missing ${lock}"

zero_hash="0000000000000000000000000000000000000000000000000000000000000000"

# is_lfs_pointer FILE - true if FILE is a git-lfs pointer rather than the real
# payload. GitHub serves those as small text files starting with a version line.
is_lfs_pointer() {
	local f="$1"
	[ "$(stat_size "${f}")" -lt 1024 ] || return 1
	head -c 64 "${f}" | grep -q '^version https://git-lfs' || return 1
	return 0
}

fetch_one() {
	local want="$1" name="$2" url="$3"
	local dest="${dldir}/${name}"

	if [ "${force}" -eq 1 ] && [ -e "${dest}" ]; then
		log "re-downloading ${name} (--force)"
		rm -f "${dest}"
	fi

	if [ ! -e "${dest}" ]; then
		log "downloading ${name}"
		log "  from ${url}"
		curl --fail --location --show-error --silent \
			--retry 3 --retry-delay 2 --retry-connrefused \
			--output "${dest}.part" "${url}" ||
			die "download failed: ${url}"
		mv -f "${dest}.part" "${dest}"
	else
		log "already downloaded: ${name}"
	fi

	# Fail loud on the two ways GitHub hands back something that is not the
	# tarball: an LFS pointer, or an HTML error page with a 200.
	if is_lfs_pointer "${dest}"; then
		rm -f "${dest}"
		die "${name} came back as a git-lfs pointer, not the tarball. Use the media.githubusercontent.com LFS URL for this record."
	fi
	if [ "$(head -c 3 "${dest}")" != "BZh" ]; then
		rm -f "${dest}"
		die "${name} is not a bzip2 stream (no BZh magic). Downloaded an error page?"
	fi

	local got
	got="$(sha256_of "${dest}")"

	if [ "${want}" = "${zero_hash}" ] || [ "${relock}" -eq 1 ]; then
		if [ "${want}" != "${got}" ]; then
			log "recording sha256 for ${name}: ${got}"
			lock_set "${name}" "${got}"
		fi
	elif [ "${want}" != "${got}" ]; then
		die "sha256 mismatch for ${name}
  expected ${want}
  got      ${got}
Refusing to continue. Delete vendor/dl/${name} to re-download, or pass --relock if you intend to re-pin."
	else
		log "sha256 ok: ${name}"
	fi

	printf '%s' "${got}"
}

# lock_set NAME HASH - rewrite the hash column of NAME's record in sources.lock.
lock_set() {
	local name="$1" hash="$2" tmp
	tmp="$(mktemp "${lock}.XXXXXX")"
	awk -v n="${name}" -v h="${hash}" '
		/^[[:space:]]*(#|$)/ { print; next }
		$2 == n { printf "%s  %s  %s\n", h, $2, $3; next }
		{ print }
	' "${lock}" >"${tmp}"
	mv -f "${tmp}" "${lock}"
}

# extract_into_volume NAME SHA - unpack vendor/dl/NAME into the /vendor volume.
# The bzip2 stream is decompressed on the host and piped into a throwaway
# container, so the container image needs nothing but tar.
extract_into_volume() {
	local name="$1" sha="$2"
	local stamp="/vendor/.stamp-${name}-${sha}"

	require_docker
	docker volume create "${VENDOR_VOLUME}" >/dev/null

	if docker run --rm -v "${VENDOR_VOLUME}:/vendor" "${HELPER_IMAGE}" \
		test -f "${stamp}" 2>/dev/null; then
		log "already unpacked into volume ${VENDOR_VOLUME}: ${name}"
		return 0
	fi

	log "unpacking ${name} into docker volume ${VENDOR_VOLUME} (this takes a minute)"
	bunzip2 --stdout "${dldir}/${name}" |
		docker run --rm --interactive \
			-v "${VENDOR_VOLUME}:/vendor" "${HELPER_IMAGE}" \
			tar --extract --file - --directory /vendor ||
		die "unpack of ${name} failed"

	docker run --rm -v "${VENDOR_VOLUME}:/vendor" "${HELPER_IMAGE}" \
		sh -c "touch '${stamp}'"
}

# extract_into_dir NAME SHA DIR - unpack onto a real filesystem, for hosts whose
# filesystem is case-sensitive (Linux, or a case-sensitive APFS volume).
extract_into_dir() {
	local name="$1" sha="$2" dir="$3"
	local stamp="${dir}/.stamp-${name}-${sha}"

	mkdir -p "${dir}"
	assert_case_sensitive "${dir}"

	if [ -f "${stamp}" ]; then
		log "already unpacked into ${dir}: ${name}"
		return 0
	fi
	log "unpacking ${name} into ${dir}"
	bunzip2 --stdout "${dldir}/${name}" | tar --extract --file - --directory "${dir}" ||
		die "unpack of ${name} failed"
	touch "${stamp}"
}

mkdir -p "${dldir}"

while read -r want name url; do
	case "${want}" in '' | \#*) continue ;; esac
	if [ -z "${name}" ] || [ -z "${url}" ]; then
		die "malformed record in sources.lock: ${want} ${name} ${url}"
	fi

	sha="$(fetch_one "${want}" "${name}" "${url}")"

	if [ "${no_extract}" -eq 1 ]; then
		continue
	elif [ -n "${extract_to}" ]; then
		extract_into_dir "${name}" "${sha}" "${extract_to}"
	else
		extract_into_volume "${name}" "${sha}"
	fi
done <"${lock}"

log "sources ready"
if [ "${no_extract}" -eq 0 ] && [ -z "${extract_to}" ]; then
	log "unpacked trees live in docker volume ${VENDOR_VOLUME}, mounted at /vendor by build.sh"
fi

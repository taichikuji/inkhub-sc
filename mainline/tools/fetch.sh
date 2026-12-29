#!/usr/bin/env bash
#
# mainline/tools/fetch.sh - fetch the shipped tools that are somebody else's.
#
# One today: dufs, the file server behind Connect over Wi-Fi.
# mainline/tools/sources.lock says which, at what version, from where, and why
# the pin is the shape it is.
#
# Everything lands in the Docker build volume (libra2-linux-build) under
# /build/tools, never on the host filesystem. The same two reasons
# mainline/reader/fetch.sh gives: keeping the host tree clean is the rule for
# this repository - sources are pinned and fetched, never vendored - and the
# volume is a case-sensitive filesystem whatever the host is.
#
# Usage:
#   ./mainline/tools/fetch.sh              fetch (or verify) everything
#   ./mainline/tools/fetch.sh --force      throw the binaries away and refetch
#   ./mainline/tools/fetch.sh --status     say what is in the volume
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

lock="${here}/mainline/tools/sources.lock"

force=0
status_only=0

while [ $# -gt 0 ]; do
	case "$1" in
	--force) force=1 ;;
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,19p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

[ -f "${lock}" ] || die "missing ${lock}"

# The whole lock is validated on the HOST before any container starts, which
# is mainline/reader/fetch.sh's rule and its reason: a malformed record is a
# typo, and the place to say so is the place it was typed.
records=0
names=""
while read -r kind name version digest url member; do
	case "${kind}" in '' | \#*) continue ;; esac
	if [ -z "${name}" ] || [ -z "${version}" ] || [ -z "${digest}" ] ||
		[ -z "${url}" ] || [ -z "${member}" ]; then
		die "malformed record in ${lock}: ${kind} ${name} ${version} ${digest} ${url} ${member}"
	fi
	case "${kind}" in
	tgz) ;;
	*) die "unknown record kind '${kind}' in ${lock} (expected tgz)" ;;
	esac
	case "${digest}" in
	[0-9a-f]*) [ "${#digest}" -eq 64 ] || die "${name}: a ${kind} pin must be a 64 character sha256, got '${digest}'" ;;
	*) die "${name}: a ${kind} pin must be a 64 character sha256, got '${digest}'" ;;
	esac
	# The member is a filename and is used as one, both inside the archive
	# and as the name the program is installed under. A path here would be a
	# way out of the directory this fetch owns.
	case "${member}" in
	*/* | . | .. | -*) die "${name}: '${member}' is not a plain filename" ;;
	esac
	case " ${names} " in
	*" ${name} "*) die "${lock} names ${name} twice, and one would quietly replace the other" ;;
	esac
	names="${names} ${name}"
	records=$((records + 1))
done <"${lock}"

[ "${records}" -gt 0 ] || die "${lock} has no records"

require_docker
require_container_image "${DOCKER_IMAGE}"
docker volume create "${BUILD_VOLUME}" >/dev/null

if [ "${status_only}" -eq 1 ]; then
	docker run --rm --volume "${BUILD_VOLUME}:/build" "${DOCKER_IMAGE}" \
		sh -c 'if [ -d /build/tools/bin ]; then
			echo "tools: /build/tools/bin"
			for f in /build/tools/bin/*; do
				[ -f "$f" ] || continue
				printf "  %-10s %s bytes  sha256 %s\n" \
					"$(basename "$f")" \
					"$(stat -c%s "$f")" \
					"$(sha256sum "$f" | cut -d" " -f1)"
			done
		else
			echo "no tools in the volume yet"
		fi'
	exit 0
fi

log "reading ${lock}: ${records} record(s)"

# The lock is read again INSIDE the container, from /repo, so the fetch and the
# verification see the same bytes the host validated.
# shellcheck disable=SC2016  # the ${...} here belong to the inner shell
in_container --root --env "TOOLS_FORCE=${force}" -- bash -euo pipefail -c '
	lock=/repo/mainline/tools/sources.lock
	root=/build/tools
	dl="${root}/dl"
	bin="${root}/bin"

	if [ "${TOOLS_FORCE}" = "1" ]; then
		echo "==> removing ${bin} and ${dl} (--force)"
		rm -rf "${bin}" "${dl}"
	fi
	mkdir -p "${dl}" "${bin}"

	while read -r kind name version digest url member; do
		case "${kind}" in ""|\#*) continue ;; esac

		file="${dl}/$(basename "${url}")"
		if [ -f "${file}" ]; then
			have="$(sha256sum "${file}" | cut -d" " -f1)"
			if [ "${have}" != "${digest}" ]; then
				echo "==> ${name}: the cached archive has the wrong hash, refetching"
				rm -f "${file}"
			fi
		fi
		if [ ! -f "${file}" ]; then
			echo "==> fetching ${name} ${version}"
			# --retry covers a transient 5xx from the release host. It is
			# not a fallback: there is one URL, and a hash that must match.
			curl --fail --location --silent --show-error \
				--retry 3 --retry-delay 2 --retry-connrefused \
				--output "${file}" "${url}"
		fi
		have="$(sha256sum "${file}" | cut -d" " -f1)"
		if [ "${have}" != "${digest}" ]; then
			echo "error: ${name}: sha256 mismatch" >&2
			echo "  wanted ${digest}" >&2
			echo "  got    ${have}" >&2
			echo "  file   ${file}" >&2
			exit 1
		fi
		echo "    ${name} ${version} sha256 ok"

		# ONE FILE, AND IT IS THE ONE THE LOCK NAMES. An archive that grew a
		# second entry, or renamed the one it has, is a release nobody has
		# looked at, which is a thing to stop for rather than to guess at.
		entries="$(tar -tzf "${file}")"
		count="$(printf "%s\n" "${entries}" | grep -c . || true)"
		if [ "${count}" -ne 1 ]; then
			echo "error: ${name}: the archive holds ${count} entries, expected 1:" >&2
			printf "%s\n" "${entries}" | sed "s/^/  /" >&2
			exit 1
		fi
		if [ "${entries}" != "${member}" ]; then
			echo "error: ${name}: the archive holds \"${entries}\" and the lock names \"${member}\"" >&2
			exit 1
		fi

		out="${bin}/${member}"
		tar --extract --gzip --file "${file}" --directory "${bin}" "${member}"
		chmod 0755 "${out}"
		echo "    ${member}: $(stat -c%s "${out}") bytes, sha256 $(sha256sum "${out}" | cut -d" " -f1)"
		# What it IS, said out loud, because a wrong architecture here is an
		# image that builds and a program that will not run on the device.
		echo "    $(file -b "${out}")"
	done <"${lock}"

	echo "==> tools ready under ${bin}"
'

log "tools are in docker volume ${BUILD_VOLUME} at /build/tools/bin"
log "next: ./mainline/mkp1.sh"

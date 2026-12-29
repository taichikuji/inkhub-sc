#!/usr/bin/env bash
#
# mainline/reader/fetch.sh - fetch the reading engine and its dependencies.
#
# crengine-ng at the commit its 0.9.13 tag points at, plus nine release
# tarballs: eight libraries the engine links, and WordNet 3.1, the dictionary
# database. Round 10 adds thirty single files, the six reading families of four
# faces and a licence each, which are fetched and not unpacked.
# mainline/reader/sources.lock says which, and why each pin is what.
#
# Everything lands in the Docker build volume (libra2-linux-build) under
# /build/reader, never on the host filesystem. Two reasons, the same two
# mainline/fetch.sh gives: a source tree with filenames differing only by case
# would silently lose files on a default macOS APFS volume, and keeping the
# host tree clean is the rule for this repository (sources are pinned and
# fetched, never vendored).
#
# Usage:
#   ./mainline/reader/fetch.sh              fetch (or verify) everything
#   ./mainline/reader/fetch.sh --force      throw the sources away and refetch
#   ./mainline/reader/fetch.sh --status     say what is in the volume
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

lock="${here}/mainline/reader/sources.lock"

force=0
status_only=0

while [ $# -gt 0 ]; do
	case "$1" in
	--force) force=1 ;;
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,23p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

[ -f "${lock}" ] || die "missing ${lock}"

# Validate the whole lock on the host before any container starts. A malformed
# record here is a typo, and the place to say so is the place it was typed.
records=0
git_records=0
font_records=0
font_families=""
font_faces=""
font_licences=""
font_basenames=""
while read -r kind name version digest url; do
	case "${kind}" in '' | \#*) continue ;; esac
	if [ -z "${name}" ] || [ -z "${version}" ] || [ -z "${digest}" ] || [ -z "${url}" ]; then
		die "malformed record in ${lock}: ${kind} ${name} ${version} ${digest} ${url}"
	fi
	case "${kind}" in
	git)
		case "${digest}" in
		[0-9a-f]*) [ "${#digest}" -eq 40 ] || die "${name}: a git pin must be a full 40 character sha1, got '${digest}'" ;;
		*) die "${name}: a git pin must be a full 40 character sha1, got '${digest}'" ;;
		esac
		git_records=$((git_records + 1))
		;;
	tar | font)
		case "${digest}" in
		[0-9a-f]*) [ "${#digest}" -eq 64 ] || die "${name}: a ${kind} pin must be a 64 character sha256, got '${digest}'" ;;
		*) die "${name}: a ${kind} pin must be a 64 character sha256, got '${digest}'" ;;
		esac
		;;
	*) die "unknown record kind '${kind}' in ${lock} (expected git, tar or font)" ;;
	esac
	if [ "${kind}" = "font" ]; then
		font_records=$((font_records + 1))
		base="$(basename "${url}")"
		# A family is a directory on the image, so two records that would
		# land on the same path is one font quietly replacing another.
		case " ${font_basenames} " in
		*" ${name}/${base} "*) die "${name}: two records both install ${base}" ;;
		esac
		font_basenames="${font_basenames} ${name}/${base}"
		case " ${font_families} " in
		*" ${name} "*) : ;;
		*) font_families="${font_families} ${name}" ;;
		esac
		case "${base}" in
		*.ttf | *.otf) font_faces="${font_faces} ${name}" ;;
		*) font_licences="${font_licences} ${name}" ;;
		esac
	fi
	records=$((records + 1))
done <"${lock}"

[ "${records}" -gt 0 ] || die "${lock} has no records"
[ "${git_records}" -eq 1 ] || die "${lock} must pin exactly one git tree, found ${git_records}"

# Every family is four faces and exactly one licence, and the shape is checked
# here rather than at image build time, because a family that is three faces
# and no licence is a typo in this file and the place to say so is the place it
# was typed. Reader round 10; docs/reader/round-10-fonts.md section 2.
if [ "${font_records}" -gt 0 ]; then
	for family in ${font_families}; do
		faces=0
		for f in ${font_faces}; do
			[ "${f}" = "${family}" ] && faces=$((faces + 1))
		done
		licences=0
		for l in ${font_licences}; do
			[ "${l}" = "${family}" ] && licences=$((licences + 1))
		done
		# THE FALLBACK SET IS NOT A FAMILY (round 78): one directory of
		# single-file Noto faces for the scripts no reading face carries,
		# consulted by the engine for missing glyphs and never offered as a
		# choice, so it has as many faces as there are scripts and no
		# italics. It still has exactly one licence.
		if [ "${family}" = fallback ]; then
			[ "${faces}" -ge 1 ] ||
				die "${lock}: the fallback set pins no faces at all"
		else
			[ "${faces}" -eq 4 ] ||
				die "${lock}: family ${family} pins ${faces} faces, and a family is four (regular, italic, bold, bold italic)"
		fi
		[ "${licences}" -eq 1 ] ||
			die "${lock}: family ${family} pins ${licences} licence files, and a family is one, installed beside its faces"
	done
fi

require_docker
require_container_image "${DOCKER_IMAGE}"
docker volume create "${BUILD_VOLUME}" >/dev/null

if [ "${status_only}" -eq 1 ]; then
	docker run --rm --volume "${BUILD_VOLUME}:/build" "${DOCKER_IMAGE}" \
		sh -c 'if [ -d /build/reader/src ]; then
			echo "sources: /build/reader/src"
			ls -1 /build/reader/src | sed "s/^/  /"
			if [ -d /build/reader/src/crengine-ng/.git ]; then
				printf "crengine-ng HEAD: %s\n" \
					"$(git -c safe.directory="*" -C /build/reader/src/crengine-ng rev-parse HEAD)"
			fi
		else
			echo "no reader sources in the volume yet"
		fi
		if [ -d /build/reader/fonts ]; then
			echo "fonts: /build/reader/fonts"
			for d in /build/reader/fonts/*; do
				[ -d "$d" ] || continue
				printf "  %-14s %s files, %s KiB\n" \
					"$(basename "$d")" \
					"$(find "$d" -type f | wc -l | tr -d " ")" \
					"$(du -sk "$d" | cut -f1)"
			done
		else
			echo "no reading faces in the volume yet"
		fi'
	exit 0
fi

log "reading ${lock}: ${records} records, ${font_records} of them font files"

# The lock is read again INSIDE the container, from /repo, so the fetch and the
# verification see the same bytes the host validated. Nothing is passed in by
# value except the flags.
# shellcheck disable=SC2016  # the ${...} here belong to the inner shell
in_container --root --env "READER_FORCE=${force}" -- bash -euo pipefail -c '
	lock=/repo/mainline/reader/sources.lock
	root=/build/reader
	dl="${root}/dl"
	src="${root}/src"
	fonts="${root}/fonts"

	if [ "${READER_FORCE}" = "1" ]; then
		echo "==> removing ${src}, ${dl} and ${fonts} (--force)"
		rm -rf "${src}" "${dl}" "${fonts}"
	fi
	mkdir -p "${dl}" "${src}" "${fonts}"

	while read -r kind name version digest url; do
		case "${kind}" in ""|\#*) continue ;; esac

		if [ "${kind}" = "font" ]; then
			# The download IS the artefact: nothing is unpacked and
			# nothing is built, so it goes straight to where the image
			# build reads it from and is verified there. A cached file
			# whose hash is wrong is refetched once and then fatal.
			dir="${fonts}/${name}"
			file="${dir}/$(basename "${url}")"
			mkdir -p "${dir}"
			if [ -f "${file}" ]; then
				have="$(sha256sum "${file}" | cut -d" " -f1)"
				if [ "${have}" = "${digest}" ]; then
					continue
				fi
				echo "==> ${name}: cached $(basename "${file}") has the wrong hash, refetching"
				rm -f "${file}"
			fi
			echo "==> fetching ${name} ${version} $(basename "${file}")"
			curl --fail --location --silent --show-error \
				--retry 3 --retry-delay 2 --retry-connrefused \
				--output "${file}" "${url}"
			have="$(sha256sum "${file}" | cut -d" " -f1)"
			if [ "${have}" != "${digest}" ]; then
				echo "error: ${name}: sha256 mismatch on $(basename "${file}")" >&2
				echo "  wanted ${digest}" >&2
				echo "  got    ${have}" >&2
				echo "  file   ${file}" >&2
				exit 1
			fi
			continue
		fi

		if [ "${kind}" = "git" ]; then
			dir="${src}/${name}"
			if [ -d "${dir}/.git" ]; then
				have="$(git -c safe.directory="*" -C "${dir}" rev-parse HEAD)"
				if [ "${have}" = "${digest}" ]; then
					echo "==> ${name} ${version} already at ${digest}"
					continue
				fi
				echo "==> ${name} is at ${have}, wanted ${digest}; refetching"
				rm -rf "${dir}"
			fi
			echo "==> fetching ${name} ${version} (${digest})"
			mkdir -p "${dir}"
			git -C "${dir}" init --quiet
			git -C "${dir}" remote add origin "${url}"
			git -C "${dir}" fetch --depth 1 --quiet origin "${digest}"
			git -C "${dir}" checkout --quiet FETCH_HEAD
			got="$(git -c safe.directory="*" -C "${dir}" rev-parse HEAD)"
			if [ "${got}" != "${digest}" ]; then
				echo "error: ${name} checked out ${got}, wanted ${digest}" >&2
				exit 1
			fi
			echo "    HEAD is ${got}"
			continue
		fi

		file="${dl}/$(basename "${url}")"
		if [ -f "${file}" ]; then
			have="$(sha256sum "${file}" | cut -d" " -f1)"
			if [ "${have}" != "${digest}" ]; then
				echo "==> ${name}: cached tarball has the wrong hash, refetching"
				rm -f "${file}"
			fi
		fi
		if [ ! -f "${file}" ]; then
			echo "==> fetching ${name} ${version}"
			# --retry covers a transient 5xx from a download mirror. It is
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

		dir="${src}/${name}"
		stamp="${dir}/.libra2-unpacked"
		if [ "$(cat "${stamp}" 2>/dev/null || true)" = "${digest}" ]; then
			continue
		fi
		rm -rf "${dir}"
		mkdir -p "${dir}"
		# Every one of these tarballs has a single top level directory, so
		# strip it and fail loud if one ever does not.
		tops="$(tar -tf "${file}" | cut -d/ -f1 | sort -u | wc -l)"
		if [ "${tops}" -ne 1 ]; then
			echo "error: ${name}: the tarball has ${tops} top level entries, expected 1" >&2
			exit 1
		fi
		tar --extract --file "${file}" --directory "${dir}" --strip-components=1
		printf "%s\n" "${digest}" >"${stamp}"
		echo "    unpacked to ${dir}"
	done <"${lock}"

	if [ -d "${fonts}" ]; then
		families="$(find "${fonts}" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d " ")"
		files="$(find "${fonts}" -type f | wc -l | tr -d " ")"
		bytes="$(du -sk "${fonts}" | cut -f1)"
		echo "==> ${families} font families, ${files} files, ${bytes} KiB in ${fonts}"
	fi

	echo "==> reader sources ready under ${root}"
'

log "reader sources are in docker volume ${BUILD_VOLUME} at /build/reader"
log "next: ./mainline/build-crengine.sh"

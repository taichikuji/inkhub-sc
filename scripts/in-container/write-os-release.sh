#!/usr/bin/env bash
#
# write-os-release.sh - the file that says what this system is called.
#
# Runs INSIDE the build container, from two callers:
#
#   br2-external/board/kobo/libra2/post-build.sh   the Buildroot rootfs, where
#                                                  there is no build number yet
#   scripts/in-container/build-p1-image.sh         the p1 image, where there is
#
# usage:
#   write-os-release.sh ROOT NAME_FILE VERSION [BUILD_NUMBER]
#
# Buildroot writes /usr/lib/os-release itself (package/skeleton-init-common)
# and points /etc/os-release at it, and what it writes is NAME=Buildroot,
# VERSION=2025.02.6, ID=buildroot. Nothing in this tree read that file until
# fastfetch arrived, and fastfetch's OS module reads exactly it - so an
# unedited image introduces itself as the build system it was made with.
#
# THE NAME COMES FROM THE FILE, NOT FROM HERE. Round 7c put the product name
# in one place, br2-external/board/kobo/libra2/rootfs-overlay/usr/share/
# libra2-linux/os-name, and tests/36-splash.sh fails if any other shipped file
# carries it. That rule is why this script takes a path rather than a string:
# a rename stays one edit.
#
# What it does NOT touch is /etc/libra2-linux-release. That file is the
# launcher's, its LIBRA2_LINUX_* fields are read by name (main.rs), and the
# two files answer different questions: one is "what is this system called",
# the other is "which build of it is this".
set -euo pipefail

die() {
	printf 'write-os-release.sh: error: %s\n' "$*" >&2
	exit 1
}

if [ $# -lt 3 ] || [ $# -gt 4 ]; then
	die "usage: write-os-release.sh ROOT NAME_FILE VERSION [BUILD_NUMBER]"
fi

root="$1"
name_file="$2"
version="$3"
build="${4:-}"

[ -d "${root}" ] || die "no such root directory: ${root}"
[ -f "${name_file}" ] || die "no such name file: ${name_file}"

name="$(tr -d '\r\n' <"${name_file}")"
[ -n "${name}" ] || die "${name_file} is empty, and the product has to be called something"
# os-release is sourced by shells, ours included. A name carrying a quote, a
# dollar, a backtick or a backslash would run as code in the reader rather
# than print as a word.
case "${name}" in
*[\"\$\`\\]*)
	die "the product name contains a character that cannot go in a shell-quoted value: ${name}"
	;;
esac

[ -n "${version}" ] || die "VERSION is empty"

# The build number, if there is one, is part of what the system calls itself:
# "<name> 0.7.0 (build 156)" is what a photograph of the terminal has to be
# able to identify, and the name is the file's, never this script's
# (tests/36-splash.sh sweeps for exactly that). The number is validated rather
# than trusted, because a field that is present and not a number would
# otherwise be printed as one.
suffix=""
if [ -n "${build}" ]; then
	case "${build}" in
	*[!0-9]*) die "BUILD_NUMBER is not a number: ${build}" ;;
	esac
	suffix=" (build ${build})"
fi

# ID is the machine-readable name: lower case, and only the characters
# os-release allows in it (a-z, 0-9, dot, underscore, hyphen).
id="$(printf '%s' "${name}" | tr '[:upper:]' '[:lower:]' | tr -c 'a-z0-9._-' '-')"
id="${id%-}"
[ -n "${id}" ] || die "the product name leaves nothing usable as an ID: ${name}"

out="${root}/usr/lib/os-release"
install -d -m 0755 "${root}/usr/lib"
{
	printf 'NAME="%s"\n' "${name}"
	printf 'ID=%s\n' "${id}"
	printf 'VERSION="%s%s"\n' "${version}" "${suffix}"
	printf 'VERSION_ID="%s"\n' "${version}"
	[ -z "${build}" ] || printf 'BUILD_ID="%s"\n' "${build}"
	printf 'PRETTY_NAME="%s %s%s"\n' "${name}" "${version}" "${suffix}"
	printf 'HOME_URL="https://einkhub.com"\n'
} >"${out}"
chmod 0644 "${out}"

# /etc/os-release is where every reader looks first, and Buildroot ships it as
# a relative symlink into /usr/lib. Repaired rather than assumed: if some
# future package replaces it with a real file, the two would disagree and the
# one that answered would be whichever the reader opened.
etc="${root}/etc/os-release"
if [ ! -L "${etc}" ]; then
	install -d -m 0755 "${root}/etc"
	rm -f "${etc}"
	ln -s ../usr/lib/os-release "${etc}"
fi

printf '==> os-release: %s %s%s\n' "${name}" "${version}" "${suffix}"

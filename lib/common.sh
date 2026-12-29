#!/usr/bin/env bash
#
# lib/common.sh - shared helpers for the libra2-linux host scripts.
# Sourced, never executed. Every function here must work on macOS (bash 3.2,
# BSD userland) and on Linux.

# Names of the Docker objects the build uses. Kept in one place so tests and
# scripts agree.
: "${DOCKER_IMAGE:=libra2-linux-build}"
# Kobo's 2015-era U-Boot and kernel need a period compiler; see
# docker/Dockerfile.vendor for why they get an image of their own.
: "${VENDOR_DOCKER_IMAGE:=libra2-linux-vendor-build}"
: "${VENDOR_VOLUME:=libra2-linux-vendor}"
: "${BUILD_VOLUME:=libra2-linux-build}"
: "${DL_VOLUME:=libra2-linux-dl}"
: "${HELPER_IMAGE:=debian:bookworm-slim}"

log() { printf '==> %s\n' "$*" >&2; }
warn() { printf 'warning: %s\n' "$*" >&2; }

die() {
	printf 'error: %s\n' "$*" >&2
	exit 1
}

# sha256_of FILE - print the lowercase hex SHA-256 of FILE.
sha256_of() {
	if command -v sha256sum >/dev/null 2>&1; then
		sha256sum "$1" | cut -d' ' -f1
	elif command -v shasum >/dev/null 2>&1; then
		shasum -a 256 "$1" | cut -d' ' -f1
	else
		die "no sha256sum or shasum on PATH"
	fi
}

# stat_size FILE - print the size of FILE in bytes.
stat_size() {
	if stat -f%z "$1" >/dev/null 2>&1; then
		stat -f%z "$1"
	else
		stat -c%s "$1"
	fi
}

require_docker() {
	command -v docker >/dev/null 2>&1 ||
		die "docker not found on PATH. Install OrbStack (or Docker Desktop) and retry."
	docker info >/dev/null 2>&1 ||
		die "the docker daemon is not reachable. Start OrbStack and retry."
}

# assert_case_sensitive DIR - fail loud unless DIR lives on a case-sensitive
# filesystem. Unpacking a kernel tree onto a case-insensitive filesystem loses
# files silently, which is far worse than refusing here.
assert_case_sensitive() {
	local dir="$1" a b
	a="${dir}/.libra2-CaseProbe"
	b="${dir}/.libra2-caseprobe"
	rm -f "${a}" "${b}"
	: >"${a}"
	if [ -e "${b}" ]; then
		rm -f "${a}" "${b}"
		die "${dir} is on a case-insensitive filesystem.
A Linux kernel tree contains filenames that differ only by case, so unpacking
there would silently lose files. Use the Docker volume (the default) or point
--extract-to at a case-sensitive volume."
	fi
	rm -f "${a}" "${b}"
}

# repo_root - print the absolute path of the repository root.
repo_root() {
	cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd
}

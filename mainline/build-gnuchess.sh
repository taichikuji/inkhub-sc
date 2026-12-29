#!/usr/bin/env bash
#
# mainline/build-gnuchess.sh - cross-build GNU Chess for the Chess app (41b).
#
# THE PLAYER IS NOT OURS, and that is the house rule rather than an economy:
# docs/apps.md's use-OSS rule asks for a survey before a line is written, and
# the survey for "something that plays chess" comes back with GNU Chess in the
# first line. mainline/gnuchess.lock carries the survey, the pin and the
# licence; this script is the half that turns the pin into a binary.
#
# IT NEEDS THE NETWORK AND THE p1 BUILD MUST NOT, which is why this is a script
# of its own rather than a step inside scripts/in-container/build-p1-image.sh.
# It is scripts/fetch-koreader.sh's arrangement said again for a tarball of
# 800 KB instead of a release of 90 MB: this fetches and builds, the p1 build
# consumes what it finds in out/ and says plainly what is missing when there is
# nothing there.
#
# WHAT IT PRODUCES
#   out/gnuchess/gnuchess          the statically linked armv7 engine
#   out/gnuchess/smallbook.bin     the opening book the release ships
#   out/gnuchess/gnuchess.ini      the engine's own defaults
#   out/gnuchess/COPYING           GPL-3.0 as the release carries it
#   out/gnuchess/PROVENANCE.txt    versions, sizes, build times
#
# The p1 build packs all of them into out/chess.img beside our own binary, so
# the engine ships on the CARD with the app that talks to it and p1 carries not
# one byte of it.
#
# WHY gnueabihf AND NOT musl. The container has Debian's arm-linux-gnueabihf
# toolchain and no musl cross compiler at all, and the answer this tree has
# always given is the one in docker/Dockerfile: link the binary fully static
# and let it stop caring what the rootfs libc is. Every Rust binary in this
# image is built the same way against the same triple, and the p1 rootfs is
# static musl with no dynamic loader, so a static gnueabihf binary and a static
# musl one are the same thing to it: a file that runs.
#
# Usage:
#   ./mainline/build-gnuchess.sh            fetch, verify, cross build
#   ./mainline/build-gnuchess.sh --status   say what has been built
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

lock="${here}/mainline/gnuchess.lock"
out="${here}/out/gnuchess"

status_only=0
while [ $# -gt 0 ]; do
	case "$1" in
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,40p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

[ -f "${lock}" ] || die "missing ${lock}"
record="$(grep -v '^[[:space:]]*#' "${lock}" | grep -v '^[[:space:]]*$' | head -1)"
# shellcheck disable=SC2034  # the name field is read for shape, not used
read -r _name version sha url <<<"${record}"
if [ -z "${version}" ] || [ -z "${sha}" ] || [ -z "${url}" ]; then
	die "mainline/gnuchess.lock has no usable record"
fi

if [ "${status_only}" -eq 1 ]; then
	if [ -f "${out}/PROVENANCE.txt" ]; then
		sed 's/^/  /' "${out}/PROVENANCE.txt"
	else
		log "nothing built yet: no out/gnuchess/PROVENANCE.txt"
	fi
	exit 0
fi

require_docker
require_container_image "${DOCKER_IMAGE}"
mkdir -p "${out}"

# Read into a variable with `read -d ""` rather than `$(cat <<EOS)`, for
# build-reader.sh's reason: macOS ships bash 3.2, whose command substitution
# parser does not skip a here-document body while it looks for the closing
# bracket, so the first unbalanced ")" would end the substitution early.
IFS='' read -r -d '' container_script <<'EOS' || true
set -euo pipefail

version="${GNUCHESS_VERSION}"
sha="${GNUCHESS_SHA256}"
url="${GNUCHESS_URL}"
triple=arm-linux-gnueabihf
work=/build/gnuchess
out=/out/gnuchess

die() {
	printf 'build-gnuchess: error: %s\n' "$*" >&2
	exit 1
}
step() { printf '\n==> %s\n' "$*"; }
now() { date +%s.%N; }
took() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", b - a }'; }

command -v "${triple}-g++" >/dev/null 2>&1 ||
	die "${triple}-g++ is not in this image. Rebuild it: ./build.sh docker"

mkdir -p "${work}" "${out}"

# --- the tarball, pinned ------------------------------------------------------
step "gnuchess ${version}, fetched and verified against the pin"
tar_path="${work}/gnuchess-${version}.tar.gz"
if [ ! -f "${tar_path}" ]; then
	curl --fail --location --silent --show-error --output "${tar_path}.part" "${url}" ||
		die "could not fetch ${url}"
	mv "${tar_path}.part" "${tar_path}"
fi
got="$(sha256sum "${tar_path}" | cut -d' ' -f1)"
[ "${got}" = "${sha}" ] || die "gnuchess-${version}.tar.gz is ${got}, the pin is ${sha}"
echo "    ${got}  matches mainline/gnuchess.lock"

src="${work}/gnuchess-${version}"
rm -rf "${src}"
tar --extract --gzip --file "${tar_path}" --directory "${work}"
[ -d "${src}" ] || die "the tarball did not unpack to gnuchess-${version}"

# --- configure and build ------------------------------------------------------
#
# --without-readline    there is no readline in this image and none on the
#                       device, and nothing types at this engine by hand: it is
#                       spoken to over a pipe by libra2-chess/src/chessengine.rs.
# ac_cv_func_*_0_nonnull  MEASURED RATHER THAN GUESSED, and it is the one
#                       thing this cross build needs that a native one does
#                       not. AC_FUNC_MALLOC runs a program to ask whether
#                       malloc(0) returns a pointer, cannot run one when it is
#                       cross compiling, and assumes the worst: gnulib then
#                       replaces stdlib.h with one that has "#define malloc
#                       rpl_malloc" in it, and libstdc++'s own <cstdlib> fails
#                       to compile on "using ::malloc". glibc's malloc(0) has
#                       returned a pointer since before this device existed, so
#                       the answer is yes and the two lines say so.
# --disable-nls         the engine's messages are parsed by our own code, in
#                       English, and a translated "Illegal move" would be a
#                       protocol we no longer speak. It also takes libintl and
#                       28 catalogues out of a static link.
# -static               the p1 rootfs is static musl with no dynamic loader, so
#                       every binary in this image is linked whole.
# --prefix              the mount point the app image gets, so PKGDATADIR is
#                       where the wrapper actually puts the book.
step "configure and build for ${triple}"
t0="$(now)"
build_log="${work}/build.txt"
(
	cd "${src}"
	./configure \
		--host="${triple}" \
		--build="$(./config.guess)" \
		--prefix=/apps-user/chess \
		--without-readline \
		--disable-nls \
		CXX="${triple}-g++" \
		CC="${triple}-gcc" \
		CXXFLAGS="-O2 -static" \
		CFLAGS="-O2 -static" \
		LDFLAGS="-static" \
		ac_cv_func_malloc_0_nonnull=yes \
		ac_cv_func_realloc_0_nonnull=yes
	make -j"$(nproc)"
) >"${build_log}" 2>&1 || {
	tail -40 "${build_log}" >&2
	die "gnuchess would not build, see above and ${build_log}"
}
build_seconds="$(took "${t0}" "$(now)")"

bin="${src}/src/gnuchess"
[ -f "${bin}" ] || die "the build produced no ${bin}"

desc="$(file -b "${bin}")"
echo "    ${desc}"
case "${desc}" in
*"ELF 32-bit"*ARM*"statically linked"*) : ;;
*) die "gnuchess is not a statically linked 32 bit ARM binary: ${desc}" ;;
esac

# The static link has to CLOSE, exactly as it must for every binary of ours.
undef="$("${triple}-nm" --undefined-only "${bin}" 2>/dev/null |
	awk '$1 != "w" && $2 != "w" { print }' || true)"
[ -z "${undef}" ] || die "gnuchess has undefined symbols, so the static link did not close:
${undef}"
echo "    nm finds no undefined symbol in it"

# AND IT HAS TO ANSWER. qemu-user is in this image for exactly this kind of
# question - one about the built binary rather than about the panel - so the
# engine is asked for a move here, on the bench, rather than first on a device.
step "the engine answers on the bench, under qemu-user"
probe="${work}/probe.txt"
# Wait for protocol readiness and an actual move instead of sending quit on
# a fixed timer. A busy build host can take longer to initialize under qemu.
python3 - "${bin}" "${probe}" <<'PYPROBE'
import os
import re
import selectors
import subprocess
import sys
import time

with open(sys.argv[2], "wb") as log:
    child = subprocess.Popen(["qemu-arm-static", sys.argv[1]],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT)
    selector = selectors.DefaultSelector()
    selector.register(child.stdout, selectors.EVENT_READ)
    pending = b""
    ready = False
    moved = False
    deadline = time.monotonic() + 90
    def send(commands):
        child.stdin.write(commands)
        child.stdin.flush()
    try:
        send(b"xboard\nprotover 2\n")
        while time.monotonic() < deadline and not moved:
            if not selector.select(timeout=min(1, max(0, deadline - time.monotonic()))):
                continue
            chunk = os.read(child.stdout.fileno(), 4096)
            if not chunk:
                break
            log.write(chunk)
            log.flush()
            pending += chunk
            while b"\n" in pending:
                line, pending = pending.split(b"\n", 1)
                if b"Invalid move:" in line or b"Illegal move" in line:
                    raise RuntimeError("GNU Chess rejected a probe command: " + line.decode(errors="replace"))
                if line.strip() == b"feature done=1" and not ready:
                    ready = True
                    send(b"new\ndepth 2\nforce\nusermove e2e4\ngo\n")
                if re.match(rb"^(move|My move is :) *[a-h][1-8][a-h][1-8]", line):
                    moved = True
        if child.poll() is None:
            send(b"quit\n")
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
    finally:
        if child.poll() is None:
            child.kill()
        child.wait()
        selector.close()
PYPROBE
# WHAT THE ANSWER LOOKS LIKE IS MEASURED HERE AND NOWHERE ELSE.
#
# The xboard protocol says an engine answers `go` with "move e7e5". This
# binary, in --xboard mode, prints the move number line and then
# "My move is : e7e5" (src/frontend/engine.cc:323). That is the fact
# libra2-chess/src/chessengine.rs::hear is written against, and this is the probe that
# found it, so the two must keep agreeing: a release that changed the wording
# would fail HERE, on the bench, rather than as a board that never moves.
if grep -qE '^(move|My move is :) *[a-h][1-8][a-h][1-8]' "${probe}"; then
	echo "    it played $(grep -oE '^(move|My move is :) *[a-h][1-8][a-h][1-8][qrbn]?' "${probe}" | head -1)"
else
	tail -20 "${probe}" >&2
	die "the engine did not answer 1. e4 with a move, see above and ${probe}"
fi

# --- publish ------------------------------------------------------------------
step "publishing to /out/gnuchess"
rm -rf "${out}"
mkdir -p "${out}"
cp -f "${bin}" "${out}/gnuchess"
"${triple}-strip" "${out}/gnuchess"
chmod 0755 "${out}/gnuchess"
cp -f "${src}/src/smallbook.bin" "${out}/smallbook.bin"
cp -f "${src}/src/gnuchess.ini" "${out}/gnuchess.ini"
cp -f "${src}/COPYING" "${out}/COPYING"
cp -f "${build_log}" "${out}/build.txt"

size="$(stat -c%s "${out}/gnuchess")"
{
	echo "GNU Chess ${version}, the player the Chess app plays against (round 41b)"
	echo ""
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "upstream:         ${url}"
	echo "sha256:           ${sha}  (mainline/gnuchess.lock)"
	echo "licence:          GPL-3.0-or-later, COPYING beside this file"
	echo "compiler:         $(${triple}-g++ --version | head -1)"
	echo "target:           ${triple}, -static, --without-readline --disable-nls"
	echo "prefix:           /apps-user/chess, which is where the app image mounts"
	echo ""
	echo "gnuchess:         ${size} bytes, stripped"
	echo "  ${desc}"
	echo "smallbook.bin:    $(stat -c%s "${out}/smallbook.bin") bytes of opening book"
	echo ""
	echo "build:            ${build_seconds}s"
	echo "bench probe:      answered 1. e4 under qemu-arm-static"
	echo ""
	echo "NOT FLASHED. Nothing in this repository writes to the device."
} >"${out}/PROVENANCE.txt"

sed 's/^/  /' "${out}/PROVENANCE.txt"

step "done"
echo "  out/gnuchess/gnuchess       the engine the p1 build packs into out/chess.img"
echo "  out/gnuchess/smallbook.bin  its opening book"
EOS

log "building GNU Chess ${version}: fetch, verify, cross build, and one game on the bench"
in_container --root \
	--env "GNUCHESS_VERSION=${version}" \
	--env "GNUCHESS_SHA256=${sha}" \
	--env "GNUCHESS_URL=${url}" \
	-- bash -c "${container_script}"

[ -f "${out}/gnuchess" ] || die "the build produced no out/gnuchess/gnuchess"

log "done: $(stat_size "${out}/gnuchess") bytes of armv7 GNU Chess in out/gnuchess/"
log "  out/gnuchess/PROVENANCE.txt   versions, sizes, build times"
log "  the app image is the p1 build's: ./mainline/mkp1.sh writes out/chess.img"
log "NOT FLASHED. Nothing here writes to the device."

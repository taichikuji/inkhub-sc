#!/usr/bin/env bash
#
# mainline/build-reader.sh - cross-build libra2-reader (reader round 3).
#
# The reader is its own crate since round 50, and its `reader` feature is the
# one the split KEPT: it gates the engine dependency as well as the binary, so
# `cargo test -p libra2-reader` runs the pure half on a machine with no engine
# prefix. This is build-launcher2.sh's shape with three differences and all
# three are load bearing:
#
#   -p libra2-reader      the crate. A build that does not name it does not
#                         build it, which is what the per-app features used to
#                         do inside one package.
#   --features reader     the feature that turns the [[bin]] on at all, and the
#                         engine with it. Without it cargo skips the target,
#                         wants no CRENGINE_PREFIX, and compiles no crengine.
#   CRENGINE_PREFIX       the armv7 staging prefix from reader round 1, which
#                         crengine-sys/build.rs requires and gives no default
#                         for: a default would find the wrong architecture's
#                         archives and the failure would arrive much later as a
#                         page of undefined symbols.
#
# It also runs the crate's own tests for the reader's pure functions first,
# because they cost a second and they are the half of this binary that can be
# wrong on the bench rather than on the glass.
#
# Kept out of build-p1-image.sh for build-launcher2.sh's reason: that script
# must run offline from a clean tree, and a cargo build wants a crate registry.
# This produces the artefact; the p1 build consumes it if it is there and says
# so plainly if it is not, the same shape as the KOReader payload cache.
#
# It needs ./mainline/build-crengine.sh to have run first: the engine, both
# staging prefixes and the test book all come from there.
#
# Usage:
#   ./mainline/build-reader.sh            test, then cross build
#   ./mainline/build-reader.sh --status   say what has been built
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

CARGO_VOLUME="${CARGO_VOLUME:-libra2-cargo}"
out="${here}/out/reader"

status_only=0
while [ $# -gt 0 ]; do
	case "$1" in
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,33p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

require_docker
require_container_image "${DOCKER_IMAGE}"

if [ "${status_only}" -eq 1 ]; then
	if [ -f "${out}/PROVENANCE.txt" ]; then
		sed 's/^/  /' "${out}/PROVENANCE.txt"
	else
		log "nothing built yet: no out/reader/PROVENANCE.txt"
	fi
	exit 0
fi

[ -d "${here}/out/crengine/lib" ] ||
	die "out/crengine is not there. Run ./mainline/build-crengine.sh first: it builds the
engine and both staging prefixes, and this links against the armv7 one."

docker volume create "${CARGO_VOLUME}" >/dev/null
mkdir -p "${out}"

# The container side. /repo, /out and /build are mounted as usual and the cargo
# volume is at /cargo.
#
# Read into a variable with `read -d ""` rather than `$(cat <<EOS)`, for
# build-crengine-rs.sh's reason: macOS ships bash 3.2, whose command
# substitution parser does not skip a here-document body while it looks for the
# closing bracket, so the first unbalanced ")" would end the substitution early.
IFS='' read -r -d '' container_script <<'EOS' || true
set -euo pipefail

crate=/repo/mainline/src/libra2-launcher2
prefix=/build/reader/prefix-target
triple=armv7-unknown-linux-gnueabihf
work=/build/reader/reader-out
out=/out/reader

die() {
	printf 'build-reader: error: %s\n' "$*" >&2
	exit 1
}
step() { printf '\n==> %s\n' "$*"; }
now() { date +%s.%N; }
took() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", b - a }'; }

[ -d "${prefix}/lib" ] || die "no armv7 prefix at ${prefix}. Run ./mainline/build-crengine.sh."
command -v cargo >/dev/null 2>&1 || die "cargo is not in this image. Rebuild it: ./build.sh docker"

export CARGO_HOME=/cargo
export PATH=/usr/local/cargo/bin:${PATH}
# The image's own cargo config carries the armv7 linker and the +crt-static
# flag, and CARGO_HOME moves to the volume, so the config has to come with it.
cp -n /usr/local/cargo/config.toml /cargo/config.toml 2>/dev/null || true
# THE PROFILE. LIBRA2_BENCH=1 is one change on the bench: the `fast` profile
# (release without whole-program optimisation, incremental) and no test step,
# because the proof is deferred until the UI work is done, by ruling. Anything
# kept is built without it, on the release profile.
if [ "${LIBRA2_BENCH:-0}" = 1 ]; then
	profile_flag="--profile fast"
	profile_dir="fast"
else
	profile_flag="--release"
	profile_dir="release"
fi

mkdir -p "${work}"
cd "${crate}"

# --- the pure functions, on the bench ----------------------------------------
#
# No feature and no prefix: libra2-reader/tests/reader-pure.rs pulls in only the reader
# modules that import nothing, so this is the ordinary test run of the crate
# and it proves the tap zones, the refresh cadence, the font pick, the grey
# conversion and the digest before anything is cross built.
#
# -j 2, and it is not a guess. Cargo builds every binary target of a package
# before it runs an integration test, so this compiles the launcher, hittest
# and preview as well as the test itself, and rustc on main.rs with the Slint
# generated code in it is a big process. Four of them at once was measured
# taking the container over its memory and coming back as a bare SIGKILL from
# rustc, which reads like a compiler crash and is not one.
step "the reader's pure functions"
t0="$(now)"
if [ "${LIBRA2_BENCH:-0}" != 1 ] && ! cargo test --offline --locked -j 1 -p libra2-reader >"${work}/cargo-test.txt" 2>&1; then
	tail -30 "${work}/cargo-test.txt" >&2
	die "the reader's own tests failed, see above and ${work}/cargo-test.txt"
fi
test_seconds="$(took "${t0}" "$(now)")"
{ grep -E '^(test result|running)' "${work}/cargo-test.txt" 2>/dev/null || true; } | sed 's/^/    /'
echo "    ${test_seconds}s"

# --- the binary --------------------------------------------------------------
step "libra2-reader, cross built for ${triple}"
export CRENGINE_PREFIX="${prefix}"
t0="$(now)"
cargo build ${profile_flag} --locked -p libra2-reader --features reader --bin libra2-reader --target "${triple}"
build_seconds="$(took "${t0}" "$(now)")"
bin="${crate}/target/${triple}/${profile_dir}/libra2-reader"
[ -f "${bin}" ] || die "cargo produced no binary at ${bin}"

desc="$(file -b "${bin}")"
echo "    ${desc}"
case "${desc}" in
*"ELF 32-bit"*ARM*"statically linked"*) : ;;
*) die "the reader is not a statically linked 32 bit ARM binary: ${desc}" ;;
esac

# The static link has to CLOSE. Weak undefined symbols are the ones a link is
# allowed to leave open. The release profile strips, so this is asked of the
# unstripped object cargo left behind rather than of the copy published.
undef="$(arm-linux-gnueabihf-nm --undefined-only "${bin}" 2>/dev/null |
	awk '$1 != "w" && $2 != "w" { print }' || true)"
[ -z "${undef}" ] || die "the reader has undefined symbols, so the static link did not close:
${undef}"
echo "    nm finds no undefined symbol in it"

# --- publish -----------------------------------------------------------------
step "publishing to /out/reader"
rm -rf "${out}"
mkdir -p "${out}"
cp -f "${bin}" "${out}/libra2-reader"
chmod 0755 "${out}/libra2-reader"
cp -f "${work}/cargo-test.txt" "${out}/cargo-test.txt"

size="$(stat -c%s "${out}/libra2-reader")"
tests_run="$(awk '/^test result:/ { n += $4 } END { print n + 0 }' "${work}/cargo-test.txt")"

{
	echo "libra2-reader, the first reader that draws on the panel (reader round 3)"
	echo ""
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "rustc:            $(rustc --version)"
	echo "cargo:            $(cargo --version)"
	echo "target:           ${triple}, +crt-static, linked with arm-linux-gnueabihf-gcc"
	echo "features:         reader (the launcher's own build names none)"
	echo "engine prefix:    ${prefix}"
	echo ""
	echo "libra2-reader:    ${size} bytes, stripped by the release profile"
	echo "  ${desc}"
	echo ""
	echo "pure tests:       ${tests_run} passed, ${test_seconds}s"
	echo "cross build:      ${build_seconds}s"
	echo ""
	echo "NOT FLASHED. Nothing in this repository writes to the device."
} >"${out}/PROVENANCE.txt"

sed 's/^/  /' "${out}/PROVENANCE.txt"

step "done"
echo "  out/reader/libra2-reader   the binary the p1 build installs into /apps/reader/"
echo "  out/reader/cargo-test.txt  the pure test run"
EOS

log "building libra2-reader: the pure tests, then the armv7 binary"
in_container --root --mount "${CARGO_VOLUME}:/cargo" --env "LIBRA2_BENCH=${LIBRA2_BENCH:-0}" -- bash -c "${container_script}"

[ -f "${out}/libra2-reader" ] || die "the build produced no out/reader/libra2-reader"

log "done: $(stat_size "${out}/libra2-reader") bytes of armv7 reader in out/reader/"
log "  out/reader/PROVENANCE.txt   versions, sizes, build times"
log "NOT FLASHED. Nothing here writes to the device."

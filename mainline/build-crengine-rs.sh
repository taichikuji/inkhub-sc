#!/usr/bin/env bash
#
# mainline/build-crengine-rs.sh - the Rust binding over the engine (round 2).
#
# Runs the crengine-rs workspace's tests natively in the build container, then
# cross builds its example for the device's target and runs that under
# qemu-arm-static. The two PGMs have to be identical, byte for byte, and so
# does the one round 1's C test wrote for the same page: that is what proves
# the Rust link is right rather than merely quiet.
#
# Cargo runs in the container and never on the Mac, the same rule
# mainline/build-launcher2.sh keeps, and for the same reason: the toolchain,
# the linker and the archives all live in the image and the volumes.
#
# It needs ./mainline/build-crengine.sh to have run first, because the engine
# and both staging prefixes come from there. Nothing here fetches anything and
# nothing here touches a device.
#
# Usage:
#   ./mainline/build-crengine-rs.sh            test, cross build, compare
#   ./mainline/build-crengine-rs.sh --clean    throw the cargo target tree away
#                                              first, for a cold build
#   ./mainline/build-crengine-rs.sh --status   say what has been built
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

CARGO_VOLUME="${CARGO_VOLUME:-libra2-cargo}"

clean=0
status_only=0

while [ $# -gt 0 ]; do
	case "$1" in
	--clean) clean=1 ;;
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,23p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

require_docker
require_container_image "${DOCKER_IMAGE}"
docker volume create "${CARGO_VOLUME}" >/dev/null

if [ "${status_only}" -eq 1 ]; then
	if [ -f "${here}/out/crengine-rs/PROVENANCE.txt" ]; then
		sed 's/^/  /' "${here}/out/crengine-rs/PROVENANCE.txt"
	else
		log "nothing built yet: no out/crengine-rs/PROVENANCE.txt"
	fi
	exit 0
fi

[ -d "${here}/out/crengine/lib" ] ||
	die "out/crengine is not there. Run ./mainline/build-crengine.sh first: it builds the
engine, both staging prefixes and the test book this round's tests read."

if [ "${clean}" -eq 1 ]; then
	log "--clean: removing the cargo target tree in the build volume"
	docker volume create "${BUILD_VOLUME}" >/dev/null
	docker run --rm --env "LIBRA2_AS_ROOT=1" \
		--volume "${BUILD_VOLUME}:/build" "${DOCKER_IMAGE}" \
		sh -c 'rm -rf /build/reader/rs-target /build/reader/rs-out'
fi

# The container side. Everything below runs as root in the build image, with
# /repo, /out and /build mounted as usual and the cargo volume at /cargo.
#
# Read into a variable with `read -d ""` rather than `$(cat <<EOS)`. macOS
# ships bash 3.2, whose command substitution parser does not skip a here
# document body while it looks for the closing bracket, so the first
# unbalanced ")" below (the case patterns) ended the substitution early and the
# host tried to run the rest of the script itself. `read` has no such parse.
# `|| true` because read returns non zero when it stops at end of input, which
# is exactly what it does here.
IFS='' read -r -d '' container_script <<'EOS' || true
set -euo pipefail

root=/build/reader
native="${root}/prefix-native"
target="${root}/prefix-target"
testdir="${root}/test"
work="${root}/rs-out"
ws=/repo/mainline/src/crengine-rs
fonts=/repo/mainline/src/libra2-launcher2/libra2-ui/fonts
out=/out/crengine-rs
triple=armv7-unknown-linux-gnueabihf

die() {
	printf 'build-crengine-rs: error: %s\n' "$*" >&2
	exit 1
}
step() { printf '\n==> %s\n' "$*"; }

# Seconds, with two decimals, so the build times in PROVENANCE are measured
# rather than remembered.
now() { date +%s.%N; }
took() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", b - a }'; }

[ -d "${native}/lib" ] || die "no native prefix at ${native}. Run ./mainline/build-crengine.sh."
[ -d "${target}/lib" ] || die "no armv7 prefix at ${target}. Run ./mainline/build-crengine.sh."
[ -f "${testdir}/book.epub" ] || die "no test book at ${testdir}/book.epub. Run ./mainline/build-crengine.sh."
[ -f "${testdir}/page1.pgm" ] || die "no page1.pgm from the C test at ${testdir}. Run ./mainline/build-crengine.sh."
[ -d "${fonts}" ] || die "no fonts at ${fonts}"
command -v cargo >/dev/null 2>&1 || die "cargo is not in this image. Rebuild it: ./build.sh docker"
command -v qemu-arm-static >/dev/null 2>&1 || die "qemu-arm-static is not in this image"

export CARGO_HOME=/cargo
export PATH=/usr/local/cargo/bin:${PATH}
export CARGO_TARGET_DIR="${root}/rs-target"
# The image's own cargo config carries the armv7 linker and the +crt-static
# flag. CARGO_HOME moves to the volume so the target tree and any registry
# state survive between runs, so the config has to come with it.
cp -n /usr/local/cargo/config.toml /cargo/config.toml 2>/dev/null || true

# The fixtures the crate's tests read: the same book, fonts and report the C
# test used. They fail loud rather than skipping if any of it is missing.
export CRE_FONT_DIR="${fonts}"
export CRENGINE_TEST_DIR="${testdir}"

mkdir -p "${work}"
cd "${ws}"

# --- the tests, natively -----------------------------------------------------

step "cargo test, against the native prefix"
export CRENGINE_PREFIX="${native}"
t0="$(now)"
if ! cargo test --offline --locked --workspace -- --nocapture >"${work}/cargo-test.txt" 2>&1; then
	tail -40 "${work}/cargo-test.txt" >&2
	die "cargo test failed, see the tail above and ${work}/cargo-test.txt"
fi
test_seconds="$(took "${t0}" "$(now)")"
grep -E '^(test result|running|leak-)' "${work}/cargo-test.txt" | sed 's/^/    /'
echo "    ${test_seconds}s"

# --- the example, natively ---------------------------------------------------

step "cre-dump, natively"
t0="$(now)"
cargo build --offline --locked --release -p crengine --example cre-dump
native_build_seconds="$(took "${t0}" "$(now)")"
native_bin="${CARGO_TARGET_DIR}/release/examples/cre-dump"
[ -x "${native_bin}" ] || die "cargo produced no native example at ${native_bin}"
"${native_bin}" "${testdir}/book.epub" 1 "${work}/page1-native.pgm" | sed 's/^/    /'

# --- the example, cross built ------------------------------------------------

step "cre-dump, cross built for ${triple}"
export CRENGINE_PREFIX="${target}"
t0="$(now)"
cargo build --offline --locked --release --target "${triple}" -p crengine --example cre-dump
cross_build_seconds="$(took "${t0}" "$(now)")"
arm_bin="${CARGO_TARGET_DIR}/${triple}/release/examples/cre-dump"
[ -x "${arm_bin}" ] || die "cargo produced no armv7 example at ${arm_bin}"

arm_desc="$(file -b "${arm_bin}")"
echo "    ${arm_desc}"
case "${arm_desc}" in
*"ELF 32-bit"*ARM*"statically linked"*) : ;;
*) die "the cross built example is not a statically linked 32 bit ARM binary: ${arm_desc}" ;;
esac

# The static link has to CLOSE, which is the question round 1 asked of its own
# binary and the one that matters again now that rustc is doing the linking.
# Weak undefined symbols are the ones a link is allowed to leave open.
undef="$(arm-linux-gnueabihf-nm --undefined-only "${arm_bin}" 2>/dev/null |
	awk '$1 != "w" && $2 != "w" { print }' || true)"
[ -z "${undef}" ] || die "the armv7 example has undefined symbols, so the static link did not close:
${undef}"
echo "    nm finds no undefined symbol in it"

step "the same example under qemu-arm-static"
qemu-arm-static "${arm_bin}" "${testdir}/book.epub" 1 "${work}/page1-armv7.pgm" | sed 's/^/    /'

# --- the acceptance ----------------------------------------------------------
#
# Three renders of the same page: C, Rust on the bench, Rust on armv7. All
# three have to be the same bytes. The first comparison says the binding
# typesets what the engine typesets; the second says the armv7 link is not
# merely quiet.
step "the pages have to be identical"
cmp "${work}/page1-native.pgm" "${work}/page1-armv7.pgm" ||
	die "the native and armv7 PGMs differ, so the cross build is not the same program"
echo "    native Rust == armv7 Rust"
cmp "${work}/page1-native.pgm" "${testdir}/page1.pgm" ||
	die "the Rust PGM differs from the one round 1's C test wrote for the same page"
echo "    and both == the C test's page1.pgm"

# --- publish -----------------------------------------------------------------

step "publishing to /out/crengine-rs"
rm -rf "${out}"
mkdir -p "${out}/bin" "${out}/test"

# Left UNSTRIPPED on purpose, the same reason round 1 publishes its test
# binary that way: nm on a stripped static binary says "no symbols" and exits
# 0, which would make the assertion in tests/89b-crengine-rs.sh pass by saying
# nothing. The stripped size is measured on a copy.
cp -f "${arm_bin}" "${out}/bin/cre-dump"
cp -f "${work}/page1-native.pgm" "${out}/test/page1-native.pgm"
cp -f "${work}/page1-armv7.pgm" "${out}/test/page1-armv7.pgm"
cp -f "${work}/cargo-test.txt" "${out}/cargo-test.txt"

unstripped="$(stat -c%s "${out}/bin/cre-dump")"
cp -f "${out}/bin/cre-dump" "${work}/strip-probe"
arm-linux-gnueabihf-strip --strip-all "${work}/strip-probe"
stripped="$(stat -c%s "${work}/strip-probe")"
rm -f "${work}/strip-probe"

tests_run="$(awk '/^test result:/ { n += $4 } END { print n + 0 }' "${work}/cargo-test.txt")"

{
	echo "crengine-rs, the Rust binding over the crengine-ng shim (reader round 2)"
	echo ""
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "rustc:            $(rustc --version)"
	echo "cargo:            $(cargo --version)"
	echo "target:           ${triple}, +crt-static, linked with arm-linux-gnueabihf-gcc"
	echo "native prefix:    ${native}"
	echo "armv7 prefix:     ${target}"
	echo ""
	echo "cargo test:       ${tests_run} passed, ${test_seconds}s"
	echo "native example:   ${native_build_seconds}s"
	echo "armv7 example:    ${cross_build_seconds}s"
	echo "  Warm figures: the archives are prebuilt and the workspace has no"
	echo "  dependencies, so a rebuild is this crate and the link, nothing else."
	echo ""
	echo "bin/cre-dump:     ${unstripped} bytes, ${stripped} stripped"
	echo "  ${arm_desc}"
	echo ""
	echo "the acceptance:   page 1 of the test book renders to the same bytes from"
	echo "                  the C test, from the native Rust example, and from the"
	echo "                  armv7 Rust example under qemu-arm-static."
	echo ""
	echo "NOT FLASHED. Nothing in this repository writes to the device."
} >"${out}/PROVENANCE.txt"

sed 's/^/  /' "${out}/PROVENANCE.txt"

step "done"
echo "  out/crengine-rs/bin/cre-dump   the cross built example, unstripped"
echo "  out/crengine-rs/test/*.pgm     the native and armv7 renders of page 1"
echo "  out/crengine-rs/cargo-test.txt the whole test run"
EOS

log "building crengine-rs: cargo test natively, then the example for armv7"
in_container --root --mount "${CARGO_VOLUME}:/cargo" -- bash -c "${container_script}"

[ -f "${here}/out/crengine-rs/bin/cre-dump" ] ||
	die "the build produced no out/crengine-rs/bin/cre-dump"

log "done: $(stat_size "${here}/out/crengine-rs/bin/cre-dump") bytes of armv7 example in out/crengine-rs/"
log "  out/crengine-rs/PROVENANCE.txt   versions, sizes, build times"
log "NOT FLASHED. Nothing here writes to the device."

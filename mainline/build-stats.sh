#!/usr/bin/env bash
#
# mainline/build-stats.sh - cross-build libra2-stats (round 63).
#
# The Reading stats app: the reader's own record on two pages of its own,
# ruled on 7 September 2026 ("we need a separate stats app feeding the widget,
# not each book's individual reading stats page"). It is build-notes.sh's
# shape, because it is the same kind of thing: a card app that is its own
# workspace member, built by `cargo -p libra2-stats` and packed into an image
# of its own by the p1 build.
#
# It brings in NO dependency of its own. Everything it draws comes out of
# libra2-ui - libra2-ui/src/fb.rs for the panel, input.rs for the touch,
# orient.rs for the turn, strip.rs for the status bar of round 48, and
# recents.rs and stats.rs for the reading records themselves. Those last two
# are the point: the launcher's Reading stats card and this app's two pages are
# ONE reading of what a `.home` and a `.read` mean, and a second would be how
# the card and the app come to disagree about what somebody has read.
#
# It runs the crate's own tests before it cross builds anything, because they
# cost a second and they are the half of this binary that can be wrong on the
# bench rather than on the glass. On a statistics app that half is ALL the
# arithmetic: the three device figures, the week's fractions, the rows' order,
# what a row says when the record cannot say the time, and round 63's flow rule
# with the pager's reserved row in it.
#
# WHERE THE APP IMAGE COMES FROM, because it is NOT this script.
# ./mainline/mkp1.sh runs scripts/in-container/build-p1-image.sh, which is the
# one place in this tree that packs a card app: it assembles
# mainline/apps/stats/ with the binary this script produced, writes the image's
# own app-version, packs an ext4 image into out/stats.img and records one tab
# separated "# Card app" line in out/p1-manifest.txt. That line is what
# tools/release.sh reads to fill the release manifest's `apps_offered` key, so
# Reading stats reaches the Add apps page without one word being added to
# tools/release.sh: the offer list is derived from the build's own manifest and
# never typed in.
#
# Kept out of build-p1-image.sh for build-launcher2.sh's reason: that script
# must run offline from a clean tree, and a cargo build wants a crate registry.
#
# Usage:
#   ./mainline/build-stats.sh            test, then cross build
#   ./mainline/build-stats.sh --status   say what has been built
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

CARGO_VOLUME="${CARGO_VOLUME:-libra2-cargo}"
out="${here}/out/stats"

status_only=0
while [ $# -gt 0 ]; do
	case "$1" in
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,45p' "${BASH_SOURCE[0]}"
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
		log "nothing built yet: no out/stats/PROVENANCE.txt"
	fi
	exit 0
fi

docker volume create "${CARGO_VOLUME}" >/dev/null
mkdir -p "${out}"

# The container side. /repo, /out and /build are mounted as usual and the cargo
# volume is at /cargo.
#
# Read into a variable with `read -d ""` rather than `$(cat <<EOS)`, for
# build-reader.sh's reason: macOS ships bash 3.2, whose command substitution
# parser does not skip a here-document body while it looks for the closing
# bracket, so the first unbalanced ")" would end the substitution early.
IFS='' read -r -d '' container_script <<'EOS' || true
set -euo pipefail

crate=/repo/mainline/src/libra2-launcher2
triple=armv7-unknown-linux-gnueabihf
work=/build/stats/stats-out
out=/out/stats

die() {
	printf 'build-stats: error: %s\n' "$*" >&2
	exit 1
}
step() { printf '\n==> %s\n' "$*"; }
now() { date +%s.%N; }
took() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", b - a }'; }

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
# libra2-stats/src/statsmodel.rs is the whole of this app that is not a
# drawing: the three device figures out of reader.conf, the week's seven
# fractions and their weekday initials, one rich row a book with round 47's two
# fallbacks in it, and round 63's flow rule - which is where the pager's
# reserved row lives, and the one piece of arithmetic in this app that a
# photograph would be a poor way to check.
#
# -j 1, which is the whole workspace's rule since 6 September 2026: cargo
# builds every binary target of a package before it runs a test, and rustc on
# main.rs with the Slint generated code in it is a big process.
step "the figures, the week, the rows and the flow rule"
t0="$(now)"
if [ "${LIBRA2_BENCH:-0}" != 1 ] && ! cargo test --offline --locked -j 1 -p libra2-stats \
		>"${work}/cargo-test.txt" 2>&1; then
	tail -30 "${work}/cargo-test.txt" >&2
	die "the stats tests failed, see above and ${work}/cargo-test.txt"
fi
test_seconds="$(took "${t0}" "$(now)")"
{ grep -E '^(test result|running)' "${work}/cargo-test.txt" 2>/dev/null || true; } | sed 's/^/    /'
echo "    ${test_seconds}s"

# --- the binary --------------------------------------------------------------
step "libra2-stats, cross built for ${triple}"
t0="$(now)"
cargo build ${profile_flag} --locked -p libra2-stats --bin libra2-stats --target "${triple}"
build_seconds="$(took "${t0}" "$(now)")"
bin="${crate}/target/${triple}/${profile_dir}/libra2-stats"
[ -f "${bin}" ] || die "cargo produced no binary at ${bin}"

desc="$(file -b "${bin}")"
echo "    ${desc}"
case "${desc}" in
*"ELF 32-bit"*ARM*"statically linked"*) : ;;
*) die "libra2-stats is not a statically linked 32 bit ARM binary: ${desc}" ;;
esac

# The static link has to CLOSE. Weak undefined symbols are the ones a link is
# allowed to leave open. The release profile strips, so this is asked of the
# unstripped object cargo left behind rather than of the copy published.
undef="$(arm-linux-gnueabihf-nm --undefined-only "${bin}" 2>/dev/null |
	awk '$1 != "w" && $2 != "w" { print }' || true)"
[ -z "${undef}" ] || die "libra2-stats has undefined symbols, so the static link did not close:
${undef}"
echo "    nm finds no undefined symbol in it"

# --- publish -----------------------------------------------------------------
step "publishing to /out/stats"
rm -rf "${out}"
mkdir -p "${out}"
cp -f "${bin}" "${out}/libra2-stats"
chmod 0755 "${out}/libra2-stats"
cp -f "${work}/cargo-test.txt" "${out}/cargo-test.txt" 2>/dev/null || true

size="$(stat -c%s "${out}/libra2-stats")"
tests_run="$(awk '/^test result:/ { n += $4 } END { print n + 0 }' "${work}/cargo-test.txt" 2>/dev/null || echo 0)"

{
	echo "libra2-stats, the reading record on two pages of its own (round 63)"
	echo ""
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "rustc:            $(rustc --version)"
	echo "cargo:            $(cargo --version)"
	echo "target:           ${triple}, +crt-static, linked with arm-linux-gnueabihf-gcc"
	echo ""
	echo "libra2-stats:     ${size} bytes, stripped by the release profile"
	echo "  ${desc}"
	echo ""
	echo "pure tests:       ${tests_run} passed, ${test_seconds}s"
	echo "cross build:      ${build_seconds}s"
	echo ""
	echo "READ ONLY. This app opens no file for writing; the reader owns these"
	echo "records and this app draws them."
	echo "NOT FLASHED. Nothing in this repository writes to the device."
} >"${out}/PROVENANCE.txt"

sed 's/^/  /' "${out}/PROVENANCE.txt"

step "done"
echo "  out/stats/libra2-stats     the binary the p1 build packs into out/stats.img"
echo "  out/stats/cargo-test.txt   the test run"
EOS

log "building libra2-stats: the pure tests, then the armv7 binary"
in_container --root --mount "${CARGO_VOLUME}:/cargo" --env "LIBRA2_BENCH=${LIBRA2_BENCH:-0}" -- bash -c "${container_script}"

[ -f "${out}/libra2-stats" ] || die "the build produced no out/stats/libra2-stats"

log "done: $(stat_size "${out}/libra2-stats") bytes of armv7 Reading stats in out/stats/"
log "  out/stats/PROVENANCE.txt   versions, sizes, build times"
log "  the app image is the p1 build's: ./mainline/mkp1.sh writes out/stats.img"
log "NOT FLASHED. Nothing here writes to the device."

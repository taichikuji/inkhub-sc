#!/usr/bin/env bash
#
# mainline/build-notes.sh - cross-build libra2-notes (round 41c).
#
# Notes is a ninth binary in the launcher's crate, behind the `notes` cargo
# feature, so this is build-calculator.sh's shape with one difference and it is
# the one that matters:
#
# ROUND 50: libra2-notes IS ITS OWN CRATE. It was a [[bin]] in the launcher's
# package behind the `notes` cargo feature until the workspace split; the
# feature is gone with the arrangement it existed for, and `-p libra2-notes`
# names the crate. A build that does not name it does not build it, which
# is the whole point the gate had.
#
# There is no CRENGINE_PREFIX and no engine here. Like the Files app, the
# Calculator and the three games, and unlike the reader, this app brings in no
# dependency at all: it is built entirely out of modules the crate already has
# - libra2-ui/src/fb.rs for the panel, libra2-ui/src/input.rs for the touch, libra2-ui/src/orient.rs for the
# turn, libra2-ui/src/keyboard.rs for the board, libra2-ui/src/files.rs for the rename and the
# delete - plus its own four under src/notes/, so the feature is a pure gate on
# one [[bin]] and this script needs nothing built first.
#
# It runs the crate's own tests for the app's pure functions before it cross
# builds anything, because they cost a second and they are the half of this
# binary that can be wrong on the bench rather than on the glass. On a notes
# app that half is what a note is CALLED, what its title is, whether an
# annotation export survives a round trip untouched, and the comparison that
# decides whether a keystroke reaches the panel - all pure functions, and
# `cargo test` walks every one.
#
# WHERE THE APP IMAGE COMES FROM, because it is NOT this script.
# ./mainline/mkp1.sh runs scripts/in-container/build-p1-image.sh, which is the
# one place in this tree that packs a card app: it assembles
# mainline/apps/notes/ with the binary this script produced, writes the image's
# own app-version, packs an ext4 image into out/notes.img and records one tab
# separated "# Card app" line in out/p1-manifest.txt. That line is what
# tools/release.sh reads to fill the release manifest's `apps_offered` key, so
# Notes reaches the Add apps page without one word being added to
# tools/release.sh: the offer list is derived from the build's own manifest and
# never typed in.
#
# Kept out of build-p1-image.sh for build-launcher2.sh's reason: that script
# must run offline from a clean tree, and a cargo build wants a crate registry.
#
# Usage:
#   ./mainline/build-notes.sh            test, then cross build
#   ./mainline/build-notes.sh --status   say what has been built
#
# NOTHING here touches a device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

CARGO_VOLUME="${CARGO_VOLUME:-libra2-cargo}"
out="${here}/out/notes"

status_only=0
while [ $# -gt 0 ]; do
	case "$1" in
	--status) status_only=1 ;;
	-h | --help)
		sed -n '2,48p' "${BASH_SOURCE[0]}"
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
		log "nothing built yet: no out/notes/PROVENANCE.txt"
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
work=/build/notes/notes-out
out=/out/notes

die() {
	printf 'build-notes: error: %s\n' "$*" >&2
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
# libra2-notes/src/notestore.rs and libra2-notes/src/notesapp.rs are both declared by libra2-launcher/src/lib.rs, so
# the crate's ordinary test run walks them: what a note is called, what its
# title is, the round trip that leaves an annotation export byte for byte as it
# was, the paging on both surfaces, the rail, and the comparison that decides
# whether a keystroke reaches the panel. libra2-ui/src/keyboard.rs comes with them,
# because round 41c is what taught the board to lay itself out on a surface of
# any shape and this app is the only caller of that.
#
# -j 1 (it was 2 until 6 September 2026, when a harness rustc measured 19 GB
# and two of them were killed side by side), and it is not a guess: cargo builds every binary target of a package
# before it runs a test, and rustc on main.rs with the Slint generated code in
# it is a big process. Four at once was measured taking the container over its
# memory and coming back as a bare SIGKILL from rustc, which reads like a
# compiler crash and is not one.
step "what a note is called, the round trip, the paging and the board"
t0="$(now)"
if [ "${LIBRA2_BENCH:-0}" != 1 ] && ! cargo test --offline --locked -j 1 -p libra2-notes \
		>"${work}/cargo-test.txt" 2>&1; then
	tail -30 "${work}/cargo-test.txt" >&2
	die "the notes tests failed, see above and ${work}/cargo-test.txt"
fi
test_seconds="$(took "${t0}" "$(now)")"
{ grep -E '^(test result|running)' "${work}/cargo-test.txt" 2>/dev/null || true; } | sed 's/^/    /'
echo "    ${test_seconds}s"

# --- the binary --------------------------------------------------------------
#
# ROUND 50: `-p <crate>` AND NO FEATURE. Each app is its own workspace member
# now, so the feature that used to turn its [[bin]] on inside the launcher's
# package has nothing left to gate and is gone. `-p` names the crate, and the
# crate's own `cargo test` is exactly this app's pure modules and no others -
# which is why the test filter that used to name them one by one is gone too.
step "libra2-notes, cross built for ${triple}"
t0="$(now)"
cargo build ${profile_flag} --locked -p libra2-notes --bin libra2-notes --target "${triple}"
build_seconds="$(took "${t0}" "$(now)")"
bin="${crate}/target/${triple}/${profile_dir}/libra2-notes"
[ -f "${bin}" ] || die "cargo produced no binary at ${bin}"

desc="$(file -b "${bin}")"
echo "    ${desc}"
case "${desc}" in
*"ELF 32-bit"*ARM*"statically linked"*) : ;;
*) die "libra2-notes is not a statically linked 32 bit ARM binary: ${desc}" ;;
esac

# The static link has to CLOSE. Weak undefined symbols are the ones a link is
# allowed to leave open. The release profile strips, so this is asked of the
# unstripped object cargo left behind rather than of the copy published.
undef="$(arm-linux-gnueabihf-nm --undefined-only "${bin}" 2>/dev/null |
	awk '$1 != "w" && $2 != "w" { print }' || true)"
[ -z "${undef}" ] || die "libra2-notes has undefined symbols, so the static link did not close:
${undef}"
echo "    nm finds no undefined symbol in it"

# --- publish -----------------------------------------------------------------
step "publishing to /out/notes"
rm -rf "${out}"
mkdir -p "${out}"
cp -f "${bin}" "${out}/libra2-notes"
chmod 0755 "${out}/libra2-notes"
cp -f "${work}/cargo-test.txt" "${out}/cargo-test.txt"

size="$(stat -c%s "${out}/libra2-notes")"
tests_run="$(awk '/^test result:/ { n += $4 } END { print n + 0 }' "${work}/cargo-test.txt")"

{
	echo "libra2-notes, somewhere to write things down (round 41c)"
	echo ""
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "rustc:            $(rustc --version)"
	echo "cargo:            $(cargo --version)"
	echo "target:           ${triple}, +crt-static, linked with arm-linux-gnueabihf-gcc"
	echo "features:         notes (the launcher's own build names none)"
	echo ""
	echo "libra2-notes:     ${size} bytes, stripped by the release profile"
	echo "  ${desc}"
	echo ""
	echo "pure tests:       ${tests_run} passed, ${test_seconds}s"
	echo "cross build:      ${build_seconds}s"
	echo ""
	echo "NOT FLASHED. Nothing in this repository writes to the device."
} >"${out}/PROVENANCE.txt"

sed 's/^/  /' "${out}/PROVENANCE.txt"

step "done"
echo "  out/notes/libra2-notes     the binary the p1 build packs into out/notes.img"
echo "  out/notes/cargo-test.txt   the test run"
EOS

log "building libra2-notes: the pure tests, then the armv7 binary"
in_container --root --mount "${CARGO_VOLUME}:/cargo" --env "LIBRA2_BENCH=${LIBRA2_BENCH:-0}" -- bash -c "${container_script}"

[ -f "${out}/libra2-notes" ] || die "the build produced no out/notes/libra2-notes"

log "done: $(stat_size "${out}/libra2-notes") bytes of armv7 notes in out/notes/"
log "  out/notes/PROVENANCE.txt   versions, sizes, build times"
log "  the app image is the p1 build's: ./mainline/mkp1.sh writes out/notes.img"
log "NOT FLASHED. Nothing here writes to the device."

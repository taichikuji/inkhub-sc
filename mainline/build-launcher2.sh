#!/usr/bin/env bash
#
# mainline/build-launcher2.sh - cross-build the Slint launcher (round 6b).
#
# Kept out of build-p1-image.sh on purpose: that script must run offline from a
# clean tree, and a cargo build wants a crate registry. This produces the
# artefact; the p1 build consumes it if it is there and says so plainly if it
# is not, the same shape as the KOReader payload cache.
#
# Usage: ./mainline/build-launcher2.sh
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
. "${here}/lib/common.sh"
. "${here}/lib/docker.sh"

target=armv7-unknown-linux-gnueabihf
out="${here}/out/launcher2"
mkdir -p "${out}"

# -p libra2-launcher --bin libra2-launcher2, and NOT the whole workspace.
#
# This script exists to produce the one artefact the image installs, and the
# workspace's thirteen other crates are not it: hittest and preview are HOST
# harnesses run on the build machine, the reader has its own script and its own
# feature, and each app has a script of its own. Building all of them for armv7
# was waste, and reader round 4 turned the waste into a failure: the reading
# view is a Slint root of its own, preview includes it, and rustc on that file
# under `lto = true` with `codegen-units = 1` took the container over its
# memory and came back as a bare SIGKILL - which reads like a compiler crash
# and is not one.
#
# ROUND 50: `-p` is what makes that a fact about the command rather than about
# a cargo feature. This build names one crate, so cargo builds one crate.
log "cross-building libra2-launcher2 for ${target}"
docker volume create libra2-cargo >/dev/null
# Through in_container rather than a bare docker run, so this build takes the
# machine-wide build lock and the jobs cap like every other one (6 September
# 2026: two lanes' launcher builds beside each other were killed for memory).
# shellcheck disable=SC2016  # the $PATH inside is for the container's shell
in_container --root --mount libra2-cargo:/cargo --env "LIBRA2_BENCH=${LIBRA2_BENCH:-0}" -- bash -c '
	set -eu
	cd /repo/mainline/src/libra2-launcher2
	export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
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
	cargo build ${profile_flag} --locked -p libra2-launcher --bin libra2-launcher2 --target '"${target}"'
	'

# The same choice on the host side, to find what the container built.
if [ "${LIBRA2_BENCH:-0}" = 1 ]; then profile_dir="fast"; else profile_dir="release"; fi
src="${here}/mainline/src/libra2-launcher2/target/${target}/${profile_dir}/libra2-launcher2"
[ -f "${src}" ] || die "cargo produced no binary at ${src}"
cp -f "${src}" "${out}/libra2-launcher2"
chmod 0755 "${out}/libra2-launcher2"
log "launcher2 ready: $(stat -f%z "${out}/libra2-launcher2" 2>/dev/null || stat -c%s "${out}/libra2-launcher2") bytes -> out/launcher2/"

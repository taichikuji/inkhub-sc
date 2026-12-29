#!/usr/bin/env bash
#
# Runs on the HOST, not in a container, because that is where these scripts run
# and where their bugs live. The rest of the suite runs inside the container and
# so never executes build.sh, mkrootfs.sh, mkimage.sh or fetch-sources.sh at
# all; this covers the argument handling and the Docker plumbing of each.
#
# Written for bash 3.2, which is what macOS ships, and run under "set -u",
# because that combination is what turned an empty array expansion in
# mkimage.sh into a runtime failure that the container-side tests could not see.
set -uo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"

TESTS_PASSED=0
TESTS_FAILED=0
TESTS_SKIPPED=0

pass() {
	TESTS_PASSED=$((TESTS_PASSED + 1))
	printf '    ok    %s\n' "$*"
}
fail() {
	TESTS_FAILED=$((TESTS_FAILED + 1))
	printf '    FAIL  %s\n' "$*"
}
skip() {
	TESTS_SKIPPED=$((TESTS_SKIPPED + 1))
	printf '    SKIP  %s\n' "$*"
}
heading() { printf '\n  %s\n' "$*"; }

heading "every entry point answers --help without erroring"

for s in fetch-sources.sh build.sh mkrootfs.sh mkimage.sh test.sh \
	mainline/fetch.sh mainline/build.sh mainline/phase2.sh \
	mainline/build-rtl8723ds.sh mainline/reader/fetch.sh mainline/build-crengine.sh \
	mainline/build-crengine-rs.sh mainline/build-reader.sh \
	tools/ubootenv.sh tools/arm-experiment.sh; do
	if out="$(bash "${here}/${s}" --help 2>&1)"; then
		if [ -n "${out}" ]; then
			pass "${s} --help"
		else
			fail "${s} --help printed nothing"
		fi
	else
		fail "${s} --help exited non-zero: ${out}"
	fi
done

heading "every entry point rejects an unknown argument"

for s in fetch-sources.sh build.sh mkrootfs.sh mkimage.sh test.sh \
	mainline/fetch.sh mainline/build.sh mainline/phase2.sh \
	mainline/build-rtl8723ds.sh mainline/reader/fetch.sh mainline/build-crengine.sh \
	mainline/build-crengine-rs.sh mainline/build-reader.sh \
	tools/ubootenv.sh tools/arm-experiment.sh; do
	if bash "${here}/${s}" --definitely-not-an-option >/dev/null 2>&1; then
		fail "${s} accepted an unknown argument"
	else
		pass "${s} rejects an unknown argument"
	fi
done

heading "a failed module graft leaves nothing flashable behind"

# The regression this exists for: mkrootfs.sh exited non-zero on a failed
# graft, but left the previous run's out/rootfs.ext4 and a complete
# out/installer/ payload sitting there, checksummed, with a MANIFEST claiming a
# graft that this run had not done. Someone reading the directory rather than
# the exit code would have flashed it.
if ! command -v docker >/dev/null 2>&1 || ! docker info >/dev/null 2>&1; then
	skip "docker is not available, cannot run mkrootfs.sh"
else
	tmp2="$(mktemp -d)"
	stash="$(mktemp -d)"

	# Park any real artefacts; this test is going to destroy what it finds.
	for a in rootfs.ext4 rootfs.ext4.sha256 rootfs-manifest.txt installer; do
		[ -e "${here}/out/${a}" ] && mv "${here}/out/${a}" "${stash}/${a}"
	done

	# Stand in a decoy that looks exactly like a finished, flashable build.
	mkdir -p "${here}/out/installer/tools"
	printf 'decoy image\n' >"${here}/out/rootfs.ext4"
	printf 'decoy  rootfs.ext4\n' >"${here}/out/rootfs.ext4.sha256"
	printf 'grafted 4 modules\n' >"${here}/out/installer/MANIFEST.txt"

	# A card in the exact shape that broke it: /lib/modules present, every
	# version directory empty, no /drivers tree at all.
	if docker run --rm --env LIBRA2_AS_ROOT=1 \
		--volume "${here}:/repo" --volume "${tmp2}:/tmpdir" \
		--volume libra2-linux-build:/build \
		libra2-linux-build /repo/tests/make-synthetic-card.sh \
		/tmpdir/empty.img 2 4.1.15-00868-g58a2758be07 empty >/dev/null 2>&1; then
		pass "built a card with only empty /lib/modules directories"
	else
		fail "could not build the empty-modules card"
	fi

	if bash "${here}/mkrootfs.sh" --modules-from "${tmp2}/empty.img" \
		>"${tmp2}/out.log" 2>&1; then
		fail "mkrootfs.sh SUCCEEDED on a graft that found no modules"
	else
		pass "mkrootfs.sh exits non-zero when the graft finds nothing"
	fi

	if grep -q "no kernel modules were found\|all empty" "${tmp2}/out.log"; then
		pass "it said why"
	else
		fail "it did not explain the failure: $(tail -2 "${tmp2}/out.log")"
	fi

	for a in rootfs.ext4 rootfs.ext4.sha256 installer; do
		if [ -e "${here}/out/${a}" ]; then
			fail "out/${a} survived a failed build and still looks flashable"
		else
			pass "out/${a} was cleared by the failed build"
		fi
	done

	# Put the real artefacts back.
	rm -rf "${here}/out/rootfs.ext4" "${here}/out/rootfs.ext4.sha256" \
		"${here}/out/installer"
	for a in rootfs.ext4 rootfs.ext4.sha256 rootfs-manifest.txt installer; do
		[ -e "${stash}/${a}" ] && mv "${stash}/${a}" "${here}/out/${a}"
	done
	rm -rf "${tmp2}" "${stash}"
fi

heading "mkimage.sh runs both ways round"

if ! command -v docker >/dev/null 2>&1 || ! docker info >/dev/null 2>&1; then
	skip "docker is not available, cannot run mkimage.sh"
elif [ ! -f "${here}/out/rootfs.ext4" ] ||
	[ ! -f "${here}/out/uboot/u-boot.imx" ] ||
	[ ! -f "${here}/out/kernel/zImage" ]; then
	skip "mkimage.sh needs a completed ./build.sh"
else
	tmp="$(mktemp -d)"
	trap 'rm -rf "${tmp}"' EXIT

	# The synthetic donor is built by the same helper the container tests use.
	if docker run --rm --env LIBRA2_AS_ROOT=1 \
		--volume "${here}:/repo" --volume "${tmp}:/tmpdir" \
		--volume libra2-linux-build:/build \
		libra2-linux-build /repo/tests/make-synthetic-card.sh \
		/tmpdir/donor.img 2 >/dev/null 2>&1; then
		pass "built a synthetic donor"
	else
		fail "could not build a synthetic donor"
	fi

	if [ -f "${tmp}/donor.img" ]; then
		if out="$(bash "${here}/mkimage.sh" --donor "${tmp}/donor.img" 2>&1)"; then
			pass "mkimage.sh --donor"
		else
			fail "mkimage.sh --donor failed: $(printf '%s' "${out}" | tail -3)"
		fi
		if [ -f "${here}/out/libra2-linux.img" ]; then
			pass "mkimage.sh --donor produced out/libra2-linux.img"
		else
			fail "mkimage.sh --donor produced no image"
		fi
	fi

	# No donor at all: the other branch of the same argument handling, and the
	# one that has to end up with a different filename.
	if out="$(bash "${here}/mkimage.sh" 2>&1)"; then
		pass "mkimage.sh without a donor"
	else
		fail "mkimage.sh without a donor failed: $(printf '%s' "${out}" | tail -3)"
	fi
	if [ -f "${here}/out/libra2-linux-nodonor.img" ]; then
		pass "a donorless image is named -nodonor"
	else
		fail "a donorless image did not get the -nodonor name"
	fi

	rm -f "${here}/out/libra2-linux.img" "${here}/out/libra2-linux.img.sha256" \
		"${here}/out/libra2-linux-nodonor.img" \
		"${here}/out/libra2-linux-nodonor.img.sha256"
fi

printf '\n  host-entrypoints.sh: %d passed, %d failed, %d skipped\n' \
	"${TESTS_PASSED}" "${TESTS_FAILED}" "${TESTS_SKIPPED}"
[ "${TESTS_FAILED}" -eq 0 ]

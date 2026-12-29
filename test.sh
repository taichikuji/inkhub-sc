#!/usr/bin/env bash
#
# test.sh - the whole suite. No hardware, no device, only Docker.
#
#   ./test.sh              everything
#   ./test.sh --no-loop    skip the loop device stage (no privileged container)
#   ./test.sh --strict     treat skipped tests as failures, including the
#                          mainline kernel build products (./mainline/build.sh)
#
# There is no qemu boot gate: qemu-system-arm cannot emulate the EPDC or this
# board, so booting the image under emulation would prove nothing. What is
# checked instead is that the init scripts parse under the shell that will run
# them, that the image layout matches the offsets read out of Kobo's U-Boot,
# and that the installer refuses everything it is supposed to refuse when
# driven against a synthetic card on a real loop device.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

run_loop=1
strict=0

while [ $# -gt 0 ]; do
	case "$1" in
	--no-loop) run_loop=0 ;;
	--strict) strict=1 ;;
	-h | --help)
		sed -n '2,14p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

require_docker
require_container_image "${DOCKER_IMAGE}"

stage0=0
log "stage 0: the entry points, on the host"
if ! bash "${here}/tests/host-entrypoints.sh"; then
	stage0=1
fi

stage1=0
log "stage 1: static checks and build artefacts"
# LIBRA2_STRICT turns the mainline tests' "not built yet" skips into failures.
# The mainline kernel has its own entry point (./mainline/build.sh) and takes
# tens of minutes, so it is not a prerequisite for a green suite by default.
if ! in_container --root --env "LIBRA2_STRICT=${strict}" -- \
	/repo/scripts/in-container/run-tests.sh '[0-8]*.sh'; then
	stage1=1
fi

stage2=0
if [ "${run_loop}" -eq 1 ]; then
	log "stage 2: installer against a loop device (privileged container)"
	if ! in_container --root --privileged -- \
		/repo/scripts/in-container/run-tests.sh '9*.sh'; then
		stage2=1
	fi
else
	warn "stage 2 skipped (--no-loop): the end to end installer test did not run"
	[ "${strict}" -eq 0 ] || die "--strict and stage 2 was skipped"
fi

if [ "${stage0}" -ne 0 ] || [ "${stage1}" -ne 0 ] || [ "${stage2}" -ne 0 ]; then
	die "tests failed"
fi

log "all tests passed"

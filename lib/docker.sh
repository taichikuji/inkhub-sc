#!/usr/bin/env bash
#
# lib/docker.sh - run a command inside the libra2-linux build container.
# Sourced by build.sh, mkrootfs.sh, mkimage.sh, test.sh and tools/.
#
# Requires lib/common.sh to have been sourced first.

# Mount map, identical for every build step so paths mean the same thing
# everywhere:
#   /repo       the repository checkout (read-write; scripts only write to /out)
#   /out        the repository's out/ directory, on the host filesystem
#   /vendor     unpacked Kobo sources, in a Docker volume (case-sensitive)
#   /vendor-dl  the downloaded tarballs, read-only from the host
#   /build      scratch build trees, in a Docker volume
#   /dl         Buildroot's download cache, in a Docker volume

# container_image_exists [NAME] - true when that build image has been built.
container_image_exists() {
	docker image inspect "${1:-${DOCKER_IMAGE}}" >/dev/null 2>&1
}

require_container_image() {
	docker image inspect "$1" >/dev/null 2>&1 ||
		die "docker image $1 is missing. Run ./build.sh docker first."
}

# in_container [--root] [--privileged] [--tty] [--image NAME] [--env K=V]... -- CMD [ARG...]
in_container() {
	local as_root=0 privileged=0 tty=0
	local image="${DOCKER_IMAGE}"
	local -a envs=()
	local -a extra_mounts=()

	while [ $# -gt 0 ]; do
		case "$1" in
		--mount)
			shift
			[ $# -gt 0 ] || die "in_container: --mount needs SRC:DST[:opts]"
			extra_mounts+=("--volume" "$1")
			shift
			;;
		--root)
			as_root=1
			shift
			;;
		--privileged)
			privileged=1
			shift
			;;
		--tty)
			tty=1
			shift
			;;
		--image)
			shift
			[ $# -gt 0 ] || die "in_container: --image needs a name"
			image="$1"
			shift
			;;
		--env)
			shift
			[ $# -gt 0 ] || die "in_container: --env needs an argument"
			envs+=("--env" "$1")
			shift
			;;
		--)
			shift
			break
			;;
		*) die "in_container: unexpected argument: $1" ;;
		esac
	done
	[ $# -gt 0 ] || die "in_container: no command given"

	require_docker
	require_container_image "${image}"

	local root
	root="$(repo_root)"
	mkdir -p "${root}/out" "${root}/vendor/dl"
	# Isolated packaging can use fresh outputs without overwriting the cache.
	local out_root="${LIBRA2_OUT_DIR:-${root}/out}"
	[ -d "${out_root}" ] || die "output directory does not exist: ${out_root}"
	out_root="$(cd -- "${out_root}" && pwd -P)"

	docker volume create "${VENDOR_VOLUME}" >/dev/null
	docker volume create "${BUILD_VOLUME}" >/dev/null
	docker volume create "${DL_VOLUME}" >/dev/null

	# The launcher's cargo target may be a SYMLINK to a volume that is not

	# inside the repo (it lives on a RAID on the Max since 14 September 2026).

	# Bind that volume at its own path so the symlink resolves inside too.

	local -a cache_mounts=()

	local target_link="${root}/mainline/src/libra2-launcher2/target"

	if [ -L "${target_link}" ]; then

		local cache_dir

		cache_dir="$(dirname "$(readlink "${target_link}")")"

		[ -d "${cache_dir}" ] && cache_mounts=("--volume" "${cache_dir}:${cache_dir}")

	fi


	local -a args=(run --rm --init)
	[ "${tty}" -eq 1 ] && args+=(--interactive --tty)
	[ "${privileged}" -eq 1 ] && args+=(--privileged)
	[ "${as_root}" -eq 1 ] && args+=(--env "LIBRA2_AS_ROOT=1")
	# Every cargo in the container runs at most this many rustc at once. Ten
	# CPUs meant ten rustc on the Slint crate, several GB each, and OrbStack's
	# VM killed them (5 September 2026). The caller's own -j still wins.
	#
	# Four, because ONE CONTAINER RUNS AT A TIME (the lock below): a rustc on
	# this crate reaches 4 GB and the VM has 23.5 GB, so four rustc fit with
	# room for the linker and two lanes of them at three each did not
	# (6 September 2026, both lanes' rustc killed by the OOM killer).
	args+=(--env "CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-1}")
	args+=(--env "CARGO_INCREMENTAL=${CARGO_INCREMENTAL:-1}")
	# ONE, MEASURED: a rustc on this crate's launcher binary is 8.2 GB
	# resident and on either harness binary (hittest, preview) 18.5 to 19 GB,
	# at HEAD, with line-tables-only debuginfo already (round 54's table,
	# 6 September 2026). Two of those do not fit a 20 or 24 GB VM together.
	# Round 50's workspace split is what makes a second job possible again.
	args+=(--env "CARGO_PROFILE_DEV_DEBUG=${CARGO_PROFILE_DEV_DEBUG:-line-tables-only}")

	args+=(
		--volume "${root}:/repo"
		--volume "${out_root}:/out"
		# Empty when the crate target is not a symlink to the RAID, and an
		# empty array expanded under set -u is an unbound variable on this
		# bash (a fresh lane on the Max died on it, 17 September 2026).
		${cache_mounts[@]+"${cache_mounts[@]}"}
		--volume "${root}/vendor/dl:/vendor-dl:ro"
		--volume "${VENDOR_VOLUME}:/vendor"
		--volume "${BUILD_VOLUME}:/build"
		--volume "${DL_VOLUME}:/dl"
		--workdir /repo
	)
	if [ "${#envs[@]}" -gt 0 ]; then
		args+=("${envs[@]}")
	fi
	if [ "${#extra_mounts[@]}" -gt 0 ]; then
		args+=("${extra_mounts[@]}")
	fi
	args+=("${image}")

	# ONE CONTAINER AT A TIME, machine-wide. Two lanes each building the
	# launcher crate beside each other were killed for memory; serialised,
	# each gets the whole VM and four rustc, and the lanes' thinking still
	# overlaps. The lock is a directory holding the taker's pid, so a lock left
	# by a dead process is taken over rather than waited on for ever.
	# LIBRA2_BUILD_LOCK=0 opts a caller out (a quick shell, not a build).
	local lock="${LIBRA2_BUILD_LOCK_DIR:-/tmp/libra2-build.lock}"
	local status=0
	if [ "${LIBRA2_BUILD_LOCK:-1}" != 0 ]; then
		local waited=0
		# A container started by a copy of this file that predates the lock
		# (a worktree not yet rebased) holds no lock, so once the lock is ours
		# a running container of OUR image is waited for as well. Only ours: a
		# machine that also runs services in docker (the Max) would wait for
		# ever on them.
		while :; do
			if mkdir "${lock}" 2>/dev/null; then
				echo "$$" >"${lock}/pid"
			fi
			if [ "$(cat "${lock}/pid" 2>/dev/null)" = "$$" ]; then
				docker ps -q --filter "ancestor=${image}" 2>/dev/null | grep -q . || break
			else
				local holder
				holder="$(cat "${lock}/pid" 2>/dev/null || true)"
				if [ -n "${holder}" ] && ! kill -0 "${holder}" 2>/dev/null; then
					echo "in_container: the build lock's holder (pid ${holder}) is gone, taking the lock" >&2
					rm -rf "${lock}"
					continue
				fi
			fi
			if [ "${waited}" -eq 0 ]; then
				echo "in_container: another container is running, waiting for the build lock" >&2
			fi
			sleep 20
			waited=$((waited + 20))
		done
		[ "${waited}" -gt 0 ] && echo "in_container: took the build lock after ${waited} s" >&2
		docker "${args[@]}" "$@" || status=$?
		rm -rf "${lock}"
		return "${status}"
	fi

	docker "${args[@]}" "$@"
}

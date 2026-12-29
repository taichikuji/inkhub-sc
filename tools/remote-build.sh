#!/bin/bash
# Run a build on another machine that has the same container image, and bring
# its products back.
#
#   tools/remote-build.sh [--host NAME] [--tree DIR] [--jobs N] -- COMMAND [ARG...]
#   tools/remote-build.sh [--host NAME] --forget DIR
#
# The tree (default: this repo) is rsynced to HOST:~/build/<its basename>/ with
# the target and out directories left out, COMMAND runs there from the tree's
# root through the host's own OrbStack docker, and out/ comes back into the
# local out/ (nothing local is deleted). Cargo's target directories stay on
# the Max and may be SYMLINKS there (they live on a RAID volume since 14
# September 2026), so the exclude has no trailing slash: 'target*/' matches
# directories only and the --delete swept the symlink away.
# the host, so the second build is incremental like a local one.
#
# THE HOST'S DISK IS THE BUDGET, NOT ITS MEMORY: a lane's copy is 22 to 30 GB
# once cargo has a target tree in it, and five finished lanes' copies filled
# the Max's 460 GB volume to 497 MB free on 6 September 2026, at which point
# its VM stopped with an I/O error and took the home services with it. So a
# lane's copy is removed when the lane is merged (`--forget DIR`), and one
# lane per machine is the rule.
#
# Why: the Air's VM holds one lane's rustc at a time (lib/docker.sh takes a
# machine-wide lock); the Max is a second machine with its own lock, so two
# lanes build at once again without sharing one memory budget (6 September
# 2026). Seed the host once with the image and the cargo volume:
#   docker save libra2-linux-build:latest | ssh HOST docker load
#   docker run --rm -v libra2-cargo:/cargo alpine tar czf - -C /cargo . \
#     | ssh HOST 'docker volume create libra2-cargo; docker run --rm -i -v libra2-cargo:/cargo alpine tar xzf - -C /cargo'
set -eu

host=max
tree="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
jobs=1
forget=""
while [ $# -gt 0 ]; do
	case "$1" in
	--host) host="$2"; shift 2 ;;
	--forget) forget="$(basename -- "$2")"; shift 2 ;;
	--tree) tree="$(cd -- "$2" && pwd)"; shift 2 ;;
	--jobs) jobs="$2"; shift 2 ;;
	--) shift; break ;;
	*) echo "remote-build: unexpected argument: $1" >&2; exit 2 ;;
	esac
done
if [ -n "${forget}" ]; then
	case "${forget}" in
	""|.|..|/*) echo "remote-build: refusing to forget '${forget}'" >&2; exit 2 ;;
	esac
	echo "remote-build: removing ${host}:~/build/${forget}" >&2
	# These validated paths and options are deliberately supplied by the client.
	# shellcheck disable=SC2029
	ssh "${host}" "rm -rf ~/build/${forget}; df -h /System/Volumes/Data | tail -1"
	exit 0
fi
[ $# -gt 0 ] || { echo "remote-build: no command given after --" >&2; exit 2; }

name="$(basename -- "${tree}")"
remote="build/${name}"
say() { echo "remote-build: $*" >&2; }
# OrbStack's docker is not on a non-login shell's PATH on the host.
# shellcheck disable=SC2016  # the variables are for the host's shell
path='export PATH=$HOME/.orbstack/bin:/Applications/OrbStack.app/Contents/MacOS/xbin:$PATH'

say "syncing ${tree} to ${host}:~/${remote}"
# These validated paths and options are deliberately supplied by the client.
# shellcheck disable=SC2029
ssh "${host}" "mkdir -p ~/${remote}"
rsync -a --delete \
	--exclude 'target*' --exclude '/out/' --exclude '/backups/' \
	--exclude '/.claude/' --exclude '/x' --exclude '/x2' --exclude '/x3' \
	--exclude '/reference/' \
	"${tree}/" "${host}:~/${remote}/"

say "running on ${host}: $*"
status=0
# The command is passed as one quoted string so the host's shell sees it
# exactly as this one would.
printf -v cmd '%q ' "$@"
# These validated paths and options are deliberately supplied by the client.
# shellcheck disable=SC2029
ssh "${host}" "${path}; cd ~/${remote} && CARGO_BUILD_JOBS=${jobs} LIBRA2_BENCH=${LIBRA2_BENCH:-0} ${cmd}" || status=$?

say "bringing out/ back (exit ${status})"
mkdir -p "${tree}/out"
rsync -a "${host}:~/${remote}/out/" "${tree}/out/" || say "out/ did not come back cleanly"
exit "${status}"

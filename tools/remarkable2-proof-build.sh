#!/usr/bin/env bash
# Build the reMarkable 2 display-proof candidates on the Max, in the
# libra2-linux build container, and bring them back to out/remarkable2-proof/.
#
#   tools/remarkable2-proof-build.sh
#
# Needs on the Max (ssh alias max): the container image libra2-linux-build
# and the sources under ~/build/rm2-src: rM2-stuff/ (timower, 4515770) and
# crate/swtcon-0.1.0/ (the crates.io tarball, unpacked). See
# tools/remarkable2-proof/build-in-container.sh for what is built and how it
# is checked (file, qemu-arm-static refusals against a fake sysfs). Nothing
# here talks to the tablet; tools/remarkable2-proof-push.sh copies the
# products there.
set -euo pipefail
cd "$(dirname "$0")/.."
host="${MAX_HOST:-max}"
remote_src='build/rm2-src'
say() { printf 'rm2-proof-build: %s\n' "$*" >&2; }

say "syncing tools/remarkable2-proof to $host:~/$remote_src/proof-src"
ssh -o BatchMode=yes "$host" "mkdir -p ~/$remote_src/proof-src ~/$remote_src/out-proof"
rsync -a --delete tools/remarkable2-proof/ "$host:$remote_src/proof-src/"
# The neutral-frame helper is a startup helper now (the session and the
# recovery unit own it), and the proof still stages it: one source file,
# copied in beside the proof sources rather than duplicated.
rsync -a tools/remarkable2-fb-neutral.c "$host:$remote_src/proof-src/"

say "building on $host (one container at a time, the lock in lib/docker.sh)"
# shellcheck disable=SC2016  # the variables are for the host's shell
ssh -o BatchMode=yes "$host" 'export PATH=$HOME/.orbstack/bin:/Applications/OrbStack.app/Contents/MacOS/xbin:$PATH
set -eu
test -d ~/build/rm2-src/rM2-stuff/libs/swtcon || { echo "missing ~/build/rm2-src/rM2-stuff" >&2; exit 1; }
test -f ~/build/rm2-src/crate/swtcon-0.1.0/Cargo.toml || { echo "missing ~/build/rm2-src/crate/swtcon-0.1.0" >&2; exit 1; }
lock=/tmp/libra2-build.lock
waited=0
while ! mkdir "$lock" 2>/dev/null; do
    holder=$(cat "$lock/pid" 2>/dev/null || true)
    if [ -n "$holder" ] && ! kill -0 "$holder" 2>/dev/null; then rm -rf "$lock"; continue; fi
    [ "$waited" -eq 0 ] && echo "another container is running, waiting for the build lock" >&2
    sleep 20; waited=$((waited + 20))
done
echo $$ > "$lock/pid"
trap "rm -rf $lock" EXIT
docker run --rm --init --memory=12g --memory-swap=12g --env LIBRA2_AS_ROOT=1 \
    --volume "$HOME/build/rm2-src:/rm2" \
    --volume "$HOME/build/rm2-src/proof-src:/proof-src:ro" \
    --volume "$HOME/build/rm2-src/out-proof:/out" \
    libra2-linux-build:latest bash /proof-src/build-in-container.sh'

say "bringing the products back to out/remarkable2-proof/"
mkdir -p out/remarkable2-proof
rsync -a "$host:$remote_src/out-proof/" out/remarkable2-proof/
cat out/remarkable2-proof/FILE.txt
say "done"

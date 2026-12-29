#!/bin/bash
#
# Container entrypoint. Makes the build volumes writable by the unprivileged
# build user and then drops to it, because Buildroot refuses to run as root.
#
# Set LIBRA2_AS_ROOT=1 to stay root - image assembly steps need that so tar
# ownership and device nodes survive.
set -euo pipefail

builder_uid="$(id -u builder)"
builder_gid="$(id -g builder)"

for d in /build /out /dl; do
	mkdir -p "${d}"
	# Bind mounts from macOS are already writable by every uid; chown there is
	# a no-op or fails harmlessly, so only chown when we actually own the dir.
	if [ "$(stat -c%u "${d}")" = "0" ]; then
		chown "${builder_uid}:${builder_gid}" "${d}" 2>/dev/null || true
	fi
done

if [ "${LIBRA2_AS_ROOT:-0}" = "1" ]; then
	exec "$@"
fi

# setpriv changes the uid and nothing else, so without this HOME is still
# root's, and /root is 0700 root-owned. Anything that keeps a per-user cache
# then fails on a directory it cannot even stat. It went unnoticed for as long
# as it did because the tools that care were not in the build: round 8c added
# libglib2, whose meson run asks cmake for a dependency, and cmake reads
# $HOME/.cmake/packages - so the whole rootfs build died with
# "PermissionError: [Errno 13] ... '/root/.cmake/packages/bash-completion'"
# out of a python traceback, several layers away from anything about HOME.
#
# Named here rather than papered over in one build script: every step that runs
# as the builder has been running with an unwritable HOME.
export HOME=/home/builder

exec setpriv --reuid "${builder_uid}" --regid "${builder_gid}" --init-groups \
	--inh-caps=-all -- "$@"

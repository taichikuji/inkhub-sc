#!/usr/bin/env bash
# Copy the reMarkable 2 display-proof candidates to the tablet.
#
#   tools/remarkable2-proof-push.sh [--dry-run]
#
# Source: out/remarkable2-proof/ (tools/remarkable2-proof-build.sh).
# Destination: /home/root/inkhub-dev/proof/ on the tablet, and nothing
# else: the binaries, the device-side supervisor (run-stage.sh), the rails
# list (rails-state.sh) and its recorded expectations (rails.expected and
# rails.thermal.expected), the
# sources' licence files and our two patches, MANIFEST.txt, FILE.txt and
# SHA256SUMS. Ownership root, mode 755 for directories, binaries and the
# two scripts, 644 for the rest; run/ is created empty for the
# supervisor's status, log, lock and starts files (run/ is kept as it
# is; a stale remarkable2-pattern-scalar from the 16 September build is
# removed). Nothing is executed on the device; sha256 is checked on both
# ends. Refuses any model but 2.0, and
# refuses while a supervisor run is in progress there.
# shellcheck disable=SC2029  # remote commands are built here, on purpose
set -euo pipefail
cd "$(dirname "$0")/.."
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
host="${REMARKABLE_HOST:-root@10.11.99.1}"
src=out/remarkable2-proof
dest=/home/root/inkhub-dev/proof
dry=no; [ "${1:-}" = --dry-run ] && dry=yes
opts=(-i "$key" -o BatchMode=yes -o StrictHostKeyChecking=accept-new
      -o ConnectTimeout=10 -o ServerAliveInterval=10 -o ServerAliveCountMax=3)
say() { printf 'rm2-proof-push: %s\n' "$*"; }
dev() { ssh "${opts[@]}" "$host" "$@"; }

for f in qsgepaper-test remarkable2-pattern remarkable2-fb-neutral \
         run-stage.sh rails-state.sh rails.expected rails.thermal.expected SHA256SUMS MANIFEST.txt FILE.txt \
         licences/rM2-stuff-LICENSE.GPL-3.0 licences/swtcon-0.1.0-LICENSE-MIT licences/swtcon-0.1.0-proof.patch \
         licences/qsgepaper-test-proof.patch; do
    test -f "$src/$f" || { say "missing $src/$f; run tools/remarkable2-proof-build.sh"; exit 1; }
done
say "local sums"
(cd "$src" && shasum -a 256 -c SHA256SUMS) | sed 's/^/  /'

for f in run-stage.sh rails-state.sh rails.expected rails.thermal.expected; do
    cmp -s "$src/$f" "tools/remarkable2-proof/$f" || { say "$src/$f differs from tools/remarkable2-proof/$f; rebuild (tools/remarkable2-proof-build.sh) so SHA256SUMS covers the repo's copy"; exit 1; }
done
model=$(dev 'tr -d "\000" </proc/device-tree/model')
[ "$model" = "reMarkable 2.0" ] || { say "expected reMarkable 2.0 at $host, found: $model"; exit 2; }
running=$(dev "cat $dest/run/status 2>/dev/null || true")
case "$running" in
    ""|*phase=done*) ;;
    *) say "a supervisor run is in progress on the device ($running); not replacing files under it"; exit 2 ;;
esac
if [ "$dry" = yes ]; then
    say "dry run: would create $dest and copy the files above; nothing sent"
    exit 0
fi

say "creating $dest and $dest/run (root, 755)"
dev "mkdir -p $dest/licences $dest/run && chmod 755 /home/root/inkhub-dev $dest $dest/licences $dest/run"
say "copying"
# COPYFILE_DISABLE: macOS tar would otherwise add AppleDouble ._ files.
COPYFILE_DISABLE=1 tar -C "$src" --no-xattrs -cf - qsgepaper-test remarkable2-pattern remarkable2-fb-neutral \
    run-stage.sh rails-state.sh rails.expected rails.thermal.expected SHA256SUMS MANIFEST.txt FILE.txt licences \
    | dev "cd $dest && tar -xf - && rm -f ._* licences/._* remarkable2-pattern-scalar && chown -R root:root . && chmod 755 . licences run qsgepaper-test remarkable2-pattern remarkable2-fb-neutral run-stage.sh rails-state.sh && chmod 644 rails.expected rails.thermal.expected SHA256SUMS MANIFEST.txt FILE.txt licences/*"
say "sums on the device"
dev "cd $dest && sha256sum -c SHA256SUMS && ls -la . licences" | sed 's/^/  /'
say "done; nothing was executed on the device"

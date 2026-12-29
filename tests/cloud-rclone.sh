#!/usr/bin/env bash
# Exercise the real ARM release in a container with qemu, or on the Kobo.
set -euo pipefail
bin=${RCLONE_TEST_BINARY:-/out/cloud/rclone}
root=$(mktemp -d /tmp/cloud-proof.XXXXXX)
trap 'rm -rf "$root"' EXIT
run() { if [ -n "${RCLONE_RUNNER:-}" ]; then "$RCLONE_RUNNER" "$bin" "$@"; else "$bin" "$@"; fi; }
run version
mkdir -p "$root/source/Unread" "$root/library/Cloud-test" "$root/library/unrelated" "$root/notes"
printf 'chapter one\n' > "$root/source/Unread/test.epub"
printf 'keep\n' > "$root/library/unrelated/keep.epub"
printf '[test]\ntype = local\n' > "$root/rclone.conf"
run sync --config "$root/rclone.conf" --transfers 1 --checkers 2 --buffer-size 1M --multi-thread-streams 0 --delete-after --exclude '/InkHub notes/**' -- "test:$root/source" "$root/library/Cloud-test"
cmp "$root/source/Unread/test.epub" "$root/library/Cloud-test/Unread/test.epub"
rm "$root/source/Unread/test.epub"
printf 'chapter two\n' > "$root/source/Unread/second.epub"
run sync --config "$root/rclone.conf" --delete-after -- "test:$root/source" "$root/library/Cloud-test"
test ! -e "$root/library/Cloud-test/Unread/test.epub"
test -f "$root/library/Cloud-test/Unread/second.epub"
test -f "$root/library/unrelated/keep.epub"
printf 'my notes\n' > "$root/notes/book.md"
printf 'not a note\n' > "$root/notes/private.conf"
run copy --config "$root/rclone.conf" --include '*.md' -- "$root/notes" "test:$root/source/InkHub notes"
test -f "$root/source/InkHub notes/book.md"
test ! -e "$root/source/InkHub notes/private.conf"
if run sync --config "$root/rclone.conf" --retries 1 -- "test:$root/missing" "$root/library/Cloud-test"; then
    echo 'Missing source unexpectedly succeeded' >&2; exit 1
fi
test -f "$root/library/Cloud-test/Unread/second.epub"
printf '%s\n' 'Real ARM rclone: download, changed/deleted books, isolated destination, notes filtering and missing-source preservation passed.'

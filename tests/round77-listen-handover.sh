#!/usr/bin/env bash
set -eu
source "$(dirname "$0")/lib.sh"
work=$(mktemp -d)
wrapper_pid=
cleanup() {
    [ -z "$wrapper_pid" ] || kill -TERM "$wrapper_pid" 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT
mkdir -p "$work/bin" "$work/app" "$work/run" "$work/data"
# Ignore the wrapper's fixed audiobook directory creation in this host test.
printf '#!/bin/sh\nexit 0\n' > "$work/bin/mkdir"
chmod +x "$work/bin/mkdir"
cat > "$work/app/libra2-listen" <<'PLAYER'
#!/bin/sh
trap 'echo parked > "$LIBRA2_DATA_DIR/parked"' USR1
trap 'echo resumed > "$LIBRA2_DATA_DIR/resumed"' USR2
trap 'exit 7' TERM
echo $$ > "$LIBRA2_DATA_DIR/pid"
echo $$ > "$LIBRA2_RUN_DIR/libra2-nosuspend"
while :; do sleep 0.1; done
PLAYER
chmod +x "$work/app/libra2-listen"
PATH="$work/bin:$PATH" LIBRA2_APP_DIR="$work/app" LIBRA2_RUN_DIR="$work/run" LIBRA2_DATA_DIR="$work/data" \
    sh "$REPO/mainline/apps/listen/libra2-listen-launch.sh" &
wrapper_pid=$!
await_file() {
    for ((i=0; i<50; i++)); do [ ! -f "$1" ] || return 0; sleep 0.1; done
    return 1
}
await_file "$work/data/pid"
kill -USR1 "$wrapper_pid"
if await_file "$work/data/parked"; then pass 'park signal reaches player'; else fail 'park signal reaches player'; fi
kill -USR2 "$wrapper_pid"
if await_file "$work/data/resumed"; then pass 'resume signal reaches player'; else fail 'resume signal reaches player'; fi
if kill -0 "$wrapper_pid"; then pass 'wrapper survives interrupted waits'; else fail 'wrapper survives interrupted waits'; fi
kill -TERM "$(cat "$work/data/pid")"
result=0
wait "$wrapper_pid" || result=$?
wrapper_pid=
assert_eq 'real player exit status survives handshake signals' 7 "$result"
if [ ! -e "$work/run/libra2-nosuspend" ]; then pass 'owned playback hold removed on final exit'; else fail 'owned playback hold removed on final exit'; fi
finish

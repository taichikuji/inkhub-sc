#!/bin/sh
# Run on reMarkable with a staged bin/ and calibre.conf. No discovery is sent.
set -eu
stage=$1
work=$(mktemp -d /home/root/inkhub-dev/calibre-check-XXXXXX)
trap 'rm -rf "$work"' EXIT HUP INT TERM
mkdir -p "$work/bin" "$work/books" "$work/preferences" "$work/cache" "$work/run/calibre"
cp "$stage"/bin/* "$work/bin/"
cp "$stage/calibre.conf" "$work/calibre.conf"
chmod 700 "$work/bin/"*
export INKHUB_REMARKABLE_ROOT="$work"
export LIBRA2_CALIBRE_IFACE=inkhub_no_radio
helper="$work/bin/remarkable-calibre"
"$helper" status > "$work/status"
grep -q 'daemon.*stopped' "$work/status"
if "$helper" start >"$work/out" 2>"$work/err"; then
    echo 'start unexpectedly succeeded without Wi-Fi' >&2; exit 1
fi
grep -q 'Wi-Fi is not connected' "$work/err"
# A pidfile that points at this test shell must never cause it to be killed.
printf '%s\n' "$$" > "$work/run/calibre/calibre.pid"
"$helper" stop
kill -0 "$$"
test ! -e "$work/run/calibre/calibre.pid"
printf '%s\n' 'not-a-pid' > "$work/run/calibre/calibre.pid"
"$helper" status > "$work/status"
test ! -e "$work/run/calibre/calibre.pid"
# Verify the ARM executable starts on stock userspace without opening sockets.
"$work/bin/libra2-calibred" --help >"$work/help" 2>&1 || true
grep -q 'usage: libra2-calibred' "$work/help"
echo 'Calibre wrapper: off status, no-Wi-Fi refusal, stale PID protection and ARM startup passed'

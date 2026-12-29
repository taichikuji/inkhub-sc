#!/bin/sh
# Run on an idle development Kobo. No update, partition or card writes.
# The original framebuffer and launcher are restored even on interruption.
set -eu
phase=$(libra2-update status | awk '$1 == "phase" {print $2}')
[ "$phase" = idle ] || { echo "The updater must be idle." >&2; exit 1; }
STAGE_DIR=$(mktemp -d /tmp/inkhub-screen-preview.XXXXXX)
mkdir "$STAGE_DIR/bin"
cp /usr/bin/libra2-splash "$STAGE_DIR/bin/install-screen"
cp /usr/share/libra2-linux/update-font.pgm "$STAGE_DIR/update-font.pgm"
for fn in install_screen_draw install_screen_start install_screen_stop install_screen_state; do
    eval "$(sed -n "/^${fn}()/,/^}/p" /usr/sbin/libra2-update)"
done
INSTALL_SCREEN_PID=""
launcher=$(pidof libra2-launcher2)
[ -n "$launcher" ]
restore() {
    install_screen_stop
    if [ -f "$STAGE_DIR/original.raw" ]; then
        dd if="$STAGE_DIR/original.raw" of=/dev/fb0 bs=65536 2>/dev/null || true
        /usr/bin/fbink -s >/dev/null 2>&1 || true
    fi
    kill -CONT $launcher 2>/dev/null || true
}
trap restore EXIT
trap 'exit 1' INT TERM
kill -STOP $launcher
dd if=/dev/fb0 of="$STAGE_DIR/original.raw" bs=65536 2>/dev/null
install_screen_start
install_screen_state 35 "Checking the written system"
sleep 7
dd if=/dev/fb0 of=/tmp/inkhub-progress-preview.raw bs=65536 2>/dev/null
echo "Display-only preview captured; restoring the previous screen."

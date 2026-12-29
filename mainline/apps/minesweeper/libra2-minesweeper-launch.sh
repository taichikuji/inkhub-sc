#!/bin/sh
set -eu
app="${LIBRA2_APP_DIR:-$(pwd)}"
cd "$app"
exec "$app/libra2-minesweeper"

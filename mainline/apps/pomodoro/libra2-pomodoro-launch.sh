#!/bin/sh
set -eu
app="${LIBRA2_APP_DIR:-$(pwd)}"
data="${LIBRA2_DATA_DIR:-/mnt/onboard/libra2-linux/pomodoro}"
mkdir -p "$data"
export LIBRA2_DATA_DIR="$data"
cd "$app"
exec ./libra2-pomodoro

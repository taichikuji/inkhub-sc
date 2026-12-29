#!/bin/sh
set -eu
cd -- "$(dirname -- "$0")"
if [ "$(uname -m)" != arm64 ]; then
    printf '%s\n' 'This test installer requires an Apple silicon Mac.'
    exit 1
fi
export PATH="$PWD/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export PYTHONNOUSERSITE=1
unset PYTHONPATH PYTHONHOME
exec "$PWD/python/bin/python3" -I -B "$PWD/tools/remarkable-customer-helper.py" --device "$(cat device)"

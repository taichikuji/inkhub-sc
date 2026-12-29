#!/bin/sh
set -eu
cd -- "$(dirname -- "$0")"
if [ "$(uname -s)" != Linux ]; then
    echo 'Use this installer on Linux.' >&2
    exit 1
fi
if [ "$(id -u)" = 0 ]; then
    echo 'Run the InkHub installer as your normal user, without sudo.' >&2
    exit 1
fi
for dependency in python3 ssh minisign; do
    if ! command -v "$dependency" >/dev/null 2>&1; then
        echo "Missing $dependency. On Ubuntu/Debian install: python3 openssh-client minisign" >&2
        exit 1
    fi
done
python3 -I -B -c 'import sys; sys.exit(0 if sys.version_info >= (3, 11) else "Python 3.11 or later is required.")'
unset PYTHONPATH PYTHONHOME
exec python3 -I -B tools/remarkable-customer-helper.py --device "$(cat device)"

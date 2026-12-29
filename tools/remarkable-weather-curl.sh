#!/bin/sh
# Bound public weather responses and retain certificate and hostname checks.
set -eu
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
exec "$root/bin/curl" --proto '=https' --proto-redir '=https' \
    --max-redirs 5 --max-filesize 1048576 "$@"

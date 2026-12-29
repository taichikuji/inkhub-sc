#!/bin/sh
set -eu
# Powerd's poweroff command takes no arguments; the session expects "off".
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
exec "$root/bin/remarkable-power-request" off

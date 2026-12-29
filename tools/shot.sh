#!/usr/bin/env bash
# Capture the dev unit's screen over USB into a PNG on this machine.
#
#   tools/shot.sh [NAME] [--rotate 0|90|180|270]
#
# Reads /dev/fb0 raw over SSH, converts it with tools/fb2png.py, and writes
# out/shots/<timestamp>-<NAME>.png. Nothing is written on the device.
set -eu
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
name="${1:-shot}"; shift || true
host="${LIBRA2_HOST:-root@192.168.2.2}"
key="${LIBRA2_KEY:-${HOME}/.ssh/libra2_ed25519}"
opts=(-i "${key}" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=20)
out="${here}/out/shots"; mkdir -p "${out}"
stamp="$(date +%Y%m%d-%H%M%S)"
raw="${out}/${stamp}-${name}.raw"
png="${out}/${stamp}-${name}.png"
geom="$(ssh "${opts[@]}" "${host}" 'cat /sys/class/graphics/fb0/virtual_size /sys/class/graphics/fb0/bits_per_pixel /sys/class/graphics/fb0/stride | tr "\n" " "')"
read -r size bpp stride <<<"${geom}"
width="${size%,*}"; height="${size#*,}"
# The geometry expands here on purpose: it was read from the device a line up.
# shellcheck disable=SC2029
ssh "${opts[@]}" "${host}" "dd if=/dev/fb0 bs=${stride} count=${height} 2>/dev/null" >"${raw}"
# The buffer is always the panel's native landscape; the apps draw into it
# turned for the way the device is held, which the orientation daemon
# publishes in /run/libra2-orientation (docs/apps.md section 10). Follow it
# so that the picture reads the way the glass did, unless --rotate says
# otherwise. Absent file: the device has been flat since boot, portrait.
turn=270
orient="$(ssh "${opts[@]}" "${host}" 'cat /run/libra2-orientation 2>/dev/null' || true)"
case "${orient}" in
portrait-left) turn=90 ;;
landscape-buttons-down) turn=0 ;;
landscape-buttons-up) turn=180 ;;
*) turn=270 ;;
esac
# Only a book rotates on this device, and the reader's own lock can hold a
# page against the daemon's word. Its rule (wanted_rotation in the reader):
# a landscape lock is the buttons-down landscape unless the panel was already
# on the other one, a portrait lock the upright portrait likewise. So when a
# reader is running and locked, the lock wins over the file.
lock="$(ssh "${opts[@]}" "${host}" 'pidof libra2-reader >/dev/null 2>&1 && sed -n "s/^rotate=//p" /mnt/onboard/libra2-linux/reader/reader.conf /var/lib/libra2/reader/reader.conf 2>/dev/null | head -n 1' || true)"
case "${lock}:${turn}" in
landscape:90 | landscape:270) turn=0 ;;
portrait:0 | portrait:180) turn=270 ;;
esac
case " $* " in *" --rotate "*) turn="" ;; esac
python3 "${here}/tools/fb2png.py" "${raw}" "${png}" --width "${width}" --height "${height}" --stride "${stride}" --bpp "${bpp}" ${turn:+--rotate "${turn}"} "$@"
[ -n "${orient}${lock}" ] && echo "orientation: ${orient:-none} reader lock: ${lock:-none}"
rm -f "${raw}"
echo "${png}"

#!/bin/sh
# Start this before connecting the powered-off reader. No fastboot writes.
set -eu
case "${1:-}" in system|personal|touch|panel|try) ;; *) exit 2 ;; esac
image=$1.img
test -s "$image"
PATH="$PATH:$HOME/Documents/projects/inkhub-testing/platform-tools"
command -v fastboot >/dev/null || { echo 'No se encuentra fastboot' >&2; exit 1; }
echo 'Kobo Libra 2 E70K10B · NO pulses encendido para entrar en fastboot.'
echo '1. Apaga el Kobo por completo.'
echo '2. Desconecta el cable USB del Kobo.'
echo '3. Mantén pulsado el botón de página superior.'
echo '4. Conecta el USB sin soltar el botón.'
limit=$(fastboot getvar max-download-size 2>&1) || { echo "$limit" >&2; exit 1; }
echo '5. Fastboot detectado. Suelta el botón de página superior.'
printf '%s\n' "$limit" | grep -Eq '(^|[[:space:]])max-download-size:[[:space:]]*0x19000000[[:space:]]*$' ||
    { echo 'Unexpected fastboot limit' >&2; exit 1; }
devices=$(fastboot devices)
serial=$(printf '%s\n' "$devices" | awk 'NF { n++; s=$1 } END { if (n!=1) exit 1; print s }') ||
    { echo 'Expected exactly one fastboot device' >&2; exit 1; }

exec fastboot -s "$serial" boot "$image"

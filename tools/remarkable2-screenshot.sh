#!/usr/bin/env bash
# Take a screenshot of the reMarkable 2's glass over the cable.
#
#   tools/remarkable2-screenshot.sh [NAME] [--host root@10.11.99.1] [--key PATH]
#
# THIS IS AN OPERATOR TOOL AT THE BENCH AND NEVER A BUILD AGENT'S. It runs
# a binary on the tablet (remarkable-session --shot), which is more than a
# build agent may do: the tablet is read-only to an agent, and an agent
# never stops or starts a service and never selects InkHub or stock.
#
# What it does, and the whole of it: asks the running session for a
# picture of its own surface, copies the file back, converts it here, and
# removes the local raw. The session writes exactly one file on the
# tablet, /run/inkhub-startup/shot.pgm, which is tmpfs. Nothing is
# started, nothing is stopped and nothing is selected.
#
# Why a PGM rather than a raw framebuffer: the panel on this board has no
# kernel behind it and /dev/fb0 is the LCDIF's drive buffer in a layout
# that is not the image. The session dumps ITS OWN surface, at the nibble
# the panel is actually driven to, so the file is what the glass was
# shown rather than what the renderer produced: sixteen levels, honestly.
#
# WHAT "WHAT THE GLASS WAS SHOWN" MEANS EXACTLY: the file is the WHOLE
# surface, not the region of the last update. A pixel a child painted and
# never asked to be driven is in the PGM and is not on the glass, so
# after a partial update the file can carry a region the panel has not
# been shown. That is the file being honest about the surface rather than
# a display defect; read an undriven region that way before reporting one.
#
# A shot asked for while the PIN screen is up is accepted by nobody and
# blocks to the client's 35 second reply timeout: `pin::gate` runs its
# own draw-and-poll loop and deliberately pumps nothing, which is correct
# and stays that way. Unlock first.
#
# Why scp rather than `ssh ... dd`: tools/shot.sh, the shape this
# follows, reads a device node on the Kobo, and this reads an ordinary
# file. The tablet carries /usr/bin/scp and /usr/libexec/sftp-server
# (read on the unit, 16 September 2026), so scp works and is the plainer
# thing. The conversion runs here because there is no python3 on the
# tablet.
#
# A still screen is taken at the display owner's quiet-window bound and
# the reply says so; this puts "-torn" in the PNG's name when it does, so
# the operator knows which shots to distrust without having to remember
# what the tablet was doing.
set -eu
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"

name="shot"
host="${REMARKABLE2_HOST:-root@10.11.99.1}"
key="${REMARKABLE2_KEY:-${HOME}/.ssh/libra2_ed25519}"
first=yes
while [ $# -gt 0 ]; do
	case "$1" in
	--host) host="$2"; shift 2 ;;
	--key) key="$2"; shift 2 ;;
	-h|--help) sed -n '2,36p' "$0"; exit 0 ;;
	--*) echo "rm2-screenshot: unexpected argument: $1" >&2; exit 2 ;;
	*)
		[ "$first" = yes ] || { echo "rm2-screenshot: one name only" >&2; exit 2; }
		name="$1"; first=no; shift ;;
	esac
done

opts=(-i "${key}" -o BatchMode=yes -o StrictHostKeyChecking=no
	-o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=20)
remote_pgm=/run/inkhub-startup/shot.pgm
out="${here}/out/shots/rm2"
mkdir -p "${out}"
stamp="$(date +%Y%m%d-%H%M%S)"
raw="${out}/${stamp}-${name}.pgm"

say() { printf 'rm2-screenshot: %s\n' "$*" >&2; }

# The session's own client. It connects to the fixed socket, asks for one
# shot and exits; it opens no panel and reads no input on that path.
answer="$(ssh "${opts[@]}" "${host}" \
	'/home/root/inkhub-dev/bin/remarkable-session --shot' 2>&1)" || {
	say "the session did not answer:"
	printf '%s\n' "${answer}" >&2
	exit 1
}
printf '%s\n' "${answer}"

torn=""
case "${answer}" in
*"outside the quiet window"*) torn="-torn" ;;
esac
png="${out}/${stamp}-${name}${torn}.png"

scp "${opts[@]}" "${host}:${remote_pgm}" "${raw}" >/dev/null
python3 "${here}/tools/fb2png.py" "${raw}" "${png}" --pgm
rm -f "${raw}"
[ -n "${torn}" ] && say "taken outside the quiet window: a claim was held and this frame could be torn"
echo "${png}"

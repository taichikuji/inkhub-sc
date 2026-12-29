#!/bin/sh
# Push freshly built launcher and reader binaries straight onto the unit on
# the cable, no image, no OTA.
#
#   tools/bench-deploy.sh [launcher] [reader] [--no-build]
#
# With no names both are pushed. Each named target is built through its
# mainline script (cargo in the container, minutes not an hour), then copied
# to the device beside the installed binary and moved into place in one shot.
# The launcher and the resident reader are then killed; init respawns
# libra2-session, which starts the new launcher, which starts the new reader.
# The device is left exactly as an image install would have left it, minus
# the build number file, which still names the image underneath. Bench only:
# a ship goes through tools/release.sh.
#
# The root filesystem is ext4 read-write on this device, and /apps lives on
# it, so the copy is a plain file write. Nothing is written to the card.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
host="${LIBRA2_HOST:-root@192.168.2.2}"
opts="-i $key -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=10"

build=yes
want=""
for a in "$@"; do
	case "$a" in
	--no-build) build=no ;;
	launcher | reader) want="$want $a" ;;
	*) echo "bench-deploy: unknown argument $a" >&2; exit 2 ;;
	esac
done
[ -n "$want" ] || want="launcher reader"

say() { printf 'bench-deploy: %s\n' "$*"; }

# A reader opening another book execs /proc/self/exe, so its process name can
# become "exe". pidof misses that resident, even after mv has unlinked the
# running binary. Match the executable's exact installed path instead. The
# optional proc root makes this probe testable with inert symlink fixtures.
# This function is expanded and executed only on the device.
# shellcheck disable=SC2016
reader_processes='
reader_pids() {
    for entry in "${1:-/proc}"/[0-9]*/exe; do
        target="$(readlink "$entry" 2>/dev/null)" || continue
        case "$target" in
        /apps/reader/libra2-reader | "/apps/reader/libra2-reader (deleted)")
            pid="${entry%/exe}"
            pid="${pid##*/}"
            case "$pid" in "" | *[!0-9]*) continue ;; esac
            printf "%s\n" "$pid"
            ;;
        esac
    done
}
'

for t in $want; do
	case "$t" in
	launcher) [ "$build" = yes ] && { say "building the launcher"; "$here/mainline/build-launcher2.sh"; } ;;
	reader) [ "$build" = yes ] && { say "building the reader"; "$here/mainline/build-reader.sh"; } ;;
	esac
done

# ssh reachable before anything is copied.
# shellcheck disable=SC2086
ssh $opts "$host" true || { say "no unit answers at $host"; exit 1; }

for t in $want; do
	case "$t" in
	launcher) src="$here/out/launcher2/libra2-launcher2"; dst=/usr/bin/libra2-launcher2 ;;
	reader) src="$here/out/reader/libra2-reader"; dst=/apps/reader/libra2-reader ;;
	esac
	[ -x "$src" ] || { say "$src is not there"; exit 1; }
	say "copying $(basename "$src") ($(wc -c <"$src" | tr -d ' ') B) to $dst.new"
	# shellcheck disable=SC2086
	scp -O $opts -q "$src" "$host:$dst.new"
	sum="$(md5 -q "$src" 2>/dev/null || md5sum "$src" | cut -d' ' -f1)"
	# shellcheck disable=SC2086
	# shellcheck disable=SC2029
	got="$(ssh $opts "$host" "md5sum $dst.new | cut -d' ' -f1")"
	[ "$sum" = "$got" ] || { say "checksum mismatch on $dst.new"; exit 1; }
done

# One remote shot: move every new binary into place, then restart. mv over a
# running executable is fine on ext4 (the old inode lives until it exits).
moves=""
for t in $want; do
	case "$t" in
	launcher) moves="$moves chmod 755 /usr/bin/libra2-launcher2.new && mv /usr/bin/libra2-launcher2.new /usr/bin/libra2-launcher2 &&" ;;
	reader) moves="$moves chmod 755 /apps/reader/libra2-reader.new && mv /apps/reader/libra2-reader.new /apps/reader/libra2-reader &&" ;;
	esac
done
say "installing and restarting the launcher"
# shellcheck disable=SC2086,SC2029
ssh $opts "$host" "$reader_processes
$moves sync && date >/run/libra2-bench-deploy && (kill \$(reader_pids) 2>/dev/null; kill \$(pidof libra2-launcher2) 2>/dev/null; true)"
sleep 4
# shellcheck disable=SC2086
ssh $opts "$host" "$reader_processes
"'l=$(pidof libra2-launcher2); r=$(reader_pids); echo "launcher pid ${l:-none}, reader pid ${r:-none}"; ls -l /usr/bin/libra2-launcher2 /apps/reader/libra2-reader | awk "{print \$5, \$9}"'

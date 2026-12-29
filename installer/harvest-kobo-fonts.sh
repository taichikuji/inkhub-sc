#!/bin/sh
#
# harvest-kobo-fonts.sh - copy the reading faces off a stock Kobo rootfs onto
# the owner's own card, while the partition they live on is still there.
#
# WHY THIS EXISTS. Round 44 settled that body text is set in the DEVICE's face,
# as stock does, and stock's face is Georgia. Georgia is Microsoft's; Amasis and
# Malabar are Monotype's; Kobo Nickel is Kobo's. This project ships none of
# them and never will, and it ships Gelasio instead, which is Georgia's metric
# clone (docs/reader/round-10-fonts.md).
#
# What every device that came from stock does have is the real files, on its own
# stock partition, and its owner holds the licence for them ON THAT DEVICE.
# Copying them from one partition of the owner's device to another redistributes
# nothing. So the install does that, once, while the stock partition is still
# readable, and after that the fonts are the owner's to keep or delete: they are
# on the FAT partition, in a folder with a README in it saying where they came
# from.
#
# IT HAS TO HAPPEN BEFORE THE FLASH. p1 is written whole by every install route
# this project has, and once it is written the stock partition is gone short of
# a factory restore. That is the same fact `harvest-bt-firmware.sh` exists for,
# and this script has the same two callers for the same reason:
#
#   installer/flash-rootfs.sh          on the device, from a root shell, with
#                                      --from-root pointed at the mounted stock
#                                      partition before stage 2 begins.
#   mainline/phase2/backup/libra2-backup
#                                      the RAM-booted backup pass of a browser
#                                      install, which mounts the stock system
#                                      read only for exactly this kind of work.
#
# NOTHING HERE MAY STOP AN INSTALL. A device with no fonts folder, an unmounted
# card, a partition that will not read: every one of those costs the owner their
# own faces and nothing else, and the release notes say what to do about it,
# which is to drop fonts on the card. The exit status says whether anything was
# taken so the caller can put the right sentence on the glass, and the caller
# ignores a failure.
#
# A FILE ALREADY THERE AT THE SAME SIZE IS LEFT ALONE. An install run twice, or
# a second device's fonts landing on a card that already carries a first's,
# must not rewrite files on a FAT partition for nothing. The size compared is
# the size of the FONT, which for a file still in its container is the length
# the container declares rather than the length of the file.
#
# THE FILES ARE NOT FONTS UNTIL THEY ARE UNPACKED (round 45b). Round 45 ran
# this by hand against a working unit's stock partition and the reader refused
# every file it took: forty of the forty-five in the Qt fonts directory begin
# with the bytes QTD and a zero, then three bytes of big endian length, then a
# zlib stream that inflates to exactly that many bytes of font. So this unpacks
# them as it copies, and `qtd-inflate` is what does the reading: neither
# busybox this runs under has a zlib tool in it, and neither environment has
# python, so the inflater is carried in the installer payload and in the backup
# image beside this script (mainline/src/qtd-inflate/). The other five files
# begin QTE, are the CJK faces, are something else, and are left behind with a
# line each saying so.
#
# POSIX sh: this runs under the stock Kobo busybox during an install, and inside
# a RAM-booted busybox during a browser one.
set -eu

self="$0"
case "${self}" in
*/*) here="${self%/*}" ;;
*) here="." ;;
esac
[ -n "${here}" ] || here="/"
here="$(cd "${here}" && pwd)"

FROM_ROOT=""
TO_DIR=""
LAYOUT="${here}/layout.conf"
INFLATE=""

say() {
	printf 'harvest-kobo-fonts: %s\n' "$*"
}

die() {
	printf 'harvest-kobo-fonts: ERROR: %s\n' "$*" >&2
	exit 1
}

usage() {
	cat <<'EOF'
usage: harvest-kobo-fonts.sh --from-root DIR --to DIR [--layout FILE]

  --from-root DIR   a mounted stock Kobo rootfs, or any directory laid out
                    like one. The fonts are read from
                    DIR/usr/local/Trolltech/QtEmbedded-4.6.2-arm/lib/fonts/.
  --to DIR          where to write them, which is fonts/kobo/ on the card.
                    Created if it does not exist.
  --layout FILE     layout.conf to read the names from. Defaults to the copy
                    next to this script.
  --inflate FILE    the qtd-inflate binary that unpacks Kobo's container.
                    Defaults to the copy beside this script, then the one in
                    tools/ beside it, then whichever is on PATH.
  -h, --help        this text.

Exit status is 0 when the source directory was there and every font in it is
now at the destination, whether this run unpacked it, copied it, or found it
already there. A file that is not a font at all is not a font in it.
EOF
}

while [ $# -gt 0 ]; do
	case "$1" in
	--from-root)
		shift
		[ $# -gt 0 ] || die "--from-root needs a directory"
		FROM_ROOT="$1"
		;;
	--to)
		shift
		[ $# -gt 0 ] || die "--to needs a directory"
		TO_DIR="$1"
		;;
	--layout)
		shift
		[ $# -gt 0 ] || die "--layout needs a path"
		LAYOUT="$1"
		;;
	--inflate)
		shift
		[ $# -gt 0 ] || die "--inflate needs a path"
		INFLATE="$1"
		;;
	-h | --help)
		usage
		exit 0
		;;
	*) die "unknown argument: $1 (try --help)" ;;
	esac
	shift
done

[ -n "${TO_DIR}" ] || die "--to is required"
[ -n "${FROM_ROOT}" ] || die "--from-root is required"

[ -f "${LAYOUT}" ] || die "no layout.conf at ${LAYOUT} (pass --layout)"
# shellcheck source=/dev/null
. "${LAYOUT}"

[ -n "${KOBO_FONTS_STOCK_DIR:-}" ] || die "${LAYOUT} does not define KOBO_FONTS_STOCK_DIR"
[ -n "${KOBO_FONTS_README:-}" ] || die "${LAYOUT} does not define KOBO_FONTS_README"

[ -d "${FROM_ROOT}" ] || die "--from-root is not a directory: ${FROM_ROOT}"

stock_dir="${KOBO_FONTS_STOCK_DIR#/}"
src="${FROM_ROOT}/${stock_dir}"

if [ ! -d "${src}" ]; then
	die "no ${KOBO_FONTS_STOCK_DIR} under ${FROM_ROOT}.
That directory is where a stock Kobo keeps the faces it sets books in. Without
it there is nothing to take, and the reader uses the open faces on the image
instead. Fonts can be dropped onto the card at any time."
fi

# size_of FILE - the file's size in bytes, or nothing at all.
#
# `wc -c` and not `stat`: busybox stat is not built into every stock Kobo
# image and wc is in all of them. The redirection rather than an argument is
# what keeps the file name out of the output.
size_of() {
	wc -c <"$1" 2>/dev/null | tr -d ' \t'
}

# THE INFLATER, and it is not optional. Every payload that carries this script
# carries it too, so a missing one is a broken payload rather than a device
# without the tool, and this refuses rather than copying forty containers onto
# the card for the reader to choke on.
if [ -z "${INFLATE}" ]; then
	for cand in "${here}/qtd-inflate" "${here}/tools/qtd-inflate"; do
		if [ -x "${cand}" ]; then
			INFLATE="${cand}"
			break
		fi
	done
fi
if [ -z "${INFLATE}" ]; then
	INFLATE="$(command -v qtd-inflate 2>/dev/null)" || INFLATE=""
fi
[ -n "${INFLATE}" ] || die "no qtd-inflate beside this script, in tools/ beside it, or on PATH.
The fonts on a stock Kobo are in a container this cannot open without it, so
nothing would be taken. Pass --inflate with the path to it."
[ -x "${INFLATE}" ] || die "${INFLATE} is not executable"

mkdir -p "${TO_DIR}" || die "could not make ${TO_DIR}"

unpacked=0
copied=0
skipped=0
left=0
failed=0
seen=0

# EVERY .ttf AND .otf, AND NOTHING ELSE. That is what the Qt fonts directory
# holds: forty-five files, all of them one of those two suffixes, and beside
# them the licence texts and fonts.dir, which are not fonts. The suffix is not
# a claim about what is IN the file - several of those .ttf are a collection
# inside a container - and what is in it is the inflater's answer below.
#
# The glob is expanded by the shell and a pattern that matches nothing comes
# back as itself, which is what the -f test catches. Upper case is matched
# separately rather than with a character class, because a FAT source would
# match twice under one.
for f in "${src}"/*.ttf "${src}"/*.otf "${src}"/*.TTF "${src}"/*.OTF; do
	[ -f "${f}" ] || continue
	seen=$((seen + 1))
	name="${f##*/}"
	dest="${TO_DIR}/${name}"

	# WHAT IS IN THIS FILE, asked of the inflater rather than of the shell:
	# the answer is two words, what it is and how many bytes of font are in
	# it, and reading four bytes here would need an od neither busybox is
	# promised to have. The name says nothing - every container on a stock
	# Kobo is called .ttf.
	if ! info="$("${INFLATE}" --kind "${f}" 2>&1)"; then
		say "could not read ${name}: ${info}"
		failed=$((failed + 1))
		continue
	fi
	kind="${info%% *}"
	want="${info##* }"

	case "${kind}" in
	qtd | font) : ;;
	qte)
		# The five CJK faces. A different container, not measured, and a
		# guess at it would put a broken file on the card.
		say "leaving ${name}: it is a QTE container, which this does not unpack"
		left=$((left + 1))
		continue
		;;
	*)
		say "leaving ${name}: its first four bytes are ${kind}, which is not a font"
		left=$((left + 1))
		continue
		;;
	esac

	# THE SIZE COMPARED IS THE FONT'S. A container that has already been
	# unpacked onto this card left the plain font there, which is longer
	# than the file it came out of.
	if [ -f "${dest}" ]; then
		have="$(size_of "${dest}")"
		if [ -n "${have}" ] && [ "${have}" = "${want}" ]; then
			skipped=$((skipped + 1))
			continue
		fi
	fi

	# Written beside the destination and renamed, so a copy interrupted by a
	# cable being pulled leaves no half a font for the reader to open. The
	# inflater checks the length it declared and the Adler-32 at the end of
	# the stream before this rename ever happens.
	if [ "${kind}" = "qtd" ]; then
		if why="$("${INFLATE}" "${f}" "${dest}.new" 2>&1)" &&
			mv "${dest}.new" "${dest}" 2>/dev/null; then
			unpacked=$((unpacked + 1))
		else
			rm -f "${dest}.new" 2>/dev/null || true
			say "could not unpack ${name}: ${why}"
			failed=$((failed + 1))
		fi
	elif cp "${f}" "${dest}.new" 2>/dev/null && mv "${dest}.new" "${dest}" 2>/dev/null; then
		copied=$((copied + 1))
	else
		rm -f "${dest}.new" 2>/dev/null || true
		say "could not copy ${name}"
		failed=$((failed + 1))
	fi
done

if [ "${seen}" -eq 0 ]; then
	die "${src} holds no .ttf or .otf, so there is nothing to take"
fi

if [ $((unpacked + copied + skipped)) -eq 0 ]; then
	die "nothing in ${src} is a font this can take: ${seen} file(s) looked at, ${left} left behind"
fi

# --- the README, which is the point of the folder being a folder -------------
#
# A person who finds this on their card has to be able to tell what it is
# without reading a repository. It says where the files came from, whose they
# are, and that they are not part of this image.
cat >"${TO_DIR}/${KOBO_FONTS_README}" <<EOF
These fonts came off this device's own Kobo system partition, from
${KOBO_FONTS_STOCK_DIR}, during the install. They were copied from one
partition of this device to another and nothing was downloaded.

Most of them were not files a font program could open where they were: Kobo
keeps them packed in a container of its own. They were unpacked as they were
copied, so what is in this folder is the plain font, byte for byte what was
inside. The few files that are packed some other way were left where they
were and are not here.

They are yours. They came with the device and they are licensed with it:
Georgia is Microsoft's, Amasis and Malabar are Monotype's, Kobo Nickel is
Kobo's. They are NOT part of this image and this project does not ship them.
Delete this folder if you would rather not have them, and the reader will use
the open faces on the image instead.

Any font you drop into the fonts/ folder on this card is offered in the
reader's own Font settings, listed under the family name inside the file.
Sub-folders are read too, so a folder per family is fine.
EOF

say "${unpacked} font(s) unpacked from Kobo's container, ${copied} copied as they were, ${skipped} already there at the same size, ${left} left behind, out of ${seen} in ${src}"
say "the README is at ${TO_DIR}/${KOBO_FONTS_README}"

[ "${failed}" -eq 0 ] || die "${failed} font(s) could not be taken"
exit 0

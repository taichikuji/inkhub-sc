#!/usr/bin/env bash
#
# Round 45, the font harvest: installer/harvest-kobo-fonts.sh, driven against a
# fake stock tree. Round 45b, the container the fonts are actually in.
#
# The faces a Kobo sets books in are Microsoft's, Monotype's and Kobo's. This
# project ships none of them and ships open substitutes instead, so the only
# honest source for the real ones is the device's own stock partition, and the
# only moment they can be taken is before the install writes over it.
#
# THE FILES THERE ARE NOT FONTS. Round 45 harvested a working unit by hand and
# the reader refused every file: forty of the forty-five begin QTD and a zero,
# then three bytes of big endian length, then a zlib stream that inflates to
# exactly that many bytes of font. Five begin QTE and are something else. So
# the harvest unpacks as it copies, and what does the inflating is
# mainline/src/qtd-inflate, built here with the bench compiler and driven for
# real: the fixtures below are made with python's own zlib and the answers are
# compared byte for byte.
#
# What this file holds is that taking them works, that the container is
# unpacked and a plain font is not touched, that a file this does not
# understand is left behind with a line about it, that a file already on the
# card at the size of the FONT is left alone, that the README says whose they
# are, and that both install routes run the harvest, and carry the inflater,
# at the one moment it can work.
#
# The tree is FAKE and always here, unlike tests/54's real p1 images: the thing
# under test is a copier and an inflater, and a real Georgia is neither ours to
# carry nor needed to prove either.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

HARVEST="${REPO}/installer/harvest-kobo-fonts.sh"
LAYOUT="${REPO}/layout.conf"

# shellcheck source=/dev/null
. "${LAYOUT}"

# Repeated here rather than read out of the script, for tests/54's reason: a
# test that reads the value it is checking checks nothing, and a change to
# where stock keeps its fonts has to fail here and be a deliberate act.
STOCK_DIR=/usr/local/Trolltech/QtEmbedded-4.6.2-arm/lib/fonts

heading "the script is where both callers look for it"

assert_file "installer/harvest-kobo-fonts.sh exists" "${HARVEST}"
if [ -x "${HARVEST}" ]; then
	pass "it is executable"
else
	fail "it is not executable (mode $(stat -c%a "${HARVEST}" 2>/dev/null))"
fi

assert_eq "layout.conf names the stock font directory" \
	"${STOCK_DIR}" "${KOBO_FONTS_STOCK_DIR:-}"
assert_eq "and where they land on the card" "fonts" "${KOBO_FONTS_SUBDIR:-}"
assert_eq "in a folder of their own" "kobo" "${KOBO_FONTS_DIR:-}"
assert_eq "with a README beside them" "README.txt" "${KOBO_FONTS_README:-}"

payload="$(cat "${REPO}/scripts/in-container/make-rootfs-image.sh")"
assert_contains "the installer payload carries it" "${payload}" \
	"installer/harvest-kobo-fonts.sh"
assert_contains "and carries it executable, because stage 1 runs it" "${payload}" \
	'install -m 0755 /repo/installer/harvest-kobo-fonts.sh'

installer="$(cat "${REPO}/installer/flash-rootfs.sh")"
assert_contains "the installer has a font harvest step" "${installer}" "harvest_kobo_fonts"
assert_contains "it can be skipped" "${installer}" "--no-kobo-fonts"
assert_contains "it writes to the card, not to the partition being replaced" \
	"${installer}" "KOBO_FONTS_SUBDIR"
assert_contains "and it runs before the staging, which is before any write" \
	"${installer}" "$(printf 'harvest_bt_firmware\nharvest_kobo_fonts\nstage')"

# Stage 2 runs with PATH pointing at one tmpfs directory because everything
# else is on the partition being overwritten. The harvest has no business
# there, exactly as the firmware harvest has none.
stage2="$(sed -n '/^stage2_main() {/,/^}/p' <<<"${installer}")"
assert_not_contains "stage 2 does not run the harvest" "${stage2}" "harvest_kobo_fonts"

# AND THE BROWSER ROUTE, which is the one that has the stock partition open for
# exactly one read-only mount before the flash.
backup="$(cat "${REPO}/mainline/phase2/backup/libra2-backup")"
assert_contains "the backup pass harvests the fonts too" "${backup}" "harvest_fonts"
# The two harvests out of the ONE read-only mount, one after the other, which
# is what says the fonts are read at the same moment the firmware is: the only
# moment the stock partition is still there.
# shellcheck disable=SC2016  # the payload's own lines, matched literally
first='harvest_firmware "${BACKUP_ROOTFS_MOUNT}" || true'
# shellcheck disable=SC2016  # likewise
second='harvest_fonts "${BACKUP_ROOTFS_MOUNT}" || true'
both=$(printf '%s\n\t\t%s' "${first}" "${second}")
assert_contains "out of the same read-only mount of the stock system" "${backup}" "${both}"
# shellcheck disable=SC2016  # likewise
runs='"${BACKUP_FONT_HARVEST}" --from-root'
assert_contains "and it runs the installer's own script" "${backup}" "${runs}"
image="$(cat "${REPO}/scripts/in-container/build-backup-image.sh")"
# shellcheck disable=SC2016  # likewise
carries='cp "${font_harvest}" "${scripts}/harvest-kobo-fonts.sh"'
assert_contains "which the payload carries byte for byte" "${image}" "${carries}"

heading "and both routes carry the inflater, because neither busybox has one"

assert_file "mainline/src/qtd-inflate/qtd-inflate.c is in the tree" \
	"${REPO}/mainline/src/qtd-inflate/qtd-inflate.c"
assert_file "with zlib's own puff.c beside it, which is what inflates" \
	"${REPO}/mainline/src/qtd-inflate/puff.c"
# shellcheck disable=SC2016  # the build scripts' own lines, matched literally
assert_contains "the installer payload cross-compiles it" "${payload}" \
	'"${qtd_src}/qtd-inflate.c" "${qtd_src}/puff.c"'
# shellcheck disable=SC2016  # likewise
assert_contains "into tools/, beside the busybox it stages" "${payload}" \
	'-o "${inst}/tools/qtd-inflate"'
assert_contains "statically, because it runs beside a partition being replaced" \
	"${payload}" "arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -O2 -static"
assert_contains "and the check that it is a static ARM binary names it" "${payload}" \
	"for t in busybox dropbear dropbearkey qtd-inflate; do"
# shellcheck disable=SC2016  # likewise
assert_contains "the backup image cross-compiles the same two files" "${image}" \
	'"${qtd_src}/qtd-inflate.c" "${qtd_src}/puff.c"'
assert_contains "and puts it where the harvest will find it on PATH" "${image}" \
	"usr/bin/qtd-inflate file mode=0755"

heading "the inflater builds and reads a container"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

buildlog="${work}/build.log"
INFLATE="${work}/qtd-inflate"
if "${CC:-cc}" -std=gnu99 -Wall -Wextra -Werror -O1 -g \
	-o "${INFLATE}" \
	"${REPO}/mainline/src/qtd-inflate/qtd-inflate.c" \
	"${REPO}/mainline/src/qtd-inflate/puff.c" >"${buildlog}" 2>&1; then
	pass "qtd-inflate builds with -Wall -Wextra -Werror"
else
	fail "qtd-inflate would not compile"
	sed 's/^/          /' "${buildlog}"
	finish
	exit
fi

# make_qtd PLAIN-FILE OUT - wrap a file in the container Kobo keeps its fonts
# in: QTD, a zero, three bytes of big endian length, then a zlib stream. The
# fixtures are made with python's zlib and read back with our own inflater, so
# the two halves of the format are never written by the same code.
make_qtd() {
	python3 -c '
import sys, zlib
plain = open(sys.argv[1], "rb").read()
with open(sys.argv[2], "wb") as out:
    out.write(b"QTD\x00")
    out.write(len(plain).to_bytes(3, "big"))
    out.write(zlib.compress(plain, 9))
' "$1" "$2"
}

root="${work}/stock"
fonts="${root}${STOCK_DIR}"
mkdir -p "${fonts}" "${work}/plain"

# FOUR CONTAINERS AND ONE PLAIN FONT, which is the shape of the real directory
# in miniature. Each plain font is a different length, because the size is what
# the skip rule keys on, and each begins with a real sfnt magic: 0x00010000 for
# TrueType outlines, OTTO for PostScript ones, ttcf for a collection, which is
# what georgia.ttf on a real device turns out to be.
printf '\000\001\000\000georgia regular' >"${work}/plain/georgia.ttf"
printf '\000\001\000\000georgia bold xx' >"${work}/plain/georgiab.ttf"
printf 'ttcfgeorgia in two faces' >"${work}/plain/collection.ttf"
for f in georgia.ttf georgiab.ttf collection.ttf; do
	make_qtd "${work}/plain/${f}" "${fonts}/${f}"
done
printf 'OTTOkobo nickel, plain and unpacked' >"${fonts}/KoboNickel.otf"
# The five CJK faces are a different container and are not this round's.
printf 'QTE\000whatever this one is' >"${fonts}/KBJ.ttf"
# And a file with the right suffix and nothing else.
printf 'not a font at all' >"${fonts}/broken.ttf"
# Not matched by the glob at all, and never was.
printf 'not a font' >"${fonts}/fonts.dir"
printf 'nor is this' >"${fonts}/LICENSE"

if cmp -s "${fonts}/georgia.ttf" "${work}/plain/georgia.ttf"; then
	fail "the fixture is not a container at all"
else
	pass "the fixture container is not the font it holds"
fi
assert_eq "the inflater reads the container's own header" \
	"qtd $(wc -c <"${work}/plain/georgia.ttf" | tr -d ' ')" \
	"$("${INFLATE}" --kind "${fonts}/georgia.ttf")"
assert_eq "and knows a plain font when it sees one" \
	"font $(wc -c <"${fonts}/KoboNickel.otf" | tr -d ' ')" \
	"$("${INFLATE}" --kind "${fonts}/KoboNickel.otf")"
assert_eq "and names QTE rather than guessing at it" "qte 24" \
	"$("${INFLATE}" --kind "${fonts}/KBJ.ttf")"
assert_eq "and gives the four bytes of anything else" "0x6e6f7420 17" \
	"$("${INFLATE}" --kind "${fonts}/broken.ttf")"

heading "against a fake stock tree"

card="${work}/card/${KOBO_FONTS_SUBDIR}/${KOBO_FONTS_DIR}"

harvest() {
	"${HARVEST}" --from-root "$1" --to "$2" --layout "${LAYOUT}" \
		--inflate "${INFLATE}" 2>&1
}

out="$(harvest "${root}" "${card}")"
status=$?
assert_eq "the harvest takes the fonts" "0" "${status}"
assert_contains "three came out of Kobo's container" "${out}" \
	"3 font(s) unpacked from Kobo's container"
assert_contains "one was already a font and was copied as it was" "${out}" \
	"1 copied as they were"
assert_contains "and two were left behind" "${out}" "2 left behind"

for f in georgia.ttf georgiab.ttf collection.ttf KoboNickel.otf; do
	assert_file "${f} is on the card" "${card}/${f}"
done
for f in KBJ.ttf broken.ttf fonts.dir LICENSE; do
	if [ -f "${card}/${f}" ]; then
		fail "${f} is not a font this can take and should not be on the card"
	else
		pass "${f} is left behind"
	fi
done

# THE POINT OF THE ROUND: what lands on the card is the FONT, byte for byte,
# and not the container it was in.
for f in georgia.ttf georgiab.ttf collection.ttf; do
	if cmp -s "${card}/${f}" "${work}/plain/${f}"; then
		pass "${f} came out of its container whole"
	else
		fail "${f} on the card is not the font that was inside it"
	fi
done
assert_eq "the collection is still a collection" "ttcf" \
	"$(head -c 4 "${card}/collection.ttf")"
assert_eq "and the plain font was not touched on the way" \
	"OTTOkobo nickel, plain and unpacked" "$(cat "${card}/KoboNickel.otf")"

assert_contains "the QTE file is named in a line of its own" "${out}" \
	"leaving KBJ.ttf: it is a QTE container"
assert_contains "and so is the file that is nothing at all, with its bytes" "${out}" \
	"leaving broken.ttf: its first four bytes are 0x6e6f7420"

if [ -n "$(find "${card}" -name '*.new' 2>/dev/null)" ]; then
	fail "a half-written file was left behind"
else
	pass "no half-written file is left behind"
fi

heading "the README, which is what makes the folder explain itself"

assert_file "there is a README" "${card}/${KOBO_FONTS_README}"
readme="$(cat "${card}/${KOBO_FONTS_README}" 2>/dev/null)"
assert_contains "it says where they came from" "${readme}" "${STOCK_DIR}"
assert_contains "it says they are the owner's" "${readme}" "They are yours"
assert_contains "it says they are licensed with the device" "${readme}" "licensed with it"
assert_contains "it says they are not part of this image" "${readme}" "NOT part of this image"
assert_contains "it says they were unpacked out of Kobo's own container" "${readme}" \
	"They were unpacked as they were"
assert_contains "and it says what to do to add more" "${readme}" "Font settings"
assert_not_contains "and it never names the product" "${readme}" "libra2"

heading "a second run copies nothing and loses nothing"

again="$(harvest "${root}" "${card}")"
status=$?
assert_eq "it still succeeds" "0" "${status}"
assert_contains "and unpacks nothing a second time" "${again}" \
	"0 font(s) unpacked from Kobo's container"
# THE SIZE COMPARED IS THE FONT'S AND NOT THE CONTAINER'S, which is the rule
# this round had to change: the file on the card is longer than the file it
# came out of, and comparing those two would rewrite every font every time.
assert_contains "every font is there at the size the container declared" \
	"${again}" "4 already there at the same size"
if cmp -s "${card}/georgia.ttf" "${work}/plain/georgia.ttf"; then
	pass "the file on the card is untouched"
else
	fail "the second run rewrote a font that was already there"
fi

# A FILE OF A DIFFERENT SIZE IS REPLACED, which is the other half of the rule:
# a card carrying half a font from an interrupted install must not keep it.
printf 'truncated' >"${card}/georgia.ttf"
third="$(harvest "${root}" "${card}")"
assert_contains "one file of the wrong size is taken again" "${third}" \
	"1 font(s) unpacked from Kobo's container"
if cmp -s "${card}/georgia.ttf" "${work}/plain/georgia.ttf"; then
	pass "and the whole one is back"
else
	fail "the short file was not replaced"
fi

heading "a container that does not check out is left behind, not half written"

bad_root="${work}/bad"
mkdir -p "${bad_root}${STOCK_DIR}"
make_qtd "${work}/plain/georgia.ttf" "${bad_root}${STOCK_DIR}/georgia.ttf"
# The last four bytes of a zlib stream are the Adler-32 of what came out of it.
# Change them and the bytes still inflate, which is exactly the corruption a
# length check alone would wave through.
python3 -c '
import sys
p = sys.argv[1]
b = bytearray(open(p, "rb").read())
b[-1] ^= 0xff
open(p, "wb").write(bytes(b))
' "${bad_root}${STOCK_DIR}/georgia.ttf"

bad_card="${work}/card-bad"
bad_out="$(harvest "${bad_root}" "${bad_card}")"
status=$?
assert_ne "a font that does not check out is a refusal" "0" "${status}"
assert_contains "and the checksum is what caught it" "${bad_out}" "checks as 0x"
if [ -f "${bad_card}/georgia.ttf" ]; then
	fail "a font that failed its checksum was put on the card anyway"
else
	pass "nothing was put on the card"
fi
if [ -n "$(find "${bad_card}" -name '*.new' 2>/dev/null)" ]; then
	fail "a half-written file was left behind"
else
	pass "and no half-written file is left behind"
fi

heading "no inflater is a refusal, because every payload carries one"

assert_refuses "a harvest with no inflater takes nothing" \
	"${HARVEST}" --from-root "${root}" --to "${work}/card4" \
	--layout "${LAYOUT}" --inflate "${work}/nowhere/qtd-inflate"

heading "a device with nothing to take"

assert_refuses "a root with no font directory is a refusal, not a copy" \
	"${HARVEST}" --from-root "${work}/nothing" --to "${card}" \
	--layout "${LAYOUT}" --inflate "${INFLATE}"

empty="${work}/empty"
mkdir -p "${empty}${STOCK_DIR}"
printf 'not a font' >"${empty}${STOCK_DIR}/fonts.dir"
assert_refuses "a font directory with no font in it is a refusal too" \
	"${HARVEST}" --from-root "${empty}" --to "${work}/card2" \
	--layout "${LAYOUT}" --inflate "${INFLATE}"

# AND A DIRECTORY WHOSE FILES ARE ALL SOMETHING ELSE. Five QTE faces and
# nothing this can open is a device whose owner keeps no faces, and the caller
# has to be able to say so on the glass.
none="${work}/none"
mkdir -p "${none}${STOCK_DIR}"
printf 'QTE\000the CJK ones' >"${none}${STOCK_DIR}/KBJ.ttf"
assert_refuses "a directory of files this cannot open is a refusal as well" \
	"${HARVEST}" --from-root "${none}" --to "${work}/card5" \
	--layout "${LAYOUT}" --inflate "${INFLATE}"

# AND OURS IS NOT A STOCK SYSTEM. A device installed once has no Kobo fonts to
# take on the next install, and the payload says so rather than copying
# nothing quietly.
ours="${work}/ours"
mkdir -p "${ours}/usr/share/libra2-linux"
printf 'a name\n' >"${ours}/usr/share/libra2-linux/os-name"
assert_refuses "a system that is already ours has no Kobo fonts on it" \
	"${HARVEST}" --from-root "${ours}" --to "${work}/card3" \
	--layout "${LAYOUT}" --inflate "${INFLATE}"
assert_contains "and the payload has a sentence for that case" "${backup}" \
	"the system partition is already ours, so there are no Kobo fonts on it to take"

heading "the words on the glass"

assert_contains "the browser route says the fonts were saved" "${backup}" \
	"The reading fonts that came with this device are saved onto the card."
assert_contains "and says so when they were not" "${backup}" \
	"The reading fonts that came with this device could not be saved."

finish

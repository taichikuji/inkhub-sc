#!/usr/bin/env bash
#
# Round 7c: the splash. The picture, the file the name lives in, the tool that
# draws it, and the three places it is drawn from.
#
# The panel is on the other side of a flash and this round may not flash, so
# nothing here claims the splash LOOKS right. What it claims is narrower and
# checkable: the picture is the size of this screen, it regenerates to the same
# bytes, the product name appears in exactly one shipped file, the tool refuses
# everything it should refuse and never waits, and the wiring calls it in the
# right order at boot, at suspend and on the way down.
#
# The rotation arithmetic - the one part that would be wrong silently - is
# checked in tests/splash/test_map.c against fb.rs's own definition. See that
# file's header.
#
# Round 17c adds the two other faces of the same picture: the powered-off one
# and the sleep one are the splash with one word under the name. Nothing here
# claims they READ well either. What is checked is that the caption lands where
# the brief put it (its own cap height under the name, on the mark's axis), that
# a captioned face is the plain face lifted and nothing else, that the p1 build
# installs all three and that the two words are English written in the build
# script rather than the product's name leaking out of its one file.
#
# Round 17c B3 adds the halt's ONE PREFERENCE: when the launcher has left a
# powered-off face of the last book read, rcK draws that and the splash is what
# a device that has read nothing gets. What is checked here is the branch, the
# two paths, and that the launcher's own constants name the same two files -
# not the picture, which src/face.rs's own tests measure.
#
# Round 7c-2 added the second half of that: the tool sends one mxcfb update on
# the way down, and the numbers it sends are a transcription of the launcher's
# own src/mxcfb.rs. Neither file can be run against this driver from here, so
# what is checked is that the two agree, constant by constant and offset by
# offset, and that the ioctl is reachable from the shutdown draw and from
# nowhere else.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

OVERLAY="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay"
MAINLINE="${REPO}/mainline/rootfs"
NAME_FILE="${OVERLAY}/usr/share/libra2-linux/os-name"
GEN="${REPO}/tools/gen-splash.py"
SVG_DIR="${REPO}/docs/design/splash"
WORK=/tmp/libra2-splash-test

# The panel, as the device reports it: landscape 1680x1264, which the launcher
# turns to portrait 1264x1680 in software. Both numbers are asserted rather
# than assumed, because the whole picture is sized off them.
FB_XRES=1680
FB_YRES=1264

rm -rf "${WORK}"
mkdir -p "${WORK}"

# ---------------------------------------------------------------------------
heading "the name lives in exactly one file"

assert_file "usr/share/libra2-linux/os-name exists in the rootfs overlay" "${NAME_FILE}"
if [ ! -f "${NAME_FILE}" ]; then
	finish
	exit
fi

name="$(cat "${NAME_FILE}")"
lines="$(wc -l <"${NAME_FILE}" | tr -d ' ')"
trimmed="$(printf '%s' "${name}" | tr -d '\r\n')"

if [ -n "${trimmed}" ]; then
	pass "it names the product: ${trimmed}"
else
	fail "it is empty, and the product has to be called something"
fi
assert_eq "it is one line" "${lines}" "1"

# Exercise the naming contract; product mentions in comments and stable paths
# are not runtime names and must not make this check fail.
if python3 - "${GEN}" <<'PYTEST'
import runpy, tempfile
from pathlib import Path
module = runpy.run_path(__import__('sys').argv[1])
with tempfile.TemporaryDirectory() as directory:
    path = Path(directory) / module['NAME_FILE']
    path.parent.mkdir(parents=True)
    path.write_text('A different reader\n')
    assert module['read_name'](directory) == 'A different reader'
    for invalid in ('', '  \n', 'one\ntwo\n'):
        path.write_text(invalid)
        try:
            module['read_name'](directory)
        except ValueError:
            pass
        else:
            raise AssertionError('invalid product name accepted')
PYTEST
then
    pass "splash reads a changed name and rejects empty or multiline names"
else
    fail "splash naming contract failed"
fi

# And the p1 builder has to put it on the image from the TREE, not from
# out/rootfs.tar, which Buildroot bakes in a much longer run and which may
# predate the file or carry an older name.
P1="${REPO}/scripts/in-container/build-p1-image.sh"
assert_file "the p1 builder exists" "${P1}"
p1="$(cat "${P1}" 2>/dev/null || true)"
assert_contains "the p1 builder refreshes the name from the tree" "${p1}" \
	"usr/share/libra2-linux/os-name"

# ---------------------------------------------------------------------------
heading "the generator, and the SVGs it is supposed to have produced"

assert_file "tools/gen-splash.py exists" "${GEN}"
if ! command -v python3 >/dev/null 2>&1; then
	skip "no python3 here, so nothing below this line can run"
	finish
	exit
fi

for c in a b c d; do
	assert_file "docs/design/splash/splash-${c}.svg is committed" "${SVG_DIR}/splash-${c}.svg"
done

# Regenerate into a scratch copy of the two directories the generator writes
# to, and diff. This is the drift check: an edit to the generator that nobody
# re-ran leaves the committed SVGs describing a mark the device no longer
# draws.
gen_repo="${WORK}/repo"
mkdir -p "${gen_repo}"
for d in br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux \
	mainline/src/libra2-launcher2/libra2-ui/fonts tools; do
	mkdir -p "${gen_repo}/${d}"
done
cp "${NAME_FILE}" "${gen_repo}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/"
cp "${REPO}/mainline/src/libra2-launcher2/libra2-ui/fonts/NotoSerif-Regular.ttf" \
	"${gen_repo}/mainline/src/libra2-launcher2/libra2-ui/fonts/" 2>/dev/null
cp "${GEN}" "${gen_repo}/tools/"

genlog="${WORK}/gen.log"
if python3 "${GEN}" --repo "${gen_repo}" --all >"${genlog}" 2>&1; then
	pass "the generator runs"
else
	fail "the generator failed"
	sed 's/^/          /' "${genlog}"
	finish
	exit
fi

for c in a b c d; do
	if cmp -s "${SVG_DIR}/splash-${c}.svg" "${gen_repo}/docs/design/splash/splash-${c}.svg"; then
		pass "splash-${c}.svg regenerates byte for byte"
	else
		fail "splash-${c}.svg has drifted from what the generator produces - re-run tools/gen-splash.py --all"
	fi
done

# And the shipped candidate's two captioned faces, which --all writes beside
# the plain one so a person can hold the three against each other. Same drift
# check: a caption geometry nobody re-ran is a committed description of a face
# the device no longer draws.
shipped="$(python3 "${GEN}" --print-shipped)"
assert_eq "the generator names one shipped candidate" "${#shipped}" "1"
for v in off sleep; do
	svg="splash-${shipped}-${v}.svg"
	assert_file "docs/design/splash/${svg} is committed" "${SVG_DIR}/${svg}"
	if cmp -s "${SVG_DIR}/${svg}" "${gen_repo}/docs/design/splash/${svg}"; then
		pass "${svg} regenerates byte for byte"
	else
		fail "${svg} has drifted from what the generator produces - re-run tools/gen-splash.py --all"
	fi
	assert_file "and its preview was written" \
		"${gen_repo}/out/preview/splash-${shipped}-${v}.png"
done

# The previews the round is judged on, at the full panel size and as crops.
for c in a b c d; do
	assert_file "the ${c} preview was written" "${gen_repo}/out/preview/splash-${c}.png"
	assert_file "and the ${c} mark crop" "${gen_repo}/out/preview/splash-${c}-mark.png"
done

# ---------------------------------------------------------------------------
heading "the asset: this screen, this depth, these bytes"

asset="${WORK}/splash.pgm"
if python3 "${GEN}" --repo "${gen_repo}" --asset "${asset}" >>"${genlog}" 2>&1; then
	pass "the shipped candidate's asset generates"
else
	fail "the asset would not generate"
	sed 's/^/          /' "${genlog}"
	finish
	exit
fi

# P5, the binary netpbm greymap: self-describing, so the C reader can check
# the header rather than trust it.
hdr="$(head -c 2 "${asset}")"
assert_eq "it is a binary greymap (P5)" "${hdr}" "P5"

dims="$(head -c 64 "${asset}" | tr '\n' ' ' | awk '{print $2, $3}')"
maxval="$(head -c 64 "${asset}" | tr '\n' ' ' | awk '{print $4}')"

# THE PICTURE IS THIS SCREEN. Portrait, which is the surface the launcher
# renders into and the surface the reader sees; the quarter turn onto the
# panel's own landscape axes happens on the device.
assert_eq "it is the portrait surface of this panel" "${dims}" "${FB_YRES} ${FB_XRES}"
assert_eq "eight bits of grey per pixel" "${maxval}" "255"

want_bytes=$((${#FB_YRES} + ${#FB_XRES} + 1 + 3 + 1 + 3 + 1 + FB_XRES * FB_YRES))
got_bytes="$(wc -c <"${asset}" | tr -d ' ')"
assert_eq "and exactly one byte per pixel after the header" "${got_bytes}" "${want_bytes}"

# Regenerated in a second process and compared: the asset is built at image
# build time and never committed, so "it regenerates identically" is the only
# thing that makes the picture on a device traceable to the tree.
asset2="${WORK}/splash2.pgm"
python3 "${GEN}" --repo "${gen_repo}" --asset "${asset2}" >>"${genlog}" 2>&1
if cmp -s "${asset}" "${asset2}"; then
	pass "and it regenerates byte for byte in a fresh process"
else
	fail "the asset is not deterministic: two runs of the generator disagree"
fi

# Black ink on a white field (ruling of 5 September 2026), and antialiased. The antialiasing is not a
# nicety: a strictly two-level frame makes the driver's content-derived
# waveform resolve to DU, which ghosts, and greys are what make it GC16.
levels="$(python3 -c '
import sys, collections
d = open(sys.argv[1], "rb").read()
i = d.index(b"255\n") + 4
px = d[i:]
c = collections.Counter(px)
print(c[0], c[255], len([v for v in c if 0 < v < 255]))
' "${asset}")"
black="$(printf '%s' "${levels}" | awk '{print $1}')"
white="$(printf '%s' "${levels}" | awk '{print $2}')"
mids="$(printf '%s' "${levels}" | awk '{print $3}')"
if [ "${black}" -gt 0 ] && [ "${white}" -gt 0 ]; then
	pass "it is black ink (${black} px) on a white field (${white} px)"
else
	fail "the asset is not black on white: ${black} black, ${white} white"
fi
if [ "${mids}" -gt 8 ]; then
	pass "with ${mids} intermediate grey levels, so the driver resolves AUTO to GC16 rather than DU"
else
	fail "the asset has only ${mids} grey levels between black and white; a two-level frame is driven with DU and ghosts"
fi

# ---------------------------------------------------------------------------
heading "the caption: the powered-off face and the sleep face"

# Round 17c. The two faces the image installs beside the plain one are the same
# picture with one word under the name, so what is measured is the WORD and the
# SHIFT, on files the generator has just written rather than on a description
# of them. Every number the measurement needs is read out of the generator
# itself, so a change to the layout moves the test with it.
cap_plain="${WORK}/plain.png"
cap_off="${WORK}/off.png"
cap_sleep="${WORK}/sleep.png"
cap_h="${WORK}/h.png"
cap_off_pgm="${WORK}/off.pgm"

cap_ok=1
python3 "${GEN}" --repo "${gen_repo}" --asset-png "${cap_plain}" \
	>>"${genlog}" 2>&1 || cap_ok=0
python3 "${GEN}" --repo "${gen_repo}" --asset "${cap_off_pgm}" \
	--asset-png "${cap_off}" --caption "Powered off" >>"${genlog}" 2>&1 || cap_ok=0
python3 "${GEN}" --repo "${gen_repo}" --asset-png "${cap_sleep}" \
	--caption "Sleeping" >>"${genlog}" 2>&1 || cap_ok=0
# And one H, which is the letter the generator measures the face's cap height
# by, so the caption's 22 px can be read off a raster rather than trusted. A
# real caption cannot do that job: every word either face uses has an ascender
# or a descender taller than the cap.
python3 "${GEN}" --repo "${gen_repo}" --asset-png "${cap_h}" \
	--caption "H" >>"${genlog}" 2>&1 || cap_ok=0
if [ "${cap_ok}" = "1" ]; then
	pass "the captioned faces generate"
else
	fail "a captioned face would not generate"
	sed 's/^/          /' "${genlog}"
fi

caps="$(python3 - "${gen_repo}/tools/gen-splash.py" "${cap_plain}" "${cap_off}" \
	"${cap_sleep}" "${cap_h}" <<'PY'
import importlib.util
import struct
import sys
import zlib

# The generator itself, so the band measured below is the geometry that file
# defines rather than a second copy of the arithmetic living in a test.
spec = importlib.util.spec_from_file_location("gensplash", sys.argv[1])
gen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gen)


def rows(path):
    """The grey rows of one of our own PNGs: 8-bit, greyscale, filter 0."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit("%s is not a PNG" % path)
    i, idat, w, h = 8, b"", 0, 0
    while i < len(data):
        length = struct.unpack(">I", data[i : i + 4])[0]
        tag = data[i + 4 : i + 8]
        body = data[i + 8 : i + 8 + length]
        if tag == b"IHDR":
            w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
            if depth != 8 or ctype != 0:
                raise SystemExit("%s is not 8-bit greyscale" % path)
        elif tag == b"IDAT":
            idat += body
        i += 12 + length
    raw = zlib.decompress(idat)
    stride = w + 1
    out = []
    for y in range(h):
        if raw[y * stride] != 0:
            raise SystemExit("%s uses a row filter this generator never writes" % path)
        out.append(raw[y * stride + 1 : (y + 1) * stride])
    return w, h, out


def ink(face, y0, y1):
    return sum(1 for y in range(y0, y1) for v in face[y] if v < 255)


def say(what, want, got):
    print("%s|%s|%s" % (what, want, got))


_, plain_base, _ = gen.group_layout(False)
_, cap_base, cap_line = gen.group_layout(True)
lift = int(plain_base - cap_base)
# The cap top of the caption, and one caption height above that: the line
# where the picture ends and the word begins, which no ascender reaches.
cap_top = int(cap_line - gen.CAPTION_HEIGHT)
above = cap_top - gen.CAPTION_HEIGHT

say(
    "the caption sits one name-gap below the baseline of the name",
    "%g px" % gen.GAP,
    "%g px" % (cap_top - cap_base),
)
say(
    "and is set at half the cap height of the name",
    "%g px" % (gen.CAP_HEIGHT / 2.0),
    "%g px" % gen.CAPTION_HEIGHT,
)
say(
    "adding it lifts the whole group by half of what it adds",
    "%g px" % ((gen.GAP + gen.CAPTION_HEIGHT) / 2.0),
    "%d px" % lift,
)

w, h, plain = rows(sys.argv[2])
say("the plain face has no ink at all where the caption goes", "0 px",
    "%d px" % ink(plain, above, h))

for word, path in (("Powered off", sys.argv[3]), ("Sleeping", sys.argv[4])):
    fw, fh, face = rows(path)
    say("%s: same panel as the plain face" % word,
        "%dx%d" % (w, h), "%dx%d" % (fw, fh))
    say("%s: there is ink in the caption band" % word,
        "some", "some" if ink(face, above, fh) else "none")
    # THE POINT OF THE ROUND, stated as bytes: above the caption the two
    # faces are the same rows, because the lift is a whole number of pixels
    # and the composition above it is untouched.
    same = all(face[y] == plain[y + lift] for y in range(above))
    say("%s: above the band it IS the plain face, lifted" % word,
        "the same rows", "the same rows" if same else "different rows")
    xs = [x for y in range(above, fh) for x, v in enumerate(face[y]) if v < 255]
    centre = (min(xs) + max(xs)) / 2.0 if xs else -1.0
    say("%s: centred on the axis of the mark" % word,
        "within 2 px of %g" % gen.MARK_CX,
        "within 2 px of %g" % gen.MARK_CX
        if abs(centre - gen.MARK_CX) <= 2.0
        else "%g" % centre)

_, hh, hface = rows(sys.argv[5])
hrows = [y for y in range(above, hh) if any(v < 255 for v in hface[y])]
say(
    "an H caption measures the cap height the brief asked for",
    "%d px, cap top at %d" % (gen.CAPTION_HEIGHT, cap_top),
    "%d px, cap top at %d" % (hrows[-1] - hrows[0] + 1, hrows[0])
    if hrows
    else "no ink under the name",
)
PY
)"
while IFS='|' read -r what want got; do
	[ -n "${what}" ] || continue
	assert_eq "${what}" "${want}" "${got}"
done <<EOF
${caps}
EOF

# A captioned asset is still an asset: the same canvas, and deterministic.
assert_eq "a captioned asset is the same number of bytes as the plain one" \
	"$(wc -c <"${asset}" | tr -d ' ')" "$(wc -c <"${cap_off_pgm}" | tr -d ' ')"
python3 "${GEN}" --repo "${gen_repo}" --asset "${WORK}/off2.pgm" \
	--caption "Powered off" >>"${genlog}" 2>&1
if cmp -s "${cap_off_pgm}" "${WORK}/off2.pgm"; then
	pass "and it regenerates byte for byte in a fresh process"
else
	fail "a captioned asset is not deterministic: two runs disagree"
fi

# What it refuses. A caption is one line with something on it, and a caption
# with nothing to write it to is an argument the generator would otherwise
# drop on the floor.
assert_refuses "it refuses a caption with a newline in it" \
	python3 "${GEN}" --repo "${gen_repo}" --asset "${WORK}/refused.pgm" \
	--caption "$(printf 'two\nlines')"
assert_refuses "it refuses an empty caption" \
	python3 "${GEN}" --repo "${gen_repo}" --asset "${WORK}/refused.pgm" --caption ""
assert_refuses "and a caption with no asset to write it to" \
	python3 "${GEN}" --repo "${gen_repo}" --all --caption "Sleeping"

# ---------------------------------------------------------------------------
heading "the three faces the p1 build installs"

gen_src="$(cat "${GEN}" 2>/dev/null || true)"
assert_contains "the generator takes --caption" "${gen_src}" '"--caption",'
assert_contains "and the group is centred with it rather than around the name" \
	"${gen_src}" "def group_layout(captioned):"

# The two words live in the BUILD SCRIPT, in English, and the generator carries
# the same pair for --all's previews. Two copies is one more than ideal, so the
# two are held against each other here: a word changed in one place and not the
# other fails the suite rather than shipping a preview of a face nobody has.
captions="$(python3 - "${GEN}" <<'PY'
import importlib.util
import sys

spec = importlib.util.spec_from_file_location("gensplash", sys.argv[1])
gen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gen)
for suffix, word in gen.PREVIEW_CAPTIONS:
    print("%s|%s" % (suffix, word))
PY
)"
while IFS='|' read -r suffix word; do
	[ -n "${suffix}" ] || continue
	assert_contains "the p1 build installs splash-${suffix}.pgm" "${p1}" \
		"usr/share/libra2-linux/splash-${suffix}.pgm"
	assert_contains "and passes the word itself: ${word}" "${p1}" \
		"--caption \"${word}\""
	if [ "${word}" = "${trimmed}" ]; then
		fail "the ${suffix} caption is the product name, which lives in one file and is not a caption"
	else
		pass "and ${word} is not the product name, which is the whole point of writing it here"
	fi
done <<EOF
${captions}
EOF
assert_contains "all three faces are checked by the reader that will draw them" \
	"${p1}" "for splash_face in splash.pgm splash-off.pgm splash-sleep.pgm; do"

# ---------------------------------------------------------------------------
heading "the chooser frame: the other picture this generator composes"

# Round 2 of the reMarkable 2 port. A finger held on the glass at power-on asks
# which system to start, and this is the question it asks with: two tiles,
# InkHub above and reMarkable below, and the sentence under the pair. Same
# generator, same face, same ink on white as the splash, composed for the panel
# it will be asked on. It is NOT an image asset: the Kobo never draws it, so it
# is not in the p1 build's splash list. It rides in the reMarkable payload.
chooser="${WORK}/chooser.pgm"
if python3 "${GEN}" --repo "${gen_repo}" --panel 1404x1872 --chooser-asset "${chooser}" \
	>>"${genlog}" 2>&1; then
	pass "the chooser frame generates for the reMarkable panel"
else
	fail "the chooser frame would not generate"
	sed 's/^/          /' "${genlog}"
fi
assert_eq "it is a binary greymap (P5)" "$(head -c 2 "${chooser}")" "P5"
assert_eq "composed for that panel and not this one" \
	"$(head -c 64 "${chooser}" | tr '\n' ' ' | awk '{print $2, $3}')" "1404 1872"

chooser2="${WORK}/chooser2.pgm"
python3 "${GEN}" --repo "${gen_repo}" --panel 1404x1872 --chooser-asset "${chooser2}" \
	>>"${genlog}" 2>&1
if cmp -s "${chooser}" "${chooser2}"; then
	pass "and it regenerates byte for byte in a fresh process"
else
	fail "the chooser frame is not deterministic: two runs of the generator disagree"
fi

# THE GEOMETRY IS THE HIT TEST, which is the one thing about this asset that is
# not merely a picture: the chooser decides which tile a lift landed in from
# the same two numbers this lays the picture out with. A drift between the two
# files is a tap that starts the other system, so the generator prints them and
# the chooser carries them as its own constants.
layout="$(python3 - "${GEN}" <<'PYCHOOSER'
import importlib.util
import sys

spec = importlib.util.spec_from_file_location("gensplash", sys.argv[1])
gen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gen)
gen.set_panel(1404, 1872)
out = gen.chooser_layout()
print("%d %d" % (out["split"], out["band"]))
PYCHOOSER
)"
assert_eq "the split is the panel midline and the band is a gap, the line and a gap" \
	"${layout}" "936 188"
CHOOSER_RS="${REPO}/mainline/src/libra2-launcher2/libra2-launcher/examples/remarkable/chooser.rs"
assert_file "the chooser carries the same arithmetic" "${CHOOSER_RS}"
chooser_rs="$(cat "${CHOOSER_RS}" 2>/dev/null || true)"
assert_contains "the split is the panel midline there too" "${chooser_rs}" "split: height / 2"
assert_contains "and the band is two gaps and a cap height" "${chooser_rs}" \
	"band: 2 * ASSET_GAP + ASSET_CAP_HEIGHT"
assert_contains "with the generator numbers asserted against it" "${chooser_rs}" \
	"assert_eq!(t.split, 936)"
assert_contains "and the band with them" "${chooser_rs}" "assert_eq!(t.band, 188)"

# THE WORDS, in one place each. The tiles name the two systems and the line
# under them says the gesture, because the contact that was already down when
# the frame was drawn can never answer the question it raised.
assert_contains "the top tile is InkHub" "${gen_src}" 'CHOOSER_TOP = "InkHub"'
assert_contains "the bottom tile is reMarkable" "${gen_src}" 'CHOOSER_BOTTOM = "reMarkable"'
assert_contains "and the line under the pair asks for the lift first" "${gen_src}" \
	'CHOOSER_LINE = "lift your finger, then tap one"'

# And the payload is where it ships, beside the splash and from the same
# script, weighed in the same sha256sum line.
assets="$(cat "${REPO}/tools/remarkable-payload-assets.sh" 2>/dev/null || true)"
assert_contains "the payload assets script composes it" "${assets}" \
	'--chooser-asset "$out/chooser.pgm"'
assert_contains "and weighs it beside the splash" "${assets}" '"$out/chooser.pgm"'
deploy36="$(cat "${REPO}/tools/remarkable2-deploy.sh" 2>/dev/null || true)"
assert_contains "the deploy manifest names it" "${deploy36}" "chooser.pgm"
assert_contains "and the probe and the chooser binary with it" "${deploy36}" \
	"bin/remarkable-boot-chooser"

# ---------------------------------------------------------------------------
heading "the tool that draws it"

SRC="${REPO}/mainline/src/libra2-splash/libra2-splash.c"
assert_file "the source exists" "${SRC}"
assert_contains "the p1 build cross-compiles that same file" "${p1}" \
	"mainline/src/libra2-splash/libra2-splash.c"
assert_contains "statically, for a static-musl rootfs" "${p1}" \
	"arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -O2 -static"
assert_contains "and generates the asset into the image rather than committing it" \
	"${p1}" "tools/gen-splash.py"

# ONE IOCTL, AND ONLY ON ONE PATH. Until round 7c-2 this line asserted that
# the source never mentioned MXCFB at all, because an MXCFB_SEND_UPDATE latches
# explicit-update mode on a driver whose latch only releases when the LAST
# opener of /dev/fb0 closes, and the launcher was an opener that issued no
# ioctls of its own.
#
# Round 16a took that premise away: the launcher takes the latch itself now, so
# while it runs a written frame is precisely what does NOT reach the glass, and
# on build 317 the shutdown draw logged "drawn" onto a panel that showed
# nothing. So the shutdown draw asks for its update outright, and what is
# pinned here instead is the SCOPE of that ioctl: the transcription at file
# scope, the calls inside explicit_update, and nowhere else. Nothing on the
# boot path can acquire one by accident.
#
# Asserted on the source with comments stripped, because the source explains
# all of this at length.
# shellcheck disable=SC2001  # a regex sed handles and bash expansion does not
src_code="$(sed 's|//.*||' "${SRC}" | python3 -c '
import re, sys
sys.stdout.write(re.sub(r"/\*.*?\*/", "", sys.stdin.read(), flags=re.S))
')"

mxcfb_scope="$(python3 - "${SRC}" <<'PY'
import re, sys

src = open(sys.argv[1]).read()
src = re.sub(r"/\*.*?\*/", "", src, flags=re.S)
src = re.sub(r"//.*", "", src)

# Which function each mention of the ABI sits in, by brace depth. At depth zero
# it is the transcription block; anywhere else it is whichever definition last
# opened a brace.
depth = 0
where = "<file scope>"
last = ""
seen = set()
for line in src.split("\n"):
    if depth == 0:
        m = re.match(r"^[A-Za-z_].*?\b([A-Za-z_]\w*)\s*\(", line)
        if m:
            last = m.group(1)
    if "MXCFB" in line:
        seen.add(where)
    opened = line.count("{")
    if depth == 0 and opened:
        where = last
    depth += opened - line.count("}")
    if depth == 0:
        where = "<file scope>"
print(" ".join(sorted(seen)))
PY
)"
assert_eq "the ABI is named only in the transcription and in explicit_update" \
	"${mxcfb_scope}" "<file scope> explicit_update"

# And explicit_update is reached from exactly one place, behind the flag.
defs_and_calls="$(printf '%s' "${src_code}" | grep -c 'explicit_update(' || true)"
assert_eq "one definition and one call site, and no more" "${defs_and_calls}" "2"
call_line="$(grep -n '^	*explicit_update(&p, progress_mode);' "${SRC}" | head -1 | cut -d: -f1)"
if [ -n "${call_line}" ]; then
	pass "the call site is in main (line ${call_line})"
	assert_contains "and it is taken only when --explicit asked for it" \
		"$(sed -n "$((call_line - 1))p" "${SRC}")" "explicit_mode"
else
	fail "nothing calls explicit_update, so --explicit would draw and say nothing"
fi

assert_not_contains "and it issues no ioctl but the two read-only screeninfo ones" \
	"${src_code}" "FBIOPUT"
for want in FBIOGET_VSCREENINFO FBIOGET_FSCREENINFO; do
	assert_contains "it does ask the driver for ${want}" "${src_code}" "${want}"
done
# Nothing waits, so nothing can hang: a splash that blocks is a boot that
# stops.
assert_not_contains "it never sleeps" "${src_code}" "sleep("
assert_not_contains "and never polls" "${src_code}" "poll("

buildlog="${WORK}/build.log"
if testmap="$(bash "${REPO}/tests/splash/build.sh" "${REPO}" "${WORK}" 2>"${buildlog}")"; then
	pass "libra2-splash.c builds with -Wall -Wextra -Werror"
	if [ -s "${buildlog}" ]; then
		fail "the build printed something, and -Werror means it should not have"
		sed 's/^/          /' "${buildlog}"
	else
		pass "and printed nothing at all"
	fi
else
	fail "libra2-splash would not compile"
	sed 's/^/          /' "${buildlog}"
	finish
	exit
fi

heading "the ioctl numbers and the struct, against mxcfb.rs"

# The C is a TRANSCRIPTION of the launcher's src/mxcfb.rs, which is itself read
# off patch 0012 and KOReader's generated FFI. Nothing here re-derives the
# numbers, because a test that computed them the same way the source does would
# only prove the arithmetic was copied twice. What it does is hold the two
# files against each other, so a constant changed in one and not the other
# fails the suite rather than the panel: a wrong request number is -ENOTTY and
# a silent screen, and a wrong offset is a waveform read out of a marker.
MXCFB_RS="${REPO}/mainline/src/libra2-launcher2/inkhub-platform-linux/src/mxcfb.rs"
HANDOVER_RS="${REPO}/mainline/src/libra2-launcher2/libra2-launcher/src/handover.rs"
assert_file "the launcher's mxcfb ABI is where the C says it read it" "${MXCFB_RS}"
assert_file "and its handover, which names the wait's bound" "${HANDOVER_RS}"

raw_src="$(cat "${SRC}")"
assert_contains "the C names mxcfb.rs as its source" "${raw_src}" \
	"mainline/src/libra2-launcher2/inkhub-platform-linux/src/mxcfb.rs"
assert_contains "and the driver patch as the other one" "${raw_src}" \
	"mainline/patches/0012-drm-mxc-epdc-mxcfb-ioctl-compat-surface.patch"

pins="$(python3 - "${MXCFB_RS}" "${SRC}" "${HANDOVER_RS}" <<'PY'
import re, sys

rs = open(sys.argv[1]).read()
c = open(sys.argv[2]).read()
ho = open(sys.argv[3]).read()

ctype = {
    "MxcfbUpdateData": "mxcfb_update_data",
    "MxcfbRect": "mxcfb_rect",
    "MxcfbAltBufferData": "mxcfb_alt_buffer_data",
}


def out(what, want, got):
    print("%s|%s|%s" % (what, want, got))


# What to drive with, from the Rust declarations themselves.
for name in ("WAVEFORM_MODE_GC16", "UPDATE_MODE_FULL", "TEMP_USE_AMBIENT",
             "FLAGS_NONE"):
    m = re.search(r"pub const %s: [iu]32 = (\d+);" % name, rs)
    n = re.search(r"^#define %s (\d+)$" % name, c, re.M)
    out(name, m.group(1) if m else "(not in mxcfb.rs)",
        n.group(1) if n else "(not in the C)")

# The two request numbers, from the Rust tests' own hex, which is 0012's
# static_assert value.
for name in ("MXCFB_SEND_UPDATE_V1", "MXCFB_WAIT_FOR_UPDATE_COMPLETE_V1"):
    m = re.search(r"assert_eq!\(%s, (0x[0-9a-fA-F_]+)\)" % name, rs)
    n = re.search(r"^#define %s (0x[0-9a-fA-F]+)UL$" % name, c, re.M)
    out(name,
        "0x%08x" % int(m.group(1).replace("_", ""), 16) if m else "(not in mxcfb.rs)",
        "0x%08x" % int(n.group(1), 16) if n else "(not in the C)")

# The layout, from the Rust's own offset assertions. The C states each one as a
# _Static_assert, so a mismatch is a compile error there and a named failure
# here.
for m in re.finditer(r"offset_of!\((Mxcfb\w+), (\w+)\), (\d+)\)", rs):
    want = "at %s" % m.group(3)
    text = "offsetof(struct %s, %s) == %s" % (ctype[m.group(1)], m.group(2),
                                              m.group(3))
    out("%s.%s" % (ctype[m.group(1)], m.group(2)), want,
        want if text in c else "(no such _Static_assert in the C)")

for m in re.finditer(r"size_of::<(Mxcfb\w+)>\(\), (\d+)\)", rs):
    want = "%s bytes" % m.group(2)
    text = "sizeof(struct %s) == %s" % (ctype[m.group(1)], m.group(2))
    out("sizeof %s" % ctype[m.group(1)], want,
        want if text in c else "(no such _Static_assert in the C)")

# The bound on the wait is the kernel's, and handover.rs is where this tree
# writes it down.
m = re.search(r"pub const WAIT_BOUND: Duration = Duration::from_millis\((\d+)\);",
              ho)
n = re.search(r"^#define WAIT_BOUND_MS (\d+)$", c, re.M)
out("WAIT_BOUND_MS", m.group(1) if m else "(not in handover.rs)",
    n.group(1) if n else "(not in the C)")
PY
)"

while IFS='|' read -r what want got; do
	[ -n "${what}" ] || continue
	assert_eq "${what} is the launcher's own value" "${want}" "${got}"
done <<EOF
${pins}
EOF

heading "the rotation and the pixel packing, against fb.rs"

maplog="${WORK}/map.log"
if "${testmap}" >"${maplog}" 2>&1; then
	pass "$(tail -1 "${maplog}")"
else
	fail "the rotation unit test failed"
	sed 's/^/          /' "${maplog}"
fi

heading "what it accepts, and everything it refuses"

TOOL="${WORK}/libra2-splash"
assert_ok "it accepts the generated asset" "${TOOL}" --check --asset "${asset}"
# And the halt face, which is the same header and the same byte count with a
# word in it. rcK hands the tool this file on every power off, so the reader
# that will draw it says so here rather than on a device that is going down.
assert_ok "and the powered-off face it is handed at every halt" \
	"${TOOL}" --check --asset "${cap_off_pgm}"

# A missing framebuffer is an ERROR, not a wait. The bound matters as much as
# the exit code: an init script that hangs here is a device that never
# finishes booting and has no console to say so.
start="$(date +%s)"
if timeout 5 "${TOOL}" --fb "${WORK}/no-such-framebuffer" --asset "${asset}" \
	>/dev/null 2>&1; then
	fail "it drew to a framebuffer that does not exist"
else
	rc=$?
	if [ "${rc}" = "124" ]; then
		fail "it HUNG on a missing framebuffer instead of failing"
	else
		pass "a missing framebuffer exits non-zero (${rc}), it does not wait"
	fi
fi
elapsed=$(($(date +%s) - start))
if [ "${elapsed}" -le 2 ]; then
	pass "and it came back at once (${elapsed}s)"
else
	fail "it took ${elapsed}s to report a missing framebuffer"
fi

# The asset reader, which is the other thing standing between a corrupt file
# and a screenful of whatever was next in memory.
bad="${WORK}/bad.pgm"

printf 'P6\n4 4\n255\n' >"${bad}"
head -c 48 /dev/zero >>"${bad}"
assert_refuses "it refuses a file that is not a P5 greymap" \
	"${TOOL}" --check --asset "${bad}"

printf 'P5\n4 4\n65535\n' >"${bad}"
head -c 32 /dev/zero >>"${bad}"
assert_refuses "it refuses 16-bit grey, which it cannot read a byte at a time" \
	"${TOOL}" --check --asset "${bad}"

head -c $((got_bytes - 1000)) "${asset}" >"${bad}"
assert_refuses "it refuses a truncated asset rather than drawing the rest as noise" \
	"${TOOL}" --check --asset "${bad}"

cat "${asset}" >"${bad}"
printf 'extra' >>"${bad}"
assert_refuses "it refuses an asset with more data than its header claims" \
	"${TOOL}" --check --asset "${bad}"

assert_refuses "it refuses an asset that is not there" \
	"${TOOL}" --check --asset "${WORK}/nothing-here.pgm"

assert_refuses "and an argument it does not know" "${TOOL}" --paint-it-blue

# --explicit is a flag it knows, which is worth a runtime check as well as a
# reading of the source: the whole failure this round fixes was a draw that
# reported success and did nothing, and a flag typo in the init script would be
# the same shape of thing again. There is no framebuffer here to drive, so what
# is checked is that the tool refuses for the RIGHT reason.
if out="$("${TOOL}" --explicit --fb "${WORK}/no-such-framebuffer" \
	--asset "${asset}" 2>&1)"; then
	fail "it drew to a framebuffer that does not exist"
else
	assert_not_contains "--explicit is a flag it knows" "${out}" "unknown argument"
	assert_contains "and it still fails on the framebuffer, not on the flag" \
		"${out}" "cannot open"
fi
assert_ok "it validates an asset with --check and --explicit together" \
	"${TOOL}" --check --explicit --asset "${asset}"
explicit_check="$("${TOOL}" --check --explicit --asset "${asset}" 2>&1)"
assert_contains "and says out loud that --check has no panel to update" \
	"${explicit_check}" "--check touches no framebuffer"
assert_contains "the usage names the flag" "$("${TOOL}" --help)" "--explicit"

# ---------------------------------------------------------------------------
heading "boot: after the display comes up, and nothing between"

INIT="${MAINLINE}/etc/init.d/S21libra2-splash"
assert_file "S21libra2-splash is in the mainline overlay" "${INIT}"
if [ -x "${INIT}" ]; then
	pass "and it is executable, which rcS requires"
else
	fail "S21libra2-splash is not executable, so rcS will step over it"
fi

# rcS runs /etc/init.d/S??* in numerical order, so the ordering IS the file
# name. The splash must come after the display stack (there is no /dev/fb0
# before it) and before everything that follows, so the picture is up for the
# whole of the rest of the boot.
before="${MAINLINE}/etc/init.d/S20libra2-display"
assert_file "the display bring-up is S20libra2-display" "${before}"
s21="$(basename "${INIT}")"
s20="$(basename "${before}")"
if [ "${s20}" \< "${s21}" ]; then
	pass "rcS runs ${s20} before ${s21}: the panel exists before anything draws on it"
else
	fail "${s21} sorts before ${s20}, so it would draw before there is a framebuffer"
fi
for after in S30libra2-usbnet S40libra2-wifi S45libra2-power S46libra2-powerkey; do
	if [ "${s21}" \< "${after}" ]; then
		pass "and before ${after}"
	else
		fail "${s21} does not sort before ${after}"
	fi
done

init="$(cat "${INIT}" 2>/dev/null || true)"
assert_contains "it draws at boot from start()" "${init}" 'draw "boot"'
assert_contains "it checks the framebuffer is there first" "${init}" "/dev/fb0"
assert_contains "and it can never fail the boot" "${init}" "return 0"

# AND THE BOOT DRAW ASKS FOR NOTHING. At S21 nothing has opened /dev/fb0 yet,
# so nothing holds the driver's update latch and deferred-io drives this frame
# on its own. An --explicit here would take the latch before the launcher
# existed, on the one path where the old behaviour is right.
assert_not_contains "and it does NOT ask for an explicit update at boot" \
	"${init}" 'draw "boot" --explicit'

# ---------------------------------------------------------------------------
heading "power off: one draw, reached by every path"

# rcK runs the same scripts in REVERSE order, so S21's stop runs after
# everything above it has stopped and before S20, which deliberately leaves
# the display stack up on the way out. That is what makes one draw enough for
# all four power-off paths: the launcher's button, the held power key, the
# daemon's low-battery halt and a person typing poweroff all end in
# /sbin/poweroff, and busybox init runs rcK before it kills anything.
assert_contains "it draws again on the way down, from stop()" "${init}" 'draw "shutdown"'

# AND THAT ONE ASKS THE DRIVER OUTRIGHT. rcK runs while the launcher is still
# an opener of /dev/fb0, so the latch it took at its first paint is still held
# and deferred-io is passive. Without the flag the frame is composed into a
# mapping the driver has been told to ignore, which is build 317's
# "shutdown: drawn" onto a glass that showed nothing.
assert_contains "and asks for an explicit update, because the latch is held by then" \
	"${init}" 'draw "shutdown" --explicit'
# ROUND 17C: and it draws the POWERED-OFF face, not the boot one. The reader is
# left looking at this picture until they switch the device back on, so it says
# what happened rather than looking like a boot that stopped.
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "and it draws the powered-off face" "${init}" \
	'draw "shutdown" --explicit --asset "${SPLASH_OFF}"'
assert_contains "which is the asset the p1 build installs" "${init}" \
	"SPLASH_OFF=/usr/share/libra2-linux/splash-off.pgm"
# ROUND 17C B3: and the LAST BOOK READ comes first when the launcher has left
# one. The launcher composes /var/lib/libra2/reader/face-off.pgm on the way back
# from an app and on the way into a sleep, and removes it when there is no book
# any more, so a file that is there is always this device's current book. The
# splash is what a device that has read nothing gets, which is why the two
# assertions above still hold: that draw is the else branch.
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "and the last book read comes before it when the launcher left one" \
	"${init}" 'if [ -s "${FACE_OFF}" ]; then'
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "which it draws by name, explicitly like the other one" "${init}" \
	'draw "shutdown" --explicit --asset "${FACE_OFF}"'
assert_contains "from the path the launcher writes it at" "${init}" \
	"FACE_OFF=/var/lib/libra2/reader/face-off.pgm"
# -s and not -e, because a zero length file is a write that did not finish and
# the splash is a better answer to that than a black panel.
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_not_contains "and an empty file is not a face" "${init}" '[ -e "${FACE_OFF}" ]'
# The launcher's own constant, so a path changed in one place and not the other
# fails here rather than on a device that has already switched itself off.
FACE_RS="${REPO}/mainline/src/libra2-launcher2/libra2-ui/src/face.rs"
assert_file "the launcher composes the face in src/face.rs" "${FACE_RS}"
face_rs="$(cat "${FACE_RS}" 2>/dev/null || true)"
assert_contains "and it writes it where S21 looks for it" "${face_rs}" \
	'pub const DIR: &str = "/var/lib/libra2/reader";'
assert_contains "under the name S21 looks for" "${face_rs}" \
	'pub const OFF_FILE: &str = "face-off.pgm";'
# And the SLEEPING face's fallback is part A's third asset, by the same rule.
assert_contains "and the sleeping face falls back to part A's own asset" "${face_rs}" \
	'pub const SPLASH_SLEEP: &str = "/usr/share/libra2-linux/splash-sleep.pgm";'
# Neither face may carry the product's name: the two words are what the device
# is doing, and the name lives in the os-name file and nowhere else that ships.
assert_contains "the sleeping face says one word" "${face_rs}" \
	'Word::Sleeping => "Sleeping",'
assert_contains "and the powered-off face says the other" "${face_rs}" \
	'Word::PoweredOff => "Powered off",'
assert_not_contains "and the boot draw still takes the tool's own default asset" \
	"${init}" 'draw "boot" --asset'
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "the draw passes what it is given straight to the tool" "${init}" \
	'"${SPLASH}" "$@"'
# The tool's own outcome line, the marker and what the driver answered, has to
# reach display.log or the acceptance for this round cannot be read off a
# device that has already switched itself off.
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "and logs what the tool said, which is where the marker lands" \
	"${init}" 'say "${when}: $(one_line "${out}")"'
if [ "${s21}" \< "S46libra2-powerkey" ]; then
	pass "rcK reaches ${s21}'s stop after S46libra2-powerkey's, in reverse order"
else
	fail "${s21} would stop before the power key watcher"
fi
if [ "${s20}" \< "${s21}" ]; then
	pass "and before ${s20}'s, which leaves the display stack up"
else
	fail "${s20} would stop before ${s21} draws"
fi

# The initiators must NOT draw as well: two draws on one halt is two waveforms
# and the reader watches the second replace the first.
pk="$(cat "${MAINLINE}/etc/init.d/S46libra2-powerkey" 2>/dev/null || true)"
# shellcheck disable=SC2001  # a regex sed handles and bash expansion does not
pk_code="$(sed 's/#.*//' <<<"${pk}")"
assert_not_contains "the power-key watcher does not draw as well" "${pk_code}" \
	"libra2-splash"
assert_contains "it still powers off, which is what reaches the draw" "${pk_code}" \
	"poweroff"

POWERD="${REPO}/br2-external/package/libra2-powerd/src/powerd.c"
assert_file "the daemon source exists" "${POWERD}"
powerd="$(cat "${POWERD}" 2>/dev/null || true)"
assert_contains "the daemon halts through the poweroff command, so rcK draws for it too" \
	"${powerd}" "poweroff_command"

# ---------------------------------------------------------------------------
heading "suspend: pm draws before the sleep state, and nothing after"

PM="${OVERLAY}/usr/sbin/pm"
assert_file "the pm tool exists" "${PM}"
pm="$(cat "${PM}" 2>/dev/null || true)"

# NOT --explicit, and that is a finding rather than a decision. The suspend
# fallback is swallowed by the same latch the shutdown draw was, whenever the
# launcher or KOReader still has /dev/fb0 open. pm is not round 7c-2's file and
# the suspend path is not its change, so the call is left exactly as it is and
# DEVIATIONS 396 says so out loud. This assertion is deliberately about the
# call being there and not about its arguments.
draw_line="$(grep -n 'run_quiet libra2-splash' "${PM}" | head -1 | cut -d: -f1)"
# shellcheck disable=SC2016  # literal script text to find, not an expansion
state_line="$(grep -n 'sysfs_write "${SLEEP_STATE}" "${POWER_STATE}"' "${PM}" |
	head -1 | cut -d: -f1)"
if [ -n "${draw_line}" ]; then
	pass "pm draws the splash (line ${draw_line})"
else
	fail "pm does not draw the splash at all"
fi
if [ -n "${draw_line}" ] && [ -n "${state_line}" ] && [ "${draw_line}" -lt "${state_line}" ]; then
	pass "before the sleep-state write (line ${state_line}), which is where execution stops"
else
	fail "the draw must come before the sleep-state write; draw ${draw_line:-nowhere}, write ${state_line:-nowhere}"
fi
assert_contains "and it steps over a missing tool rather than failing to suspend" \
	"${pm}" "command -v libra2-splash"

# Nothing draws on resume. A line of text on top of a full-screen mark is
# worse than either, and the launcher has no resume hook to clear it with -
# which is written down in pm and in DEVIATIONS rather than papered over.
resume_draws="$(sed -n "${state_line},\$p" "${PM}" | sed 's/#.*//' |
	grep -c 'run_quiet libra2-splash\|fbink ' || true)"
assert_eq "nothing is drawn on the way back" "${resume_draws}" "0"
assert_contains "and pm records the launcher hook that would clear it" "${pm}" \
	"SIGUSR1"

finish

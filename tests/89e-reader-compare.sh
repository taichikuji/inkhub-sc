#!/usr/bin/env bash
#
# Reader round 10, item 3: the comparison harness.
#
# tools/reader-compare.py takes a stock screenshot of a reading page and our
# render of the same page and says where the two disagree. Everything it prints
# is a claim about pixels, so everything here is checked against pixels this
# file drew itself.
#
# THE FIXTURE PAIR. Two synthetic 1264 by 1680 frames with a body of eight
# lines at a pitch of 140 and an ink height of 67, six words to a line except
# one short line of two, every word 150 px wide with two 5 px gaps inside it
# and 30 px between words. The body is IDENTICAL in both. The chrome is not:
# fixture A wears stock's bars-hidden shape (a header band, a footer band and
# the book's own full-width progress track at y 1663, below the footer), and
# fixture B wears the bars-shown shape (a status strip, a top bar and the two
# full-width hairlines at y 158 and y 1344). That pair is the point of the
# file: photos.md 4.2 measured that hiding the bars does not move the page by a
# pixel, so a harness that called those two frames different would be useless
# at the bench, and one that could not find the block at all in the first would
# be worse.
#
# It asks five things.
#
#   1. Does it carry anything in with it? It runs in the build container where
#      pip has never been run, so every import is checked against the
#      interpreter's own standard library list.
#   2. Does it read the pixels? The same body is written as eight PNGs -
#      greyscale at 1, 2, 4, 8 and 16 bits, RGB, palette, and one with all five
#      row filters cycling - and every one must measure the same.
#   3. Does it measure? Every number in the report is compared against the
#      fixture's own geometry, which this file chose and can therefore state.
#   4. Does it notice? A body moved three pixels down, and a line with one word
#      fewer on it, each has to come back as a difference with the right name
#      on it.
#   5. Does it fail loud? A missing file, a file that is not a PNG, an
#      interlaced one, two frames of different sizes, a nonsense argument: each
#      is an exit code and a sentence, not a report full of zeroes.
#
# No network, no image library, no device. It is 89e and not 90 because
# test.sh sends [0-8]*.sh to stage 1 and 9*.sh to the privileged loop-device
# stage, and nothing here needs a loop device. It sits after 89d-dictionary.sh.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

TOOL="${REPO}/tools/reader-compare.py"
DOC="${REPO}/docs/reader/round-10-fonts.md"
WORK=/tmp/libra2-reader-compare-test

rm -rf "${WORK}"
mkdir -p "${WORK}"

# report_lines TEXT - turn a PASS/FAIL report from one of the python blocks
# below into this file's own assertions, one each.
#
# The blocks print a line per claim rather than exiting non-zero, so a run that
# finds four things wrong says all four. Anything else on stdout is a failure
# by itself: a python block that printed a traceback would otherwise be a
# silent green. This is 89d's idiom and the reason is the same.
report_lines() {
	local text="$1"
	local line
	while IFS= read -r line; do
		[ -n "${line}" ] || continue
		case "${line}" in
		"PASS "*) pass "${line#PASS }" ;;
		"FAIL "*) fail "${line#FAIL }" ;;
		*) fail "the report printed something that is not a claim: ${line}" ;;
		esac
	done <<<"${text}"
}

# ---------------------------------------------------------------------------
heading "the tool exists, and carries nothing in with it"

assert_file "tools/reader-compare.py exists" "${TOOL}"
if [ -x "${TOOL}" ]; then
	pass "and is executable"
else
	fail "tools/reader-compare.py is not executable"
fi

if [ -f "${TOOL}" ]; then
	assert_eq "its shebang is python3" "#!/usr/bin/env python3" \
		"$(head -1 "${TOOL}")"
	assert_ok "it compiles under this python" python3 -m py_compile "${TOOL}"

	strays=""
	found=0
	while IFS= read -r module; do
		found=$((found + 1))
		if python3 -c 'import sys; raise SystemExit(0 if sys.argv[1] in sys.stdlib_module_names else 1)' \
			"${module}"; then
			continue
		fi
		strays="${strays} ${module}"
	done < <(sed -n 's/^import \([a-zA-Z0-9_]*\).*/\1/p;s/^from \([a-zA-Z0-9_]*\) import.*/\1/p' "${TOOL}" | sort -u)
	if [ "${found}" -eq 0 ]; then
		fail "no import lines found at all, so nothing was checked"
	elif [ -z "${strays}" ]; then
		pass "all ${found} of its imports are standard library modules"
	else
		fail "it imports${strays}, which the build container does not promise"
	fi

	tool_text="$(cat "${TOOL}")"
	# The house rule is no em-dash anywhere, including in this file, so the
	# character is built from its code point rather than typed.
	emdash="$(printf '\u2014')"
	assert_not_contains "no em-dash anywhere in it" "${tool_text}" "${emdash}"
	assert_contains "it says it is not OCR" "${tool_text}" "WHAT THIS IS NOT"
	assert_contains "and it names the exit codes" "${tool_text}" "EXIT STATUS"
fi

# ---------------------------------------------------------------------------
heading "the fixture pair, drawn here so its numbers are known"

cat >"${WORK}/mkfixture.py" <<'PYEOF'
#!/usr/bin/env python3
"""Draw the fixture frames tests/89e-reader-compare.sh measures.

Nothing here is imported from the tool under test: this writes PNGs the long
way round so that a bug shared between a writer and a reader cannot hide.

The body is the same in every frame:
  8 lines, the first at row 256, pitch 140, ink height 67
  6 words a line except line 4, which has 2
  a word is 150 px wide: 45 ink, 5 paper, 50 ink, 5 paper, 45 ink
  words start at x 96 + 180 k, so the block runs x 96 to 1145
  a 10 px descender stub hangs under the first word of every line
"""
import struct
import sys
import zlib

W, H = 1264, 1680
FIRST_ROW = 256
PITCH = 140
INK_H = 67
CAP_H = 51            # rows of full-height ink, so the baseline is row 50
WORD_W = 150
WORD_STEP = 180
LEFT = 96
LINES = 8
SHORT_LINE = 3        # zero based: line 4 on the page
WORDS = 6
SHORT_WORDS = 2
SEGMENTS = ((0, 45), (50, 50), (105, 45))   # (offset, width) inside a word


def blank():
    return [bytearray([255] * W) for _ in range(H)]


def box(px, x0, x1, y0, y1, level=0):
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            px[y][x] = level


def word_boxes(line):
    n = SHORT_WORDS if line == SHORT_LINE else WORDS
    return [(LEFT + WORD_STEP * k, LEFT + WORD_STEP * k + WORD_W - 1)
            for k in range(n)]


def draw_body(px, shift=0, drop_word_on=None):
    for i in range(LINES):
        top = FIRST_ROW + PITCH * i + shift
        boxes = word_boxes(i)
        if drop_word_on == i:
            # One word fewer on that line, which is what a reflow looks like
            # from the outside: the same rows, one box less on them.
            boxes = boxes[:-1]
        for wx0, _wx1 in boxes:
            for off, width in SEGMENTS:
                box(px, wx0 + off, wx0 + off + width - 1, top, top + CAP_H - 1)
        first = boxes[0][0]
        box(px, first + 20, first + 29, top + CAP_H, top + INK_H - 1)


def draw_chrome_hidden(px):
    box(px, 400, 800, 48, 68)            # header caps
    box(px, 400, 800, 1610, 1630)        # footer caps
    box(px, 0, 265, 1661, 1665)          # the book's progress fill, 21 %
    box(px, 0, W - 1, 1663, 1663)        # on its full-width track


def draw_chrome_shown(px):
    box(px, 40, 1200, 20, 45)            # status strip
    box(px, 30, 1230, 84, 131)           # top bar
    box(px, 0, W - 1, 158, 158)          # the top hairline
    box(px, 0, W - 1, 1344, 1344)        # the bottom hairline
    box(px, 500, 760, 1410, 1430)        # PAGE n OF m
    box(px, 130, 1133, 1512, 1512)       # the slider track
    box(px, 74, 1200, 1580, 1627)        # the footer's bottom row


def paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def encode(raw_rows, bpp, filters):
    out = bytearray()
    prev = bytearray(len(raw_rows[0]))
    for y, raw in enumerate(raw_rows):
        ft = filters[y % len(filters)]
        line = bytearray(len(raw))
        for i in range(len(raw)):
            left = raw[i - bpp] if i >= bpp else 0
            up = prev[i]
            ul = prev[i - bpp] if i >= bpp else 0
            if ft == 0:
                v = raw[i]
            elif ft == 1:
                v = raw[i] - left
            elif ft == 2:
                v = raw[i] - up
            elif ft == 3:
                v = raw[i] - ((left + up) >> 1)
            else:
                v = raw[i] - paeth(left, up, ul)
            line[i] = v & 0xFF
        out.append(ft)
        out += line
        prev = bytearray(raw)
    return bytes(out)


def chunk(kind, body):
    return (struct.pack(">I", len(body)) + kind + body
            + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF))


def write(path, px, colour=0, depth=8, interlace=0, filters=(0,)):
    palette = b""
    raw_rows = []
    for row in px:
        if colour == 0 and depth == 8:
            raw = bytearray(row)
        elif colour == 0 and depth == 16:
            raw = bytearray()
            for v in row:
                raw += struct.pack(">H", v * 257)
        elif colour == 0 and depth in (1, 2, 4):
            top = (1 << depth) - 1
            per = 8 // depth
            raw = bytearray((W + per - 1) // per)
            for x, v in enumerate(row):
                s = top if v == 255 else 0
                raw[x // per] |= s << (8 - depth * (x % per + 1))
        elif colour == 2:
            raw = bytearray()
            for v in row:
                raw += bytes((v, v, v))
        elif colour == 3:
            raw = bytearray(1 if v == 255 else 0 for v in row)
        else:
            raise SystemExit("colour type %d is not one this writes" % colour)
        raw_rows.append(raw)
    if colour == 3:
        palette = bytes((0, 0, 0, 255, 255, 255))

    chans = {0: 1, 2: 3, 3: 1}[colour]
    bpp = max(1, chans * depth // 8)
    blob = bytearray(b"\x89PNG\r\n\x1a\n")
    blob += chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, depth, colour,
                                       0, 0, interlace))
    if palette:
        blob += chunk(b"PLTE", palette)
    blob += chunk(b"IDAT", zlib.compress(encode(raw_rows, bpp, filters), 6))
    blob += chunk(b"IEND", b"")
    with open(path, "wb") as fh:
        fh.write(bytes(blob))


def main(outdir):
    hidden = blank()
    draw_body(hidden)
    draw_chrome_hidden(hidden)

    shown = blank()
    draw_body(shown)
    draw_chrome_shown(shown)

    moved = blank()
    draw_body(moved, shift=3)
    draw_chrome_shown(moved)

    reflowed = blank()
    draw_body(reflowed, drop_word_on=1)
    draw_chrome_shown(reflowed)

    write(outdir + "/a-hidden.png", hidden, colour=0, depth=8)
    write(outdir + "/b-shown.png", shown, colour=2, depth=8)
    write(outdir + "/b-moved.png", moved, colour=0, depth=8)
    write(outdir + "/b-reflowed.png", reflowed, colour=0, depth=8)

    # The same body, eight ways, for the decoder.
    write(outdir + "/shape-grey1.png", hidden, colour=0, depth=1)
    write(outdir + "/shape-grey2.png", hidden, colour=0, depth=2)
    write(outdir + "/shape-grey4.png", hidden, colour=0, depth=4)
    write(outdir + "/shape-grey16.png", hidden, colour=0, depth=16)
    write(outdir + "/shape-rgb.png", hidden, colour=2, depth=8)
    write(outdir + "/shape-palette.png", hidden, colour=3, depth=8)
    write(outdir + "/shape-filters.png", hidden, colour=0, depth=8,
          filters=(0, 1, 2, 3, 4))
    write(outdir + "/shape-interlaced.png", hidden, colour=0, depth=8,
          interlace=1)

    # RGB at 4 bits is not a PNG. The header says so and the data does not
    # match it, which is exactly what must be refused rather than unpacked at
    # a stride somebody guessed.
    write(outdir + "/shape-impossible.png", hidden, colour=0, depth=8)
    blob = bytearray(open(outdir + "/shape-impossible.png", "rb").read())
    blob[24] = 4      # IHDR bit depth
    blob[25] = 2      # IHDR colour type
    blob[29:33] = struct.pack(">I", zlib.crc32(blob[12:29]) & 0xFFFFFFFF)
    open(outdir + "/shape-impossible.png", "wb").write(bytes(blob))

    # Half a frame, for the size refusal.
    small = [bytearray([255] * W) for _ in range(4)]
    globals()["H"] = 4
    write(outdir + "/tiny.png", small, colour=0, depth=8)
    globals()["H"] = 1680

    with open(outdir + "/not-a.png", "wb") as fh:
        fh.write(b"this is not a PNG, it is a sentence\n")

    print("fixtures written")


if __name__ == "__main__":
    main(sys.argv[1])
PYEOF

if out="$(python3 "${WORK}/mkfixture.py" "${WORK}" 2>&1)"; then
	assert_eq "the fixture generator ran" "fixtures written" "${out}"
else
	fail "the fixture generator failed: ${out}"
fi

for f in a-hidden.png b-shown.png b-moved.png b-reflowed.png; do
	assert_file "fixture ${f} was written" "${WORK}/${f}"
done

# ---------------------------------------------------------------------------
heading "the pair with the same body and different chrome measures the same"

pair_out="$(python3 "${TOOL}" --stock "${WORK}/a-hidden.png" \
	--ours "${WORK}/b-shown.png" --report "${WORK}/pair.txt" \
	--diff "${WORK}/pair-diff.png" 2>&1)"
pair_status=$?
assert_eq "the harness exits 0 on two frames whose bodies agree" \
	"0" "${pair_status}"
assert_file "and wrote the report where it was told" "${WORK}/pair.txt"
assert_file "and the diff image" "${WORK}/pair-diff.png"

pair="$(cat "${WORK}/pair.txt" 2>/dev/null || true)"
assert_contains "the report also went to stdout" "${pair_out}" \
	"$(printf '%s\n' "${pair}" | sed -n '1,12p')"

quiet_out="$(python3 "${TOOL}" --stock "${WORK}/a-hidden.png" \
	--ours "${WORK}/b-shown.png" --quiet --report "${WORK}/quiet.txt" 2>&1)"
assert_eq "and --quiet writes the file and says nothing" "" "${quiet_out}"
assert_eq "with the same bytes in it" \
	"$(cat "${WORK}/pair.txt")" "$(cat "${WORK}/quiet.txt")"

assert_contains "the report names its own format version" "${pair}" \
	"reader-compare 1"
for section in "== the body block ==" "== the lines ==" "== the words ==" \
	"== the verdict =="; do
	assert_contains "it has the section ${section}" "${pair}" "${section}"
done
assert_contains "the block table's columns are named" "${pair}" \
	"measure                       A        B     diff"
assert_contains "the line table's columns are named" "${pair}" \
	"n    rows          base   ink x         words  first        last"
assert_contains "A found its block under the header band" "${pair}" \
	"A top    the header band, rows 48 to 68"
assert_contains "and above the footer band, not the progress track" "${pair}" \
	"A bottom the footer band, rows 1610 to 1630"
assert_contains "B found its block under the top hairline" "${pair}" \
	"B top    the hairline at y 158"
assert_contains "and above the bottom one" "${pair}" \
	"B bottom the hairline at y 1344"
assert_contains "the boundaries are shown and not scored" "${pair}" \
	"not scored, the chrome decides this"
assert_not_contains "and no ink run straddled a boundary" "${pair}" "WARN"
assert_contains "and the verdict is that they are the same" "${pair}" \
	"SAME within 2 px"

# Every number in the block table, against the geometry the fixture drew.
block_report="$(python3 - "${WORK}/pair.txt" <<'PYEOF'
import re
import sys

text = open(sys.argv[1]).read()
want = {
    "top boundary": (69, 159),
    "bottom boundary": (1609, 1343),
    "line count": (8, 8),
    "word count": (44, 44),
    "first ink row": (256, 256),
    "last ink row": (1302, 1302),
    "left ink extent": (96, 96),
    "right ink extent": (1145, 1145),
    "left margin": (96, 96),
    "right margin": (118, 118),
    "baseline pitch": (140, 140),
    "line ink height": (67, 67),
}
for name, (wa, wb) in sorted(want.items()):
    m = re.search(r"^  %s\s+(-?\d+)\s+(-?\d+)\s" % re.escape(name),
                  text, re.M)
    if not m:
        print("FAIL the block table has no row for %s" % name)
        continue
    ga, gb = int(m.group(1)), int(m.group(2))
    if (ga, gb) == (wa, wb):
        print("PASS %s is %d in A and %d in B" % (name, wa, wb))
    else:
        print("FAIL %s is %d/%d, expected %d/%d" % (name, ga, gb, wa, wb))

pitches = re.search(r"^  A pitches\s+(.*)$", text, re.M)
if pitches and pitches.group(1).split() == ["140"] * 7:
    print("PASS every one of the seven gaps in A is 140, not just the median")
else:
    print("FAIL A pitches reads %r" % (pitches.group(1) if pitches else None))
PYEOF
)"
report_lines "${block_report}"

# Every line, and every word box on it.
line_report="$(python3 - "${WORK}/pair.txt" <<'PYEOF'
import re
import sys

text = open(sys.argv[1]).read()

LEFT, STEP, WIDTH = 96, 180, 150
rows = re.findall(r"^  (\d+)\s+([AB])\s+(\d+)-(\d+)\s+(\d+)\s+(\d+)-(\d+)"
                  r"\s+(\d+)\s+(\d+-\d+)\s+(\d+-\d+)$", text, re.M)
if len(rows) != 16:
    print("FAIL the line table has %d rows, expected 16" % len(rows))
else:
    print("PASS the line table has eight lines for each of A and B")

bad = [] if rows else ["the line table could not be read at all"]
for n, tag, y0, y1, base, x0, x1, words, first, last in rows:
    i = int(n) - 1
    top = 256 + 140 * i
    count = 2 if i == 3 else 6
    right = LEFT + STEP * (count - 1) + WIDTH - 1
    got = (int(y0), int(y1), int(base), int(x0), int(x1), int(words),
           first, last)
    exp = (top, top + 66, top + 50, LEFT, right, count,
           "%d-%d" % (LEFT, LEFT + WIDTH - 1),
           "%d-%d" % (LEFT + STEP * (count - 1), right))
    if got != exp:
        bad.append("line %s%s is %r, expected %r" % (n, tag, got, exp))
if bad:
    for b in bad:
        print("FAIL %s" % b)
else:
    print("PASS every line's rows, baseline, extents, word count and end "
          "boxes are the ones drawn")

boxes = re.findall(r"^  (\d+)\s+([AB])\s+gap (\d+)\s+ink (\d+)\s+(.*)$",
                   text, re.M)
if len(boxes) != 16:
    print("FAIL the word table has %d rows, expected 16" % len(boxes))
else:
    print("PASS the word table has a row per line per frame")
wrong = [] if boxes else ["the word table could not be read at all"]
for n, tag, gap, ink, rest in boxes:
    i = int(n) - 1
    count = 2 if i == 3 else 6
    want = ["%d-%d" % (LEFT + STEP * k, LEFT + STEP * k + WIDTH - 1)
            for k in range(count)]
    if rest.split() != want:
        wrong.append("line %s%s boxes are %r" % (n, tag, rest))
    if int(gap) != 13:
        wrong.append("line %s%s used a word gap of %s, not 13" % (n, tag, gap))
    # 140 ink columns a word over 51 rows, and a 10 by 16 descender stub.
    if int(ink) != count * 140 * 51 + 160:
        wrong.append("line %s%s reports %s ink px, expected %d"
                     % (n, tag, ink, count * 140 * 51 + 160))
if wrong:
    for x in wrong:
        print("FAIL %s" % x)
else:
    print("PASS the 5 px gaps inside a word merged and the 30 px gaps "
          "between words did not, at a threshold of 13 px")
PYEOF
)"
report_lines "${line_report}"

# ---------------------------------------------------------------------------
heading "the decoder reads the same body out of every PNG shape"

for shape in grey1 grey2 grey4 grey16 rgb palette filters; do
	if out="$(python3 "${TOOL}" --stock "${WORK}/a-hidden.png" \
		--ours "${WORK}/shape-${shape}.png" --quiet 2>&1)"; then
		pass "shape-${shape}.png measures identical to the 8 bit grey original"
	else
		fail "shape-${shape}.png did not measure the same: ${out}"
	fi
done

# ---------------------------------------------------------------------------
heading "a body that moved, and a line that reflowed"

python3 "${TOOL}" --stock "${WORK}/a-hidden.png" --ours "${WORK}/b-moved.png" \
	--quiet --report "${WORK}/moved.txt"
assert_eq "three pixels down is a difference, and the exit code is 1" \
	"1" "$?"
python3 "${TOOL}" --stock "${WORK}/a-hidden.png" \
	--ours "${WORK}/b-reflowed.png" --quiet --report "${WORK}/reflowed.txt"
assert_eq "a line with one word fewer is a difference too" "1" "$?"

# The counts are compared exactly and not against the pixel tolerance: a word
# more on a line is never a word that drifted two pixels. A tolerance of 100 px
# swallows the three pixel shift and must not swallow the reflow.
python3 "${TOOL}" --stock "${WORK}/a-hidden.png" --ours "${WORK}/b-moved.png" \
	--quiet --tolerance 100
assert_eq "a tolerance of 100 px does swallow a three pixel shift" "0" "$?"
python3 "${TOOL}" --stock "${WORK}/a-hidden.png" \
	--ours "${WORK}/b-reflowed.png" --quiet --tolerance 100
assert_eq "and does not swallow a word that is not there" "1" "$?"

change_report="$(python3 - "${WORK}/moved.txt" "${WORK}/reflowed.txt" <<'PYEOF'
import re
import sys

moved = open(sys.argv[1]).read()
reflowed = open(sys.argv[2]).read()


def row(text, name):
    m = re.search(r"^  %s\s+(-?\d+)\s+(-?\d+)\s+([-+]\d+)(.*)$"
                  % re.escape(name), text, re.M)
    return (int(m.group(1)), int(m.group(2)), int(m.group(3)),
            "DIFF" in m.group(4)) if m else None


for text, tag, name, want in (
        (moved, "moved", "first ink row", (256, 259, 3, True)),
        (moved, "moved", "last ink row", (1302, 1305, 3, True)),
        (moved, "moved", "baseline pitch", (140, 140, 0, False)),
        (moved, "moved", "line count", (8, 8, 0, False)),
        (moved, "moved", "word count", (44, 44, 0, False)),
        (reflowed, "reflowed", "word count", (44, 43, -1, True)),
        (reflowed, "reflowed", "line count", (8, 8, 0, False)),
        (reflowed, "reflowed", "first ink row", (256, 256, 0, False)),
        (reflowed, "reflowed", "right ink extent", (1145, 1145, 0, False))):
    got = row(text, name)
    if got is None:
        print("FAIL the %s report has no row for %s" % (tag, name))
    elif got == want:
        print("PASS %s: %s reads %d, %d, %+d%s"
              % (tag, name, want[0], want[1], want[2],
                 " and is flagged" if want[3] else " and is not flagged"))
    else:
        print("FAIL %s: %s reads %r, expected %r" % (tag, name, got, want))

if re.search(r"^       diff: top \+3  base \+3  bottom \+3  left \+0  "
             r"right \+0  words \+0", moved, re.M):
    print("PASS every line of the moved body reports the same three pixels")
else:
    print("FAIL no line of the moved report reads top +3 base +3 bottom +3")

# The reflowed frame lost the last word of line 2 only. Its right ink extent on
# that line drops by one word step, and no other line moves at all.
m = re.search(r"^  2\s+B\s+396-462\s+446\s+96-(\d+)\s+(\d+)\s", reflowed,
              re.M)
if m and (int(m.group(1)), int(m.group(2))) == (965, 5):
    print("PASS line 2 of the reflowed frame is five words ending at x 965")
else:
    print("FAIL line 2 of the reflowed frame reads %r"
          % (m.groups() if m else None))
others = re.findall(r"^       same within 2 px$", reflowed, re.M)
if len(others) == 7:
    print("PASS and the other seven lines are untouched")
else:
    print("FAIL %d lines came back unchanged, expected 7" % len(others))
PYEOF
)"
report_lines "${change_report}"

# ---------------------------------------------------------------------------
heading "the diff image"

diff_report="$(python3 - "${WORK}/pair-diff.png" <<'PYEOF'
import struct
import sys
import zlib

blob = open(sys.argv[1], "rb").read()
if blob[:8] != b"\x89PNG\r\n\x1a\n":
    print("FAIL the diff image is not a PNG")
    raise SystemExit
w, h, depth, colour, comp, filt, il = struct.unpack(">IIBBBBB", blob[16:29])
if (w, h) == (1264, 1680):
    print("PASS the diff image is the size of the frames, 1264 by 1680")
else:
    print("FAIL the diff image is %d by %d" % (w, h))
if (depth, colour, il) == (8, 2, 0):
    print("PASS and is 8 bit RGB, not interlaced")
else:
    print("FAIL the diff image is depth %d colour %d interlace %d"
          % (depth, colour, il))

idat = b""
pos = 8
while pos + 8 <= len(blob):
    length = struct.unpack(">I", blob[pos:pos + 4])[0]
    kind = blob[pos + 4:pos + 8]
    if kind == b"IDAT":
        idat += blob[pos + 8:pos + 8 + length]
    pos += 12 + length
raw = zlib.decompress(idat)
stride = w * 3

# Six colours and no others, and the green channel tells them apart on its own
# (255, 0, 40, 80, 140, 120 are all different). So the check is: every green
# byte is one of the six, and the red and blue bytes are the ones that green
# implies. Both are byte translations, which keeps a 2.1 megapixel image out of
# a Python loop.
NAMED = {
    255: (255, 255, b"paper"),
    0: (0, 0, b"ink in both"),
    40: (220, 40, b"ink in A only"),
    80: (40, 220, b"ink in B only"),
    140: (0, 60, b"the A guide"),
    120: (230, 0, b"the B guide"),
}
unknown = bytes(0 if v in NAMED else 1 for v in range(256))
to_red = bytes(NAMED[v][0] if v in NAMED else 0 for v in range(256))
to_blue = bytes(NAMED[v][1] if v in NAMED else 0 for v in range(256))

counts = dict.fromkeys(NAMED, 0)
strays = 0
mismatched = 0
for y in range(h):
    ft = raw[y * (stride + 1)]
    if ft != 0:
        print("FAIL diff row %d uses filter %d; this writer uses none" % (y, ft))
        raise SystemExit
    line = raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)]
    r, g, b = line[0::3], line[1::3], line[2::3]
    strays += g.translate(unknown).count(1)
    if g.translate(to_red) != r or g.translate(to_blue) != b:
        mismatched += 1
    for v in NAMED:
        counts[v] += g.count(v)

if strays:
    print("FAIL %d pixels of the diff are a colour nothing named" % strays)
elif mismatched:
    print("FAIL %d rows carry a colour whose channels do not agree"
          % mismatched)
else:
    print("PASS every pixel of the diff is one of the six named colours")

# The bodies are identical, so no body pixel may be one-sided. What IS
# one-sided is the chrome, and it is all outside the block.
both = counts[0]
a_only = counts[40]
b_only = counts[80]
body_ink = (7 * 6 + 2) * 140 * 51 + 8 * 10 * 16
# The two chromes overlap in exactly one place, and it is worth naming rather
# than designing away: fixture A's footer caps (x 400 to 800, rows 1610 to
# 1630) sit inside fixture B's footer row (x 74 to 1200, rows 1580 to 1627),
# so 401 columns of 18 rows are ink in both.
chrome_shared = 401 * 18
if both == body_ink + chrome_shared:
    print("PASS the ink both frames share is the %d px body plus the %d px "
          "where the two footers overlap" % (body_ink, chrome_shared))
else:
    print("FAIL the shared ink is %d px, and body plus overlap is %d"
          % (both, body_ink + chrome_shared))
if a_only and b_only:
    print("PASS both chromes are drawn, %d px red and %d px blue"
          % (a_only, b_only))
else:
    print("FAIL one-sided ink came out %d red and %d blue" % (a_only, b_only))

guide_a = counts[140]
guide_b = counts[120]
if guide_a == 48 and guide_b == 48:
    print("PASS each frame's two boundaries are drawn 24 px into the margin")
else:
    print("FAIL the guides are %d px green and %d px orange, expected 48 each"
          % (guide_a, guide_b))
PYEOF
)"
report_lines "${diff_report}"

# ---------------------------------------------------------------------------
heading "it fails loud"

loud() {
	local name="$1"
	local needle="$2"
	shift 2
	local out status
	out="$(python3 "${TOOL}" "$@" 2>&1)"
	status=$?
	if [ "${status}" -ne 2 ]; then
		fail "${name}: exited ${status}, expected 2"
		return
	fi
	case "${out}" in
	*"${needle}"*) pass "${name}" ;;
	*) fail "${name}: exit 2 but the message was: $(printf '%s' "${out}" | head -c 160)" ;;
	esac
}

loud "a missing file names it" "cannot read" \
	--stock "${WORK}/nowhere.png" --ours "${WORK}/b-shown.png"
loud "a file that is not a PNG says which" "is not a PNG" \
	--stock "${WORK}/not-a.png" --ours "${WORK}/b-shown.png"
loud "an interlaced PNG is refused rather than guessed at" "interlaced" \
	--stock "${WORK}/shape-interlaced.png" --ours "${WORK}/b-shown.png"
loud "and a colour type at a bit depth PNG does not allow" "PNG does not allow" \
	--stock "${WORK}/shape-impossible.png" --ours "${WORK}/b-shown.png"
loud "two frames of different sizes are refused" "different sizes" \
	--stock "${WORK}/tiny.png" --ours "${WORK}/b-shown.png"
loud "an ink level outside 0 to 255 is refused" "grey level" \
	--stock "${WORK}/a-hidden.png" --ours "${WORK}/b-shown.png" --ink 300
loud "a rule fraction outside 0 to 1 is refused" "share of the width" \
	--stock "${WORK}/a-hidden.png" --ours "${WORK}/b-shown.png" --rule-frac 1.5
loud "a header zone below the footer zone is refused" "is not above" \
	--stock "${WORK}/a-hidden.png" --ours "${WORK}/b-shown.png" \
	--head-frac 0.95
loud "a negative tolerance is refused" "0 or more" \
	--stock "${WORK}/a-hidden.png" --ours "${WORK}/b-shown.png" --tolerance -1

# An all-white frame has no body at all, and the harness must say that rather
# than report a block of zero lines.
python3 - "${WORK}/blank.png" <<'PYEOF'
import struct
import sys
import zlib


def chunk(kind, body):
    return (struct.pack(">I", len(body)) + kind + body
            + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF))


w, h = 1264, 1680
raw = b"".join(b"\x00" + b"\xff" * w for _ in range(h))
blob = (b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 6))
        + chunk(b"IEND", b""))
open(sys.argv[1], "wb").write(blob)
PYEOF
loud "a frame with no text on it says so" "no lines of body text" \
	--stock "${WORK}/blank.png" --ours "${WORK}/b-shown.png"

# ---------------------------------------------------------------------------
heading "the round wrote down what the report says"

assert_file "docs/reader/round-10-fonts.md exists" "${DOC}"
if [ -f "${DOC}" ]; then
	doc="$(cat "${DOC}")"
	assert_contains "it documents the harness" "${doc}" "reader-compare.py"
	assert_contains "and names the report's format version" "${doc}" \
		"reader-compare 1"
	assert_contains "and the three exit codes" "${doc}" "exit 2"
	assert_contains "and the sample run against the stock frames" "${doc}" \
		"fb-114418"
	assert_not_contains "no em-dash in the round's document" "${doc}" \
		"$(printf '\u2014')"
fi

rm -rf "${WORK}"
finish

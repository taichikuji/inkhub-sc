#!/usr/bin/env bash
#
# Reader round 1: the engine, cross compiled, with a C shim and a headless test.
#
# Two halves. The first runs always and is about the things a source tree can be
# wrong about on its own: the lock file's shape, the cross toolchain file, the
# rule that no C++ leaks through the shim's header, and the build image having
# the tools the round added. The second needs artefacts, which come from
# ./mainline/build-crengine.sh and take a couple of minutes, so it SKIPS when
# they are not there. Run ./test.sh --strict to turn those skips into failures.
#
# What the second half actually proves, and it is the round's whole acceptance:
# a real EPUB opens, paginates, renders pixels, and hands back a position
# string that still names the same paragraph after the font size changes and
# every page boundary in the book has moved.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

strict="${LIBRA2_STRICT:-0}"

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1 (--strict)"
	else
		skip "$1"
	fi
}

LOCK="${REPO}/mainline/reader/sources.lock"
TOOLCHAIN="${REPO}/mainline/reader/toolchain-armv7-gnueabihf.cmake"
SHIM="${REPO}/mainline/src/crengine-shim"
FETCH="${REPO}/mainline/reader/fetch.sh"
BUILD_HOST="${REPO}/mainline/build-crengine.sh"
BUILD_IN="${REPO}/scripts/in-container/build-crengine.sh"
DOCKERFILE="${REPO}/docker/Dockerfile"
OUT_CRE="${OUT}/crengine"
VOL=/build/reader
WORK=/tmp/libra2-crengine-test

rm -rf "${WORK}"
mkdir -p "${WORK}"

# ---------------------------------------------------------------------------
heading "the source lock says what is pinned, and pins it properly"

assert_file "mainline/reader/sources.lock exists" "${LOCK}"

if [ -f "${LOCK}" ]; then
	lock_report="$(python3 - "${LOCK}" <<'PY'
import re
import sys

problems = []
notes = []
names = {}
kinds = {"git": 0, "tar": 0, "font": 0}
families = {}

sha1 = re.compile(r"^[0-9a-f]{40}$")
sha256 = re.compile(r"^[0-9a-f]{64}$")

with open(sys.argv[1], encoding="utf-8") as fh:
    for lineno, line in enumerate(fh, 1):
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 5:
            problems.append("line %d has %d fields, expected 5" % (lineno, len(fields)))
            continue
        kind, name, version, digest, url = fields
        if kind not in kinds:
            problems.append("line %d: unknown kind %r" % (lineno, kind))
            continue
        kinds[kind] += 1
        # Reader round 10's font records name a FAMILY, and a family is five
        # records: four faces and its licence. So a font record's identity is
        # the family and the file it installs, and repeating the family name is
        # what it is meant to do.
        key = "%s/%s" % (name, url.rsplit("/", 1)[-1]) if kind == "font" else name
        if key in names:
            problems.append("%s is pinned twice, lines %d and %d" % (key, names[key], lineno))
        names[key] = lineno
        if kind == "font":
            families.setdefault(name, []).append(url.rsplit("/", 1)[-1])
        if kind == "git" and not sha1.match(digest):
            problems.append("%s: a git pin must be a 40 character sha1" % name)
        if kind in ("tar", "font") and not sha256.match(digest):
            problems.append("%s: a %s pin must be a 64 character sha256" % (name, kind))
        if not url.startswith("https://"):
            problems.append("%s: %s is not https" % (name, url))
        if not version:
            problems.append("%s: no version" % name)

wanted = {
    "crengine-ng", "zlib", "libpng", "libjpeg-turbo", "freetype",
    "harfbuzz", "fribidi", "libunibreak", "utf8proc",
}
absent = wanted - set(names)
if absent:
    problems.append("nothing pins: %s" % ", ".join(sorted(absent)))
extra = set(names) - wanted - set(n for n in names if "/" in n)
if extra:
    notes.append("also pinned: %s" % ", ".join(sorted(extra)))
if families:
    notes.append("font families: %s" % ", ".join(sorted(families)))

if kinds["git"] != 1:
    problems.append("expected exactly one git pin, found %d" % kinds["git"])
if kinds["tar"] < 8:
    problems.append("expected at least eight tarball pins, found %d" % kinds["tar"])
for family, files in sorted(families.items()):
    faces = [f for f in files if f.lower().endswith((".ttf", ".otf"))]
    licences = [f for f in files if f not in faces]
    if family == "fallback":
        if len(faces) != 19 or len(licences) != 1:
            problems.append("fallback requires its 19 pinned fonts and licence")
        continue
    if len(faces) != 4:
        problems.append("family %s pins %d faces, and a family is four"
                        % (family, len(faces)))
    if len(licences) != 1:
        problems.append("family %s pins %d licence files, and a family is one"
                        % (family, len(licences)))

print("RECORDS %d" % len(names))
for n in notes:
    print("NOTE %s" % n)
for p in problems:
    print("PROBLEM %s" % p)
PY
	)"
	records="$(awk '$1 == "RECORDS" { print $2 }' <<<"${lock_report}")"
	problems="$(grep '^PROBLEM ' <<<"${lock_report}" || true)"
	if [ -z "${problems}" ]; then
		pass "all ${records} records parse, every one carries a digest and an https url"
	else
		fail "the lock has problems:"
		printf '%s\n' "${problems}" | sed 's/^PROBLEM /          /'
	fi

	# The engine's version and commit are the round's identity. Asserted by
	# value so a silent bump to another release cannot pass this file.
	# $1 !~ /^#/ everywhere the lock is read by awk: the comment block above
	# the records is prose, and prose has a second word too.
	cre_line="$(awk '$1 !~ /^#/ && $2 == "crengine-ng" { print }' "${LOCK}")"
	assert_contains "crengine-ng is pinned by commit, not by a tarball" "${cre_line}" "git "
	assert_contains "and it is the 0.9.13 release" "${cre_line}" " 0.9.13 "
	assert_contains "and it comes from the coolreader-ng GitLab group" "${cre_line}" \
		"gitlab.com/coolreader-ng/crengine-ng"

	# The survey's own reasoning, kept where a future reader will find it.
	lock_text="$(cat "${LOCK}")"
	assert_contains "the lock says why a commit id and not a tarball hash" \
		"${lock_text}" "byte for byte"
	assert_contains "and names what was switched off" "${lock_text}" "Fontconfig"
fi

# ---------------------------------------------------------------------------
heading "the cross toolchain targets armv7 with static glibc, not musl"

assert_file "the toolchain file exists" "${TOOLCHAIN}"
if [ -f "${TOOLCHAIN}" ]; then
	tc="$(cat "${TOOLCHAIN}")"
	assert_contains "it builds for Linux" "${tc}" "CMAKE_SYSTEM_NAME Linux"
	assert_contains "on arm" "${tc}" "CMAKE_SYSTEM_PROCESSOR arm"
	assert_contains "with the image's hard float cross g++" "${tc}" \
		"arm-linux-gnueabihf-g++"
	assert_contains "linking static" "${tc}" "-static"
	assert_contains "and it takes a staging prefix" "${tc}" "CRE_STAGE_PREFIX"

	# The one mistake this file exists to prevent, written down in it: the
	# Buildroot musl toolchain in the volume is a different libc, and the
	# Rust side cannot link against it.
	assert_contains "and says in words why not the Buildroot musl toolchain" \
		"${tc}" "musl"

	# A cross build that can see the container's own arm64 libraries is a
	# configure log full of "found" and a link that fails much later.
	assert_contains "find_library is confined to the two roots" "${tc}" \
		"CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY"
fi

# ---------------------------------------------------------------------------
heading "the shim's header is C, and stays C"

HDR="${SHIM}/crengine_shim.h"
assert_file "crengine_shim.h exists" "${HDR}"
if [ -f "${HDR}" ]; then
	hdr="$(cat "${HDR}")"

	# THE POINT OF THIS BLOCK. Round 2 puts a Rust crate on the other side of
	# this file and hand writes against it. One "class", one "std::", one
	# template parameter, and the header stops being C.
	#
	# ROUND 12 MADE IT A CHECK ON THE CODE RATHER THAN ON THE WHOLE FILE, and
	# that is a loosening with a reason. `cre_link_at` reports an element's
	# `class` attribute and finds its `type` attribute in any namespace, and
	# there is no honest way to document either without writing the words down.
	# The comments are therefore stripped first - the same thing
	# `crengine-sys/tests/header_matches.rs` does to the same file, for the same
	# reason - and what is left is the declarations, where a "class" would
	# still mean this file had stopped being C.
	hdr_code="$(LC_ALL=C sed -e 's|/\*.*\*/||g' "${HDR}" |
		awk 'BEGIN { c = 0 }
			/\/\*/ { c = 1 }
			c == 0 { print }
			/\*\// { c = 0 }' | LC_ALL=C sed -e 's|//.*||')"
	for word in "class" "namespace" "std::" "template"; do
		if printf '%s' "${hdr_code}" | LC_ALL=C grep -c -- "${word}" >/dev/null 2>&1; then
			fail "the header contains '${word}', so it is not C any more"
			LC_ALL=C grep -n -- "${word}" "${HDR}" | sed 's/^/          /'
		else
			pass "no '${word}' in the header"
		fi
	done

	assert_contains "it opens an extern \"C\" block for C++ callers" "${hdr}" \
		'extern "C"'
	assert_contains "and closes it" "${hdr}" "#ifdef __cplusplus"

	# Every function the round's brief asks for, by name. A shim that quietly
	# lost one would still compile.
	for fn in cre_create cre_destroy cre_set_page_size cre_set_dpi \
		cre_set_font_dir cre_set_data_dir cre_set_font_face cre_set_font_size \
		cre_set_line_spacing cre_set_margins cre_set_justify \
		cre_set_embedded_styles cre_set_hyphenation_language \
		cre_open_file cre_page_count cre_current_page cre_go_to_page \
		cre_get_position cre_go_to_position cre_percent_read \
		cre_render_page cre_cover_image cre_toc_count cre_toc_entry \
		cre_get_title cre_get_author cre_get_language cre_last_error; do
		assert_contains "it declares ${fn}" "${hdr}" "${fn}("
	done

	# Reader round 5's two: the Aa panel's Advanced sheet, which is "the
	# weight and sharpness of the currently selected font face" in Kobo's own
	# words on fb-120449, and which is crengine's base weight and its glyph
	# gamma.
	for fn in cre_set_font_weight cre_set_font_gamma; do
		assert_contains "it declares ${fn}" "${hdr}" "${fn}("
	done
	# And round 38's two, which are the document cache: where it is, and the
	# call that finishes writing one book's entry and says whether this open
	# read one.
	for fn in cre_set_cache_dir cre_finish_cache; do
		assert_contains "it declares ${fn}" "${hdr}" "${fn}("
	done
	# And round 58b's two, which are the node storage: how much of a book's
	# nodes, styles and render rects the engine keeps uncompressed, and what it
	# compressed, wrote, read back and decompressed while laying the book out.
	# The second is what tells a relayout that is slow because the book is long
	# from one that is slow because its rects do not fit the first.
	for fn in cre_set_storage_mb cre_storage_traffic cre_render_phases; do
		assert_contains "it declares ${fn}" "${hdr}" "${fn}("
	done
	assert_contains "the phase call names the four pieces a render is" "${hdr}" \
		"FOUR pieces of work, only the third of which"
	assert_contains "the storage call says a relayout rewrites every rect" \
		"${hdr}" "A relayout rewrites every element's render rect"
	assert_contains "and that it is read when a document is constructed" \
		"${hdr}" "read when a DOCUMENT IS CONSTRUCTED"
	assert_contains "the cache directory call says it is process wide" \
		"${hdr}" "PROCESS WIDE, exactly as cre_set_font_dir"
	assert_contains "and that it has to be called before the open" \
		"${hdr}" "Call it BEFORE cre_open_file"
	assert_contains "and that the budget is a bound on the directory" \
		"${hdr}" "a bound on the directory and never a bound on"
	assert_contains "the finish call says why the engine does not finish it itself" \
		"${hdr}" "postpones the body of the"

	# And round 58c's one, which is whether a document may have a cache file at
	# all. It exists because the cache is one file per BOOK: a reader that
	# keeps a SECOND layout of the book it is showing has two documents over
	# one EPUB, and one document's render rects read back as the other's is the
	# wrong words on the page rather than a slow open.
	assert_contains "it declares cre_set_document_cache" "${hdr}" "cre_set_document_cache("
	assert_contains "the second document call says why one book is one file" \
		"${hdr}" "TWO documents of ONE book map to ONE"
	assert_contains "and what the second document pays instead" "${hdr}" \
		"PARSES its book"
	assert_contains "and when it has to be called" "${hdr}" \
		"call it before cre_open_file"

	# And reader round 6's one, which is in-book search.
	assert_contains "it declares cre_find" "${hdr}" "cre_find("
	assert_contains "the search call says a miss is an ordinary answer" \
		"${hdr}" "an ordinary answer and not a failure"
	# Reader round 7's three, which are the selection: the word under a
	# finger, where a range is drawn, and what it quotes.
	for fn in cre_word_at cre_select cre_range_text; do
		assert_contains "it declares ${fn}" "${hdr}" "${fn}("
	done
	assert_contains "the word call says a press on paper is not a failure" \
		"${hdr}" "That is an ordinary answer"
	assert_contains "and that the point is in the page's own pixels" \
		"${hdr}" "x and y are in the page's own pixels"
	assert_contains "the select call says a rectangle off this page is dropped" \
		"${hdr}" "on another page is dropped"
	assert_contains "and that four ints make a rectangle" \
		"${hdr}" "four ints per rectangle"
	assert_contains "the weight setter says 400 is the engine's own" \
		"${hdr}" "cre_set_font_weight(v, 400) and never calling it are the same page"
	assert_contains "the gamma setter takes HUNDREDTHS and no floating point" \
		"${hdr}" "gamma in HUNDREDTHS"
	assert_contains "and both say they are process wide" "${hdr}" "PROCESS WIDE"
	assert_contains "which is the reason: one static in the renderer" \
		"${hdr}" "LVRendSetBaseFontWeight"

	# Errors come back as codes, and there is exactly one way to read the text.
	assert_contains "there is an OK code" "${hdr}" "#define CRE_OK"
	assert_contains "and a range code for a short buffer" "${hdr}" "#define CRE_ERR_RANGE"
	# Round 17c B1: the cover, and the code that says a book has none. It is
	# its own code and not CRE_ERR_NOTFOUND, because "this book has no cover"
	# is an ordinary answer and the caller acts on it rather than reports it.
	assert_contains "and a code of its own for a book with no cover" "${hdr}" \
		"#define CRE_ERR_NO_COVER"
	assert_contains "the cover call says the field is filled, not left as found" \
		"${hdr}" "paper white"
	assert_contains "and that it reports the drawn size" "${hdr}" "out_width"
	# Reader round 8's three: the details sheet's Synopsis tab and the book's
	# own printed page boundaries.
	for fn in cre_get_description cre_page_list_count cre_page_list_entry; do
		assert_contains "it declares ${fn}" "${hdr}" "${fn}("
	done
	assert_contains "the description says it arrives with its markup" \
		"${hdr}" "MARKUP AND ALL"
	assert_contains "and that a book with none is not an error" \
		"${hdr}" "which is not an error"
	assert_contains "the page list says what it is and what it is not" \
		"${hdr}" "a different thing from the"
	assert_contains "and that its labels are strings because a page can be iii" \
		"${hdr}" "a front matter page is"
fi

assert_file "the implementation exists" "${SHIM}/crengine_shim.cpp"
assert_file "the shim has a README" "${SHIM}/README.md"
if [ -f "${SHIM}/README.md" ]; then
	rm_text="$(cat "${SHIM}/README.md")"
	assert_contains "which says what is deliberately not exposed yet" \
		"${rm_text}" "Deliberately not here yet"
	# `search` came off this list in round 6, `Highlights` in round 7 and
	# `Links` in round 12: `cre_find`, the selection's three and now
	# `cre_link_at` and `cre_go_to_link` are all here, and what is left on the
	# list is the engine's own selection state and its own link cursor, which
	# this reader deliberately does not use.
	for later in "link cursor" "Footnotes on the page" "Two page spreads"; do
		assert_contains "and names ${later} as a later round" "${rm_text}" "${later}"
	done
	assert_contains "and it says searching and the selection are here now" \
		"${rm_text}" "so searching and resolving a finger to a word"
	# Reader round 7: the coordinate system the selection's rectangles cross,
	# which is the one thing about those three calls nobody would guess.
	assert_contains "the README explains the selection's three calls" \
		"${rm_text}" "The selection, which is three calls and one coordinate system"
	assert_contains "and names the call the word comes from" \
		"${rm_text}" "getNodeByPoint"
	assert_contains "and the one the rectangles come from" \
		"${rm_text}" "getSegmentRects"
	assert_contains "and says which way they are converted" \
		"${rm_text}" "docToWindowPoint"
	# The cover's engine call is not the obvious one, and the README is where
	# the next reader should find out why.
	assert_contains "and it says which engine call the cover comes from" \
		"${rm_text}" "getBookCoverImageStream"
	assert_contains "and why not getCoverPageImage" "${rm_text}" "protected"
	# Round 5's two, and the README is where the reason they are process wide
	# lives.
	assert_contains "it names the weight setter's engine call" \
		"${rm_text}" "LVRendSetBaseFontWeight"
	assert_contains "and the gamma setter's" "${rm_text}" "LVFontManager::SetGamma"
	assert_contains "and says both are process wide" "${rm_text}" "Both are process wide"
	# Reader round 6: the two overrides and the mechanism behind them, which
	# is the one thing about this shim a future reader will not guess.
	assert_contains "the README explains the two overrides" \
		"${rm_text}" "The two overrides, which are one appended stylesheet"
	assert_contains "and names the engine mechanism they rest on" \
		"${rm_text}" "higher_importance = true"
	assert_contains "and says what round 5 got wrong" \
		"${rm_text}" "appended \`body { text-align: ... }\` with no importance"
	# Reader round 12: the two link calls, the one thing about an EPUB's own
	# hrefs that nobody would guess, and the refusal that keeps a tap from
	# closing the document.
	assert_contains "the README explains the links" \
		"${rm_text}" "The links, which are one record and one refusal"
	assert_contains "and that an EPUB's own links are rewritten" \
		"${rm_text}" "convertHref"
	assert_contains "and why the record is one buffer" \
		"${rm_text}" "One buffer of NUL separated fields"
	assert_contains "and why the id lookup does not add to the table" \
		"${rm_text}" "findAttrValueIndex"
fi

# ---------------------------------------------------------------------------
heading "the entry points and the image the round needs"

assert_file "the fetch step exists" "${FETCH}"
assert_file "the host wrapper exists" "${BUILD_HOST}"
assert_file "the in-container builder exists" "${BUILD_IN}"
assert_file "the shim CMakeLists exists" "${SHIM}/CMakeLists.txt"
assert_file "the headless test exists" "${SHIM}/test/shim_test.c"
if [ -f "${SHIM}/test/shim_test.c" ]; then
	test_text="$(cat "${SHIM}/test/shim_test.c")"
	# Reader round 7: the C test presses a point it FOUND in the pixels it
	# had just rendered, which is what makes the claim about the engine and
	# the renderer agreeing rather than about a coordinate somebody typed.
	assert_contains "the C test finds its own point in the rendered page" \
		"${test_text}" "The point is FOUND rather than typed in"
	assert_contains "and asks that the rectangle covers it" \
		"${test_text}" "select-covers-the-point"
	assert_contains "and that a press in the margin is not found" \
		"${test_text}" "word-at-margin-rc"
	# Reader round 10: the font directory walk, and the fixture it is proved
	# on, which the test builds for itself.
	assert_contains "the C test builds a nested font tree of its own" \
		"${test_text}" "fontwalk-nested-rc"
	assert_contains "and a second one with no font in it at any level" \
		"${test_text}" "fontwalk-empty-rc"
	# Round 78: the fallback directory beside the family, and the chain the
	# engine reports for it.
	assert_contains "the C test puts a fallback directory beside the family" \
		"${test_text}" "fallback-faces"
	# Reader round 12: the links, found in the pixels the same way the word
	# was, and the one measurement that says whether the engine is already
	# drawing footnotes into the page.
	assert_contains "the C test finds every link on the page rather than typing a point" \
		"${test_text}" "EVERY POINT BELOW IS FOUND AND NONE IS TYPED IN"
	assert_contains "it asserts each of the six links it expects" \
		"${test_text}" "struct link_claim"
	assert_contains "it presses a word that is not a link" \
		"${test_text}" "link-on-plain-found"
	assert_contains "it follows the internal one and looks at where it landed" \
		"${test_text}" "link-goto-landed-on"
	assert_contains "it refuses to follow one that leaves the book" \
		"${test_text}" "link-goto-external-rc"
	assert_contains "and it measures whether the engine is drawing notes in the page" \
		"${test_text}" "inpage-footnote-on-page-1"
fi
assert_file "the book generator exists" "${SHIM}/test/make-book.sh"
assert_file "and its notice says where the text came from" "${SHIM}/test/book/NOTICE.txt"

chapters="$(find "${SHIM}/test/book" -name 'chapter-*.xhtml' | wc -l | tr -d ' ')"
if [ "${chapters}" -ge 3 ]; then
	pass "the book is checked in as ${chapters} plain XHTML chapters"
else
	fail "the book has ${chapters} chapters, which is not enough for a nested toc"
fi

# ---------------------------------------------------------------------------
heading "the generated books: one with a cover and one without"

# THE POINT OF THIS BLOCK. Round 17c B1 gave the fixture a cover so the sleep
# face has something to be. The cover is a PNG written by hand in make-book.py,
# with zlib and struct out of the standard library, because there is no Pillow
# in the build image and the rule is that the repository carries text and the
# build generates the bytes. And the second book, the same four chapters with
# no cover in its OPF, is what proves CRE_ERR_NO_COVER rather than assuming it.
if [ -f "${SHIM}/test/make-book.py" ]; then
	mkbook="$(cat "${SHIM}/test/make-book.py")"
	assert_contains "make-book.py writes the PNG itself, with zlib" "${mkbook}" "import zlib"
	assert_contains "and struct, and nothing else" "${mkbook}" "import struct"
	assert_not_contains "no Pillow is imported" "${mkbook}" "import PIL"
	assert_not_contains "and no PIL either" "${mkbook}" "from PIL"
	assert_contains "it names the cover in the OPF the EPUB 2 way" "${mkbook}" \
		'name="cover"'
	assert_contains "and it takes --no-cover" "${mkbook}" "--no-cover"
fi
if [ -f "${SHIM}/test/make-book.sh" ]; then
	assert_contains "make-book.sh passes --no-cover through" \
		"$(cat "${SHIM}/test/make-book.sh")" "--no-cover"
	assert_contains "and --links, which is round 12's own book" \
		"$(cat "${SHIM}/test/make-book.sh")" "--links"
fi

if "${SHIM}/test/make-book.sh" "${WORK}/with-cover.epub" >/dev/null 2>&1 &&
	"${SHIM}/test/make-book.sh" --no-cover "${WORK}/without-cover.epub" >/dev/null 2>&1; then
	pass "both books generate"
	books_report="$(python3 - "${WORK}/with-cover.epub" "${WORK}/without-cover.epub" <<'BOOKS'
import struct
import sys
import zipfile
import zlib

problems = []


def look(path, wanted):
    z = zipfile.ZipFile(path)
    names = z.namelist()
    opf = z.read("OEBPS/content.opf").decode("utf-8")
    has_item = "OEBPS/cover.png" in names
    has_meta = 'name="cover"' in opf
    name = path.rsplit("/", 1)[-1]
    if has_item != wanted or has_meta != wanted:
        problems.append(
            "%s: cover file %s, cover meta %s, wanted both %s"
            % (name, has_item, has_meta, wanted)
        )
        return
    if not wanted:
        print("NOCOVER %s: no cover.png and no cover meta" % name)
        return
    png = z.read("OEBPS/cover.png")
    if png[:8] != b"\x89PNG\r\n\x1a\n":
        problems.append("%s: cover.png is not a PNG" % name)
        return
    # IHDR is always the first chunk: length, tag, then the fields.
    w, h, depth, colour = struct.unpack(">IIBB", png[16:26])
    print("COVER %s: %dx%d, %d bit, colour type %d, %d bytes"
          % (name, w, h, depth, colour, len(png)))
    if (depth, colour) != (8, 0):
        problems.append("%s: the cover is %d bit colour type %d, not 8 bit greyscale"
                        % (name, depth, colour))
    if w < 100 or h < 100:
        problems.append("%s: the cover is %dx%d, which is too small to scale" % (name, w, h))
    if w >= h:
        problems.append("%s: the cover is %dx%d, and a cover is taller than it is wide"
                        % (name, w, h))
    # And it has to decode: the CRC of every chunk, and the IDAT stream.
    i = 8
    idat = b""
    while i < len(png):
        (length,) = struct.unpack(">I", png[i:i + 4])
        tag = png[i + 4:i + 8]
        data = png[i + 8:i + 8 + length]
        (crc,) = struct.unpack(">I", png[i + 8 + length:i + 12 + length])
        if crc != zlib.crc32(tag + data) & 0xFFFFFFFF:
            problems.append("%s: chunk %r has a bad CRC" % (name, tag))
        if tag == b"IDAT":
            idat += data
        i += 12 + length
    raw = zlib.decompress(idat)
    if len(raw) != h * (w + 1):
        problems.append("%s: %d bytes of scanline for %dx%d" % (name, len(raw), w, h))
    else:
        levels = len(set(raw))
        print("LEVELS %s: %d" % (name, levels))
        if levels < 16:
            problems.append("%s: the cover has %d byte values, so it is nearly flat"
                            % (name, levels))


look(sys.argv[1], True)
look(sys.argv[2], False)

for p in problems:
    print("PROBLEM %s" % p)
BOOKS
	)"
	books_problems="$(grep '^PROBLEM ' <<<"${books_report}" || true)"
	if [ -z "${books_problems}" ]; then
		pass "the first carries an 8 bit greyscale PNG cover named in its OPF, and the second carries neither"
		grep -E '^(COVER|LEVELS|NOCOVER) ' <<<"${books_report}" | sed 's/^[A-Z]* /          /'
	else
		fail "the generated books are wrong:"
		printf '%s\n' "${books_problems}" | sed 's/^PROBLEM /          /'
	fi
else
	fail "make-book.sh would not make the two books"
fi

# ---------------------------------------------------------------------------
heading "the links book, reader round 12"

# THE THIRD BOOK, and it is a different book rather than four more paragraphs
# in the one above: every page count in the headless test is measured against
# that one. What is checked here is that it generates, that it is a valid EPUB
# container by the same rule, and that each of the six links the C test looks
# for is in the chapter it says it is in.
if "${SHIM}/test/make-book.sh" --links "${WORK}/links.epub" >/dev/null 2>&1; then
	pass "the links book generates"
	# The python goes to a FILE and not into a command substitution, and that
	# is macOS bash 3.2: its parser does not skip a here-document body while it
	# looks for the closing bracket, so an apostrophe in the python would end
	# the substitution early. mainline/build-crengine-rs.sh records the same
	# hazard for the same reason.
	python3 - "${WORK}/links.epub" >"${WORK}/links-report.txt" 2>&1 <<'LINKS'
import sys
import zipfile

problems = []
path = sys.argv[1]
z = zipfile.ZipFile(path)
names = z.namelist()

if names[0] != "mimetype":
    problems.append("mimetype is not the first entry")
if z.getinfo("mimetype").compress_type != zipfile.ZIP_STORED:
    problems.append("mimetype is not stored")

one = z.read("OEBPS/chapter-1.xhtml").decode("utf-8")
three = z.read("OEBPS/chapter-3.xhtml").decode("utf-8")

wanted = [
    ('the internal link', 'href="chapter-3.xhtml#target"'),
    ('the external link', 'href="https://example.org/manual"'),
    ('the noteref with a sup', '<a epub:type="noteref" href="#fn1"><sup>1</sup></a>'),
    ('the bare superscript link', '<a href="#fn2"><sup>2</sup></a>'),
    ('the plain link into a block of notes', 'href="#fn3"'),
    ('the noteref with no sup', '<a epub:type="noteref" href="#fn4">'),
    ('the aside the first one names', '<aside epub:type="footnote" id="fn1">'),
    ('the block of notes the third one is in', '<div class="footnotes">'),
    ('the epub namespace', 'xmlns:epub="http://www.idpf.org/2007/ops"'),
]
for what, text in wanted:
    if text not in one:
        problems.append("chapter 1 has no %s (%s)" % (what, text))

if 'id="target"' not in three:
    problems.append("chapter 3 has no target for the internal link")

# The notes are a page away from the references, which is what makes the
# headless test's in-page footnote measurement mean anything.
gap = one.index('<aside') - one.index('href="#fn4"')
print("GAP %d characters between the last reference and the first note" % gap)
if gap < 1000:
    problems.append("only %d characters between the references and the notes" % gap)

print("SIZE %d bytes, %d entries" % (len(open(path, "rb").read()), len(names)))
for p in problems:
    print("PROBLEM %s" % p)
LINKS
	links_report="$(cat "${WORK}/links-report.txt")"
	links_problems="$(grep '^PROBLEM ' <<<"${links_report}" || true)"
	if [ -z "${links_problems}" ]; then
		pass "it carries an internal link, an external link and four note references"
		grep -E '^(GAP|SIZE) ' <<<"${links_report}" | sed 's/^[A-Z]* /          /'
	else
		fail "the links book is wrong:"
		printf '%s\n' "${links_problems}" | sed 's/^PROBLEM /          /'
	fi
else
	fail "make-book.sh --links would not make the links book"
fi

if [ -f "${DOCKERFILE}" ]; then
	dockerfile="$(cat "${DOCKERFILE}")"
	for tool in cmake ninja-build meson; do
		assert_contains "the build image installs ${tool}" "${dockerfile}" "${tool}"
	done
	assert_contains "and says what they are for" "${dockerfile}" "crengine-ng needs CMake"
else
	fail "no docker/Dockerfile"
fi

# ---------------------------------------------------------------------------
heading "house style, over everything this round added"

# No em-dashes. The repository rule, checked here for this round's files
# because this is the file that owns them.
style_files=()
while IFS= read -r f; do
	style_files+=("${f}")
done < <(
	find "${REPO}/mainline/reader" "${REPO}/mainline/src/crengine-shim" \
		"${REPO}/docs/reader" -type f 2>/dev/null
	printf '%s\n' "${BUILD_IN}" "${BUILD_HOST}" "$0"
)
strays=0
for f in "${style_files[@]}"; do
	[ -f "${f}" ] || continue
	if LC_ALL=C grep -c $'\xe2\x80\x94' "${f}" >/dev/null 2>&1; then
		fail "an em-dash reached ${f#"${REPO}"/}"
		strays=$((strays + 1))
	fi
done
if [ "${strays}" -eq 0 ]; then
	pass "no em-dash in any of the ${#style_files[@]} files this round added"
fi

# ---------------------------------------------------------------------------
heading "the cross built artefacts"

if [ ! -d "${OUT_CRE}/lib" ]; then
	missing "out/crengine is not built (./mainline/build-crengine.sh)"
else
	for a in libcrengine-ng.a libcrengine_shim.a libfreetype.a libharfbuzz.a \
		libfribidi.a libunibreak.a libutf8proc.a libz.a libpng16.a libjpeg.a; do
		assert_file "lib/${a} is there" "${OUT_CRE}/lib/${a}"
	done

	assert_file "the engine's pkg-config file came with it" \
		"${OUT_CRE}/lib/pkgconfig/crengine-ng.pc"
	assert_file "and its exported CMake package" \
		"${OUT_CRE}/lib/cmake/crengine-ng/crengine-ng-config.cmake"
	assert_file "the shim's own header is installed beside the engine's" \
		"${OUT_CRE}/include/crengine_shim.h"
	assert_file "the engine's headers are there too" \
		"${OUT_CRE}/include/crengine-ng/lvdocview.h"

	# The runtime data the engine reads from disk, found by reading its
	# install() rules rather than its README: one stylesheet per document
	# format, and the hyphenation patterns.
	css="$(find "${OUT_CRE}/share" -name '*.css' | wc -l | tr -d ' ')"
	pat="$(find "${OUT_CRE}/share" -name '*.pattern' | wc -l | tr -d ' ')"
	if [ "${css}" -ge 10 ]; then
		pass "${css} stylesheets in share/crengine-ng"
	else
		fail "only ${css} stylesheets in share/crengine-ng"
	fi
	if [ "${pat}" -ge 20 ]; then
		pass "${pat} hyphenation pattern files"
	else
		fail "only ${pat} hyphenation pattern files"
	fi
	assert_file "including British English, which is the house language" \
		"${OUT_CRE}/share/crengine-ng/hyph/hyph-en-gb.pattern"
	assert_file "and the EPUB stylesheet the shim loads at open" \
		"${OUT_CRE}/share/crengine-ng/epub.css"

	# It has to BE armv7. "file" on an archive says only "ar archive", so the
	# question is asked of a member.
	if [ -f "${OUT_CRE}/lib/libcrengine-ng.a" ]; then
		mkdir -p "${WORK}/member"
		member="$(ar t "${OUT_CRE}/lib/libcrengine-ng.a" 2>/dev/null | head -1)"
		if [ -n "${member}" ] &&
			(cd "${WORK}/member" && ar x "${OUT_CRE}/lib/libcrengine-ng.a" "${member}"); then
			desc="$(file -b "${WORK}/member/${member}")"
			assert_contains "libcrengine-ng.a holds 32 bit ARM objects (${member})" \
				"${desc}" "ELF 32-bit"
			assert_contains "and they are ARM, not something else" "${desc}" "ARM"
		else
			fail "could not read a member out of libcrengine-ng.a"
		fi
	fi

	BIN="${OUT_CRE}/bin/crengine_shim_test"
	assert_file "the cross built test binary is published" "${BIN}"
	if [ -f "${BIN}" ]; then
		bindesc="$(file -b "${BIN}")"
		assert_contains "it is a 32 bit ARM executable" "${bindesc}" "ELF 32-bit"
		assert_contains "for ARM" "${bindesc}" "ARM"
		assert_contains "and it is statically linked" "${bindesc}" "statically linked"
		assert_not_contains "with no interpreter, so no loader is needed" \
			"${bindesc}" "interpreter"

		# THE LINK QUESTION, and why it is asked this way.
		#
		# Asking "does nm list libstdc++ symbols in the archives" answers
		# nothing: of course it does, an archive is not linked, and every C++
		# object in it carries undefined references to the runtime. The
		# question that matters to round 2, which will link these archives
		# into a Rust binary, is whether the static link CLOSES. A fully
		# linked static executable with an undefined symbol left in it is a
		# program that cannot run, so nm on this binary is the whole answer,
		# and it must print nothing.
		#
		# Weak undefined symbols are excluded: they are the ones a link is
		# allowed to leave open, and glibc's static build carries a few.
		undef="$(arm-linux-gnueabihf-nm --undefined-only "${BIN}" 2>/dev/null |
			awk '$1 != "w" && $2 != "w" { print }' || true)"
		if [ -z "${undef}" ]; then
			pass "nm finds no undefined symbol in it: the static link closed"
		else
			fail "the static link left symbols undefined:"
			printf '%s\n' "${undef}" | head -20 | sed 's/^/          /'
		fi

		# And the assertion above is not vacuous: the engine really is C++ and
		# really does need the runtime, which the archive still says.
		cxxrefs="$(arm-linux-gnueabihf-nm --undefined-only \
			"${OUT_CRE}/lib/libcrengine-ng.a" 2>/dev/null |
			awk '/__cxa_|_ZSt|_ZNSt|_ZTVN10__cxxabiv/ { print $NF }' | sort -u)"
		n_cxx="$(printf '%s' "${cxxrefs}" | grep -c . || true)"
		if [ "${n_cxx}" -gt 0 ]; then
			pass "libcrengine-ng.a still names ${n_cxx} libstdc++ symbols, so the link above did real work"
		else
			fail "libcrengine-ng.a names no libstdc++ symbol, which cannot be right for a C++ engine"
		fi

		# Every one of them has to be satisfiable from the toolchain's own
		# static libstdc++, because that is the only place the reader's link
		# will find them.
		libstdcxx="$(arm-linux-gnueabihf-g++ -print-file-name=libstdc++.a 2>/dev/null)"
		if [ -n "${cxxrefs}" ] && [ -f "${libstdcxx}" ]; then
			have="$(arm-linux-gnueabihf-nm --defined-only "${libstdcxx}" 2>/dev/null |
				awk '{ print $NF }' | sort -u)"
			absent="$(comm -23 <(printf '%s\n' "${cxxrefs}") <(printf '%s\n' "${have}"))"
			if [ -z "${absent}" ]; then
				pass "and libstdc++.a defines all ${n_cxx} of them"
			else
				fail "libstdc++.a does not define:"
				printf '%s\n' "${absent}" | head -10 | sed 's/^/          /'
			fi
		else
			missing "no arm libstdc++.a to compare against"
		fi
	fi

	# THE CROSS CHECK. Both builds ran the same test over the same book, and
	# the build script fails if they disagree. Asserted again here, out of the
	# two published reports, because this is the file a person runs.
	if [ -f "${OUT_CRE}/test/report.txt" ] && [ -f "${OUT_CRE}/test/report-armv7.txt" ]; then
		agreed=1
		for key in pagecount pagecount2 toc-count cover-size cover-ink cover-levels nocover-rc \
			page-list-count; do
			a="$(awk -v k="${key}:" '$1 == k { print $2 }' "${OUT_CRE}/test/report.txt")"
			b="$(awk -v k="${key}:" '$1 == k { print $2 }' "${OUT_CRE}/test/report-armv7.txt")"
			if [ -z "${a}" ] || [ "${a}" != "${b}" ]; then
				fail "${key} differs between the builds: native '${a}', armv7 '${b}'"
				agreed=0
			fi
		done
		if [ "${agreed}" -eq 1 ]; then
			pass "the native and armv7 runs agree on the pages, the toc, the cover and the coverless book"
		fi
	else
		missing "one of the two published reports is not there"
	fi
	assert_file "the cover the native run drew was published" "${OUT_CRE}/test/cover.pgm"
	assert_file "and the coverless book with it" "${OUT_CRE}/test/book-nocover.epub"

	assert_file "the provenance file records what was built" "${OUT_CRE}/PROVENANCE.txt"
	if [ -f "${OUT_CRE}/PROVENANCE.txt" ]; then
		prov="$(cat "${OUT_CRE}/PROVENANCE.txt")"
		assert_contains "naming the engine's commit" "${prov}" \
			"$(awk '$1 !~ /^#/ && $2 == "crengine-ng" { print $4 }' "${LOCK}")"
		assert_contains "and the compiler that built it" "${prov}" "arm-linux-gnueabihf-g++"
	fi
fi

# ---------------------------------------------------------------------------
heading "the headless test, run here rather than taken on trust"

NATIVE="${VOL}/prefix-native/bin/crengine_shim_test"
BOOK="${VOL}/test/book.epub"
NOCOVER="${VOL}/test/book-nocover.epub"
LINKSBOOK="${VOL}/test/book-links.epub"
# Round 38's two, which are the same four chapters with the prose repeated so
# that each file is over the engine's 30,000 byte cache floor. Two of them
# because an eviction cannot be shown with one entry.
BIGBOOK="${VOL}/test/book-big.epub"
LARGEBOOK="${VOL}/test/book-large.epub"
FONTS="${REPO}/mainline/src/libra2-launcher2/libra2-ui/fonts"
DATA="${VOL}/prefix-native/share/crengine-ng"

# The cover plate the sleep face asks for, and the size a 600 by 900 cover
# fits into it at: 1008 by 1512, because the width binds first and 900 * 1008
# / 600 is 1512. Written out rather than computed, so a change to either
# number is a change somebody has to make on purpose.
COVER_BOX="1008x1520"
COVER_FIT="1008x1512"

if [ ! -x "${NATIVE}" ]; then
	missing "the native test binary is not in the build volume (./mainline/build-crengine.sh)"
elif [ ! -d "${DATA}" ]; then
	missing "the native staging prefix has no share/crengine-ng"
else
	if [ ! -f "${BOOK}" ]; then
		"${SHIM}/test/make-book.sh" "${WORK}/book.epub" >/dev/null 2>&1 &&
			BOOK="${WORK}/book.epub"
	fi
	# The cache fixtures are cheap to make and are needed whether or not the
	# build volume already has them, so they are generated here when it has
	# not. The names matter: the cache block asks which book is still cached
	# by looking for the book's name in the cache file's name, so neither
	# stem may be a substring of the other.
	if [ ! -f "${BIGBOOK}" ]; then
		"${SHIM}/test/make-book.sh" --big "${WORK}/book-big.epub" >/dev/null 2>&1 &&
			BIGBOOK="${WORK}/book-big.epub"
	fi
	if [ ! -f "${LARGEBOOK}" ]; then
		"${SHIM}/test/make-book.sh" --big --no-cover "${WORK}/book-large.epub" \
			>/dev/null 2>&1 && LARGEBOOK="${WORK}/book-large.epub"
	fi
	# The coverless book comes from the build volume too, and falls back to the
	# one the block above generated. So does round 12's links book.
	[ -f "${NOCOVER}" ] || NOCOVER="${WORK}/without-cover.epub"
	[ -f "${LINKSBOOK}" ] || LINKSBOOK="${WORK}/links.epub"
	[ -f "${BIGBOOK}" ] || BIGBOOK="${WORK}/big.epub"
	[ -f "${LARGEBOOK}" ] || LARGEBOOK="${WORK}/large.epub"
	if [ ! -f "${BOOK}" ]; then
		fail "there is no test book, and make-book.sh would not make one"
	elif [ ! -f "${NOCOVER}" ]; then
		fail "there is no coverless test book, and make-book.sh would not make one"
	elif [ ! -f "${LINKSBOOK}" ]; then
		fail "there is no links book, and make-book.sh --links would not make one"
	elif [ ! -f "${BIGBOOK}" ] || [ ! -f "${LARGEBOOK}" ]; then
		fail "there is no cache fixture, and make-book.sh --big would not make one"
	else
		mkdir -p "${WORK}/run"
		if "${NATIVE}" "${BOOK}" "${FONTS}" "${DATA}" "${WORK}/run" "${NOCOVER}" \
			"${LINKSBOOK}" "${BIGBOOK}" "${LARGEBOOK}" \
			>"${WORK}/run/report.txt" 2>"${WORK}/run/stderr.txt"; then
			pass "the headless test ran and exited 0"
		else
			fail "the headless test exited non-zero"
			sed 's/^/          /' "${WORK}/run/stderr.txt" | head -20
		fi

		report="$(cat "${WORK}/run/report.txt" 2>/dev/null || true)"
		field() { awk -v k="$1:" '$1 == k { print $2 }' "${WORK}/run/report.txt"; }

		assert_eq "it reports no failures of its own" "0" "$(field failures)"
		assert_eq "the engine is the pinned 0.9.13" "0.9.13" "$(field engine)"
		assert_contains "it read the book's title out of the EPUB" "${report}" \
			"title: Pride and Prejudice"
		assert_contains "and its author" "${report}" "author: Jane Austen"
		assert_contains "and its language" "${report}" "language: en-GB"

		pages="$(field pagecount)"
		pages2="$(field pagecount2)"
		if [ -n "${pages}" ] && [ "${pages}" -gt 5 ]; then
			pass "it paginated the book into ${pages} pages at the first font size"
		else
			fail "the page count is '${pages}', which is not a paginated book"
		fi
		if [ -n "${pages2}" ] && [ "${pages2}" -ne "${pages}" ]; then
			pass "and into ${pages2} at the larger one, so the reflow is real"
		else
			fail "the font size changed and the page count did not (${pages} then ${pages2})"
		fi

		# The nested table of contents: a volume, with chapters under it.
		toc="$(field toc-count)"
		if [ -n "${toc}" ] && [ "${toc}" -ge 5 ]; then
			pass "the table of contents has ${toc} entries"
		else
			fail "the table of contents has '${toc}' entries"
		fi
		assert_contains "the first is the volume, at depth 1" "${report}" \
			"toc[0]: depth=1"
		assert_contains "and the second is a chapter under it, at depth 2" \
			"${report}" "toc[1]: depth=2"

		# The position round trip, which is the reason an xpointer is the
		# thing a reader saves and a page number is not.
		assert_contains "the saved position still names the same paragraph" \
			"${report}" "paragraph-match: yes"
		assert_contains "and going back to it lands on the page it says" \
			"${report}" "position-landed-matches: yes"
		before="$(field position-page-before)"
		after="$(field position-page-after)"
		if [ -n "${before}" ] && [ -n "${after}" ] && [ "${before}" -ne "${after}" ]; then
			pass "the paragraph moved from page ${before} to page ${after}, and the string did not"
		else
			fail "the paragraph did not move (${before} then ${after}), so nothing was proved"
		fi

		# THE COVER, which is round 17c B1's half of this file.
		#
		# Four separate claims, and each can be false while the others hold:
		# the drawn size is the aspect preserving fit of the cover in the
		# plate, the field around it was FILLED with paper white rather than
		# left as the caller had it, a pitch narrower than the field is
		# refused, and a book with no cover comes back CRE_ERR_NO_COVER with
		# not one byte of the caller's buffer written.
		assert_eq "the cover was asked for at the sleep face's plate size" \
			"${COVER_BOX}" "$(field cover-box)"
		assert_eq "and came back at the aspect preserving fit of it" \
			"${COVER_FIT}" "$(field cover-size)"
		assert_eq "the corner of the field is paper white, so the letterbox was filled" \
			"255" "$(field cover-corner)"
		cover_ink="$(field cover-ink)"
		cover_levels="$(field cover-levels)"
		if [ -n "${cover_ink}" ] && [ "${cover_ink}" -gt 100000 ]; then
			pass "the cover has ${cover_ink} inked pixels, which is a picture and not a blank plate"
		else
			fail "the cover has '${cover_ink}' inked pixels"
		fi
		if [ -n "${cover_levels}" ] && [ "${cover_levels}" -ge 16 ]; then
			pass "and ${cover_levels} grey levels, so the generated ramp survived the scale"
		else
			fail "the cover has '${cover_levels}' grey levels"
		fi
		# THE FONT DIRECTORY WALK, reader round 10. The six reading faces
		# ship one directory per family, so the reader hands over the root
		# once; before this round that came back CRE_ERR_IO, because the
		# only fonts in such a tree are one level down.
		assert_eq "a tree whose only font is one level down is registered" \
			"0" "$(field fontwalk-nested-rc)"
		assert_eq "and a tree with no font at any level is still CRE_ERR_IO" \
			"$(field fontwalk-io-code)" "$(field fontwalk-empty-rc)"
		# ROUND 78: the fallback chain. The fixture's fallback/ holds Noto
		# Sans Symbols 2 out of the launcher's fonts, and the chain the
		# engine reports names it by the family inside the file.
		assert_eq "the fallback chain is readable" "0" "$(field fallback-rc)"
		if [ "$(field fallback-checked)" = "1" ]; then
			assert_contains "and it names the face in fallback/ by its family" \
				"$(sed -n 's/^fallback-faces: //p' "${WORK}/run/report.txt")" "Noto Sans Symbols 2"
		else
			fail "the build machine's FONTDIR has no NotoSansSymbols2-Regular.ttf, so the chain was not checked"
		fi

		# ROUND 38: THE DOCUMENT CACHE.
		#
		# The claim is one sentence and these are it: an empty cache
		# directory gives a cold open, the SAME open a moment later reads
		# the serialised document back, and the two lay the book out to the
		# same pages. Everything after that is about the budget being a
		# real bound on the directory rather than a number nothing reads.
		assert_eq "the first open into an empty cache parsed the book" \
			"no" "$(field cache-first-from-cache)"
		assert_eq "and the second open of the same book read the cache" \
			"yes" "$(field cache-second-from-cache)"
		assert_eq "one open leaves one cache file" \
			"1" "$(field cache-files-after-first)"
		assert_eq "and an index beside it" "yes" "$(field cache-index-written)"
		assert_contains "the cache file is named after the book" \
			"$(field cache-file-name)" "book-big.epub"
		cache_p1="$(field cache-first-pages)"
		cache_p2="$(field cache-second-pages)"
		if [ -n "${cache_p1}" ] && [ "${cache_p1}" = "${cache_p2}" ] &&
			[ "${cache_p1}" -gt 5 ]; then
			pass "the parsed open and the cached open both lay it out to ${cache_p1} pages"
		else
			fail "the two opens disagree about the pages: '${cache_p1}' then '${cache_p2}'"
		fi
		cold_ms="$(field cache-first-ms)"
		warm_ms="$(field cache-second-ms)"
		if [ -n "${cold_ms}" ] && [ -n "${warm_ms}" ]; then
			pass "cold open ${cold_ms} ms, warm open ${warm_ms} ms, on the machine this ran on"
		else
			fail "the cache block reported no timings"
		fi
		assert_eq "a second book is a second cold open" \
			"no" "$(field cache-second-book-from-cache)"
		assert_eq "and leaves two entries" "2" "$(field cache-files-with-two-books)"
		assert_eq "the cache reopens under a smaller budget" \
			"0" "$(field cache-shrink-rc)"
		assert_eq "and what the directory holds is what the next open gets" \
			"yes" "$(field cache-after-shrink-agrees)"

		assert_eq "a pitch narrower than the field is CRE_ERR_ARG" \
			"-1" "$(field cover-narrow-pitch-rc)"
		assert_eq "a book with no cover is CRE_ERR_NO_COVER" \
			"-8" "$(field nocover-rc)"
		assert_eq "which is the code the header defines" \
			"$(field nocover-expected-rc)" "$(field nocover-rc)"
		assert_contains "and the refused call wrote nothing into the buffer" \
			"${report}" "nocover-buffer-untouched: yes"

		# The cover's pixels, as a plate: the pad rows are paper white, the
		# middle of it is not, and the two are not the same rows by accident.
		cover_report="$(python3 - "${WORK}/run/cover.pgm" 1008 1520 1008 1512 <<'COVERPGM'
import sys

path = sys.argv[1]
box_w, box_h, fit_w, fit_h = (int(a) for a in sys.argv[2:6])
problems = []

with open(path, "rb") as fh:
    data = fh.read()
header = b"P5\n%d %d\n255\n" % (box_w, box_h)
if not data.startswith(header):
    problems.append("the header is not the P5 %dx%d one the C test writes" % (box_w, box_h))
    body = b""
else:
    body = data[len(header):]
    if len(body) != box_w * box_h:
        problems.append("%d pixel bytes for a %dx%d plate" % (len(body), box_w, box_h))
        body = b""

if body:
    top = (box_h - fit_h) // 2
    left = (box_w - fit_w) // 2
    print("PAD %d rows above and below, %d columns each side" % (top, left))
    if top == 0 and left == 0:
        problems.append("nothing is padded, so the letterbox proves nothing here")
    for y in range(top):
        row = body[y * box_w:(y + 1) * box_w]
        if any(b != 255 for b in row):
            problems.append("pad row %d is not paper white" % y)
            break
    for y in range(box_h - top, box_h):
        row = body[y * box_w:(y + 1) * box_w]
        if any(b != 255 for b in row):
            problems.append("pad row %d at the foot is not paper white" % y)
            break
    middle = body[(box_h // 2) * box_w:(box_h // 2 + 1) * box_w]
    inked = sum(1 for b in middle if b < 250)
    print("MIDDLE row %d has %d inked pixels of %d" % (box_h // 2, inked, box_w))
    if inked == 0:
        problems.append("the middle row of the plate has no ink at all")
    ink = sum(1 for b in body if b < 250)
    pct = 100.0 * ink / (box_w * box_h)
    print("INK %.2f%% of the plate, %d levels" % (pct, len(set(body))))
    if pct < 5.0:
        problems.append("only %.2f%% of the plate is not paper white" % pct)
    if pct > 90.0:
        problems.append("%.2f%% of the plate is ink, which is not a cover" % pct)

for p in problems:
    print("PROBLEM %s" % p)
COVERPGM
		)"
		cover_problems="$(grep '^PROBLEM ' <<<"${cover_report}" || true)"
		if [ -z "${cover_problems}" ]; then
			pass "the plate is ${COVER_BOX}, letterboxed in paper white, with the cover inked in the middle of it"
			grep -E '^(PAD|MIDDLE|INK) ' <<<"${cover_report}" | sed 's/^[A-Z]* /          /'
		else
			fail "the rendered cover is wrong:"
			printf '%s\n' "${cover_problems}" | sed 's/^PROBLEM /          /'
		fi

		# The pages themselves.
		pgm_report="$(python3 - "${WORK}/run/page1.pgm" "${WORK}/run/page2.pgm" <<'PY'
import sys

WANT_W, WANT_H = 1264, 1680


def read_pgm(path):
    with open(path, "rb") as fh:
        data = fh.read()
    fields, i = [], 0
    while len(fields) < 4:
        while i < len(data) and data[i:i + 1].isspace():
            i += 1
        if data[i:i + 1] == b"#":
            while i < len(data) and data[i:i + 1] != b"\n":
                i += 1
            continue
        j = i
        while j < len(data) and not data[j:j + 1].isspace():
            j += 1
        fields.append(data[i:j])
        i = j
    i += 1
    return fields, int(fields[1]), int(fields[2]), data[i:]


pages = []
problems = []
for path in sys.argv[1:]:
    try:
        fields, w, h, body = read_pgm(path)
    except Exception as exc:                       # noqa: BLE001
        problems.append("%s: cannot be read as a PGM (%s)" % (path, exc))
        continue
    name = path.rsplit("/", 1)[-1]
    if fields[0] != b"P5":
        problems.append("%s: magic is %r, not P5" % (name, fields[0]))
    if fields[3] != b"255":
        problems.append("%s: maxval is %r, not 255" % (name, fields[3]))
    if (w, h) != (WANT_W, WANT_H):
        problems.append("%s: is %dx%d, wanted %dx%d" % (name, w, h, WANT_W, WANT_H))
    if len(body) != w * h:
        problems.append("%s: %d pixel bytes for a %dx%d page" % (name, len(body), w, h))
        continue

    ink = sum(1 for b in body if b < 250)
    black = sum(1 for b in body if b < 32)
    levels = len(set(body))
    pct = 100.0 * ink / (w * h)
    print("SIZE %s %dx%d" % (name, w, h))
    print("INK %s %.2f%% %d levels" % (name, pct, levels))
    # A blank sheet is 0%% and one level. A page of text at this size is a few
    # per cent. Anything above a third is a picture or a bug, not prose.
    if pct < 0.5:
        problems.append("%s: only %.2f%% of it is not paper white, which is a blank page" % (name, pct))
    if pct > 33.0:
        problems.append("%s: %.2f%% of it is ink, which is not a page of text" % (name, pct))
    if black == 0:
        problems.append("%s: nothing on it is actually black" % name)
    if levels < 16:
        problems.append("%s: only %d grey levels, so nothing was antialiased" % (name, levels))
    pages.append(body)

if len(pages) == 2 and pages[0] == pages[1]:
    problems.append("page 1 and page 2 are the same pixels")

for p in problems:
    print("PROBLEM %s" % p)
PY
		)"
		pgm_problems="$(grep '^PROBLEM ' <<<"${pgm_report}" || true)"
		if [ -z "${pgm_problems}" ]; then
			pass "both PGMs are 1264x1680, 8 bit, inked and antialiased, and differ from each other"
			grep '^INK ' <<<"${pgm_report}" | sed 's/^INK /          /'
		else
			fail "the rendered pages are wrong:"
			printf '%s\n' "${pgm_problems}" | sed 's/^PROBLEM /          /'
		fi
	fi
fi

# ---------------------------------------------------------------------------
heading "the docs page carries the numbers"

DOC="${REPO}/docs/reader/round-1-engine.md"
assert_file "docs/reader/round-1-engine.md exists" "${DOC}"
if [ -f "${DOC}" ]; then
	doc="$(cat "${DOC}")"
	assert_contains "it names the engine version" "${doc}" "0.9.13"
	assert_contains "and the engine's commit" "${doc}" \
		"$(awk '$1 !~ /^#/ && $2 == "crengine-ng" { print $4 }' "${LOCK}")"
	assert_contains "and the target triple" "${doc}" "armv7-unknown-linux-gnueabihf"
	for dep in zlib libpng libjpeg-turbo freetype harfbuzz fribidi libunibreak utf8proc; do
		version="$(awk -v d="${dep}" '$1 !~ /^#/ && $2 == d { print $3 }' "${LOCK}")"
		assert_contains "and ${dep} ${version}" "${doc}" "${version}"
	done
	assert_contains "it says what the runtime data files are" "${doc}" "hyph-en-gb.pattern"
	assert_contains "and gives a page 1 render time" "${doc}" "render"
fi

rm -rf "${WORK}"
finish

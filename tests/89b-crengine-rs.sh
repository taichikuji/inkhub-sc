#!/usr/bin/env bash
#
# Reader round 2: the Rust binding over the engine, and the proof that its
# armv7 link is the same program as its native one.
#
# Two halves, the same shape as tests/89-crengine.sh. The first runs always and
# is about what a source tree can be wrong about on its own: the workspace's
# shape, the rule that all the pointer work lives in crengine-sys, the rule
# that Cargo.lock has nothing in it a network could change, and the check that
# keeps the FFI declarations and round 1's header from drifting apart. The
# second needs artefacts from ./mainline/build-crengine.sh and
# ./mainline/build-crengine-rs.sh, so it SKIPS when they are not there. Run
# ./test.sh --strict to turn those skips into failures.
#
# What the second half proves, and it is the round's whole acceptance: the
# workspace's own tests pass against the native engine, the cross built example
# is a static 32 bit ARM binary with nothing left undefined, and running it
# under qemu-arm-static renders page 1 of the test book to exactly the bytes
# the native build rendered.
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

WS="${REPO}/mainline/src/crengine-rs"
SYS="${WS}/crengine-sys"
SAFE="${WS}/crengine"
SHIM="${REPO}/mainline/src/crengine-shim"
BUILD_HOST="${REPO}/mainline/build-crengine-rs.sh"
OUT_CRE="${OUT}/crengine"
OUT_RS="${OUT}/crengine-rs"
VOL=/build/reader
WORK=/tmp/libra2-crengine-rs-test

rm -rf "${WORK}"
mkdir -p "${WORK}"

# ---------------------------------------------------------------------------
heading "the workspace is two packages and nothing else"

assert_file "the workspace manifest exists" "${WS}/Cargo.toml"
assert_file "the lock is committed" "${WS}/Cargo.lock"
assert_file "crengine-sys has a manifest" "${SYS}/Cargo.toml"
assert_file "and a build script" "${SYS}/build.rs"
assert_file "and the raw declarations" "${SYS}/src/ffi.rs"
assert_file "and the handle that owns the calls" "${SYS}/src/view.rs"
assert_file "crengine has a manifest" "${SAFE}/Cargo.toml"
assert_file "and a library" "${SAFE}/src/lib.rs"
assert_file "the example that renders a page" "${SAFE}/examples/cre-dump.rs"
assert_file "the tests against the C test's own numbers" "${SAFE}/tests/engine.rs"
assert_file "the header versus declarations check" "${SYS}/tests/header_matches.rs"
assert_file "the host entry point exists" "${BUILD_HOST}"

if [ -f "${WS}/Cargo.toml" ]; then
	ws_toml="$(cat "${WS}/Cargo.toml")"
	assert_contains "the workspace names crengine-sys" "${ws_toml}" '"crengine-sys"'
	assert_contains "and crengine" "${ws_toml}" '"crengine"'
	assert_contains "and pins the edition in one place" "${ws_toml}" 'edition = "2021"'
	assert_contains "and the licence, which is the engine's" "${ws_toml}" \
		'license = "GPL-2.0-or-later"'
fi

# THE POINT OF THIS BLOCK. The whole workspace has no dependencies, which is
# what lets cargo test run in this container: it mounts no crate registry at
# all. A dependency added without noticing would break the test below rather
# than this one, at a much greater distance from the cause, so it is asserted
# here where the reason can be written down.
if [ -f "${WS}/Cargo.lock" ]; then
	locked="$(awk '$1 == "name" { print $3 }' "${WS}/Cargo.lock" | tr -d '"' | sort)"
	want="$(printf 'crengine\ncrengine-sys\n')"
	assert_eq "Cargo.lock holds the two workspace packages and nothing else" \
		"${want}" "${locked}"
fi

# ---------------------------------------------------------------------------
heading "every raw pointer is in crengine-sys, and the compiler is told so"

if [ -f "${SAFE}/src/lib.rs" ]; then
	assert_contains "the safe crate forbids unsafe code outright" \
		"$(cat "${SAFE}/src/lib.rs")" "#![forbid(unsafe_code)]"
fi

# And the attribute is not the only guard: grep the package. Every line that
# names unsafe at all must be that attribute, so a #[allow] or a stray block
# in an example or a test is caught too.
strays=0
files=0
while IFS= read -r f; do
	files=$((files + 1))
	while IFS= read -r line; do
		case "${line}" in
		*"forbid(unsafe_code)"*) : ;;
		*)
			fail "the crengine package names unsafe outside its own forbid: ${f#"${REPO}"/}"
			printf '          %s\n' "${line}"
			strays=$((strays + 1))
			;;
		esac
	done < <(LC_ALL=C grep -n "unsafe" "${f}" || true)
done < <(find "${SAFE}" -name '*.rs' -type f | sort)
if [ "${files}" -eq 0 ]; then
	fail "found no Rust in ${SAFE#"${REPO}"/}"
elif [ "${strays}" -eq 0 ]; then
	pass "no unsafe anywhere in the ${files} Rust files of the crengine package"
fi

# The other half of the same claim: crengine-sys really does carry the calls,
# so the rule above is a division of labour rather than an absence of work.
if [ -f "${SYS}/src/view.rs" ]; then
	calls="$(LC_ALL=C grep -c "unsafe {" "${SYS}/src/view.rs" || true)"
	if [ "${calls}" -ge 25 ]; then
		pass "crengine-sys/src/view.rs holds ${calls} of them, one per shim call"
	else
		fail "crengine-sys/src/view.rs has only ${calls} calls across the wall"
	fi
fi

# ---------------------------------------------------------------------------
heading "the declarations cannot drift from round 1's header"

if [ -f "${SYS}/tests/header_matches.rs" ]; then
	check="$(cat "${SYS}/tests/header_matches.rs")"
	assert_contains "the check reads the real header" "${check}" \
		"crengine-shim/crengine_shim.h"
	assert_contains "and the real declarations" "${check}" "src/ffi.rs"
	assert_contains "and compares the error codes by value too" "${check}" "#define"
fi

# Round 1 shipped 31 functions, round 17c's sleep face added the thirty second
# (cre_cover_image), reader round 5 added the weight and the gamma, and reader
# round 6 added cre_find. Counted here as well as in the Rust, because this
# file is where a change to the contract should be noticed.
if [ -f "${SHIM}/crengine_shim.h" ] && [ -f "${SYS}/src/ffi.rs" ]; then
	in_header="$(LC_ALL=C grep -oE '\bcre_[a-z_]+\(' "${SHIM}/crengine_shim.h" |
		sort -u | wc -l | tr -d ' ')"
	in_sys="$(LC_ALL=C grep -oE '\bcre_[a-z_]+\(' "${SYS}/src/ffi.rs" |
		sort -u | wc -l | tr -d ' ')"
	assert_eq "the header and the declarations name the same number of functions" \
		"${in_header}" "${in_sys}"
	if [ "${in_header}" = "55" ]; then
		pass "and it is the 31 round 1 shipped, round 17c's cre_cover_image, reader round 5's two, round 6's cre_find, round 7's three, round 8's three, round 38's two, round 43's cre_page_sole_image and round 44's cre_inline_borders, which round 44b kept as a count and stopped acting on"
	else
		fail "the shim now has ${in_header} functions, not 55: read the header before changing this"
	fi
fi

if [ -f "${SYS}/tests/header_matches.rs" ]; then
	assert_contains "and the Rust side's own count agrees" \
		"$(cat "${SYS}/tests/header_matches.rs")" "EXPECTED_FUNCTIONS: usize = 55"
fi

# ---------------------------------------------------------------------------
heading "reader round 8: the description and the book's own page list"

# THE POINT OF THIS BLOCK. Both calls answer something a sheet draws, and both
# can be wrong without anything failing: a description that arrives stripped
# would leave the Synopsis tab a wall of one paragraph, and a page list whose
# labels came back as numbers would put `1` where the book prints `iii`.
if [ -f "${SHIM}/crengine_shim.h" ]; then
	h8="$(cat "${SHIM}/crengine_shim.h")"
	assert_contains "cre_get_description is a metadata call like the other three" \
		"${h8}" "int cre_get_description(cre_view* v, char* buf, size_t len, size_t* needed);"
	assert_contains "cre_page_list_count counts the book's own printed pages" \
		"${h8}" "int cre_page_list_count(cre_view* v, int* out);"
	assert_contains "and cre_page_list_entry hands back a LABEL and not a number" \
		"${h8}" "int cre_page_list_entry(cre_view* v, int index,"
	assert_contains "the header says the label is a string and why" \
		"${h8}" "a front matter page is \`iii\`"
	assert_contains "and that the description arrives with its markup" \
		"${h8}" "MARKUP AND ALL"
fi

if [ -f "${SYS}/src/ffi.rs" ]; then
	f8="$(cat "${SYS}/src/ffi.rs")"
	for fn in cre_get_description cre_page_list_count cre_page_list_entry; do
		assert_contains "${fn} is declared on the Rust side" "${f8}" "pub fn ${fn}("
	done
fi

# The C test's own report, which is what both sides are compared against.
report="${VOL}/test/report.txt"
if [ -f "${report}" ]; then
	r8="$(cat "${report}")"
	assert_contains "the C test reports the description" "${r8}" "description: <p>"
	assert_contains "and the page list's own count" "${r8}" "page-list-count: 4"
	assert_contains "and its first label, which is a roman numeral" \
		"${r8}" "page-list[0]: page=1 label=i"
	assert_contains "and the xpointer that goes with it" "${r8}" "page-list-pos[0]: /body/"
else
	skip "no report at ${report}: run ./mainline/build-crengine.sh"
fi

if [ -f "${SAFE}/tests/engine.rs" ]; then
	e8="$(cat "${SAFE}/tests/engine.rs")"
	assert_contains "and the safe crate asks the same two questions" \
		"${e8}" "fn the_description_and_the_page_list_are_the_ones_the_c_test_found"
	assert_contains "and holds the labels to the book's own four" \
		"${e8}" 'vec!["i", "ii", "1", "2"]'
fi

# ---------------------------------------------------------------------------
heading "reader round 7: the selection's three calls"

# THE POINT OF THIS BLOCK. The three calls are the ones a long press needs, and
# every one of them can be got wrong silently: a point in the wrong coordinate
# system finds the wrong word, a rectangle in document coordinates paints a
# wash in the wrong place, and a range that will not sort its own ends draws
# nothing at all when a handle is dragged past the other one.
if [ -f "${SHIM}/crengine_shim.h" ]; then
	h7="$(cat "${SHIM}/crengine_shim.h")"
	assert_contains "cre_word_at takes a point and three buffers" \
		"${h7}" "int cre_word_at(cre_view* v, int x, int y,"
	assert_contains "cre_select takes two positions and an int array" \
		"${h7}" "int cre_select(cre_view* v, const char* start, const char* end,"
	assert_contains "and cre_range_text quotes the whole range" \
		"${h7}" "int cre_range_text(cre_view* v, const char* start, const char* end,"
fi
if [ -f "${SYS}/src/ffi.rs" ]; then
	f7="$(cat "${SYS}/src/ffi.rs")"
	for fn in cre_word_at cre_select cre_range_text; do
		assert_contains "the sys crate declares ${fn}" "${f7}" "pub fn ${fn}("
	done
fi
if [ -f "${SYS}/src/view.rs" ]; then
	v7="$(cat "${SYS}/src/view.rs")"
	assert_contains "the handle gathers the word call's twelve arguments" \
		"${v7}" "pub struct WordOut<'a>"
	assert_contains "and divides the rectangle slice by four" \
		"${v7}" "(rects.len() / 4) as c_int"
fi
if [ -f "${SAFE}/src/document.rs" ]; then
	d7="$(cat "${SAFE}/src/document.rs")"
	assert_contains "the safe crate turns a press on paper into Ok(None)" \
		"${d7}" "pub fn word_at(&mut self, x: u32, y: u32) -> Result<Option<Word>>"
	assert_contains "and hands the rectangles back as a Vec" \
		"${d7}" "pub fn select(&mut self, start: &Position, end: &Position) -> Result<Vec<Rect>>"
	assert_contains "and says a range off this page is an ordinary empty answer" \
		"${d7}" "Empty when none of it is on this page"
fi

# AND THE HEADLESS TEST PROVES IT ON PIXELS: the point it presses is one it
# found in the page it had just rendered, so this is the engine and the
# renderer agreeing about where a word is rather than a coordinate somebody
# typed into a test.
if [ -f "${OUT_CRE}/test/report.txt" ]; then
	rep7="$(cat "${OUT_CRE}/test/report.txt")"
	assert_contains "the word under the point was found" "${rep7}" "word-at-rc: 0"
	assert_contains "it covers at least one rectangle" "${rep7}" "select-rc: 0"
	assert_contains "and that rectangle covers the point that was pressed" \
		"${rep7}" "select-covers-the-point: yes"
	assert_contains "the range between its own ends reads back" \
		"${rep7}" "range-text-rc: 0"
	assert_contains "and a press in the margin is CRE_ERR_NOTFOUND" \
		"${rep7}" "word-at-margin-rc: -6"
	word="$(awk '$1 == "word-text:" { print $2 }' "${OUT_CRE}/test/report.txt")"
	quoted="$(awk '$1 == "range-text:" { print $2 }' "${OUT_CRE}/test/report.txt")"
	if [ -n "${word}" ] && [ "${word}" = "${quoted}" ]; then
		pass "the word under the finger and the text of its own range are both ${word}"
	else
		fail "the word is '${word}' and its range quotes '${quoted}'"
	fi
else
	missing "no headless report to read the round 7 numbers out of"
fi

# ---------------------------------------------------------------------------
heading "reader round 6: the search call, and the two overrides it came with"

# THE POINT OF THIS BLOCK. Round 6 changed the shape of the boundary in three
# ways, and each one is a thing a caller can get wrong silently: cre_find is a
# new call that reports a PLACE and does not go there, cre_set_font_face grew
# an argument that says whether a face is a choice, and cre_set_justify grew a
# third state that puts the book's own alignment back. All three cross as
# integers and strings, and the safe crate turns the first into an Option.
if [ -f "${SHIM}/crengine_shim.h" ]; then
	h6="$(cat "${SHIM}/crengine_shim.h")"
	assert_contains "cre_find takes a needle, a place to start and a direction" \
		"${h6}" "int cre_find(cre_view* v, const char* needle, const char* from_position,"
	assert_contains "it says no match is an ordinary answer" \
		"${h6}" "an ordinary answer and not a failure"
	assert_contains "and that the view does not move" "${h6}" "The view does not move"
	assert_contains "the face setter says which of its two jobs it is doing" \
		"${h6}" "TWO CALLS IN ONE"
	assert_contains "and the justify setter has three states" \
		"${h6}" "Three states and not two"
fi
if [ -f "${SYS}/src/ffi.rs" ]; then
	f6="$(cat "${SYS}/src/ffi.rs")"
	assert_contains "the sys crate declares cre_find" "${f6}" "pub fn cre_find("
	assert_contains "and the face setter's third argument" "${f6}" "override_book: c_int"
fi
if [ -f "${SAFE}/src/document.rs" ]; then
	d6="$(cat "${SAFE}/src/document.rs")"
	assert_contains "the safe crate turns no match into Ok(None)" \
		"${d6}" "Err(e) if e.kind() == ErrorKind::NotFound => Ok(None)"
	assert_contains "and says why that is the shape" "${d6}" "is a caller who will get it wrong"
fi
if [ -f "${SAFE}/src/engine.rs" ]; then
	e6="$(cat "${SAFE}/src/engine.rs")"
	assert_contains "set_justify takes three states as an Option" \
		"${e6}" "pub fn set_justify(&mut self, on: Option<bool>)"
	assert_contains "and set_font_face says what override_book means" \
		"${e6}" "the whole of the difference between a fallback and a"
fi

# THE HEADLESS TEST PROVES THE TWO OVERRIDES ON PIXELS, over a document whose
# every paragraph carries an inline style: nothing but crengine's higher
# !important can beat one of those, which is exactly what the shim appends.
if [ -f "${OUT_CRE}/test/report.txt" ]; then
	rep6="$(cat "${OUT_CRE}/test/report.txt")"
	a_flush="$(awk '$1 == "styled-a-flush:" { print $2 }' "${OUT_CRE}/test/report.txt")"
	a_lines="$(awk '$1 == "styled-a-lines:" { print $2 }' "${OUT_CRE}/test/report.txt")"
	c_flush="$(awk '$1 == "styled-c-flush:" { print $2 }' "${OUT_CRE}/test/report.txt")"
	c_lines="$(awk '$1 == "styled-c-lines:" { print $2 }' "${OUT_CRE}/test/report.txt")"
	face_diff="$(awk '$1 == "styled-face-diff:" { print $2 }' "${OUT_CRE}/test/report.txt")"
	if [ -n "${a_lines}" ] && [ "${a_lines}" -ge 8 ] && [ "${a_flush}" -le 4 ]; then
		pass "with the face a fallback and no justification of ours, only ${a_flush} of ${a_lines} lines are flush: the book's own centring stands"
	else
		fail "the styled document proves nothing: ${a_flush} of ${a_lines} lines flush"
	fi
	if [ -n "${c_lines}" ] && [ "${c_flush}" = "${c_lines}" ]; then
		pass "and after choosing Left, all ${c_lines} of them are: the inline text-align was overridden"
	else
		fail "choosing Left left ${c_flush} of ${c_lines} lines flush"
	fi
	if [ -n "${face_diff}" ] && [ "${face_diff}" -gt 10000 ]; then
		pass "choosing a face changed ${face_diff} pixels, so the book's own font-family was overridden too"
	else
		fail "choosing a face changed '${face_diff}' pixels"
	fi
	assert_contains "a word that is in the book is found from the start" \
		"${rep6}" "find-first-rc: 0"
	assert_contains "searching on from a match finds the next one" \
		"${rep6}" "find-next-moved: yes"
	assert_contains "backwards from the end lands somewhere else" \
		"${rep6}" "find-last-differs: yes"
	assert_contains "a word that is not there is CRE_ERR_NOTFOUND" \
		"${rep6}" "find-absent-rc: -6"
	assert_contains "and the search left the view where it was" \
		"${rep6}" "find-page-after: 1"
else
	missing "no headless report to read the round 6 numbers out of"
fi

# ---------------------------------------------------------------------------
heading "reader round 5: the weight and the gamma cross the wall as integers"

# THE POINT OF THIS BLOCK. The Aa panel's Advanced sheet is one control with
# two engine values behind it, and the two are the only floating point numbers
# anywhere near this boundary. They cross it as INTEGERS - a base weight in
# crengine's own 1 to 999 and a gamma in hundredths - because nothing else in
# this binding passes a double, and because the engine snaps the gamma to the
# nearest of its own 48 levels anyway.
if [ -f "${SYS}/src/ffi.rs" ]; then
	ffi5="$(cat "${SYS}/src/ffi.rs")"
	assert_contains "the declarations carry cre_set_font_weight" \
		"${ffi5}" "pub fn cre_set_font_weight"
	assert_contains "and cre_set_font_gamma" "${ffi5}" "pub fn cre_set_font_gamma"
	assert_not_contains "and neither takes a double" "${ffi5}" "c_double"
fi
if [ -f "${SYS}/src/view.rs" ]; then
	vw5="$(cat "${SYS}/src/view.rs")"
	assert_contains "the handle owns the weight call" "${vw5}" "pub fn set_font_weight"
	assert_contains "and the gamma one" "${vw5}" "pub fn set_font_gamma"
fi
if [ -f "${SAFE}/src/engine.rs" ]; then
	eng5="$(cat "${SAFE}/src/engine.rs")"
	assert_contains "the engine takes a base weight in the engine's own units" \
		"${eng5}" "pub fn set_font_weight(&mut self, weight: u32)"
	assert_contains "and a gamma in hundredths" \
		"${eng5}" "pub fn set_font_gamma(&mut self, hundredths: u32)"
	assert_contains "and says both are process wide" "${eng5}" "PROCESS WIDE"
fi
if [ -f "${SAFE}/src/document.rs" ]; then
	doc5="$(cat "${SAFE}/src/document.rs")"
	assert_contains "a live document can be told both" "${doc5}" "pub fn set_font_weight"
	# THE ONE THAT DOES NOT REFLOW, which is worth knowing because a saved
	# position survives it untouched.
	assert_contains "and the gamma says the layout stands" "${doc5}" "The LAYOUT STANDS"
fi

# ---------------------------------------------------------------------------
heading "the cover crosses the wall as an owned image, and no cover as None"

# THE POINT OF THIS BLOCK. Round 17c B1 added one function to the shim and one
# method to the crate, and the shape of the method is the decision worth
# guarding: a book with no cover is Ok(None) and not an error, because most
# plain EPUBs have none and a reader that tells that apart by reading an error
# code will get it wrong. The rest is the plumbing being present at all.
if [ -f "${SYS}/src/ffi.rs" ]; then
	ffi="$(cat "${SYS}/src/ffi.rs")"
	assert_contains "the declarations carry cre_cover_image" "${ffi}" "pub fn cre_cover_image"
	assert_contains "and the no cover code, by value" "${ffi}" \
		"pub const CRE_ERR_NO_COVER: c_int = -8;"
fi
if [ -f "${SYS}/src/view.rs" ]; then
	assert_contains "the handle owns the call" "$(cat "${SYS}/src/view.rs")" \
		"pub fn cover_image"
fi
if [ -f "${SAFE}/src/lib.rs" ]; then
	assert_contains "the safe crate exports the image type" "$(cat "${SAFE}/src/lib.rs")" \
		"Grey"
fi
if [ -f "${SAFE}/src/document.rs" ]; then
	doc_cover="$(cat "${SAFE}/src/document.rs")"
	assert_contains "Document::cover returns an optional image" "${doc_cover}" \
		"pub fn cover(&mut self, width: u32, height: u32) -> Result<Option<Grey>>"
	assert_contains "and no cover is that None rather than an error" "${doc_cover}" \
		"if rc == sys::CRE_ERR_NO_COVER {"
	assert_contains "Grey carries its width" "${doc_cover}" "pub fn width(&self) -> u32"
	assert_contains "its height" "${doc_cover}" "pub fn height(&self) -> u32"
	assert_contains "and its pixels" "${doc_cover}" "pub fn pixels(&self) -> &[u8]"
fi
if [ -f "${SAFE}/tests/engine.rs" ]; then
	crate_tests="$(cat "${SAFE}/tests/engine.rs")"
	for t in the_cover_is_the_plate_the_c_test_rendered \
		a_book_with_no_cover_answers_none_rather_than_failing \
		a_cover_field_with_no_area_is_an_error; do
		assert_contains "the crate's tests carry ${t}" "${crate_tests}" "fn ${t}"
	done
fi

# ---------------------------------------------------------------------------
heading "the build script says where the archives are and in what order"

if [ -f "${SYS}/build.rs" ]; then
	build_rs="$(cat "${SYS}/build.rs")"
	assert_contains "the prefix is required, with no default" "${build_rs}" \
		"CRENGINE_PREFIX is not set"
	assert_contains "and the error names the script that sets it" "${build_rs}" \
		"mainline/build-crengine-rs.sh"
	for archive in crengine_shim crengine-ng harfbuzz freetype png16 jpeg fribidi \
		unibreak utf8proc z; do
		assert_contains "it links ${archive}" "${build_rs}" "\"${archive}\""
	done
	assert_contains "and the C++ runtime, statically" "${build_rs}" \
		"cargo:rustc-link-lib=static=stdc++"
	assert_contains "found through the compiler that built the engine" "${build_rs}" \
		"print-file-name"

	# The order is the dependency graph flattened, and the two edges that
	# decide it are asserted by position rather than by prose.
	order="$(sed -n '/^const ARCHIVES/,/^];/p' "${SYS}/build.rs" |
		LC_ALL=C grep -oE '"[a-z0-9_+-]+"' | tr -d '"')"
	pos() { printf '%s\n' "${order}" | LC_ALL=C grep -n "^$1$" | cut -d: -f1; }
	shim_at="$(pos crengine_shim)"
	engine_at="$(pos crengine-ng)"
	hb_at="$(pos harfbuzz)"
	ft_at="$(pos freetype)"
	png_at="$(pos png16)"
	z_at="$(pos z)"
	if [ -n "${shim_at}" ] && [ -n "${engine_at}" ] && [ "${shim_at}" -lt "${engine_at}" ]; then
		pass "the shim comes before the engine it calls"
	else
		fail "the shim is not before the engine in the link order"
	fi
	if [ -n "${hb_at}" ] && [ -n "${ft_at}" ] && [ "${hb_at}" -lt "${ft_at}" ]; then
		pass "HarfBuzz before FreeType, which is the edge round 1 made point one way"
	else
		fail "HarfBuzz is not before FreeType in the link order"
	fi
	if [ -n "${png_at}" ] && [ -n "${z_at}" ] && [ "${png_at}" -lt "${z_at}" ] &&
		[ "${ft_at}" -lt "${z_at}" ]; then
		pass "and zlib last, after both the things that call it"
	else
		fail "zlib is not after libpng and FreeType in the link order"
	fi
fi

# ---------------------------------------------------------------------------
heading "the swallowed page turn, fixed in the shim (reader round 3)"

# WHAT THIS IS ABOUT. Round 2 found that the first cre_go_to_page after a
# document opened did nothing and returned CRE_OK: LVDocView::goToPage ends by
# asking getBookmark(), getBookmark begins with checkPos(), and checkPos with
# _posIsSet still clear turns to page 0 and puts _page back to it. The turn was
# swallowed whole (DEVIATIONS 394). Round 2 could not fix it, because the shim
# is round 1's file, so the crate worked around it in Document::go_to_page.
# Round 3 put the fix where it belongs and deleted the workaround.
#
# Three assertions, and they are three because each one can be true while
# another is false: the fix is in the shim, the workaround is gone from the
# crate, and the C test asks the question that would notice if either changed.

if [ -f "${SHIM}/crengine_shim.cpp" ]; then
	# The function's own body, not the file: a checkPos() somewhere else in
	# the file (cre_go_to_position has always had one) would make a
	# file-wide grep pass while the bug was back.
	body="$(awk '/^int cre_go_to_page\(/ { on = 1 } on { print } on && /^}/ { exit }' \
		"${SHIM}/crengine_shim.cpp")"
	assert_contains "cre_go_to_page settles the view before it turns" \
		"${body}" "checkPos()"
	assert_contains "and the line says which bug it is for" "${body}" "_posIsSet"
	assert_contains "and it still does the turn afterwards" "${body}" "goToPage(page - 1)"
fi

if [ -f "${SAFE}/src/document.rs" ]; then
	doc_rs="$(cat "${SAFE}/src/document.rs")"
	assert_not_contains "the crate's workaround is gone: no settle()" \
		"${doc_rs}" "fn settle"
	assert_not_contains "and nothing calls it" "${doc_rs}" "self.settle()"
	# The comment stays, because a reader of go_to_page should still learn
	# what the bug was and where it is fixed.
	assert_contains "go_to_page still says what the bug was" "${doc_rs}" "_posIsSet"
fi

if [ -f "${SAFE}/tests/engine.rs" ]; then
	assert_contains "and the regression test that found it is still there" \
		"$(cat "${SAFE}/tests/engine.rs")" \
		"fn the_first_page_turn_lands_with_nothing_rendered_first"
fi

if [ -f "${SHIM}/test/shim_test.c" ]; then
	c_test="$(cat "${SHIM}/test/shim_test.c")"
	assert_contains "the C test turns a page before it renders one" \
		"${c_test}" "turn-before-render-target"
	assert_contains "and again after a font size change" \
		"${c_test}" "turn-after-font-target"
fi

# And the answer, out of the report round 1's C test actually wrote. This is
# the assertion that would fail if the fix were reverted: the other four are
# about the source saying the right thing, and this one is about the engine
# doing it.
REPORT="${VOL}/test/report.txt"
if [ ! -f "${REPORT}" ]; then
	missing "no report.txt in the build volume (./mainline/build-crengine.sh)"
else
	field() { awk -v k="$1:" '$1 == k { print $2 }' "${REPORT}"; }
	before_target="$(field turn-before-render-target)"
	before_landed="$(field turn-before-render-landed)"
	font_target="$(field turn-after-font-target)"
	font_landed="$(field turn-after-font-landed)"
	if [ -z "${before_target}" ] || [ -z "${font_target}" ]; then
		missing "this report predates round 3's turn cases (rebuild: ./mainline/build-crengine.sh)"
	else
		assert_eq "a turn before any render lands on the page it asked for" \
			"${before_target}" "${before_landed}"
		assert_eq "and so does the first turn after a font size change" \
			"${font_target}" "${font_landed}"
	fi

	# And the cover, out of the same report and its armv7 twin. The C test is
	# the one that renders it; what this file adds is that both compilers got
	# the same plate, which is the same question round 2 asks of page 1.
	ARM_REPORT="${VOL}/test/arm/report.txt"
	cover_fit="$(field cover-size)"
	if [ -z "${cover_fit}" ]; then
		missing "this report predates round 17c's cover (rebuild: ./mainline/build-crengine.sh)"
	else
		assert_eq "the cover fitted the sleep face's plate" "1008x1512" "${cover_fit}"
		assert_eq "and a book with no cover answered CRE_ERR_NO_COVER" \
			"-8" "$(field nocover-rc)"
		if [ -f "${ARM_REPORT}" ]; then
			arm_field() { awk -v k="$1:" '$1 == k { print $2 }' "${ARM_REPORT}"; }
			assert_eq "the armv7 run drew the same size" "${cover_fit}" "$(arm_field cover-size)"
			assert_eq "with the same ink" "$(field cover-ink)" "$(arm_field cover-ink)"
			if [ -f "${VOL}/test/cover.pgm" ] && [ -f "${VOL}/test/arm/cover.pgm" ]; then
				if cmp -s "${VOL}/test/cover.pgm" "${VOL}/test/arm/cover.pgm"; then
					pass "and the two plates are the same bytes"
				else
					fail "the native and armv7 builds drew different cover pixels"
				fi
			else
				missing "one of the two cover plates is not in the build volume"
			fi
		else
			missing "no armv7 report in the build volume"
		fi
	fi
fi

# ---------------------------------------------------------------------------
heading "house style, over everything this round added"

style_files=()
while IFS= read -r f; do
	style_files+=("${f}")
done < <(
	# target/ is cargo's, when somebody has run cargo in the tree by hand.
	# The scripts here keep it in the build volume instead.
	find "${WS}" -path "${WS}/target" -prune -o -type f -print 2>/dev/null
	printf '%s\n' "${BUILD_HOST}" "${REPO}/docs/reader/round-2-binding.md" "$0"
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
heading "the workspace builds and its tests pass, here, now"

CARGO=/usr/local/cargo/bin/cargo
NATIVE_PREFIX="${VOL}/prefix-native"
BOOK="${VOL}/test/book.epub"
FONTS="${REPO}/mainline/src/libra2-launcher2/libra2-ui/fonts"

if [ ! -x "${CARGO}" ]; then
	missing "cargo is not in this image (./build.sh docker)"
elif [ ! -d "${NATIVE_PREFIX}/lib" ]; then
	missing "the native engine prefix is not in the build volume (./mainline/build-crengine.sh)"
elif [ ! -f "${BOOK}" ]; then
	missing "the test book is not in the build volume (./mainline/build-crengine.sh)"
else
	# --offline and --locked together: no registry is mounted in this
	# container and the lock is the whole dependency graph, so anything that
	# wanted to resolve a version would fail here rather than reach out.
	if (cd "${WS}" && env \
		CARGO_HOME=/usr/local/cargo \
		CARGO_TARGET_DIR="${VOL}/rs-target" \
		CRENGINE_PREFIX="${NATIVE_PREFIX}" \
		CRE_FONT_DIR="${FONTS}" \
		CRENGINE_TEST_DIR="${VOL}/test" \
		"${CARGO}" test --offline --locked --workspace \
		>"${WORK}/cargo-test.txt" 2>&1); then
		passed="$(awk '/^test result:/ { n += $4 } END { print n + 0 }' "${WORK}/cargo-test.txt")"
		pass "cargo test: ${passed} tests passed"
		LC_ALL=C grep -E '^test result:' "${WORK}/cargo-test.txt" | sed 's/^/          /'
		# And the three the cover added really ran, rather than being
		# compiled and filtered out.
		ran="$(cat "${WORK}/cargo-test.txt")"
		for t in the_cover_is_the_plate_the_c_test_rendered \
			a_book_with_no_cover_answers_none_rather_than_failing \
			a_cover_field_with_no_area_is_an_error; do
			assert_contains "including ${t}" "${ran}" "test ${t} ... ok"
		done
	else
		fail "cargo test failed:"
		tail -25 "${WORK}/cargo-test.txt" | sed 's/^/          /'
	fi
fi

# ---------------------------------------------------------------------------
heading "the cross built example, and the qemu run that has to match it"

if [ ! -d "${OUT_CRE}/lib" ]; then
	missing "out/crengine is not built (./mainline/build-crengine.sh)"
elif [ ! -f "${OUT_RS}/bin/cre-dump" ]; then
	missing "out/crengine-rs is not built (./mainline/build-crengine-rs.sh)"
else
	BIN="${OUT_RS}/bin/cre-dump"
	bindesc="$(file -b "${BIN}")"
	assert_contains "the example is a 32 bit ARM executable" "${bindesc}" "ELF 32-bit"
	assert_contains "for ARM" "${bindesc}" "ARM"
	assert_contains "and it is statically linked" "${bindesc}" "statically linked"
	assert_not_contains "with no interpreter, so no loader is needed" \
		"${bindesc}" "interpreter"

	# The same question round 1 asked of its own binary, now that rustc is
	# the one calling the linker: a static link that leaves a symbol
	# undefined is a program that cannot run. Weak undefined symbols are the
	# ones a link is allowed to leave open.
	undef="$(arm-linux-gnueabihf-nm --undefined-only "${BIN}" 2>/dev/null |
		awk '$1 != "w" && $2 != "w" { print }' || true)"
	if [ -z "${undef}" ]; then
		pass "nm finds no undefined symbol in it: the static link closed"
	else
		fail "the static link left symbols undefined:"
		printf '%s\n' "${undef}" | head -20 | sed 's/^/          /'
	fi

	# It has to carry the C++ side of the engine, or the assertion above is
	# about a program that does not use crengine at all. The symbol list is
	# read into a variable first: a pipeline ending in grep -q can be killed
	# by SIGPIPE with the producer still writing, and then says the opposite
	# of what it found (tests/lib.sh has the measurements).
	defined="$(arm-linux-gnueabihf-nm --defined-only "${BIN}" 2>/dev/null |
		awk '{ print $NF }' || true)"
	for symbol in cre_open_file cre_render_page __gxx_personality_v0; do
		case "
${defined}
" in
		*"
${symbol}
"*) pass "and ${symbol} is in it" ;;
		*) fail "${symbol} is not defined in the example, which cannot be right" ;;
		esac
	done

	assert_file "the native render was published" "${OUT_RS}/test/page1-native.pgm"
	assert_file "and the armv7 one" "${OUT_RS}/test/page1-armv7.pgm"
	if [ -f "${OUT_RS}/test/page1-native.pgm" ] && [ -f "${OUT_RS}/test/page1-armv7.pgm" ]; then
		if cmp -s "${OUT_RS}/test/page1-native.pgm" "${OUT_RS}/test/page1-armv7.pgm"; then
			pass "the two published pages are the same bytes"
		else
			fail "the published native and armv7 pages differ"
		fi
	fi

	# Not taken on trust: the armv7 binary is run again, here, and its page
	# has to come out the same as the native one did. This is the round's
	# acceptance and it is cheap enough to repeat on every test run.
	if ! command -v qemu-arm-static >/dev/null 2>&1; then
		missing "qemu-arm-static is not in this image"
	elif [ ! -f "${BOOK}" ]; then
		missing "the test book is not in the build volume"
	elif [ ! -d "${VOL}/prefix-target/share/crengine-ng" ]; then
		missing "the armv7 prefix has no share/crengine-ng"
	else
		if CRE_FONT_DIR="${FONTS}" qemu-arm-static "${BIN}" "${BOOK}" 1 \
			"${WORK}/page1.pgm" >"${WORK}/qemu.txt" 2>&1; then
			pass "the armv7 example ran under qemu-arm-static"
			LC_ALL=C grep -E '^(engine|pagecount|ink|levels):' "${WORK}/qemu.txt" |
				sed 's/^/          /'
		else
			fail "the armv7 example would not run under qemu-arm-static:"
			tail -10 "${WORK}/qemu.txt" | sed 's/^/          /'
		fi
		if [ -f "${WORK}/page1.pgm" ]; then
			if cmp -s "${WORK}/page1.pgm" "${OUT_RS}/test/page1-native.pgm"; then
				pass "and its page 1 is the native build's page 1, byte for byte"
			else
				fail "the qemu run rendered a different page from the native build"
			fi
			# And the C test's, which is the stronger statement: the Rust
			# binding typesets what round 1's C typeset.
			if [ -f "${VOL}/test/page1.pgm" ]; then
				if cmp -s "${WORK}/page1.pgm" "${VOL}/test/page1.pgm"; then
					pass "and round 1's C test's page 1 as well"
				else
					fail "the Rust page differs from the C test's page"
				fi
			fi
		fi
	fi

	assert_file "the provenance file records what was built" "${OUT_RS}/PROVENANCE.txt"
	if [ -f "${OUT_RS}/PROVENANCE.txt" ]; then
		prov="$(cat "${OUT_RS}/PROVENANCE.txt")"
		assert_contains "naming the target triple" "${prov}" \
			"armv7-unknown-linux-gnueabihf"
		assert_contains "and the static link flag" "${prov}" "crt-static"
		assert_contains "and the stripped size" "${prov}" "stripped"
	fi
	assert_file "and the whole test run was published" "${OUT_RS}/cargo-test.txt"
fi

# ---------------------------------------------------------------------------
heading "round 44b: cre_inline_borders is a count and the engine does the drawing"

# THE POINT OF THIS BLOCK. The call kept its name, its signature and its
# number, and what it MEANS changed completely: round 44 promoted every span it
# counted to an inline block, and round 44b counts them and does nothing else,
# because the engine draws their borders itself. A doc comment left saying
# "promoted" would be the only place a reader of this crate could find out, and
# it would be wrong.
DOCRS="${SAFE}/src/document.rs"
if [ -f "${DOCRS}" ]; then
	d44b="$(cat "${DOCRS}")"
	assert_contains "the binding says it is a count and nothing else" "${d44b}" \
		"A COUNT AND NOTHING ELSE."
	assert_contains "and that round 44b took the promotion out" "${d44b}" \
		"Round 44b took that out and taught the engine to draw the"
	assert_not_contains "and no longer claims the shim writes a display onto a span" \
		"${d44b}" "the shim writes \`display: inline-block\` onto such a span"
fi

if [ -f "${SHIM}/crengine_shim.h" ]; then
	h44b="$(cat "${SHIM}/crengine_shim.h")"
	assert_contains "the header points at the engine patch that does the drawing" \
		"${h44b}" "mainline/src/crengine-shim/patches"
fi

# ---------------------------------------------------------------------------
heading "the docs page carries the numbers"

DOC="${REPO}/docs/reader/round-2-binding.md"
assert_file "docs/reader/round-2-binding.md exists" "${DOC}"
if [ -f "${DOC}" ]; then
	doc="$(cat "${DOC}")"
	assert_contains "it names the target triple" "${doc}" "armv7-unknown-linux-gnueabihf"
	assert_contains "and the API's two types" "${doc}" "Document"
	assert_contains "and the cover's own type" "${doc}" "Grey"
	assert_contains "and the link order" "${doc}" "libcrengine_shim.a"
	assert_contains "and the leak numbers" "${doc}" "/proc/self/statm"
	assert_contains "and the stripped size of the cross built example" "${doc}" "stripped"
	assert_contains "and how long a warm build takes" "${doc}" "warm"
fi

rm -rf "${WORK}"
finish

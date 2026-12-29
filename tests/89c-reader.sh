#!/usr/bin/env bash
#
# Reader round 3: the reader is an app, the app is gated, and the gate holds.
#
# Three questions, and they are separate on purpose because each can be true
# while the others are false:
#
#   1. Is there an app? A directory with a manifest the contract accepts and a
#      wrapper that is POSIX sh, checks the contract's own variables and draws
#      nothing.
#   2. Is it gated? The reader binary is a second [[bin]] in the launcher's
#      crate behind a cargo feature, with the engine binding as an optional
#      dependency. Every existing build must be exactly what it was, and the
#      launcher that ships must carry no engine at all.
#   3. Does the image install it? Present or skipped, never half shipped, and
#      the engine's runtime data with it.
#
# The halves that need artefacts SKIP when they are not there
# (./mainline/build-crengine.sh, ./mainline/build-reader.sh,
# ./mainline/build-launcher2.sh, ./mainline/mkp1.sh). Run ./test.sh --strict to
# turn those skips into failures.
#
# It is 89c and not 90 because test.sh sends [0-8]*.sh to stage 1 and 9*.sh to
# the privileged loop-device stage, and nothing here needs a loop device. It
# sits beside 89-crengine.sh (the engine) and 89b-crengine-rs.sh (the binding),
# which is the order the three rounds happened in.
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

APP="${REPO}/mainline/apps/reader"
CRATE="${REPO}/mainline/src/libra2-launcher2"
BUILDER="${REPO}/scripts/in-container/build-p1-image.sh"
BUILD_READER="${REPO}/mainline/build-reader.sh"
PROBE="${REPO}/tools/page-turn-probe.sh"
DOC="${REPO}/docs/reader/round-3-page-on-glass.md"
DOC4="${REPO}/docs/reader/round-4-bars.md"

# ---------------------------------------------------------------------------
heading "the app, held to the contract that admits it"

assert_file "mainline/apps/reader/app.conf exists" "${APP}/app.conf"
assert_file "and the wrapper it names" "${APP}/libra2-reader-launch.sh"

if [ -f "${APP}/app.conf" ]; then
	conf="$(cat "${APP}/app.conf")"
	app_name="$(sed -n 's/^name=//p' "${APP}/app.conf" | head -1)"
	app_exec="$(sed -n 's/^exec=//p' "${APP}/app.conf" | head -1)"
	app_opens="$(sed -n 's/^opens=//p' "${APP}/app.conf" | head -1)"
	assert_eq "it is called Reader" "Reader" "${app_name}"
	assert_eq "and runs the wrapper" "libra2-reader-launch.sh" "${app_exec}"
	assert_contains "it carries a blurb, because the launcher must not invent one" \
		"${conf}" "blurb="
	assert_contains "and an icon class" "${conf}" "icon="
	# The formats round 1 built support for, and no others. PDF and the comic
	# formats are MuPDF's and this engine cannot open one at all.
	for ext in epub fb2 mobi txt html htm; do
		assert_contains "it claims .${ext}" " ${app_opens} " " ${ext} "
	done
	for ext in pdf cbz cbr djvu; do
		assert_not_contains "and does not claim .${ext}, which it cannot open" \
			" ${app_opens} " " ${ext} "
	done
fi

if [ -x "${APP}/libra2-reader-launch.sh" ]; then
	pass "the wrapper is executable, which is what makes it an app at all"
else
	fail "the wrapper is not executable: the launcher skips an app whose exec is not"
fi

if [ -f "${APP}/libra2-reader-launch.sh" ]; then
	wrapper="$(cat "${APP}/libra2-reader-launch.sh")"
	assert_contains "it is POSIX sh" "${wrapper}" "#!/bin/sh"
	assert_contains "it honours the contract's books directory" \
		"${wrapper}" "LIBRA2_BOOKS_DIR"
	assert_contains "and its state directory" "${wrapper}" "LIBRA2_STATE_DIR"
	assert_contains "and the app directory it is started in" \
		"${wrapper}" "LIBRA2_APP_DIR"
	assert_contains "it says what to do when no book was named" \
		"${wrapper}" "LIBRA2_OPEN"
	# Three needles that are literal text in another file, written with
	# escaped dollars inside double quotes rather than in single ones:
	# single quotes here would be SC2016 ("expressions do not expand"),
	# which is the whole point of them and would fail tests/10-shellcheck.sh.
	assert_contains "it checks the file is still there before running anything" \
		"${wrapper}" "is not there any more"
	assert_contains "and execs, so no shell is left holding the framebuffer" \
		"${wrapper}" "exec \"\${reader}\""
	# The next two are asked of the CODE and not of the file: the wrapper
	# explains at length why it does neither of these things, and a check
	# that read its comments would fail on the explanation.
	code="$(LC_ALL=C grep -v '^[[:space:]]*#' "${APP}/libra2-reader-launch.sh" || true)"
	# The rule with a mechanism behind it, docs/apps.md section 4: fbink
	# writes landscape and latches the driver's explicit-update mode.
	assert_not_contains "it draws nothing through fbink" "${code}" "fbink"
	# And the failure mode koreader-launch.sh had to grow a bounded loop for.
	assert_not_contains "and has no restart loop to trap a reader outside the launcher" \
		"${code}" "while ["
fi

if command -v shellcheck >/dev/null 2>&1; then
	# tests/10-shellcheck.sh runs over every script in the tree and this
	# would be caught there too. It is repeated here because this file is
	# where someone reads about the app, and a wrapper that lints clean is
	# part of what makes it one.
	for s in "${APP}/libra2-reader-launch.sh" "${BUILD_READER}" "${PROBE}"; do
		if out="$(shellcheck --exclude=SC1091 "${s}" 2>&1)"; then
			pass "shellcheck ${s#"${REPO}"/}"
		else
			fail "shellcheck ${s#"${REPO}"/}"
			printf '%s\n' "${out}" | sed 's/^/          /'
		fi
	done
else
	missing "no shellcheck in this image"
fi

# ---------------------------------------------------------------------------
heading "the gate: a feature, an optional dependency, and nothing else changed"

assert_file "the reader binary's source is in the launcher crate" \
	"${CRATE}/libra2-reader/src/app.rs"
assert_file "the host entry point that builds it" "${BUILD_READER}"

# ROUND 50: THE READER IS ITS OWN CRATE, and the feature is what it always was.
# `libra2-reader` is a workspace member; the engine is still optional and still
# behind `reader`, because `cargo test -p libra2-reader` has to compile and run
# the pure half on a machine with no engine prefix. What is gone is `test =
# false`: the binary is three lines that call the library, so there are no
# by-path modules left in it to run twice.
if [ -f "${CRATE}/libra2-reader/Cargo.toml" ]; then
	toml="$(cat "${CRATE}/libra2-reader/Cargo.toml")"
	assert_contains "the reader is its own crate" "${toml}" 'name = "libra2-reader"'
	assert_contains "and its binary is src/main.rs" "${toml}" 'path = "src/main.rs"'
	# THE LINE THE WHOLE GATE RESTS ON. Without it cargo builds the reader
	# in every build of this workspace, and every other member's build would
	# need the engine prefix.
	assert_contains "and it requires the feature" "${toml}" 'required-features = ["reader"]'
	assert_contains "the feature turns on the engine binding and nothing else" \
		"${toml}" 'reader = ["dep:crengine", "dep:resvg", "dep:roxmltree", "dep:image"]'
	assert_contains "which is an optional path dependency" \
		"${toml}" 'crengine = { path = "../../crengine-rs/crengine", optional = true }'
	assert_contains "and it depends on the shared crate" "${toml}" \
		'libra2-ui = { path = "../libra2-ui" }'
fi
if [ -f "${CRATE}/Cargo.toml" ]; then
	assert_contains "the workspace lists it as a member" "$(cat "${CRATE}/Cargo.toml")" \
		'"libra2-reader",'
fi
# THE ENGINE IS BEHIND THE FEATURE IN THE SOURCE AS WELL, which is what makes
# the pure half compile without it: the three files that name `crengine::` are
# the only three the gate covers.
if [ -f "${CRATE}/libra2-reader/src/lib.rs" ]; then
	libr="$(cat "${CRATE}/libra2-reader/src/lib.rs")"
	for m in book page app; do
		assert_contains "src/${m}.rs is behind the reader feature" "${libr}" \
			"#[cfg(feature = \"reader\")]"
		assert_contains "and declared" "${libr}" "pub mod ${m};"
	done
fi

if [ -f "${CRATE}/Cargo.lock" ]; then
	# The lock gains the two path packages and NOTHING a network could
	# change. crengine-rs has no dependencies at all, which is what makes
	# this assertable at all.
	added="$(awk '/^name = "crengine/ { print $3 }' "${CRATE}/Cargo.lock" | tr -d '"' | sort)"
	assert_eq "the lock gains exactly crengine and crengine-sys" \
		"$(printf 'crengine\ncrengine-sys\n')" "${added}"
	engine_block="$(awk '/^name = "crengine"$/ { on = 1 } on { print } on && /^$/ { exit }' \
		"${CRATE}/Cargo.lock")"
	assert_not_contains "and neither comes from a registry" \
		"${engine_block}" "source = "
fi

# ---------------------------------------------------------------------------
heading "the reader's own modules, and the launcher's that it must not copy"

# ROUND 50: THE READER'S MODULES ARE IN TWO CRATES, and which one a module is
# in is decided by who else reads it. `libra2-reader` holds what only the
# reader draws; `libra2-ui` holds what the calibre daemon and the launcher's
# Reading Stats card read as well - the record, its arithmetic and the settings
# that shape it - because those were pulled in by path by three binaries before
# and one crate is what the split is for.
for m in book cadence chapter fonts page pagetypes readerui view; do
	assert_file "libra2-reader/src/${m}.rs" "${CRATE}/libra2-reader/src/${m}.rs"
done
for m in bands conf geom grey readerface sha256 store typography zones; do
	assert_file "libra2-ui/src/${m}.rs" "${CRATE}/libra2-ui/src/${m}.rs"
done

if [ -f "${CRATE}/libra2-reader/src/app.rs" ]; then
	rs="$(cat "${CRATE}/libra2-reader/src/app.rs")"
	# THE RULE THIS ROUND WAS GIVEN: pull the launcher's modules in by
	# path, never copy them. Each of these is the real file, and a reader
	# that reimplemented any of them would be a second thing to keep right.
	# png.rs joined this list in round 20 and left src/reader/ to do it: the
	# launcher writes the same screenshot, so the encoder and the rules
	# round it are the crate's rather than the reader's.
	# ROUND 50: the by-path declaration became a re-export of the shared
	# crate. The rule it enforced is the same one and is now enforced by
	# cargo: there is one libra2-ui/src/fb.rs and every crate links it.
	lib="$(cat "${CRATE}/libra2-reader/src/lib.rs")"
	for m in fb refresh mxcfb input twotone orient png; do
		assert_contains "it takes the real ${m} from the shared crate" "${lib}" \
			"pub use libra2_ui::${m};"
		assert_not_contains "and there is no copy of it in the reader's crate" \
			"$(ls "${CRATE}/libra2-reader/src/")" "${m}.rs"
	done
	assert_contains "it refuses to run without a book" "${rs}" "LIBRA2_OPEN"
	assert_contains "and exits 2 when there is none" "${rs}" "EXIT_NO_BOOK: i32 = 2"
	assert_contains "the first frame is a GC16 full update" "${rs}" "Reason::FirstFrame"
	assert_contains "an ordinary turn is an AUTO partial" "${rs}" "Reason::InPage"
	assert_contains "a long press on either page key is the way out" \
		"${rs}" "PageUp { long: true }"
fi

# THE PURE SET IS PURE, which is what lets it be tested without a panel, an
# engine or a book. The check is mechanical, and since round 4 it is one step
# looser than "no crate imports at all": a pure module may name ANOTHER PURE
# MODULE and nothing else. conf.rs uses bands::Value because the two band
# settings are that type and a second spelling of them would be a second thing
# to keep right, and typography::Typography for the device record; store.rs
# uses sha256 for the digest and typography and conf for the sidecar. What
# still must not appear is crate::fb, crate::readerui or anything else that
# would drag Slint or the panel into the test target.
#
# Round 5 put two more in it: typography.rs, which imports nothing at all, and
# store.rs, which is here now because the per-book record is a file and the
# round trip of that file is worth running on the bench.
#
# Round 6 put three more: dict.rs and notes.rs, which import nothing at all,
# and sheets.rs, which names geom for the two capacities and dict for the type
# a lookup comes back as. store.rs and conf.rs each gained one name for the
# same reason they gained the others: the third sidecar is notes::EXT and how
# many searches are remembered is geom::SEARCH_HISTORY.
# Round 7 put two more: marks.rs, which takes geom's own Rect and the two wash
# levels, and select.rs, which takes geom and notes. Both are still inside the
# set, which is the property this list is about.
#
# Round 8 put four more. dark.rs, details.rs and speed.rs import nothing at
# all; settings.rs names zones, because the onscreen-controls row IS
# zones::Layout. And three that were already here gained a name for the same
# reason they gained the others: cadence.rs names settings for the Refresh row
# and dark for the one Dark Mode constant, conf.rs names settings, speed and
# zones for the eight new values, and bands.rs names speed because Time
# remaining is a record divided into what is left.
#
# Round 9 put one more: hold.rs, the daemon's inhibitor hook and the two files
# of the residency handshake. It names conf for the flat-file parser and
# nothing else, and everything it does is a small file under a directory it is
# handed - so the park, the resume and the hook's own "a file that was already
# there is not ours" rule are all run by the plain cargo test.
#
# Round 20 took one OUT, and it is the first module ever to leave this set.
# png.rs moved up to libra2-ui/src/png.rs because the launcher writes screenshots too,
# and there it grew the rules that go with one - the card's mount, the
# directory, the name - which name crate::clock and crate::sysfs. Its tests
# did not go anywhere: the launcher declares `mod png`, so the same cargo test
# runs them once in the crate's own suite.
#
# Round 12 put one more: links.rs, which decides what a tap on a link means.
# It names details for the wrap the card's body uses - one wrap in this reader,
# not two - and geom for the card's own column, and both were already here. The
# rules it carries are rules about WORDS in a publisher's markup, which is
# exactly the kind of thing that belongs where a test can walk it.
#
# Round 30 put two more of the reader's own in, and named two of the
# LAUNCHER's as well.
#
# kosidecar.rs is KOReader's own file for the same book, read and written in
# place, and it imports nothing at all. sync.rs is the policy between the two -
# when to push, when to pull, what to ask - and it names store for the position,
# kosidecar for the other reader's file, and the launcher's md5 and kosync for
# what a document key is and what a push means.
#
# THOSE LAST TWO ARE NOT UNDER src/reader/ AND THAT IS THE POINT. The launcher
# owns the sync account, because it is the one with a keyboard on it; this
# reader owns the pushing and the pulling; and one file has to decide what a
# push means, whichever of them is asking. It is `grey.rs` and `speed.rs` going
# the other way - libra2-launcher/src/lib.rs pulls those two out of src/reader/ by path for
# exactly the same reason - so they are listed apart here, checked apart below,
# and they are still inside the property this whole heading is about: neither
# names a framebuffer, a panel or an engine.
#
# Round 57 put one more in: pagetypes.rs, the eleven kinds of page, what each
# construct declares, what the reader must ink for it and which stock capture
# it was judged against or is still wanted. It imports nothing at all, and the
# ink itself is measured further down this file by rendering the fixture book.
#
# Round 58 put one more in: turn.rs, which turns reflow and which do not, where
# the page as it stands goes inside a surface of another shape, where its marks
# go with it, and the order a turn happens in. It imports geom for the
# rectangle and grey for the body's eight levels, both of which are here.
PURE="bands cadence chapter conf dark details dict face fonts geom grey hold kosidecar links marks notes pagetypes select settings sha256 sheets speed store sync turn typography zones"
# `log` is round 37's: one stamp on the front of every line, and it imports
# nothing but libc, so it belongs in this set beside md5.
#
# ROUND 54 PUT `zip` IN, and it is `grey.rs` and `speed.rs` going the same way
# as ever: a card dictionary's body is a `.dict.dz`, which is gzip with a chunk
# table, so `dict.rs` calls the deflate decoder the launcher already uses to
# read an EPUB rather than carrying a second one. `libra2-ui/src/zip.rs` imports
# `std::fs`, `std::io` and `std::path` and not one thing out of this crate,
# which is the property this whole heading is about, and the loop below now
# holds it to that from its own side.
#
# `openkind` is round 49's, and it belongs here for the reason kosync does,
# going the other way: the LAUNCHER decides whether it is handing over a book
# or a document and the reader is told, one file has to say what those two
# words mean whichever of them is asking, and it imports `std::path` and
# nothing else at all.
#
# ROUND 55 PUT `words` IN, and it is the same arrangement with both ends of it
# doing work. The words of every book on the card are one file per book: THE
# READER writes them, because the engine is the only thing in this system that
# can turn a book into text, and THE LAUNCHER reads them, because Search is its
# page. One file has to say what the format is whichever of them is asking, and
# it imports `std::collections`, `std::fs`, `std::io` and `std::path` and not
# one thing out of this crate.
PURE_SHARED="kosync md5 log zip openkind words"
# ROUND 50: A PURE MODULE IS IN ONE OF TWO CRATES NOW, and the walk looks in
# both. `face` is `readerface` in libra2-ui, because `face.rs` beside it is the
# sleeping device's card and the two were called `face` in different binaries
# before there was one crate to hold them both.
pure_file() {
	case "$1" in
	face) set -- readerface ;;
	esac
	if [ -f "${CRATE}/libra2-ui/src/$1.rs" ]; then
		printf '%s\n' "${CRATE}/libra2-ui/src/$1.rs"
	elif [ -f "${CRATE}/libra2-reader/src/$1.rs" ]; then
		printf '%s\n' "${CRATE}/libra2-reader/src/$1.rs"
	fi
}
strays=0
for m in ${PURE}; do
	f="$(pure_file "${m}")"
	if [ -z "${f}" ] || [ ! -f "${f}" ]; then continue; fi
	while IFS= read -r line; do
		case "${line}" in
		"use crate::"*)
			named="${line#use crate::}"
			named="${named%%::*}"
			named="${named%;}"
			case " ${PURE} ${PURE_SHARED} readerface " in
			*" ${named} "*) : ;;
			*)
				fail "${f} imports crate::${named}, which is not in the pure set"
				strays=$((strays + 1))
				;;
			esac
			;;
		esac
	done < <(LC_ALL=C grep "^use crate::" "${f}" || true)
done
# And the two shared ones are held to the same rule from their own side: a
# launcher module the reader links must not drag the launcher in with it.
for m in ${PURE_SHARED}; do
	f="$(pure_file "${m}")"
	if [ -z "${f}" ] || [ ! -f "${f}" ]; then continue; fi
	while IFS= read -r line; do
		case "${line}" in
		"use crate::"*)
			named="${line#use crate::}"
			named="${named%%::*}"
			named="${named%;}"
			case " ${PURE} ${PURE_SHARED} readerface " in
			*" ${named} "*) : ;;
			*)
				fail "${f} imports crate::${named}, which is not in the pure set"
				strays=$((strays + 1))
				;;
			esac
			;;
		esac
	done < <(LC_ALL=C grep "^use crate::" "${f}" || true)
done
if [ "${strays}" -eq 0 ]; then
	# shellcheck disable=SC2086  # both are word lists and word splitting is the point
	n_pure="$(printf '%s\n' ${PURE} ${PURE_SHARED} | wc -w | tr -d ' ')"
	pass "the ${n_pure} pure modules import nothing outside the pure set"
fi

assert_file "and the test target that runs their tests" "${CRATE}/libra2-reader/tests/reader-pure.rs"
if [ -f "${CRATE}/libra2-reader/tests/reader-pure.rs" ]; then
	pure="$(cat "${CRATE}/libra2-reader/tests/reader-pure.rs")"
	# ROUND 50: the by-path declarations became imports, and the property
	# they bought is now cargo's rather than this file's. Each module is
	# compiled ONCE, in the crate that owns it, and its unit tests run there;
	# this target is the eleven tests written in it and the modules it names.
	for m in ${PURE}; do
		name="${m}"
		[ "${m}" = face ] && name=readerface
		if [ -f "${CRATE}/libra2-ui/src/${name}.rs" ]; then
			assert_contains "it takes ${name} from the shared crate" "${pure}" \
				"use libra2_ui::${name}"
		else
			assert_contains "it takes ${name} from the reader's crate" "${pure}" \
				"use libra2_reader::${name}"
		fi
	done
	for m in ${PURE_SHARED}; do
		assert_contains "it takes ${m} from the shared crate" "${pure}" \
			"use libra2_ui::${m};"
	done
	assert_not_contains "and it declares no module of its own any more" \
		"${pure}" '#[path'
	assert_not_contains "png.rs is not named here any more, it is the shared crate's" \
		"${pure}" 'libra2_ui::png'
fi

# ---------------------------------------------------------------------------
heading "round 4: the chrome is a second Slint root, and the launcher never sees it"

UI="${CRATE}/libra2-ui/ui/reader.slint"
assert_file "ui/reader.slint is there" "${UI}"
# ROUND 50: THE ORDER GATE IS GONE BECAUSE THE PROBLEM IS. One build script
# used to compile every root in the tree, and slint::include_modules!() expands
# to the LAST of them, so app.slint had to be last - and every other binary,
# this reader included, carried the whole launcher UI to make three by-path
# modules type-check. Each crate now compiles the one root it draws.
if [ -f "${CRATE}/libra2-reader/build.rs" ]; then
	brs="$(cat "${CRATE}/libra2-reader/build.rs")"
	assert_contains "libra2-reader/build.rs compiles it" "${brs}" \
		'compile_with_config("ui/reader.slint"'
	assert_eq "and it is the only root that crate compiles" "1" \
		"$(LC_ALL=C grep -c 'compile_with_config(' "${CRATE}/libra2-reader/build.rs")"
	assert_not_contains "so ui/app.slint is not in it" "${brs}" 'ui/app.slint'
fi

if [ -f "${CRATE}/libra2-reader/src/readerui.rs" ]; then
	uirs="$(cat "${CRATE}/libra2-reader/src/readerui.rs")"
	assert_contains "libra2-reader/src/readerui.rs includes the generated reading view" \
		"${uirs}" 'OUT_DIR'
	assert_contains "and it is the reader's file and not the launcher's" "${uirs}" '"/reader.rs"'
fi

# ui/app.slint MUST NOT KNOW ABOUT IT. An import there would put every
# component and every baked glyph of the reading view into the launcher.
if [ -f "${CRATE}/libra2-ui/ui/app.slint" ]; then
	if LC_ALL=C grep -Eq '^import .*reader\.slint' "${CRATE}/libra2-ui/ui/app.slint"; then
		fail "ui/app.slint imports the reading view, so the shipped launcher carries it"
	else
		pass "ui/app.slint does not import the reading view"
	fi
fi

if [ -f "${UI}" ]; then
	ui="$(cat "${UI}")"
	assert_contains "the page arrives as one image" "${ui}" "in property <image> page;"
	assert_contains "drawn unscaled" "${ui}" "image-rendering: pixelated"
	assert_contains "the bars are one property" "${ui}" "in property <bool> bars"
	assert_contains "and the panels are one string" "${ui}" 'in property <string> panel: "";'
	# EVERY Text IS BOUNDED, which tests/41-slint-text-bounds.sh walks the
	# whole ui/ directory for. Asked here too because this is the file that
	# added a .slint to that walk.
	texts="$(LC_ALL=C grep -c 'Text {' "${UI}")"
	bounds="$(LC_ALL=C grep -cE 'overflow: elide|wrap: word-wrap' "${UI}")"
	if [ "${bounds}" -ge "${texts}" ]; then
		pass "all ${texts} Text elements in it carry a wrap or an overflow"
	else
		fail "${texts} Text elements and only ${bounds} bounds in ui/reader.slint"
	fi
	# THE GLYPH COVERAGE BLOCK. Every string a reader reads in this view is
	# composed in Rust and arrives through a property, so the compiler sees
	# none of its characters and bakes none of them unless they are named
	# here. ui/app.slint carries the same block for the same reason.
	assert_contains "and the glyph coverage block that makes the bands drawable" \
		"${ui}" "property <string> coverage:"
	assert_contains "including the middle dot the bands join with" "${ui}" "·"
fi

# ---------------------------------------------------------------------------
heading "round 4: the geometry is one table, and the tests walk it"

if [ -f "${CRATE}/libra2-ui/src/geom.rs" ]; then
	geom="$(cat "${CRATE}/libra2-ui/src/geom.rs")"
	# The measured numbers the whole round rests on, each named in the file
	# beside the frame it came from.
	assert_contains "the body's top margin is 256" "${geom}" "MARGIN_TOP: usize = 256"
	assert_contains "its left is 96" "${geom}" "MARGIN_LEFT: usize = 96"
	assert_contains "its right is 92" "${geom}" "MARGIN_RIGHT: usize = 92"
	# ROUND 56: the bottom is 215, which is the row 1465 that stock's own
	# cover box already had, and the hairline at 1344 is the chrome's own
	# constant rather than the box's foot.
	assert_contains "and its bottom is 215, which is stock's last row at 1465" \
		"${geom}" "MARGIN_BOTTOM: usize = 215"
	assert_contains "the hairline is its own measurement at 336" \
		"${geom}" "TEXT_RULE_FROM_BOTTOM: usize = 336"
	assert_contains "and the box's foot is the plate's own row" \
		"${geom}" "IMAGE_BOX_FROM_BOTTOM: usize = 215"
	assert_contains "a band that is off leaves the clearance the header keeps" \
		"${geom}" "BAND_CLEARANCE: usize = HEADER_CAP_TOP"
	assert_contains "and the two vertical boxes are named" "${geom}" "pub enum Vertical {"
	assert_contains "the top bar's hairline is at 158" "${geom}" "BAR_RULE_Y: usize = 158"
	assert_contains "the header caps sit at 48" "${geom}" "HEADER_CAP_TOP: usize = 48"
	assert_contains "the progress bar's track is 17 up from the foot" \
		"${geom}" "PROGRESS_TRACK_FROM_BOTTOM: usize = 17"
	assert_contains "and its fill is five pixels" "${geom}" "PROGRESS_FILL_H: usize = 5"
	assert_contains "the slider's centre line is 168 up" \
		"${geom}" "SLIDER_MID_FROM_BOTTOM: usize = 168"
	assert_contains "the thumb is two circles of 48 and 30" "${geom}" "THUMB_OUTER: usize = 48"
	assert_contains "the open panel's disc is 80" "${geom}" "OPEN_DISC: usize = 80"
	# And the frames are named, so a reader can check any of it.
	for frame in fb-114501 fb-114418 fb-120134 fb-120911 fb-120519 screen_006 screen_008; do
		assert_contains "it names ${frame}" "${geom}" "${frame}"
	done
fi

# THE ENGINE IS HANDED THE SAME MARGINS, which is what makes the page box and
# the chrome's pockets one geometry rather than two.
#
# Reader round 10 split the top one in two and the needle says so: MARGIN_TOP
# is where stock's first ascender is and is what the chrome is laid out on,
# ENGINE_MARGIN_TOP is what the engine is told so that its first ascender lands
# there. Both come from geom.rs, which is the property this asks about.
if [ -f "${CRATE}/libra2-reader/src/book.rs" ]; then
	bk="$(cat "${CRATE}/libra2-reader/src/book.rs")"
	assert_contains "book.rs takes its margins from geom.rs" \
		"${bk}" "pub use crate::geom::{"
	for c in ENGINE_MARGIN_TOP FIRST_LINE_LEAD MARGIN_BOTTOM MARGIN_LEFT MARGIN_RIGHT MARGIN_TOP; do
		assert_contains "including ${c}" "${bk}" "${c}"
	done
	# Round 56: the two are no longer constants in this file, because the two
	# bands and the Margins sheet move them. They come off the same table,
	# which is the property this asks about.
	assert_contains "and the engine is handed the box's own head" \
		"${bk}" "let top = g.box_head(bands, vertical) as u32;"
	assert_contains "and the box's own foot" \
		"${bk}" "let bottom = h.saturating_sub(g.box_foot(bands, vertical)) as u32;"
	assert_not_contains "and round 3's tenth-of-the-width guess is gone" \
		"${bk}" "MARGIN_SIDE_PX"
fi

# THE REFERENCE THE PREVIEW COMPARES AGAINST.
TAB="${CRATE}/libra2-ui/fixtures/reader-chrome.tab"
assert_file "fixtures/reader-chrome.tab is there" "${TAB}"
if [ -f "${TAB}" ]; then
	tab="$(cat "${TAB}")"
	assert_contains "it says how it was measured" "${tab}" "0.299 R + 0.587 G + 0.114 B"
	assert_contains "and which frames it is of" "${tab}" "band fb-114501"
	for frame in screen_006 fb-114501 fb-114418 screen_008; do
		n="$(LC_ALL=C grep -c "^band ${frame} " "${TAB}" || true)"
		if [ "${n}" -ge 3 ]; then
			pass "${frame} has ${n} bands in it"
		else
			fail "${frame} has ${n} bands in fixtures/reader-chrome.tab"
		fi
	done
	# The bars-shown frame's own bands, to the row: the status strip, the top
	# bar, its hairline, the text block's hairline, the progress line, the
	# slider and the footer's bottom row.
	assert_contains "the status strip is rows 20 to 45" "${tab}" "band fb-114501 20 45"
	assert_contains "the top bar is rows 84 to 131" "${tab}" "band fb-114501 84 131"
	assert_contains "its hairline is one row at 158" "${tab}" "band fb-114501 158 158"
	assert_contains "the text block's is one row at 1344" "${tab}" "band fb-114501 1344 1344"
	assert_contains "the slider band is rows 1488 to 1535" "${tab}" "band fb-114501 1488 1535"
	assert_contains "and with the bars away the book's bar is rows 1661 to 1665" \
		"${tab}" "band fb-114418 1661 1665"
fi

# ---------------------------------------------------------------------------
heading "round 56: the bottom of the page, the two pockets and the Margins sheet"

R56="${REPO}/docs/reader/round-56-page-bottom.md"
assert_file "the round note is there" "${R56}"
if [ -f "${R56}" ]; then
	r56="$(cat "${R56}")"
	assert_contains "it says what 336 was" "${r56}" "hairline"
	assert_contains "and names the frame the foot comes from" "${r56}" "fb-120134"
	assert_contains "and carries the page counts of the fixture book" "${r56}" "| before | 90 |"
	assert_contains "and the four combinations" "${r56}" "| footer off | Compact | 117 | 152 | 1632 | 10 |"
fi
if [ -f "${CRATE}/libra2-ui/src/geom.rs" ]; then
	g56="$(cat "${CRATE}/libra2-ui/src/geom.rs")"
	assert_contains "the box follows the bands and the choice" \
		"${g56}" "pub fn body_in(&self, bands: Bands, vertical: Vertical) -> Rect"
	assert_contains "the chrome has a pocket at the top" "${g56}" "pub fn bar_pocket(&self)"
	assert_contains "and one at the foot" "${g56}" "pub fn foot_pocket(&self)"
	assert_contains "and the Margins sheet's own two cells" "${g56}" "pub fn vert_cell(&self, i: usize)"
fi
if [ -f "${CRATE}/libra2-ui/src/typography.rs" ]; then
	t56="$(cat "${CRATE}/libra2-ui/src/typography.rs")"
	assert_contains "the vertical box is a control of the record" "${t56}" "Control::Vertical"
	assert_contains "and its key is vertical" "${t56}" 'Control::Vertical => "vertical"'
fi
if [ -f "${UI}" ]; then
	ui56="$(cat "${UI}")"
	assert_contains "the Margins label opens a sheet" "${ui56}" "margins-sheet-opened"
	assert_contains "the sheet's two cells choose the box" "${ui56}" "vertical-chosen(0)"
	assert_contains "and it says the rows the box is on" "${ui56}" "root.vertical-rows"
	assert_contains "the chrome paints its pockets in paper first" \
		"${ui56}" "the chrome's own two pockets (round 56)"
fi
if [ -f "${CRATE}/libra2-ui/src/settings.rs" ]; then
	s56="$(cat "${CRATE}/libra2-ui/src/settings.rs")"
	assert_contains "and a band that is turned off lays the book out again" \
		"${s56}" "matches!(self, Row::Header | Row::Footer)"
fi

# ---------------------------------------------------------------------------
heading "round 5: the Aa panel, Publisher Default, and the override policy"

TYPO="${CRATE}/libra2-ui/src/typography.rs"
DOC5="${REPO}/docs/reader/round-5-aa.md"

assert_file "libra2-ui/src/typography.rs is there" "${TYPO}"
if [ -f "${TYPO}" ]; then
	ty="$(cat "${TYPO}")"
	# THE POLICY, stated where the code is rather than only in a docs page.
	assert_contains "it states the override policy" "${ty}" "does not override the book"
	assert_contains "and says what None means at the engine, control by control" \
		"${ty}" "What \`None\` means at the engine"
	assert_contains "and the precedence, in one sentence" "${ty}" \
		"a per-book value wins"
	# The six controls and no more, which is the round's own restraint.
	for k in "Control::Face" "Control::Size" "Control::Spacing" "Control::Margins" \
		"Control::Justify" "Control::Weight"; do
		assert_contains "it has ${k}" "${ty}" "${k}"
	done
	# The measured defaults, each with its frame beside it in the file.
	assert_contains "the font size base step is 9, which is 65 px" \
		"${ty}" "SIZE_BASE_STEP: u32 = 9"
	assert_contains "the line spacing base step is 7, which is 156 per cent" \
		"${ty}" "SPACING_BASE_STEP: u32 = 7"
	assert_contains "the margins base step is round 4's own page box" \
		"${ty}" "MARGIN_BASE_STEP: u32 = 3"
	assert_contains "the weight base step is the engine's own 400" \
		"${ty}" "WEIGHT_BASE_STEP: u32 = 4"
	assert_contains "Publisher Default is stock's own words" \
		"${ty}" 'PUBLISHER_DEFAULT: &str = "Publisher Default"'
	# The gamma table, every entry of which is one of crengine's own 48.
	assert_contains "the gamma table runs down as the weight runs up" \
		"${ty}" "WEIGHT_GAMMA: [u32; WEIGHT_STEPS as usize] ="
	# Justification Off is the publisher's and writes no rule.
	assert_contains "Justify::Off calls no setter at all" "${ty}" "Justify::Off => None"
	# And the file stays in the PURE SET, which is what libra2-reader/tests/reader-pure.rs
	# rests on. It imported nothing at all until round 56; it now imports
	# `geom::Vertical`, because the file that measures the page box is the file
	# that spells its two values, and `geom.rs` is already in the pure set. So
	# what is asked is what the property actually is: every import is of a
	# module reader-pure.rs already pulls in, and none is of the crate at large.
	pure="$(LC_ALL=C grep -E "^use " "${TYPO}" || true)"
	stray="$(printf '%s\n' "${pure}" | LC_ALL=C grep -vE "^use crate::(geom)::" || true)"
	if [ -z "${pure}" ]; then
		pass "it imports nothing at all, so libra2-reader/tests/reader-pure.rs can pull it in alone"
	elif [ -z "${stray}" ]; then
		pass "its one import is geom, which is in the pure set beside it"
	else
		fail "libra2-ui/src/typography.rs imports something outside the pure set: ${stray}"
	fi
fi

# THE ENGINE IS TOLD SEVEN THINGS AND ONLY WHEN IT SHOULD BE.
if [ -f "${CRATE}/libra2-reader/src/book.rs" ]; then
	bk5="$(cat "${CRATE}/libra2-reader/src/book.rs")"
	assert_contains "book.rs applies a resolved record" "${bk5}" "pub fn apply<T: Typeset>"
	assert_contains "and says which five setters always go" "${bk5}" \
		"FIVE SETTERS ALWAYS AND TWO SOMETIMES"
	# ROUND 56: the slider still moves the two sides and nothing else; what
	# moves the top and the foot is the two bands and the Margins sheet, which
	# is why the same function now takes both of them.
	assert_contains "the margins slider moves the two SIDES only" "${bk5}" \
		"THE MARGINS SLIDER STILL MOVES THE SIDES ONLY"
	assert_contains "and the page box takes the bands and the choice" "${bk5}" \
		"pub fn page_box("
	assert_contains "embedded styles are on, which is what the policy rests on" \
		"${bk5}" "set_embedded_styles(true)"
	# Round 3's two numbers are gone from this file.
	assert_not_contains "round 3's 24 px font size is gone" "${bk5}" "FONT_PX: u32 = 24"
	assert_not_contains "and its 100 per cent line spacing with it" \
		"${bk5}" "LINE_SPACING: u32 = 100"
fi

# THE TWO RECORDS, and the two files they live in.
if [ -f "${CRATE}/libra2-ui/src/store.rs" ]; then
	st="$(cat "${CRATE}/libra2-ui/src/store.rs")"
	assert_contains "the per-book record is a sidecar beside the position" \
		"${st}" 'format!("{}.type"'
	assert_contains "and a reverted book stops having one" "${st}" "if !t.touched_any()"
fi
if [ -f "${CRATE}/libra2-ui/src/conf.rs" ]; then
	cf="$(cat "${CRATE}/libra2-ui/src/conf.rs")"
	assert_contains "reader.conf carries the device record" "${cf}" "pub typography: Typography"
	assert_contains "and its comment header says what an absent line means" \
		"${cf}" "no line at all for a control nobody has"
fi

# THE PANEL ITSELF, in the .slint, at the frame's own numbers.
if [ -f "${UI}" ]; then
	ui5="$(cat "${UI}")"
	assert_contains "the panel is a full-width band and not a drop panel" \
		"${ui5}" "component ReaderBand inherits Rectangle"
	assert_contains "it closes with a hairline rather than a border" \
		"${ui5}" "The hairline that closes it"
	assert_contains "the six controls are there: the dropdown" "${ui5}" "face-list-toggled"
	assert_contains "Advanced" "${ui5}" "advanced-opened"
	assert_contains "the three sliders" "${ui5}" "component AaSlider inherits Rectangle"
	assert_contains "and the three justification cells" \
		"${ui5}" "component SegCell inherits Rectangle"
	assert_contains "the font list sets each name in its own face" \
		"${ui5}" "sans ? Theme.face-sans : Theme.face-serif"
	assert_contains "the Advanced sheet is a dialog inset 25 px" "${ui5}" "x: 25px;"
	assert_contains "with BEFORE and AFTER panes" "${ui5}" "source: root.before-pane;"
	# NOTHING IS GREYED OUT to say a control is unavailable, which is the
	# standing house rule. The two greys in this file are stock's own measured
	# fills for the segmented control and the sheet's bands.
	assert_contains "the selected cell's fill is stock's measured 38" "${ui5}" "#262626"
	assert_contains "and the unselected one's is its measured 217" "${ui5}" "#d9d9d9"
fi

# THE GEOMETRY, against the two frames.
if [ -f "${CRATE}/libra2-ui/src/geom.rs" ]; then
	g5="$(cat "${CRATE}/libra2-ui/src/geom.rs")"
	assert_contains "the panel's own hairline is at 720" "${g5}" "AA_RULE_Y: usize = 720"
	assert_contains "the dropdown box is 472 by 80 at 271,219" "${g5}" "AA_BOX_W: usize = 472"
	assert_contains "the three sliders sit on 352, 445 and 537" \
		"${g5}" "AA_SLIDER_MID: [usize; 3] = [352, 445, 537]"
	assert_contains "the track starts at 483" "${g5}" "AA_TRACK_LEFT: usize = 483"
	assert_contains "the cells are rows 589 to 670" "${g5}" "AA_CELLS_TOP: usize = 589"
	assert_contains "the dialog is inset 25 px" "${g5}" "DIALOG_INSET: usize = 25"
	assert_contains "over a backdrop of level 77" "${g5}" "DIALOG_BACKDROP: u8 = 77"
	for frame in fb-120401 fb-120449 IMG_2504 screen_007; do
		assert_contains "it names ${frame}" "${g5}" "${frame}"
	done
	# The font list's own two numbers, both off a PHOTOGRAPH, which the file
	# says out loud.
	assert_contains "the list's rows are 92 px" "${g5}" "FONT_LIST_ROW_H: usize = 92"
	assert_contains "twelve of them to a page" "${g5}" "FONT_LIST_ROWS: usize = 12"
	assert_contains "and it says a photograph is not a dump" \
		"${g5}" "A PHOTOGRAPH AND NOT A DUMP"
fi

# THE FIXTURE grew a second kind of line.
if [ -f "${TAB}" ]; then
	tab5="$(cat "${TAB}")"
	for frame in fb-120401 fb-120449; do
		n="$(LC_ALL=C grep -c "^panel ${frame} " "${TAB}" || true)"
		if [ "${n}" -ge 6 ]; then
			pass "${frame} has ${n} panel bands in it"
		else
			fail "${frame} has ${n} panel bands in fixtures/reader-chrome.tab"
		fi
	done
	assert_contains "the panel's own hairline is one row at 720" \
		"${tab5}" "panel fb-120401 720 720 0 1263"
fi

# THE FONT LIST comes off the font directory rather than a list somebody typed.
if [ -f "${CRATE}/libra2-reader/src/fonts.rs" ]; then
	fn5="$(cat "${CRATE}/libra2-reader/src/fonts.rs")"
	assert_contains "fonts.rs lists the families it actually has" "${fn5}" "pub fn families"
	# Reader round 10: six families, one directory each, and the walk that
	# reads them the way the shim registers them.
	assert_contains "and it walks one level, as cre_set_font_dir does" \
		"${fn5}" "pub fn walk"
	assert_contains "and knows which faces carry oldstyle figures" "${fn5}" "pub fn oldstyle"
	for family in "Source Serif 4" Cabin "Zilla Slab" Gelasio "Crimson Pro" Literata; do
		assert_contains "it knows ${family}" "${fn5}" "${family}"
	done
	assert_contains "and refuses to offer one that is not there" "${fn5}" "pub fn known"

	# ROUND 45: THE OWNER'S OWN FONTS, off the card, named by the family
	# their own file declares rather than by a table this repository wrote.
	assert_contains "it reads the card recursively" "${fn5}" "pub fn walk_card"
	assert_contains "and names a font out of its own name table" "${fn5}" "pub fn family_in"
	assert_contains "and remembers the answer by path and size" "${fn5}" "pub fn scan_card"
	assert_contains "and offers the card's families beside the shipped ones" \
		"${fn5}" "pub fn offered"
	assert_contains "and falls back to Georgia when the owner has it" \
		"${fn5}" "pub fn pick_offered"
	assert_contains "which is a family name spelled once" "${fn5}" 'pub const GEORGIA'

	# ROUND 45b: A COLLECTION IS FACES. Three of the faces a Kobo sets books
	# in are one file with two whole fonts inside it, Georgia among them, so
	# the scan reads every face and names each by its own name table. The
	# Type 1 pair are still not opened: they have no name table at all.
	assert_contains "and names every face in a file, not just the first" \
		"${fn5}" "pub fn families_in"
	assert_contains "off the card it opens .ttf, .otf and .ttc" "${fn5}" \
		'CARD_SUFFIXES: &[&str] = &[".ttf", ".otf", ".ttc"]'
	assert_contains "a collection is read face by face" "${fn5}" \
		"fn family_at(bytes: &[u8], dir: usize)"
	# The engine's own list is wider still and has not moved: it registers a
	# Type 1 font the panel could never name, and it always did.
	assert_contains "the engine's own suffix list is unchanged" "${fn5}" \
		'FONT_SUFFIXES: &[&str] = &[".ttf", ".ttc", ".otf", ".pfa", ".pfb"]'
fi

# AND THE TWO HALVES OF THE CARD'S FONT FOLDER AGREE. The reader reads it, the
# installer writes into it, and layout.conf is where the installer's half is
# spelled: the two spellings are held together here exactly as face.conf's and
# cover.pgm's are.
if [ -f "${CRATE}/libra2-reader/src/book.rs" ]; then
	bk45="$(cat "${CRATE}/libra2-reader/src/book.rs")"
	assert_contains "the reader reads the card's own fonts folder" \
		"${bk45}" 'pub const CARD_FONT_DIR: &str = "/mnt/onboard/fonts"'
	assert_contains "and remembers what it found there" \
		"${bk45}" 'pub const CARD_FONT_MANIFEST'
	assert_contains "and hands each of its directories to the engine" \
		"${bk45}" "add_font_dir"
	lay45="$(cat "${REPO}/layout.conf")"
	assert_contains "layout.conf names the same folder" "${lay45}" "KOBO_FONTS_SUBDIR=fonts"
	assert_contains "and where stock keeps the faces it sets books in" "${lay45}" \
		"KOBO_FONTS_STOCK_DIR=/usr/local/Trolltech/QtEmbedded-4.6.2-arm/lib/fonts"
fi

# ---------------------------------------------------------------------------
heading "round 6: the sheets, the annotations file, the search and the dictionary"

READER_BIN="${CRATE}/libra2-reader/src/app.rs"
SHEETS="${CRATE}/libra2-reader/src/sheets.rs"
NOTES="${CRATE}/libra2-ui/src/notes.rs"
DICT="${CRATE}/libra2-reader/src/dict.rs"
DOC6="${REPO}/docs/reader/round-6-sheets.md"

for f in "${SHEETS}" "${NOTES}" "${DICT}"; do
	assert_file "${f#"${CRATE}/"} is there" "${f}"
done

# THE PURE SET IS STILL THE PURE SET. Round 6's three modules are pulled into
# libra2-reader/tests/reader-pure.rs, so none of them may reach for the engine, Slint or the
# panel. sheets.rs uses geom and dict, which are already in it; the other two
# use nothing outside std.
for f in "${SHEETS}" "${NOTES}" "${DICT}"; do
	name="$(basename "${f}")"
	if [ -f "${f}" ]; then
		bad="$(LC_ALL=C grep -nE "^use (crengine|slint)" "${f}" || true)"
		if [ -z "${bad}" ]; then
			pass "${name} reaches for neither the engine nor Slint"
		else
			fail "${name} imports something the pure set cannot have:"
			printf '%s\n' "${bad}" | sed 's/^/          /'
		fi
	fi
done
if [ -f "${CRATE}/libra2-reader/tests/reader-pure.rs" ]; then
	pure6="$(cat "${CRATE}/libra2-reader/tests/reader-pure.rs")"
	for m in dict notes sheets; do
		assert_contains "libra2-reader/tests/reader-pure.rs pulls ${m} in" "${pure6}" "::${m};"
	done
fi

# THE ANNOTATIONS FILE: the format round 7 writes and this round reads.
if [ -f "${NOTES}" ]; then
	nt="$(cat "${NOTES}")"
	assert_contains "one record per line, six tab separated fields" \
		"${nt}" "kind <TAB> start <TAB> end <TAB> created <TAB> passage <TAB> note"
	assert_contains "the extension is notes" "${nt}" 'EXT: &str = "notes"'
	assert_contains "the timestamp is seconds and not a rendered date" \
		"${nt}" "seconds since the Unix epoch"
	assert_contains "and it says why a rendered date could not be re-rendered" \
		"${nt}" "not be re-rendered when they change it"
	for kind in highlight note bookmark; do
		assert_contains "it has the ${kind} kind" "${nt}" "\"${kind}\""
	done
	assert_contains "a bad line is reported with its number and skipped" \
		"${nt}" "line {number}: {why} - skipped"
	assert_contains "the four filters are stock's own words" "${nt}" "IMG_2496"
	assert_contains "and the two sorts are too" "${nt}" "IMG_2494"
	assert_contains "TODAY is measured off fb-115829" "${nt}" "fb-115829"
	assert_contains "and YESTERDAY is ours and says so" "${nt}" "YESTERDAY"
	assert_contains "the empty state is ours and is marked guessed" \
		"${nt}" "EMPTY_STATE"
fi
assert_file "the annotations fixture is there" "${CRATE}/libra2-ui/fixtures/reader-annotations.notes"
if [ -f "${CRATE}/libra2-ui/fixtures/reader-annotations.notes" ]; then
	nf="$(cat "${CRATE}/libra2-ui/fixtures/reader-annotations.notes")"
	assert_contains "it carries a highlight" "${nf}" "highlight"
	assert_contains "a note" "${nf}" "note"
	assert_contains "and a bookmark" "${nf}" "bookmark"
fi

# THE STARDICT READER: a pure Rust one, over its own generated fixture.
if [ -f "${DICT}" ]; then
	dc="$(cat "${DICT}")"
	assert_contains "it parses the ifo's own magic line" \
		"${dc}" "StarDict's dict ifo file"
	assert_contains "it binary searches the index rather than walking it" \
		"${dc}" "binary search"
	assert_contains "the collation is the spec's g_ascii_strcasecmp" \
		"${dc}" "g_ascii_strcasecmp"
	assert_contains "and it says what a non-ASCII headword does under it" \
		"${dc}" "UTF-8 bytes"
	assert_contains "the stemming rules are the classic short list" \
		"${dc}" "STEM_RULES"
	assert_contains "and it says stock's own rule is NOT known from the survey" \
		"${dc}" "not known from the survey"
	assert_contains "the payload is installed at /usr/share/dict/wordnet" \
		"${dc}" 'DICT_DIR: &str = "/usr/share/dict/wordnet"'
fi
for f in libra2-test.ifo libra2-test.idx libra2-test.dict; do
	assert_file "the StarDict fixture has ${f}" "${CRATE}/libra2-ui/fixtures/dict/${f}"
done

# THE SHEETS' OWN RULES, in the module the pure tests walk.
if [ -f "${SHEETS}" ]; then
	sh6="$(cat "${SHEETS}")"
	assert_contains "the current entry is the LAST one at or before the page" \
		"${sh6}" "pub fn current_entry"
	assert_contains "and it says that is what fb-114619 bolds" "${sh6}" "fb-114619"
	assert_contains "the indent comes off the engine's own depth" \
		"${sh6}" "pub fn indent_of"
	assert_contains "the paging is one function" "${sh6}" "pub fn page_slice"
	assert_contains "the history is ten, most recent first, no repeats" \
		"${sh6}" "pub fn remember"
	assert_contains "a result quotes the words round the match" "${sh6}" "pub fn snippet"
	assert_contains "and the dictionary entry becomes lines" "${sh6}" "pub fn lines"
fi

# THE SHIM'S TWO OVERRIDES AND ITS SEARCH CALL, which are round 6's carry-over
# from DEVIATIONS 410 section 12 and the round's own engine addition.
SHIM_H="${REPO}/mainline/src/crengine-shim/crengine_shim.h"
SHIM_C="${REPO}/mainline/src/crengine-shim/crengine_shim.cpp"
if [ -f "${SHIM_H}" ]; then
	sh="$(cat "${SHIM_H}")"
	assert_contains "cre_set_font_face takes an override flag" \
		"${sh}" "cre_set_font_face(cre_view* v, const char* face, int override_book)"
	assert_contains "cre_set_justify has a third state that puts the book's back" \
		"${sh}" "ANY NEGATIVE VALUE puts the"
	assert_contains "and cre_find is declared" "${sh}" "int cre_find(cre_view* v,"
fi
if [ -f "${SHIM_C}" ]; then
	sc="$(cat "${SHIM_C}")"
	assert_contains "the font override is one inherit rule on the universal selector" \
		"${sc}" "* { font-family: inherit !important; }"
	assert_contains "the alignment override names body, p and li" \
		"${sc}" "body, p:-libra-prose, li:-libra-prose { text-align:"
	assert_contains "and both carry !important at crengine's higher level" \
		"${sc}" "higher_importance = true"
fi
if [ -f "${CRATE}/libra2-ui/src/typography.rs" ]; then
	ty6="$(cat "${CRATE}/libra2-ui/src/typography.rs")"
	assert_contains "a chosen face is a choice and Publisher Default is not" \
		"${ty6}" "pub face_chosen: bool"
fi

# THE GEOMETRY, against the four frames this round measured.
if [ -f "${CRATE}/libra2-ui/src/geom.rs" ]; then
	g6="$(cat "${CRATE}/libra2-ui/src/geom.rs")"
	assert_contains "a list row is 82 px" "${g6}" "LIST_ROW_H: usize = 82"
	assert_contains "sixteen of them to a page" "${g6}" "LIST_ROWS: usize = 16"
	assert_contains "a top level entry is at x 199" "${g6}" "LIST_TEXT_X: usize = 199"
	assert_contains "and a level in is 72 px" "${g6}" "LIST_INDENT: usize = 72"
	assert_contains "the tab rule is at 219" "${g6}" "TAB_RULE_Y: usize = 219"
	assert_contains "the chapter band is level 238" "${g6}" "ANNOT_BAND_FILL: u8 = 238"
	assert_contains "the passage wash is level 198" "${g6}" "ANNOT_WASH_FILL: u8 = 198"
	assert_contains "the sort pill is level 216" "${g6}" "ANNOT_PILL_FILL: u8 = 216"
	assert_contains "the search field is a 3 px bordered box" \
		"${g6}" "SEARCH_FIELD_BORDER: usize = 3"
	assert_contains "ten searches are remembered" "${g6}" "SEARCH_HISTORY: usize = 10"
	assert_contains "the dictionary panel is 647 rows tall" "${g6}" "DICT_H: usize = 647"
	assert_contains "on a 47 px line pitch" "${g6}" "DICT_LINE_H: usize = 47"
	# The chevron that cannot be used is grey, which is STOCK'S and is the
	# second place in this whole product that greys a control.
	assert_contains "the disabled chevron is stock's own level 170" \
		"${g6}" "CHEVRON_GREY: u8 = 170"
	assert_contains "and the file says which two frames prove it" \
		"${g6}" "on page one of the table of contents"
	# What is NOT drawn, and why.
	assert_contains "stock's dictionary foot row is not drawn" \
		"${g6}" "STOCK'S FOOT ROW IS NOT DRAWN"
	assert_contains "and the reason is that this device has no browser" \
		"${g6}" "no browser and no network dictionary"
	for frame in fb-114721 fb-114619 fb-115829 fb-115552 fb-115140 fb-114806 IMG_2492; do
		assert_contains "it names ${frame}" "${g6}" "${frame}"
	done
	# The results list is designed and says so.
	assert_contains "the results list is designed and not measured" \
		"${g6}" "DESIGNED AND NOT MEASURED"
fi

# THE FIXTURE grew four more frames.
if [ -f "${TAB}" ]; then
	tab6="$(cat "${TAB}")"
	for frame in fb-114721 fb-115829 fb-115552 fb-114806; do
		n="$(LC_ALL=C grep -c "^panel ${frame} " "${TAB}" || true)"
		if [ "${n}" -ge 4 ]; then
			pass "${frame} has ${n} panel bands in it"
		else
			fail "${frame} has ${n} panel bands in fixtures/reader-chrome.tab"
		fi
	done
	assert_contains "the tab rule is one row at 219, full column width" \
		"${tab6}" "panel fb-114721 213 219 72 1191"
fi

# THE SCENE: the three sheets, the panel, and the board that is the shell's.
if [ -f "${UI}" ]; then
	ui6="$(cat "${UI}")"
	assert_contains "one dialog shell serves all three sheets" \
		"${ui6}" "component ReaderSheet inherits Rectangle"
	assert_contains "with two tabs on it" "${ui6}" "component SheetTab inherits Rectangle"
	# ROUND 36: the sheets' own scrollbar is `PagingBar` from ui/chrome.slint,
	# at this sheet's own column, so there is one bar on this device rather
	# than a launcher one and a reader one. The component it replaced was
	# `SheetScroll`, and what is asked for here is that it is gone and that
	# the shared one is imported and placed.
	assert_not_contains "the sheets no longer carry a scrollbar of their own" \
		"${ui6}" "component SheetScroll inherits Rectangle"
	assert_contains "they draw the shared paging bar instead" \
		"${ui6}" 'import { Slider, SliderEnd, Pill, PagingBar } from "chrome.slint";'
	assert_contains "at the sheet column the frames measure" \
		"${ui6}" "cx: root.scroll-cx;"
	assert_contains "the list's own row" "${ui6}" "component TocRowItem inherits Rectangle"
	assert_contains "the annotations row" "${ui6}" "component AnnotItem inherits Rectangle"
	assert_contains "the two menus" "${ui6}" "component AnnotMenu inherits Rectangle"
	assert_contains "and the menu they drop" \
		"${ui6}" "component AnnotMenuPanel inherits Rectangle"
	# THE BOARD IS THE SHELL'S, imported rather than drawn again.
	assert_contains "the search sheet imports the shell's own keyboard" \
		"${ui6}" 'import { Keyboard, KeyCap } from "keyboard.slint"'
	assert_contains "and draws it below the dialog" "${ui6}" "root.show-keyboard: Keyboard"
	# The current entry was the serif drawn twice while this image had no bold
	# serif. Round 7 ships one, so it is a family now and the comment says
	# which round changed it.
	assert_contains "the current entry is set in the bold serif" \
		"${ui6}" "root.current ? Theme.face-serif-bold : Theme.face-serif"
	assert_contains "and says round 6 could not have it" \
		"${ui6}" "THE CURRENT ENTRY IS A REAL BOLD SERIF NOW"
fi

# THE READER ITSELF: the three sheets open from the footer's own controls, the
# search runs where the engine is, and the dictionary has a way in.
if [ -f "${READER_BIN}" ]; then
	rd6="$(cat "${READER_BIN}")"
	assert_contains "the list glyph opens the table of contents" \
		"${rd6}" "Act::SheetOpen(sheets::Sheet::Toc)"
	assert_contains "the annotations glyph opens the annotations" \
		"${rd6}" "Act::SheetOpen(sheets::Sheet::Annot)"
	assert_contains "the magnifier opens the search" \
		"${rd6}" "Act::SheetOpen(sheets::Sheet::Search)"
	assert_contains "a sheet is a whole new screen, so it flashes" \
		"${rd6}" "A SHEET IS EVERY PIXEL OF THE SURFACE"
	assert_contains "the search runs a slice at a time on this thread" \
		"${rd6}" "THE SEARCH, A SLICE AT A TIME AND ON THIS THREAD"
	assert_contains "and says why it cannot be on another one" \
		"${rd6}" "would be a second owner of one engine"
	assert_contains "a row goes to an xpointer and not to a page" \
		"${rd6}" "fn go_to_position"
	assert_contains "the dictionary has a way in for the bench" \
		"${rd6}" "LIBRA2_READER_LOOK_UP"
	assert_contains "and round 7's long press is the other one" \
		"${rd6}" "fn press_and_hold"
fi

# reader.conf remembers the searches, one key per search.
if [ -f "${CRATE}/libra2-ui/src/conf.rs" ]; then
	cf6="$(cat "${CRATE}/libra2-ui/src/conf.rs")"
	assert_contains "reader.conf holds the remembered searches" \
		"${cf6}" 'SEARCH_KEY: &str = "recent-search"'
	assert_contains "one key per search rather than a separator" \
		"${cf6}" "ONE KEY PER SEARCH"
fi

# The third sidecar, beside the position and the typography.
if [ -f "${CRATE}/libra2-ui/src/store.rs" ]; then
	st6="$(cat "${CRATE}/libra2-ui/src/store.rs")"
	assert_contains "the annotations are a third sidecar" "${st6}" "THE THIRD SIDECAR"
	assert_contains "and one bad line costs only itself" "${st6}" "pub fn load_notes_in"
fi

# ---------------------------------------------------------------------------
heading "round 7: the selection, the wash, the note editor and the dog-ear"

MARKS="${CRATE}/libra2-reader/src/marks.rs"
SELECT="${CRATE}/libra2-reader/src/select.rs"
DOC7="${REPO}/docs/reader/round-7-annotations.md"

for f in "${MARKS}" "${SELECT}"; do
	assert_file "${f#"${CRATE}/"} is there" "${f}"
done

# THE PURE SET IS STILL THE PURE SET. Round 7's two modules are pulled into
# libra2-reader/tests/reader-pure.rs, so neither may reach for the engine, Slint or the
# panel: marks.rs takes geom's own Rect and the two wash levels, and select.rs
# takes geom and notes, all of which are already in it.
for f in "${MARKS}" "${SELECT}"; do
	name="$(basename "${f}")"
	if [ -f "${f}" ]; then
		bad="$(LC_ALL=C grep -nE "^use (crengine|slint)" "${f}" || true)"
		if [ -z "${bad}" ]; then
			pass "${name} reaches for neither the engine nor Slint"
		else
			fail "${name} imports something the pure set cannot have:"
			printf '%s\n' "${bad}" | sed 's/^/          /'
		fi
	fi
done
if [ -f "${CRATE}/libra2-reader/tests/reader-pure.rs" ]; then
	pure7="$(cat "${CRATE}/libra2-reader/tests/reader-pure.rs")"
	for m in marks select; do
		assert_contains "libra2-reader/tests/reader-pure.rs pulls ${m} in" "${pure7}" "::${m};"
	done
fi

# THE MARKS ARE PIXELS OF THE PAGE, which is the round's one structural
# decision: a wash is behind the glyphs and a selection is the glyphs reversed,
# so neither can be a rectangle drawn over the page in the scene.
if [ -f "${MARKS}" ]; then
	mk="$(cat "${MARKS}")"
	assert_contains "the wash is a multiply and not a fill" \
		"${mk}" "It is a MULTIPLY and not a fill"
	assert_contains "a selection is exactly 255 minus the page" \
		"${mk}" "It is exactly \`255 - v\`"
	assert_contains "and that is measured against two frames" \
		"${mk}" "20,064 of the 20,160 pixels"
	assert_contains "the dither is anchored to the screen and not the rectangle" \
		"${mk}" "The pattern is anchored to the SCREEN and not to the rectangle"
	assert_contains "the eight levels are the body's own" \
		"${mk}" "LEVELS: [u8; 8] = [0, 36, 73, 109, 146, 182, 219, 255]"
	assert_contains "and the dog-ear is drawn on the page for the same reason" \
		"${mk}" "pub fn dog_ear"
fi

# THE POPUP'S WORDS AND ITS PLACEMENT, in the module the pure tests walk.
if [ -f "${SELECT}" ]; then
	sl="$(cat "${SELECT}")"
	for label in "Highlight" "Add Note" "Remove Highlight" "Delete Annotation" \
		"Edit Note" "Search in book" "Search Wikipedia" "Search the web"; do
		assert_contains "the popup says ${label}" "${sl}" "\"${label}\""
	done
	assert_contains "the notch points at the finger" \
		"${sl}" "The notch points at the finger"
	assert_contains "a highlight with a note gets a different menu" \
		"${sl}" "pub fn for_annotation"
	assert_contains "the two web rows say this device has no browser" \
		"${sl}" "no browser"
	assert_contains "and are drawn in ink rather than greyed" \
		"${sl}" "drawn in full ink and takes"
	assert_contains "the confirmation's body is stock's own for the noted case" \
		"${sl}" "This highlight has a note attached to it. Are you sure you want to delete it?"
	assert_contains "and the two buttons are Cancel and Continue" \
		"${sl}" 'ASK_CONTINUE: &str = "Continue"'
	assert_contains "the note editor's commit key says Save" \
		"${sl}" 'NOTE_COMMIT: &str = "Save"'
fi

# THE GEOMETRY, against the frames this round measured.
if [ -f "${CRATE}/libra2-ui/src/geom.rs" ]; then
	g7="$(cat "${CRATE}/libra2-ui/src/geom.rs")"
	assert_contains "the wash is levels 182 and 219" \
		"${g7}" "WASH_DARK: u8 = 182"
	assert_contains "and the lighter of the two" "${g7}" "WASH_LIGHT: u8 = 219"
	assert_contains "the handle's ring is 40 px on a 24 px stalk" \
		"${g7}" "HANDLE_RING: usize = 40"
	assert_contains "a popup row is 89 px" "${g7}" "POPUP_ROW_H: usize = 89"
	assert_contains "the popup is never narrower than 247" \
		"${g7}" "POPUP_MIN_W: usize = 247"
	assert_contains "its four widths are one per menu" "${g7}" "POPUP_W: [usize; 4]"
	assert_contains "the confirmation is 884 by 429" "${g7}" "ASK_W: usize = 884"
	assert_contains "on buttons filled at level 217" "${g7}" "ASK_BUTTON_FILL: u8 = 217"
	assert_contains "the note editor's column is 40 px inside the dialog" \
		"${g7}" "NOTE_COLUMN_INSET: usize = 40"
	assert_contains "the dog-ear is 115 px along the top edge" \
		"${g7}" "DOGEAR_W: usize = 115"
	assert_contains "the card is three fifths of the page" "${g7}" "CARD_NUM: usize = 3"
	assert_contains "and its tabs are 122 px of a 614 px box" \
		"${g7}" "CARD_TAB_W: usize = 122"
	for frame in fb-114806 fb-114905 fb-115458 fb-115015 fb-115924 fb-115301 \
		fb-121206 fb-120048; do
		assert_contains "it names ${frame}" "${g7}" "${frame}"
	done
fi

# THE FIXTURE grew four more windows.
if [ -f "${TAB}" ]; then
	tab7="$(cat "${TAB}")"
	for frame in fb-114806-popup fb-115924 fb-115301 fb-120048; do
		n="$(LC_ALL=C grep -c "^panel ${frame} " "${TAB}" || true)"
		if [ "${n}" -ge 3 ]; then
			pass "${frame} has ${n} panel bands in it"
		else
			fail "${frame} has ${n} panel bands in fixtures/reader-chrome.tab"
		fi
	done
	assert_contains "the popup's two dividers are one row each" \
		"${tab7}" "panel fb-114806-popup 540 540 612 836"
fi

# THE SCENE: the handles, the popup, the confirmation, the note editor and the
# card, and the one ordering fact that matters.
if [ -f "${UI}" ]; then
	ui7="$(cat "${UI}")"
	assert_contains "the handle is its own component" \
		"${ui7}" "component SelectHandle inherits Rectangle"
	assert_contains "so is the popup" "${ui7}" "component SelectPopup inherits Rectangle"
	assert_contains "so is the confirmation" "${ui7}" "component AskBox inherits Rectangle"
	assert_contains "and the scrub preview's tab" \
		"${ui7}" "component CardTab inherits Rectangle"
	assert_contains "the handles are drawn over the popup, and it says why" \
		"${ui7}" "THE HANDLES GO OVER THE POPUP"
	assert_contains "the corner takes the bookmark only with the bars away" \
		"${ui7}" "ONLY WITH THE BARS AWAY"
	assert_contains "the page reports its own press and lift" \
		"${ui7}" "root.page-touched(true, self.mouse-x, self.mouse-y)"
	assert_contains "the tab bleeds off the edge of the screen" \
		"${ui7}" "IT BLEEDS OFF THE EDGE"
	assert_contains "and the notch opens inside the border" \
		"${ui7}" "IT STARTS INSIDE THE BORDER"
fi

# THE FONT THIS ROUND SHIPPED, which is what round 6 said it was waiting for.
assert_file "the bold serif is in fonts/" "${CRATE}/libra2-ui/fonts/NotoSerifBold-Regular.ttf"
if [ -f "${CRATE}/libra2-ui/ui/theme.slint" ]; then
	th7="$(cat "${CRATE}/libra2-ui/ui/theme.slint")"
	assert_contains "the theme names it as a family of its own" \
		"${th7}" 'face-serif-bold: "Noto Serif Bold"'
	assert_contains "and says why it is a family and not a weight" \
		"${th7}" "with the same two"
	# AND THE THEME DOES NOT IMPORT THE FILE, which is the whole gate: an
	# import of a .ttf bakes its glyphs into the compilation unit, and
	# ui/app.slint imports this file. The reading view imports the face
	# itself, so the shipped launcher carries none of it.
	assert_not_contains "the theme does not carry the file itself" \
		"${th7}" 'import "../fonts/NotoSerifBold-Regular.ttf"'
	assert_contains "and says why not" "${th7}" "THE FILE IS IMPORTED BY ui/reader.slint"
fi
if [ -f "${UI}" ]; then
	assert_contains "the reading view imports the bold serif itself" \
		"$(cat "${UI}")" 'import "../fonts/NotoSerifBold-Regular.ttf"'
fi
if [ -f "${CRATE}/libra2-ui/fonts/NotoSerifBold-Regular.ttf" ]; then
	# THE FILE HAS TO CALL ITSELF WHAT THE THEME ASKS FOR, which is the fault
	# DEVIATIONS 332 cost a build to find: the software renderer collects the
	# glyphs it bakes in BY FAMILY NAME, so a face whose name table says
	# something else renders correctly on a workstation and wrong on the
	# glass. The name records are UTF-16BE, which `strings` does not print,
	# so they are read the way a font tool reads them.
	if python3 - "${CRATE}/libra2-ui/fonts/NotoSerifBold-Regular.ttf" <<'FONT'; then
import struct
import sys

data = open(sys.argv[1], "rb").read()
count = struct.unpack(">H", data[4:6])[0]
table = None
for i in range(count):
    o = 12 + 16 * i
    if data[o:o + 4] == b"name":
        _, off, length = struct.unpack(">III", data[o + 4:o + 16])
        table = data[off:off + length]
if table is None:
    print("no name table")
    sys.exit(1)
_, records, strings_at = struct.unpack(">HHH", table[:6])
found = {}
for i in range(records):
    p = 6 + 12 * i
    pid, eid, lid, nid, ln, off = struct.unpack(">HHHHHH", table[p:p + 12])
    if pid == 3:
        found.setdefault(nid, table[strings_at + off:strings_at + off + ln].decode("utf-16-be"))
family = found.get(1, "")
style = found.get(2, "")
print("family %r subfamily %r" % (family, style))
if family != "Noto Serif Bold" or style != "Regular":
    sys.exit(1)
# And the style bits, which are the other half of the same fix.
for i in range(count):
    o = 12 + 16 * i
    if data[o:o + 4] == b"head":
        _, off, _ = struct.unpack(">III", data[o + 4:o + 16])
        if struct.unpack(">H", data[off + 44:off + 46])[0] & 0x3:
            print("head.macStyle still says bold or italic")
            sys.exit(1)
    if data[o:o + 4] == b"OS/2":
        _, off, _ = struct.unpack(">III", data[o + 4:o + 16])
        weight = struct.unpack(">H", data[off + 4:off + 6])[0]
        fs = struct.unpack(">H", data[off + 62:off + 64])[0]
        if weight != 400 or fs & 0x20 or not fs & 0x40:
            print("OS/2 says weight %d fsSelection %#x" % (weight, fs))
            sys.exit(1)
FONT
		pass "the file calls itself Noto Serif Bold Regular, with the bold bits cleared"
	else
		fail "the bold serif's name table or style bits are not what the theme asks for"
	fi
fi

# THE READER ITSELF: the long press, the record it writes, and the two buffers
# round 7 added.
if [ -f "${READER_BIN}" ]; then
	rd7="$(cat "${READER_BIN}")"
	assert_contains "a long press selects the word under the finger" \
		"${rd7}" "fn press_and_hold"
	assert_contains "and it is fired from the wait rather than on the lift" \
		"${rd7}" "THE LONG PRESS, fired here rather than on the lift"
	assert_contains "a finger that travels is not a press" \
		"${rd7}" "A FINGER THAT TRAVELS IS NOT A PRESS"
	assert_contains "and a gesture that was a press is not also a tap" \
		"${rd7}" "A GESTURE THAT WAS A LONG PRESS IS NOT ALSO A TAP"
	assert_contains "a tap on a highlight opens its own menu" \
		"${rd7}" "A TAP ON A HIGHLIGHT IS NOT A PAGE TURN"
	assert_contains "the annotations are written whole and renamed into place" \
		"${rd7}" "fn write_notes"
	assert_contains "a note is a kind of its own" \
		"${rd7}" "A NOTE IS A KIND OF ITS OWN"
	assert_contains "a bookmark quotes nothing" "${rd7}" "A BOOKMARK QUOTES NOTHING"
	assert_contains "the scrub card is rendered by the engine and scaled" \
		"${rd7}" "fn show_card"
	assert_contains "and the engine is put back whatever the render did" \
		"${rd7}" "BACK FIRST, whatever the render did"
	assert_contains "a turn takes the selection with it" "${rd7}" "fn clear_selection"
	assert_contains "and the marks are asked for once, where the page is published" \
		"${rd7}" "fn refresh_marks"
fi

# THE FILE ROUND 6 COULD ONLY READ.
if [ -f "${CRATE}/libra2-ui/src/store.rs" ]; then
	st7="$(cat "${CRATE}/libra2-ui/src/store.rs")"
	assert_contains "round 7 writes the annotations file" "${st7}" "pub fn save_notes_in"
	assert_contains "whole and renamed into place" "${st7}" "renamed into place"
	assert_contains "and a failure is reported rather than swallowed" \
		"${st7}" "It is REPORTED"
fi

# THE ROUND'S OWN DOCUMENT.
assert_file "the round has a document" "${DOC7}"
if [ -f "${DOC7}" ]; then
	d7="$(cat "${DOC7}")"
	assert_contains "it says nothing has been on a device" \
		"${d7}" "NOTHING HERE HAS"
	assert_contains "it lists what had to be guessed" "${d7}" "had to be guessed"
	assert_contains "and names the frames it measured" "${d7}" "fb-114806"
fi

# ---------------------------------------------------------------------------
heading "round 4: reader.conf, the origin, and the device's rotation switch"

if [ -f "${CRATE}/libra2-ui/src/conf.rs" ]; then
	cf="$(cat "${CRATE}/libra2-ui/src/conf.rs")"
	assert_contains "reader.conf sits beside the position files" "${cf}" 'FILE: &str = "reader.conf"'
	for key in header footer progress bars rotate; do
		assert_contains "it holds ${key}" "${cf}" "${key}={}"
	done
	# THE DEVICE-WIDE HALF. A rotation lock is the whole device's on stock, so
	# the choice is also written where the shell's own switch lives, and that
	# path has to be the one prefs.rs builds out of its own two constants.
	assert_contains "and the shell's rotation switch by its full path" \
		"${cf}" '/mnt/onboard/libra2-linux/launcher/auto-rotate'
fi
if [ -f "${CRATE}/libra2-ui/src/prefs.rs" ] && [ -f "${CRATE}/libra2-ui/src/orient.rs" ]; then
	machinery="$(sed -n 's/^pub const MACHINERY: &str = "\(.*\)";$/\1/p' "${CRATE}/libra2-ui/src/prefs.rs")"
	subdir="$(sed -n 's/^pub const SUBDIR: &str = "\(.*\)";$/\1/p' "${CRATE}/libra2-ui/src/prefs.rs")"
	switch="$(sed -n 's/^pub const SWITCH: &str = "\(.*\)";$/\1/p' "${CRATE}/libra2-ui/src/orient.rs")"
	built="/mnt/onboard/${machinery}/${subdir}/${switch}"
	if LC_ALL=C grep -q "\"${built}\"" "${CRATE}/libra2-ui/src/conf.rs"; then
		pass "the reader's path is the one prefs.rs and orient.rs build: ${built}"
	else
		fail "the reader writes a different path from prefs.rs's ${built}"
	fi
fi
if [ -f "${CRATE}/libra2-reader/src/app.rs" ]; then
	rd="$(cat "${CRATE}/libra2-reader/src/app.rs")"
	assert_contains "the reader reads LIBRA2_OPEN_FROM" "${rd}" "LIBRA2_OPEN_FROM"
	assert_contains "the mount is checked before the card is written" \
		"${rd}" "sysfs::is_mounted"
	assert_contains "the middle third toggles the bars" "${rd}" "Tap::ToggleBars"
	assert_contains "a turn puts them away" "${rd}" "turn_hides_bars"
	assert_contains "the page reaches the panel as an image" "${rd}" "pages_image.image"
	assert_contains "and the cover and the facts are written on the way in and out" \
		"${rd}" "write_face"
fi
if [ -f "${CRATE}/libra2-ui/src/bands.rs" ]; then
	bd="$(cat "${CRATE}/libra2-ui/src/bands.rs")"
	assert_contains "the origin label is Back to My Books" "${bd}" '"Back to My Books"'
	assert_contains "or Back to Home" "${bd}" '"Back to Home"'
	# THE ONE PLACE STOCK GREYS A CONTROL, drawn as stock draws it.
	assert_contains "the |< end greys on the first two pages" "${bd}" "start_end_is_grey"
	assert_contains "and the frames that prove it are named" "${bd}" "fb-120253"
fi
if [ -f "${CRATE}/libra2-launcher/src/lib.rs" ]; then
	assert_contains "the launcher sets LIBRA2_OPEN_FROM at the launch site" \
		"$(cat "${CRATE}/libra2-launcher/src/lib.rs")" '"LIBRA2_OPEN_FROM"'
	assert_contains "with the two words the contract defines and no others" \
		"$(cat "${CRATE}/libra2-launcher/src/lib.rs")" 'if from == "library" { "library" } else { "home" }'
fi

# ---------------------------------------------------------------------------
heading "round 4: the sleep face's two files"

if [ -f "${CRATE}/libra2-ui/src/readerface.rs" ]; then
	fc="$(cat "${CRATE}/libra2-ui/src/readerface.rs")"
	assert_contains "the cover goes to cover.pgm" "${fc}" 'COVER_FILE: &str = "cover.pgm"'
	assert_contains "the facts to face.conf" "${fc}" 'FACE_FILE: &str = "face.conf"'
	assert_contains "the plate is the sleep face's own 1008" "${fc}" "COVER_W: u32 = 1008"
	assert_contains "by 1520" "${fc}" "COVER_H: u32 = 1520"
	assert_contains "it is a binary PGM" "${fc}" "P5"
	assert_contains "written through a temporary name and a rename" "${fc}" "fs::rename"
	assert_contains "a book with no cover removes a stale one" "${fc}" "remove_file"
	for key in path title author percent; do
		assert_contains "face.conf carries ${key}" "${fc}" "${key}={}"
	done
fi

# ---------------------------------------------------------------------------
heading "the gate, from the other side: what is actually in the binaries"

# NOT nm. Both binaries are stripped by the release profile, so
# `nm --undefined-only` prints nothing and exits 0 on either of them, and an
# assertion built on it would pass by saying nothing at all (round 1 published
# its test binary unstripped for exactly this reason). What survives stripping
# is the string literals, so that is what is asked, in BOTH directions: the
# reader has to carry the engine and the launcher has to carry none of it. A
# check with only the negative half could pass because it was looking at the
# wrong file.
L2="${OUT}/launcher2/libra2-launcher2"
RD="${OUT}/reader/libra2-reader"

if [ ! -f "${RD}" ]; then
	missing "out/reader/libra2-reader is not built (./mainline/build-reader.sh)"
else
	desc="$(file -b "${RD}")"
	assert_contains "the reader is a 32 bit ARM executable" "${desc}" "ELF 32-bit"
	assert_contains "for ARM" "${desc}" "ARM"
	assert_contains "and statically linked" "${desc}" "statically linked"
	assert_not_contains "with no interpreter, so no loader is needed" \
		"${desc}" "interpreter"
	# The positive control.
	if LC_ALL=C grep -a -q "cre_open_file" "${RD}"; then
		pass "and the engine really is in it (cre_open_file's own error text)"
	else
		fail "no engine string in the reader: this is not a binary with crengine in it"
	fi
	size="$(stat -c%s "${RD}")"
	if [ "${size}" -gt 4000000 ]; then
		pass "it weighs ${size} bytes, which is the engine plus this round's Rust"
	else
		fail "the reader is ${size} bytes, which is too small to have an engine in it"
	fi
	if [ -x "${RD}" ]; then
		pass "and it is executable"
	else
		fail "out/reader/libra2-reader is not executable"
	fi
fi

if [ ! -f "${L2}" ]; then
	missing "out/launcher2/libra2-launcher2 is not built (./mainline/build-launcher2.sh)"
else
	# The negative half, and the one the feature exists for.
	for needle in cre_open_file crengine; do
		if LC_ALL=C grep -a -q "${needle}" "${L2}"; then
			fail "the shipped launcher carries ${needle}: the reader feature is not off"
		else
			pass "the shipped launcher carries no ${needle}"
		fi
	done
	undef="$(arm-linux-gnueabihf-nm "${L2}" 2>&1 | LC_ALL=C grep -c "cre_" || true)"
	assert_eq "and nm finds no cre_ symbol in it either" "0" "${undef}"
fi

# The three ways in that a bench can exercise without a panel. It is run under
# qemu-arm-static, the same way round 1 and round 2 run their armv7 binaries,
# and it proves rather more than it looks: the binary starts on the target
# architecture, its argument handling works, and each of its three refusals is
# one sentence and the exit code the contract expects. The paths past this need
# a framebuffer and are the bench's.
if [ ! -f "${RD}" ]; then
	: # already reported above
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	missing "qemu-arm-static is not in this image"
else
	out="$(qemu-arm-static "${RD}" 2>&1)"
	code=$?
	assert_eq "with no book named it exits 2" "2" "${code}"
	assert_contains "and says so in one sentence" "${out}" "no LIBRA2_OPEN"

	out="$(LIBRA2_OPEN=/tmp/libra2-no-such-book.epub qemu-arm-static "${RD}" 2>&1)"
	code=$?
	assert_eq "with a book that has gone it exits 2" "2" "${code}"
	assert_contains "and names the file" "${out}" "libra2-no-such-book.epub"

	BOOK="/build/reader/test/book.epub"
	if [ ! -f "${BOOK}" ]; then
		missing "no test book in the build volume (./mainline/build-crengine.sh)"
	else
		out="$(LIBRA2_OPEN="${BOOK}" LIBRA2_FB=/tmp/libra2-not-a-framebuffer \
			qemu-arm-static "${RD}" 2>&1)"
		code=$?
		assert_eq "with a book and no panel it exits 1" "1" "${code}"
		assert_contains "and says which node it could not open" \
			"${out}" "cannot open the panel"
	fi

	out="$(qemu-arm-static "${RD}" --nonsense 2>&1)"
	code=$?
	assert_eq "an argument it does not take exits 1" "1" "${code}"
	assert_contains "and names the one mode it has" "${out}" "--preview"
fi

# ---------------------------------------------------------------------------
heading "the preview mode, and the geometry table it has to land on"

# READER ROUND 10's ACCEPTANCE, and the reason it can be a test rather than a
# bench note: `--preview` renders a page to a 1264 by 1680 greyscale PNG with
# no panel under it, and `tools/reader-compare.py` measures that PNG the same
# way it measures a stock screenshot. So the numbers below are the harness's
# own measurement of our own render, held against
# `docs/reader/round-4-bars.md`'s geometry table.
#
# Both frames are ours, which is what makes the comparison a MEASUREMENT
# rather than a diff: with A and B the same file every scored measure agrees
# by construction, the report still prints the table, and what is asserted is
# what is in it. The stock frames live in a directory outside this repository
# (`docs/reader/round-10-fonts.md` section 5.3 has the run against them), so a
# test cannot reach them and does not pretend to.

PREVIEW_FONTS="/build/reader/fonts"
PREVIEW_DATA="/build/reader/prefix-target/share/crengine-ng"
PREVIEW_BOOK="/build/reader/test/book.epub"
PREVIEW_WORK="/tmp/libra2-reader-preview-$$"
COMPARE="${REPO}/tools/reader-compare.py"

if [ ! -f "${RD}" ]; then
	: # already reported above
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	missing "qemu-arm-static is not in this image"
elif [ ! -d "${PREVIEW_FONTS}" ] || [ ! -f "${PREVIEW_BOOK}" ] || [ ! -d "${PREVIEW_DATA}" ]; then
	missing "the reading faces, the test book or the engine data are not in the build volume (./mainline/build-crengine.sh)"
else
	rm -rf "${PREVIEW_WORK}"
	mkdir -p "${PREVIEW_WORK}/state"
	# PAGE 14 AND NOT PAGE 6, which is round 56 and not a change of test. The
	# taller box moved the fixture book's pagination by one page (90 to 89), so
	# the page that carries eight lines of prose with an ASCENDER on the first
	# of them - which is what the 256 below is about - is now page 14. Every
	# page of prose in this book still sets eight lines on a 140 px pitch with
	# its last ink at 1304; the ones whose first word has no ascender start at
	# 260, which is the x-height and not the box.
	shot="${PREVIEW_WORK}/page14.png"
	# The state directory is EMPTY on purpose: the numbers below are what a
	# book opens at, and a reader.conf left on a bench would move them.
	if LIBRA2_READER_FONTS="${PREVIEW_FONTS}" \
		LIBRA2_READER_DATA="${PREVIEW_DATA}" \
		LIBRA2_READER_STATE_DIR="${PREVIEW_WORK}/state" \
		qemu-arm-static "${RD}" --preview "${PREVIEW_BOOK}" 14 "${shot}" \
		>"${PREVIEW_WORK}/log.txt" 2>&1; then
		pass "the reader rendered page 14 to a PNG with no panel under it"
	else
		fail "--preview would not run:"
		sed 's/^/          /' "${PREVIEW_WORK}/log.txt" | head -10
	fi
	log="$(cat "${PREVIEW_WORK}/log.txt" 2>/dev/null || true)"
	assert_contains "on the face the six-family tree falls back to" "${log}" "Gelasio at 65 px"
	assert_contains "and the leading stock's pitch needs" "${log}" "leading 169 %"
	assert_contains "and the page box the engine is handed" \
		"${log}" "page box 96,221 to 1172,1465 (kobo)"

	if [ ! -f "${shot}" ]; then
		fail "no PNG was written"
	else
		# The file really is a 1264 by 1680 8-bit greyscale PNG, read with
		# nothing but the standard library, which is also what the harness
		# and every viewer will read it with.
		shape="$(python3 - "${shot}" <<'PNG'
import struct
import sys

with open(sys.argv[1], "rb") as fh:
    data = fh.read()
assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
w, h = struct.unpack(">II", data[16:24])
depth, colour, comp, filt, interlace = data[24:29]
print("%dx%d depth=%d colour=%d interlace=%d" % (w, h, depth, colour, interlace))
PNG
)"
		assert_eq "and it is a 1264 by 1680 greyscale PNG, not interlaced" \
			"1264x1680 depth=8 colour=0 interlace=0" "${shape}"

		if [ ! -f "${COMPARE}" ]; then
			fail "tools/reader-compare.py is not there"
		else
			block="$(python3 "${COMPARE}" --stock "${shot}" --ours "${shot}" 2>&1 |
				sed -n '/== the body block ==/,/== the lines ==/p')"
			# docs/reader/round-4-bars.md section 3: the body box is rows 256
			# to 1344 at x 96 to 1172, and photos.md 4.2 has eight lines on
			# the page at a 140 px pitch. ROUND 56 MOVED THE FOOT TO 1465 AND
			# THE PAGE IS THE SAME EIGHT LINES: 1244 px is eight of 140 with
			# 124 to spare, and a ninth needs 1260. So this block is the
			# regression test for the round's own first claim.
			assert_eq "the first ink row is the table's 256" "256" \
				"$(echo "${block}" | awk '$1=="first" && $2=="ink" { print $4 }')"
			assert_eq "the baseline pitch is the table's 140" "140" \
				"$(echo "${block}" | awk '$1=="baseline" && $2=="pitch" { print $3 }')"
			assert_eq "eight lines on the page, as stock sets" "8" \
				"$(echo "${block}" | awk '$1=="line" && $2=="count" { print $3 }')"
			# ROUND 56: THE FOOT OF THE GRID, which is what pins "the taller
			# box did not add a ninth line". The eighth line's descender is at
			# 1304 and the box now runs to 1465.
			assert_eq "and the eighth line's last ink is 1304" "1304" \
				"$(echo "${block}" | awk '$1=="last" && $2=="ink" { print $4 }')"
			# THE RIGHT INK EXTENT, WITH THE LEFT MARGIN'S OWN TOLERANCE and
			# for the same reason: the box's right edge is 1172 and a
			# justified line's last glyph can ink a few pixels past it on its
			# own side bearing, exactly as the first can start a few pixels
			# inside the left. Pages of this book measure 1171, 1172, 1174 and
			# 1184. Nothing in round 56 touches the horizontal; what changed
			# under this check is which page of the book page 14 is.
			right="$(echo "${block}" | awk '$1=="right" && $2=="ink" { print $4 }')"
			if [ -n "${right}" ] && [ "${right}" -ge 1168 ] && [ "${right}" -le 1186 ]; then
				pass "the right ink extent is ${right}, within a glyph of the table's 1172"
			else
				fail "the right ink extent is '${right}', and the table says 1172"
			fi
			left="$(echo "${block}" | awk '$1=="left" && $2=="margin" { print $3 }')"
			if [ -n "${left}" ] && [ "${left}" -ge 94 ] && [ "${left}" -le 98 ]; then
				pass "the left margin is ${left}, within a side bearing of the table's 96"
			else
				fail "the left margin is '${left}', and the table says 96"
			fi
		fi
	fi

	# ROUND 56'S OWN PAGE: the chapter opener at page 18 of the same fixture,
	# which is where the round is visible rather than argued. Its heading is at
	# rows 303 to 389 and its last line of prose at 1349 to 1413 - BELOW the
	# 1344 the box used to end at, so that line could not be set at all before
	# this round and the page held one fewer. It is inside the new box's own
	# foot at 1465 and it is 9 px from where stock sets the same kind of line
	# on `fb-120330` (1340 to 1406).
	opener="${PREVIEW_WORK}/page18.png"
	if LIBRA2_READER_FONTS="${PREVIEW_FONTS}" \
		LIBRA2_READER_DATA="${PREVIEW_DATA}" \
		LIBRA2_READER_STATE_DIR="${PREVIEW_WORK}/state" \
		qemu-arm-static "${RD}" --preview "${PREVIEW_BOOK}" 18 "${opener}" \
		>"${PREVIEW_WORK}/opener.txt" 2>&1 && [ -f "${opener}" ]; then
		pass "the reader rendered the opener at page 18"
		block="$(python3 "${COMPARE}" --stock "${opener}" --ours "${opener}" 2>&1 |
			sed -n '/== the body block ==/,/== the lines ==/p')"
		last="$(echo "${block}" | awk '$1=="last" && $2=="ink" { print $4 }')"
		assert_eq "its last line of prose ends at 1413" "1413" "${last}"
		if [ -n "${last}" ] && [ "${last}" -gt 1344 ] && [ "${last}" -lt 1465 ]; then
			pass "which is under the old foot at 1344 and inside the new one at 1465"
		else
			fail "the opener's last ink is '${last}', which is not inside 1344 to 1465"
		fi
		assert_eq "and its heading's first ink is 303" "303" \
			"$(echo "${block}" | awk '$1=="first" && $2=="ink" { print $4 }')"
	else
		fail "--preview would not render page 18:"
		sed 's/^/          /' "${PREVIEW_WORK}/opener.txt" 2>/dev/null | head -5
	fi
	rm -rf "${PREVIEW_WORK}"
fi

# ---------------------------------------------------------------------------
heading "round 57: every kind of page, rendered and measured"

# `docs/plans/round-57-page-types-against-stock.md` and
# `docs/reader/round-57-page-types.md`. The eleven kinds of page the round is
# about, nine of them constructs in a book and two of them the reader's own
# chrome. The books the round was judged on are Justin's and are not in this
# repository, so the constructs are in a fixture the build makes:
# `mainline/src/crengine-shim/test/make-book.py --pagetypes`, one chapter each.
#
# EVERY NUMBER BELOW WAS MEASURED OFF THIS RENDER and every one of them is a
# consequence of a declaration the fixture carries or of a rule in the engine's
# own `epub.css`. `libra2-reader/src/pagetypes.rs` is the same table with the reasons
# on it and is walked by `cargo test -p libra2-reader`; this is where the ink
# is.
#
# THE CHAPTERS ARE ADDRESSED BY XPOINTER AND NOT BY PAGE NUMBER. A chapter that
# grew by a line would move every page number after it, and the round's own
# change to in-page footnotes moved one: `/body/DocFragment[N]/body` is the
# chapter itself whatever the pagination does.

PT_WORK="/tmp/libra2-reader-pagetypes-$$"
PT_BOOK="/build/reader/test/book-pagetypes.epub"

# runs_of FILE - one line per ink run in the page box, as
# "top bottom rows left right width darkest".
#
# ROWS 200 TO 1470, which is the page box (221 to 1465) with a margin either
# side and NOT the whole panel: the header band's own caps end at 68 and a
# capital Q in it descends to 73, so a scan from the top would report the
# chrome as a run of the page.
#
# INK HERE IS ANYTHING THAT IS NOT PAPER, at or under 250, and NOT
# tools/reader-compare.py's own 127. That threshold is for a page of body text,
# where the four light levels of the eight are the paper round the letters.
# Half of what this round measures is a RULE a book asked for in a light grey:
# the engine's own bare <hr> is #808080, which lands on level 146, and the
# double rule under a chapter numeral is #bdbec0, which lands on 182. Both are
# paper at 127 and both are the very thing being measured, so the threshold is
# the one that separates ink of any weight from the page.
runs_of() {
	python3 - "$1" <<'PY'
import struct
import sys
import zlib

path = sys.argv[1]
blob = open(path, "rb").read()
pos = 8
w = h = None
idat = []
while pos + 8 <= len(blob):
    ln = struct.unpack(">I", blob[pos:pos + 4])[0]
    tag = blob[pos + 4:pos + 8]
    data = blob[pos + 8:pos + 8 + ln]
    if tag == b"IHDR":
        w, h, depth, colour = struct.unpack(">IIBB", data[:10])
        assert depth == 8 and colour == 0, "the preview writes 8 bit grey"
    elif tag == b"IDAT":
        idat.append(data)
    elif tag == b"IEND":
        break
    pos += 12 + ln
raw = zlib.decompress(b"".join(idat))
rows = []
prev = bytearray(w)
p = 0
for y in range(h):
    ft = raw[p]
    p += 1
    line = bytearray(raw[p:p + w])
    p += w
    if ft == 1:
        for i in range(1, w):
            line[i] = (line[i] + line[i - 1]) & 0xFF
    elif ft == 2:
        for i in range(w):
            line[i] = (line[i] + prev[i]) & 0xFF
    elif ft == 3:
        for i in range(w):
            left = line[i - 1] if i else 0
            line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
    elif ft == 4:
        for i in range(w):
            a = line[i - 1] if i else 0
            b = prev[i]
            c = prev[i - 1] if i else 0
            pp = a + b - c
            pa, pb, pc = abs(pp - a), abs(pp - b), abs(pp - c)
            pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
            line[i] = (line[i] + pr) & 0xFF
    rows.append(line)
    prev = line

TOP, BOT, INK = 200, 1470, 250
run = None
for y in range(TOP, min(BOT, h)):
    xs = [x for x in range(w) if rows[y][x] <= INK]
    if xs:
        lo, hi, dk = min(xs), max(xs), min(rows[y][x] for x in xs)
        if run is None:
            run = [y, y, lo, hi, dk]
        else:
            run[1] = y
            run[2] = min(run[2], lo)
            run[3] = max(run[3], hi)
            run[4] = min(run[4], dk)
    elif run is not None:
        print("%d %d %d %d %d %d %d" % (run[0], run[1], run[1] - run[0] + 1,
                                        run[2], run[3], run[3] - run[2] + 1, run[4]))
        run = None
if run is not None:
    print("%d %d %d %d %d %d %d" % (run[0], run[1], run[1] - run[0] + 1,
                                    run[2], run[3], run[3] - run[2] + 1, run[4]))
PY
}

# field N FIELD - one field of one run, 1 based.
pt_field() { echo "$1" | awk -v n="$2" -v f="$3" 'NR == n { print $f }'; }
pt_runs() { echo "$1" | grep -c . ; }

if [ ! -f "${RD}" ]; then
	: # already reported above
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	missing "qemu-arm-static is not in this image"
elif [ ! -f "${PT_BOOK}" ] || [ ! -d "${PREVIEW_FONTS}" ] || [ ! -d "${PREVIEW_DATA}" ]; then
	missing "the page-types fixture is not in the build volume (./mainline/build-crengine.sh)"
else
	rm -rf "${PT_WORK}"
	mkdir -p "${PT_WORK}/state"
	pt_ok=1
	for n in 1 2 3 4 5 6 7 8 9 10; do
		if ! LIBRA2_READER_FONTS="${PREVIEW_FONTS}" \
			LIBRA2_READER_DATA="${PREVIEW_DATA}" \
			LIBRA2_READER_STATE_DIR="${PT_WORK}/state" \
			qemu-arm-static "${RD}" --preview "${PT_BOOK}" \
			"/body/DocFragment[${n}]/body" "${PT_WORK}/ch${n}.png" \
			>"${PT_WORK}/ch${n}.txt" 2>&1; then
			fail "--preview would not render chapter ${n} of the page-types book:"
			sed 's/^/          /' "${PT_WORK}/ch${n}.txt" | head -5
			pt_ok=0
		fi
	done
	if [ "${pt_ok}" -eq 1 ]; then
		pass "the reader rendered all ten chapters of the page-types book"
	fi

	# --- 1. section breaks and ornaments ---------------------------------
	#
	# Three of them on one page: the book's own hairline (Regime Change's
	# `hr.secbreak`, `border-bottom: 1px solid` with 45 % margins), the
	# engine's bare `<hr>` (`border: 1px solid #808080`, epub.css) and an
	# asterism, which is type and not a rule at all.
	#
	# A CSS PIXEL IS A NINETY SIXTH OF AN INCH (the ruling of 18 September
	# 2026, DEVIATIONS 556): the engine is handed the panel's 300 dpi, so
	# `1px solid` is three rows and the bare rule's two borders are six.
	# Round 57 had handed it 96 and drew one and two, to match two stock
	# captures; those numbers are history, and the widths, which are
	# percentages and ems, did not move.
	r="$(runs_of "${PT_WORK}/ch1.png")"
	assert_eq "the section-break page has seven runs of ink" "7" "$(pt_runs "${r}")"
	assert_eq "the book's own rule is THREE rows deep, a CSS pixel at 300 dpi" "3" "$(pt_field "${r}" 2 3)"
	assert_eq "and a tenth of the column wide, which is its 45 % margins" \
		"108" "$(pt_field "${r}" 2 6)"
	mid="$(( ($(pt_field "${r}" 2 4) + $(pt_field "${r}" 2 5)) / 2 ))"
	if [ "${mid}" -ge 632 ] && [ "${mid}" -le 636 ]; then
		pass "and centred on the column at ${mid}, whose middle is 634"
	else
		fail "the section-break rule is centred on ${mid} and the column's middle is 634"
	fi
	assert_eq "the engine's bare rule is SIX rows, a top border and a bottom of three each" \
		"6" "$(pt_field "${r}" 4 3)"
	assert_eq "and runs the whole column" "1076" "$(pt_field "${r}" 4 6)"
	assert_eq "in the grey epub.css asks for and not in ink" "146" "$(pt_field "${r}" 4 7)"
	amid="$(( ($(pt_field "${r}" 6 4) + $(pt_field "${r}" 6 5)) / 2 ))"
	if [ "${amid}" -ge 632 ] && [ "${amid}" -le 636 ]; then
		pass "the asterism is centred at ${amid} and is type: $(pt_field "${r}" 6 6) px of ink and $(pt_field "${r}" 6 3) rows of it"
	else
		fail "the asterism is centred on ${amid} and the column's middle is 634"
	fi

	# --- 2. block quotes and epigraphs ------------------------------------
	#
	# epub.css gives a blockquote `margin-left: 2em; margin-right: 1em`, so
	# 130 px in from a 96 px margin at 65 px of body; the epigraph is
	# `margin-left: 3em` at `font-size: .9em`, and an em is the ELEMENT'S
	# own, so three of 58.5 is 175 and its ink is smaller than the prose's.
	r="$(runs_of "${PT_WORK}/ch2.png")"
	assert_eq "the block quote page has four runs" "4" "$(pt_runs "${r}")"
	assert_eq "the quote starts two of the body's ems in" "239" "$(pt_field "${r}" 2 4)"
	assert_eq "and the epigraph three of its own smaller ones" "272" "$(pt_field "${r}" 4 4)"
	q="$(pt_field "${r}" 1 3)"
	e="$(pt_field "${r}" 4 3)"
	if [ "${e}" -lt "${q}" ]; then
		pass "the epigraph's ink is ${e} rows to the prose's ${q}, which is the .9em"
	else
		fail "the epigraph's ink is ${e} rows and the prose's is ${q}: it is not smaller"
	fi

	# --- 3. poetry and verse ----------------------------------------------
	#
	# The hanging indent, which is the whole of what a verse needs: the
	# line starts at the poem's own indent and everything it wraps to
	# starts two ems further in, because `text-indent: -2em` is against
	# `margin-left: 2em`.
	r="$(runs_of "${PT_WORK}/ch3.png")"
	assert_eq "the verse page has eight runs" "8" "$(pt_runs "${r}")"
	first="$(pt_field "${r}" 2 4)"
	wrapped="$(pt_field "${r}" 3 4)"
	hang="$(( wrapped - first ))"
	if [ "${hang}" -ge 126 ] && [ "${hang}" -le 132 ]; then
		pass "a wrapped verse line hangs ${hang} px in, which is two ems of 65"
	else
		fail "a wrapped verse line hangs ${hang} px in and two ems of 65 is 130"
	fi

	# --- 4. lists, ordered and unordered, nested --------------------------
	#
	# Two bullets, two numbers, and a nested list inside the third. Every
	# item is one line at the body's own pitch and the nested pair is
	# indented past its parent's marker.
	r="$(runs_of "${PT_WORK}/ch4.png")"
	assert_eq "the list page has seven items" "7" "$(pt_runs "${r}")"
	assert_eq "the top level starts at the list's own 1em indent" \
		"165" "$(pt_field "${r}" 1 4)"
	assert_eq "and the nested list further in again" "313" "$(pt_field "${r}" 6 4)"

	# --- 5. tables ---------------------------------------------------------
	#
	# One block of ink, because the collapsed cell rules join every row to
	# the next. epub.css gives a cell `padding: 3px` and the book gives it
	# `border: 1px solid`, both of which are CSS pixels and so three dots each
	# at 300 dpi since the ruling of 18 September 2026 (DEVIATIONS 556); at
	# one dot a pixel, round 57's rule, the same table was 481 rows and 449
	# wide.
	r="$(runs_of "${PT_WORK}/ch5.png")"
	assert_eq "the table is one run of ink, because its rules are collapsed" \
		"1" "$(pt_runs "${r}")"
	assert_eq "it stands 539 rows deep" "539" "$(pt_field "${r}" 1 3)"
	assert_eq "and 493 px wide" "493" "$(pt_field "${r}" 1 6)"
	tmid="$(( ($(pt_field "${r}" 1 4) + $(pt_field "${r}" 1 5)) / 2 ))"
	if [ "${tmid}" -ge 632 ] && [ "${tmid}" -le 636 ]; then
		pass "centred at ${tmid} by its own auto margins"
	else
		fail "the table is centred on ${tmid} and the column's middle is 634"
	fi
	assert_eq "and it begins nine dots below the box, which is its 3px margin at 300 dpi" \
		"230" "$(pt_field "${r}" 1 1)"

	# --- 6. footnotes and endnotes on the page ----------------------------
	#
	# THE ROUND'S SECOND CHANGE. crengine's own epub.css marks a note block
	# `-cr-hint: footnote-inpage` and DOC_FLAG_ENABLE_FOOTNOTES, whose
	# default is on, drew a hairline and a SECOND copy of the note at the
	# foot of the page carrying its reference. This chapter is the case that
	# shows it: an EPUB 3 `<aside epub:type="footnote">` straight after the
	# paragraph, which is what the specification asks a publisher to write.
	# `crengine_shim.cpp` turns the flag off, so the note is drawn once,
	# where the book put it, and the chapter fits one page instead of two.
	r="$(runs_of "${PT_WORK}/ch6.png")"
	assert_eq "the notes page has six runs and no seventh" "6" "$(pt_runs "${r}")"
	rules="$(echo "${r}" | awk '$3 <= 2 { n++ } END { print n + 0 }')"
	assert_eq "and not one of them is a rule, so there is no in-page footnote" \
		"0" "${rules}"
	# The marker itself: `sup` at 70 % inside a noteref at 80 %, raised by
	# `vertical-align: super`. The line it is on has the same LAST inked row
	# as an ordinary line of prose and its first is six rows higher, which
	# is the superscript standing above the capitals.
	assert_eq "the line carrying a marker is 57 rows of ink" "57" "$(pt_field "${r}" 1 3)"
	assert_eq "against an ordinary line's 51, and the six are the raised marker" \
		"254" "$(pt_field "${r}" 1 1)"

	# --- 7. drop caps ------------------------------------------------------
	#
	# `p.ot::first-letter { font-size: 2.8em }` is Regime Change's own, and
	# NEITHER engine draws it: crengine has no ::first-letter at all, and
	# stock draws none either - `fb-120330` is chapter 1 of that very book
	# and its first paragraph is one plain line. So the test is that the
	# first line is no taller than the second and starts at the margin,
	# because `.ot` also turns the text indent off.
	r="$(runs_of "${PT_WORK}/ch7.png")"
	assert_eq "the drop cap page has two lines" "2" "$(pt_runs "${r}")"
	assert_eq "the first is no taller than the second" \
		"$(pt_field "${r}" 2 3)" "$(pt_field "${r}" 1 3)"
	assert_eq "and starts at the margin, because .ot has no text indent" \
		"95" "$(pt_field "${r}" 1 4)"
	assert_eq "where the paragraph under it is indented" "172" "$(pt_field "${r}" 2 4)"

	# --- 8. images inside text --------------------------------------------
	#
	# The fixture's small picture is 240 by 160 and carries no CSS size, so
	# it is drawn at its own pixel size and centred. AT 300 DPI IT WAS DRAWN
	# AT 750 BY 500: `scaleForRenderDPI` scales an image's native size by
	# exactly the number it scales a border width by, which is what makes
	# this the same change as the rule above.
	r="$(runs_of "${PT_WORK}/ch8.png")"
	assert_eq "the figure page has four runs" "4" "$(pt_runs "${r}")"
	assert_eq "the picture is drawn at its own 160 rows" "160" "$(pt_field "${r}" 2 3)"
	assert_eq "and its own 240 columns" "240" "$(pt_field "${r}" 2 6)"
	imid="$(( ($(pt_field "${r}" 2 4) + $(pt_field "${r}" 2 5)) / 2 ))"
	if [ "${imid}" -ge 632 ] && [ "${imid}" -le 636 ]; then
		pass "centred at ${imid} by the figure's own text-align"
	else
		fail "the picture is centred on ${imid} and the column's middle is 634"
	fi
	cap="$(pt_field "${r}" 3 3)"
	if [ "${cap}" -lt 51 ]; then
		pass "and the caption is ${cap} rows of ink, under a body line's 51"
	else
		fail "the caption is ${cap} rows and a body line is 51: it is not smaller"
	fi

	# --- 9. headings of every level ---------------------------------------
	#
	# epub.css: h1 150 %, h2 140 %, h3 130 %, h4 120 %, h5 110 %, h6 100 %,
	# each with `margin-top: .7em; margin-bottom: .5em` in ITS OWN em. So
	# the six get smaller and the paper round them gets smaller with them,
	# and that is what these two walks assert rather than six literals.
	nine="$(runs_of "${PT_WORK}/ch9.png")"
	ten="$(runs_of "${PT_WORK}/ch10.png")"
	assert_eq "three headings and three lines of prose on the first page" \
		"6" "$(pt_runs "${nine}")"
	assert_eq "and three of each on the second" "6" "$(pt_runs "${ten}")"
	heights="$(
		for n in 1 3 5; do pt_field "${nine}" "${n}" 3; done
		for n in 1 3 5; do pt_field "${ten}" "${n}" 3; done
	)"
	assert_eq "the six levels' ink heights, h1 down to h6" \
		"$(printf '96\n89\n83\n76\n69\n63\n')" "${heights}"
	gaps="$(
		for n in 1 3 5; do
			echo "$(( $(pt_field "${nine}" $((n + 1)) 1) - $(pt_field "${nine}" "${n}" 2) ))"
		done
		for n in 1 3 5; do
			echo "$(( $(pt_field "${ten}" $((n + 1)) 1) - $(pt_field "${ten}" "${n}" 2) ))"
		done
	)"
	falling=1
	prev=999
	for gp in ${gaps}; do
		[ "${gp}" -lt "${prev}" ] || falling=0
		prev="${gp}"
	done
	if [ "${falling}" -eq 1 ]; then
		pass "and the paper under each heading falls with it: $(echo "${gaps}" | tr '\n' ' ')"
	else
		fail "the space under the headings does not fall with the level: $(echo "${gaps}" | tr '\n' ' ')"
	fi

	rm -rf "${PT_WORK}"
fi

# ---------------------------------------------------------------------------
heading "round 57: the two bands and dark mode, which need no book of their own"

# Items 10 and 11 of the brief. Both are the reader's own frame rather than a
# construct in a book, and both are measured on the SAME page - round 10's
# fixture at page 14 - so that what moves is only the setting.

PT_WORK="/tmp/libra2-reader-chrome-$$"

if [ ! -f "${RD}" ]; then
	: # already reported above
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	missing "qemu-arm-static is not in this image"
elif [ ! -f "${PREVIEW_BOOK}" ] || [ ! -d "${PREVIEW_FONTS}" ] || [ ! -d "${PREVIEW_DATA}" ]; then
	missing "the reading faces, the test book or the engine data are not in the build volume"
else
	rm -rf "${PT_WORK}"
	mkdir -p "${PT_WORK}/plain" "${PT_WORK}/adobe" "${PT_WORK}/dark"
	printf 'adobe-pages=on\n' >"${PT_WORK}/adobe/reader.conf"
	printf 'dark=on\n' >"${PT_WORK}/dark/reader.conf"
	for which in plain adobe dark; do
		LIBRA2_READER_FONTS="${PREVIEW_FONTS}" \
			LIBRA2_READER_DATA="${PREVIEW_DATA}" \
			LIBRA2_READER_STATE_DIR="${PT_WORK}/${which}" \
			qemu-arm-static "${RD}" --preview "${PREVIEW_BOOK}" 14 \
			"${PT_WORK}/${which}.png" >"${PT_WORK}/${which}.txt" 2>&1 || true
	done

	# THE PAGE LIST REACHES THE PREVIEW, which is round 57's own change to it:
	# `Show Adobe EPUB page numbers` counts the book's own page list, and until
	# this round --preview never read one, so the setting could not be measured
	# at all.
	assert_contains "the preview reads the book's page list" \
		"$(cat "${PT_WORK}/adobe.txt" 2>/dev/null)" "4 entr(ies) in the page list"
	assert_contains "and says the box is ticked" \
		"$(cat "${PT_WORK}/adobe.txt" 2>/dev/null)" "Adobe page numbers on"
	assert_contains "and that it is not, on the same page with the same book" \
		"$(cat "${PT_WORK}/plain.txt" 2>/dev/null)" "Adobe page numbers off"
	assert_contains "the preview says which page box it drew in" \
		"$(cat "${PT_WORK}/plain.txt" 2>/dev/null)" "page box 96,221 to 1172,1465 (kobo)"
	assert_contains "and that dark mode was off" \
		"$(cat "${PT_WORK}/plain.txt" 2>/dev/null)" "dark off"
	assert_contains "and on, when reader.conf says so" \
		"$(cat "${PT_WORK}/dark.txt" 2>/dev/null)" "dark on"

	if [ ! -f "${PT_WORK}/plain.png" ] || [ ! -f "${PT_WORK}/adobe.png" ] ||
		[ ! -f "${PT_WORK}/dark.png" ]; then
		fail "one of the three previews was not written"
	else
		chrome="$(python3 - "${PT_WORK}/plain.png" "${PT_WORK}/adobe.png" \
			"${PT_WORK}/dark.png" <<'PY'
import struct
import sys
import zlib


def grey(path):
    blob = open(path, "rb").read()
    pos, w, h, idat = 8, None, None, []
    while pos + 8 <= len(blob):
        ln = struct.unpack(">I", blob[pos:pos + 4])[0]
        tag = blob[pos + 4:pos + 8]
        data = blob[pos + 8:pos + 8 + ln]
        if tag == b"IHDR":
            w, h = struct.unpack(">II", data[:8])
        elif tag == b"IDAT":
            idat.append(data)
        elif tag == b"IEND":
            break
        pos += 12 + ln
    raw = zlib.decompress(b"".join(idat))
    rows, prev, p = [], bytearray(w), 0
    for _ in range(h):
        ft = raw[p]
        p += 1
        line = bytearray(raw[p:p + w])
        p += w
        if ft == 1:
            for i in range(1, w):
                line[i] = (line[i] + line[i - 1]) & 0xFF
        elif ft == 2:
            for i in range(w):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif ft == 3:
            for i in range(w):
                left = line[i - 1] if i else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif ft == 4:
            for i in range(w):
                a = line[i - 1] if i else 0
                b = prev[i]
                c = prev[i - 1] if i else 0
                pp = a + b - c
                pa, pb, pc = abs(pp - a), abs(pp - b), abs(pp - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 0xFF
        rows.append(line)
        prev = line
    return w, h, rows


def band(rows, w, y0, y1):
    xs = [x for x in range(w) if any(rows[y][x] <= 127 for y in range(y0, y1))]
    return (min(xs), max(xs)) if xs else (0, 0)


w, h, plain = grey(sys.argv[1])
_, _, adobe = grey(sys.argv[2])
_, _, dark = grey(sys.argv[3])

pl, pr = band(plain, w, 1600, 1645)
al, ar = band(adobe, w, 1600, 1645)
print("footer-plain %d %d" % (pl, pr))
print("footer-adobe %d %d" % (al, ar))
hl, hr = band(plain, w, 40, 80)
hal, har = band(adobe, w, 40, 80)
print("header-same %s" % ("yes" if (hl, hr) == (hal, har) else "no"))

off = 0
worst = 0
for y in range(h):
    a, b = plain[y], dark[y]
    for x in range(w):
        d = abs((255 - a[x]) - b[x])
        if d:
            off += 1
            if d > worst:
                worst = d
print("dark-worst %d" % worst)
print("dark-off %d of %d" % (off, w * h))
PY
)"
		fp="$(echo "${chrome}" | awk '$1 == "footer-plain" { print $2 "-" $3 }')"
		fa="$(echo "${chrome}" | awk '$1 == "footer-adobe" { print $2 "-" $3 }')"
		assert_eq "with the box clear the footer's ink runs 409 to 856" "409-856" "${fp}"
		assert_eq "and with it ticked the fraction is the printed edition's" \
			"426-840" "${fa}"
		assert_eq "the header does not move, because it counts the CHAPTER" \
			"yes" "$(echo "${chrome}" | awk '$1 == "header-same" { print $2 }')"
		worst="$(echo "${chrome}" | awk '$1 == "dark-worst" { print $2 }')"
		# DARK MODE IS THE COMPLEMENT OF THE SAME PAGE, and it is measured
		# rather than asserted: libra2-reader/src/dark.rs complements the RGB565
		# word, which is exact on every one of the 256 levels, and the two
		# pixels of slack here are the trip back out to 8 bit grey through
		# a five and six bit field. The panel's own sixteen levels are
		# seventeen apart, so nothing here is visible on the glass.
		if [ -n "${worst}" ] && [ "${worst}" -le 2 ]; then
			pass "the dark page is the light page's complement to within ${worst} level(s)"
		else
			fail "the dark page is ${worst} levels off the light page's complement"
		fi
		echo "${chrome}" | grep '^dark-off' | sed 's/^/          /'
	fi
	rm -rf "${PT_WORK}"
fi

# ---------------------------------------------------------------------------
heading "the p1 build installs it, or says it did not"

assert_file "the p1 builder exists" "${BUILDER}"
if [ -f "${BUILDER}" ]; then
	b="$(cat "${BUILDER}")"
	assert_contains "it looks for the reader where build-reader.sh puts it" \
		"${b}" "/out/reader/libra2-reader"
	assert_contains "it skips the app when the binary is absent" \
		"${b}" "app SKIPPED"
	assert_contains "and names the two commands that would produce it" \
		"${b}" "./mainline/build-reader.sh"
	assert_contains "it installs the engine's own data directory" \
		"${b}" "/usr/share/crengine-ng"
	assert_contains "with only the hyphenation the image can be set to" \
		"${b}" 'READER_HYPH_LANGS="en-gb en-us"'
	assert_contains "and the manifest records which it was" "${b}" "# Reader: BUNDLED"
	assert_contains "or that it was not" "${b}" "# Reader: NOT bundled"
fi

# ---------------------------------------------------------------------------
heading "the probe measures the new reader with the same instrument"

assert_file "tools/page-turn-probe.sh exists" "${PROBE}"
if [ -f "${PROBE}" ]; then
	probe="$(cat "${PROBE}")"
	assert_contains "it takes --app" "${probe}" "--app"
	assert_contains "and knows both readers" "${probe}" "koreader | reader"
	assert_contains "it starts ours with the contract's own variable" \
		"${probe}" "LIBRA2_OPEN=\"\${book}\""
	assert_contains "it arms the trace before the book opens" \
		"${probe}" "step 4: arm the trace"
	assert_contains "and prints open to first frame" "${probe}" "open to first frame"
	assert_contains "and writes it into the capture" "${probe}" "open-to-first-frame"
	assert_contains "the twelve turns are still twelve turns" "${probe}" "turns=12"
fi

# ---------------------------------------------------------------------------
heading "the image, where there is one"

img="${OUT}/p1-mainline.ext4"
manifest="${OUT}/p1-manifest.txt"
if [ ! -f "${img}" ] || [ ! -f "${manifest}" ]; then
	missing "out/p1-mainline.ext4 is not on this machine (./mainline/mkp1.sh on the Mac)"
elif ! command -v debugfs >/dev/null 2>&1; then
	missing "no debugfs in this image, so nothing can be read out of the ext4"
elif ! LC_ALL=C grep -q "^# Reader: BUNDLED" "${manifest}"; then
	if LC_ALL=C grep -q "^# Reader: " "${manifest}"; then
		skip "this image was built without out/reader (the manifest agrees; build the reader and rebuild)"
	else
		missing "this image predates reader round 3 (rebuild with ./mainline/mkp1.sh)"
	fi
else
	# debugfs is not trusted through its exit status: e2fsprogs 1.47 exits 0
	# even when it prints "File not found", so the check demands the
	# positive signal, which is a real stat printing "Inode:".
	img_has() {
		case "$(debugfs -R "stat $1" "${img}" 2>/dev/null)" in
		*"Inode:"*) return 0 ;;
		*) return 1 ;;
		esac
	}
	for path in /apps/reader/app.conf /apps/reader/libra2-reader-launch.sh \
		/apps/reader/libra2-reader \
		/usr/share/crengine-ng/epub.css \
		/usr/share/crengine-ng/hyph/hyph-en-gb.pattern \
		/usr/share/crengine-ng/hyph/hyph-en-us.pattern; do
		if img_has "${path}"; then
			pass "image contains ${path}"
		else
			fail "manifest says the reader is bundled but the image lacks ${path}"
		fi
	done
	# The size decision, asserted rather than remembered: the other
	# twenty-six pattern files are 4.6 MB the image does not carry, and the
	# only thing keeping them out is one list in the builder.
	if img_has /usr/share/crengine-ng/hyph/hyph-hu.pattern; then
		fail "the image carries the Hungarian hyphenation patterns: READER_HYPH_LANGS is not being honoured, and that is 1.8 MB of p1"
	else
		pass "and none of the languages this image cannot be set to"
	fi
fi

# ---------------------------------------------------------------------------
heading "the docs, and the house style over everything this round added"

assert_file "docs/reader/round-3-page-on-glass.md exists" "${DOC}"
if [ -f "${DOC}" ]; then
	doc="$(cat "${DOC}")"
	assert_contains "it names the cargo feature" "${doc}" "required-features"
	assert_contains "and the tap zones" "${doc}" "third"
	assert_contains "and the flash cadence" "${doc}" "Every sixth turn"
	assert_contains "and the font it chose" "${doc}" "Noto Serif"
	assert_contains "and what the binary weighs" "${doc}" "stripped"
	assert_contains "and the open question about which app opens an EPUB" \
		"${doc}" "scan order"
fi

assert_file "docs/reader/round-4-bars.md exists" "${DOC4}"
if [ -f "${DOC4}" ]; then
	doc4="$(cat "${DOC4}")"
	# The needle is short because the sentence is folded at 79 columns like
	# every other line in these pages.
	assert_contains "it says nothing has been on a device" "${doc4}" "HAS BEEN ON A"
	assert_contains "it carries the geometry table" "${doc4}" "## 3. The geometry table"
	assert_contains "and the list of what had to be guessed" \
		"${doc4}" "## 4. Every number that had to be guessed"
	assert_contains "the pixel proof's own number" "${doc4}" "1170688 of 1170688"
	assert_contains "the tolerance the comparison is made at" "${doc4}" "tolerance of **30 px**"
	assert_contains "the one band that differs, and why" "${doc4}" "caught PRESSED"
	assert_contains "and what the binary weighs" "${doc4}" "16,215,948"
fi

assert_file "docs/reader/round-5-aa.md exists" "${DOC5}"
if [ -f "${DOC5}" ]; then
	doc5="$(cat "${DOC5}")"
	assert_contains "it says nothing has been on a device" "${doc5}" "HAS BEEN ON A"
	assert_contains "it carries the override policy as a table" \
		"${doc5}" "## 2. The override policy"
	assert_contains "and the precedence in one sentence" \
		"${doc5}" "A per-book value wins"
	assert_contains "and the two numbers the frames settled" \
		"${doc5}" "## 5. The two numbers the panel settled"
	assert_contains "and the mapping from step to engine value" \
		"${doc5}" "## 6. The mappings, end to end"
	assert_contains "and the list of what had to be guessed" \
		"${doc5}" "## 11. Every number that had to be guessed"
	# THE GAP THIS ROUND LEAVES, named where the next round will look.
	assert_contains "and the one thing a chosen face does not do" \
		"${doc5}" "A CHOSEN FACE DOES NOT OVERRIDE A BOOK"

assert_file "docs/reader/round-6-sheets.md exists" "${DOC6}"
if [ -f "${DOC6}" ]; then
	d6="$(cat "${DOC6}")"
	assert_contains "it says nothing has been on a device" "${d6}" "NOTHING HERE HAS"
	assert_contains "it carries the carry-over from DEVIATIONS 410" \
		"${d6}" "The carry-over, which is the round's first act"
	assert_contains "and the mechanism the fix rests on" "${d6}" "higher_importance = true"
	assert_contains "and the three renders that prove it on pixels" \
		"${d6}" "18 of 18"
	assert_contains "it carries the geometry of all three sheets" \
		"${d6}" "The dialog, and the geometry of all three sheets"
	assert_contains "the annotations record, one line long" \
		"${d6}" "kind <TAB> start <TAB> end <TAB> created <TAB> passage <TAB> note"
	assert_contains "the search call and why it runs on this thread" \
		"${d6}" "a second owner of one engine"
	assert_contains "the StarDict collation" "${d6}" "g_ascii_strcasecmp"
	assert_contains "and that stock's own stemming is not known" \
		"${d6}" "What stock does here is NOT known"
	assert_contains "the list of what had to be guessed" \
		"${d6}" "Every number that had to be guessed"
	assert_contains "the one band that differs, and why" \
		"${d6}" "stock's three web controls"
	assert_contains "and what the binary weighs" "${d6}" "19,046,284 bytes"
fi

assert_file "docs/reader/round-7-annotations.md exists" "${DOC7}"
if [ -f "${DOC7}" ]; then
	d7doc="$(cat "${DOC7}")"
	assert_contains "it says nothing has been on a device" "${d7doc}" "NOTHING HERE HAS"
	assert_contains "it carries the three engine calls" \
		"${d7doc}" "The three engine calls, and the one coordinate system"
	assert_contains "and the point the C test found rather than typed" \
		"${d7doc}" "select-covers-the-point: yes"
	assert_contains "the round's one structural decision" \
		"${d7doc}" "The marks are pixels of the page"
	assert_contains "the selection's own arithmetic" \
		"${d7doc}" "The selection is exactly"
	assert_contains "the wash's, and that it is a multiply" \
		"${d7doc}" "The wash is a MULTIPLY"
	assert_contains "the geometry table" "${d7doc}" "The geometry, measured"
	assert_contains "the notch's own rule" "${d7doc}" "notch points at the FINGER"
	assert_contains "the bold serif and where it came from" \
		"${d7doc}" "the same Noto"
	assert_contains "the list of what had to be guessed" \
		"${d7doc}" "Every number that had to be guessed"
	assert_contains "and what the binary weighs" "${d7doc}" "21,827,468"
fi
	assert_contains "and what the binary weighs" "${doc5}" "17,653,644"
fi

# ---------------------------------------------------------------------------
heading "reader round 8: Reading settings, Dark Mode, the record and the two sheets"

DOC8="${REPO}/docs/reader/round-8-settings.md"
SETTINGS="${CRATE}/libra2-ui/src/settings.rs"
SPEED="${CRATE}/libra2-ui/src/speed.rs"
DARK="${CRATE}/libra2-reader/src/dark.rs"
DETAILS="${CRATE}/libra2-reader/src/details.rs"

for f in "${SETTINGS}" "${SPEED}" "${DARK}" "${DETAILS}"; do
	assert_file "${f#"${REPO}"/} is there" "${f}"
done

# THE ROWS ARE ONE LIST. settings.rs names them, geom.rs places them, conf.rs
# holds them and the .slint draws what it is handed. What must not happen is a
# row that exists in one of the four and not in the others, so every row's own
# key is looked for in the file it is written to.
if [ -f "${SETTINGS}" ] && [ -f "${CRATE}/libra2-ui/src/conf.rs" ]; then
	set8="$(cat "${SETTINGS}")"
	conf8="$(cat "${CRATE}/libra2-ui/src/conf.rs")"
	for key in header footer progress buttons refresh rotate adobe-pages dark layout \
		pinch edge-brightness turn-by; do
		assert_contains "settings.rs names the ${key} row" "${set8}" "\"${key}\""
		assert_contains "and reader.conf writes it" "${conf8}" "${key}="
	done
	# ROUND 6 DEALT THE FOUR BANDS OUT DIFFERENTLY (DEVIATIONS 546), so the
	# counts moved with them: page one carries READING PROGRESS and PAGE
	# APPEARANCE, which is seven rows, and page two ONSCREEN CONTROLS and
	# BUTTON CONTROLS, which is five. No row was added or removed and the
	# order inside each band is stock's.
	assert_contains "page 1 is its two bands' seven rows" "${set8}" "pub const PAGE_1: [Row; 7]"
	assert_contains "and page 2 its own five" "${set8}" "pub const PAGE_2: [Row; 5]"
	assert_contains "the footer menu is fb-120817 word for word" \
		"${set8}" "Time remaining in {subject}"
	assert_contains "the note under the progress row is stock's own" \
		"${set8}" "some books will not be able to display chapter progress"
	assert_contains "and the two lines above the drawings are too" \
		"${set8}" "Choose where you prefer to tap your screen"
	assert_contains "a book with no page list says so rather than offering a dead box" \
		"${set8}" "NO_PAGE_LIST"
fi

# THE GEOMETRY IS MEASURED and the frames it came from are named beside it.
if [ -f "${CRATE}/libra2-ui/src/geom.rs" ]; then
	g8="$(cat "${CRATE}/libra2-ui/src/geom.rs")"
	assert_contains "the settings rows run x 100 to 1155" "${g8}" "pub const SET_ROW_RIGHT: usize = 1155;"
	assert_contains "page 1's three rows are at their measured tops" \
		"${g8}" "SET_P1_ROW_TOP: [usize; 3] = [319, 420, 522]"
	# ROUND 6 MOVED THE BANDS AND THIS ASSERTION WITH THEM. `SET_P2_ROW_TOP`
	# was the four PAGE APPEARANCE rows at their absolutes on page two; the
	# band is at the foot of page one now (DEVIATIONS 546), so what is
	# measured is the four rows DOWN FROM THEIR OWN BAND'S TOP, which is the
	# same four numbers less the 272 the frame drew the band at.
	assert_contains "and the four rows of the band under it, from their own band's top" \
		"${g8}" "SET_BAND_ROW_OFF: [usize; 4] = [47, 148, 250, 352]"
	assert_contains "the four drawings are 150 by 200 on a 264 px pitch" \
		"${g8}" "pub const SET_CELL_PITCH: usize = 264;"
	assert_contains "the two-cell control keeps stock's own uneven split" \
		"${g8}" "pub const SET_SEG_SPLIT: usize = 497;"
	assert_contains "the chooser menu is the frame's own box" \
		"${g8}" "pub const SET_MENU_W: usize = 511;"
	assert_contains "and its rows are 91 px" "${g8}" "pub const SET_MENU_ROW_H: usize = 91;"
	assert_contains "the overflow menu is the rotate menu's own box" \
		"${g8}" "pub const MORE_MENU_W: usize = ROTATE_MENU_W;"
	assert_contains "the details sheet's cover box is measured" \
		"${g8}" "pub const DET_COVER_W: usize = 285;"
	assert_contains "and its body's 45 px line pitch" "${g8}" "pub const DET_LINE_H: usize = 45;"
	assert_contains "the statistics sheet says it is designed and not measured" \
		"${g8}" "DESIGNED AND NOT MEASURED"
	assert_contains "and the settings scroll says stock draws no chevron on it" \
		"${g8}" "STOCK DRAWS NO CHEVRONS HERE"
fi

# DARK MODE IS TWO THINGS: a complement of the composited frame, and the two
# eclipse waveforms. Neither is in the scene and neither is in the kernel.
if [ -f "${DARK}" ]; then
	d8="$(cat "${DARK}")"
	assert_contains "the inversion is the frame and not the scene" \
		"${d8}" "Why the inversion happens to the FRAME and not to the page"
	assert_contains "and it is exactly a complement" "${d8}" "pub fn invert_word(w: u16) -> u16 {"
	assert_contains "the union exists because two rects can overlap" "${d8}" "pub fn union("
	assert_contains "and Dark Mode caps the cadence at two turns" \
		"${d8}" "pub const DARK_FLASH_EVERY: u32 = 2;"
fi
if [ -f "${CRATE}/libra2-ui/src/refresh.rs" ]; then
	r8="$(cat "${CRATE}/libra2-ui/src/refresh.rs")"
	assert_contains "the platform adapter carries GCK16 at the vendor's own 9" \
		"$(cat "${CRATE}/inkhub-platform-linux/src/mxcfb.rs")" "pub const WAVEFORM_MODE_GCK16: u32 = 9;"
	assert_contains "and GLKW16 at 10" "$(cat "${CRATE}/inkhub-platform-linux/src/mxcfb.rs")" "pub const WAVEFORM_MODE_GLKW16: u32 = 10;"
	assert_contains "an inverted update swaps both" "${r8}" "pub fn inverted(self) -> Refresh {"
	assert_contains "and the file says what the kernel does with them today" \
		"${r8}" "epdc_sanitize_waveform"
fi

# THE READING RECORD, and the two things about it that matter: it is bounded,
# and it refuses to divide by too little.
if [ -f "${SPEED}" ]; then
	s8="$(cat "${SPEED}")"
	assert_contains "a gap between two turns is capped" \
		"${s8}" "pub const GAP_CAP_SECONDS: u64 = 300;"
	assert_contains "and a record too short to divide by answers None" \
		"${s8}" "pub fn minutes_for(&self, pages_left: u64) -> Option<u64> {"
	assert_contains "a book's own record wins over the device's" "${s8}" "pub fn over<'a>("
	assert_contains "and the words the band says are ours" "${s8}" "pub fn remaining(minutes: u64)"
fi
if [ -f "${CRATE}/libra2-ui/src/store.rs" ]; then
	st8="$(cat "${CRATE}/libra2-ui/src/store.rs")"
	assert_contains "the record is the fourth sidecar" "${st8}" "THE FOURTH SIDECAR"
	assert_contains "named after the same digest" "${st8}" '{}.read'
fi

# THE DETAILS SHEET: what it can fill and what it cannot.
if [ -f "${DETAILS}" ]; then
	dt8="$(cat "${DETAILS}")"
	assert_contains "the two tabs are fb-113900's own" "${dt8}" 'Tab::Synopsis => "Synopsis"'
	assert_contains "the ISBN row is a stated gap and not an omission" \
		"${dt8}" "ISBN is not here and that is a gap"
	assert_contains "the wrap is counted in characters and says so" \
		"${dt8}" "the wrap is counted in CHARACTERS"
	assert_contains "and the markup a description carries is stripped here" \
		"${dt8}" "pub fn strip_markup(src: &str) -> String {"
fi

# THE FIXTURE grew the four frames this round is compared against.
if [ -f "${TAB}" ]; then
	t8="$(cat "${TAB}")"
	for frame in fb-120604 fb-120625 fb-120817 fb-113900; do
		assert_contains "${TAB##*/} carries ${frame}" "${t8}" "panel ${frame} "
	done
fi

# THE SCENE draws what it is handed and nothing else: the settings rows arrive
# placed, which is the one place in this file that is not a literal.
if [ -f "${UI}" ]; then
	u8="$(cat "${UI}")"
	assert_contains "the rows carry their own geometry" "${u8}" "export struct SetRow {"
	assert_contains "and the file says why that one does" "${u8}" "IT CARRIES ITS OWN GEOMETRY"
	assert_contains "the four drawings are one component" "${u8}" "component SetCell inherits Rectangle {"
	assert_contains "the checkbox is not greyed when it is off" \
		"${u8}" "NOT GREYED AND NOT FILLED WHEN IT IS OFF"
	assert_contains "and Dark Mode draws nothing here" "${u8}" "Dark Mode, which this file draws nothing for"
fi

# THE DOCS PAGE.
assert_file "docs/reader/round-8-settings.md is there" "${DOC8}"
if [ -f "${DOC8}" ]; then
	d8doc="$(cat "${DOC8}")"
	assert_contains "it says nothing has been on a device" \
		"${d8doc}" "NOTHING HERE HAS BEEN ON A DEVICE"
	assert_contains "the two frames the pages come from" "${d8doc}" "fb-120604"
	assert_contains "and the one the menu comes from" "${d8doc}" "fb-120817"
	assert_contains "what Dark Mode does to the waveform" "${d8doc}" "GCK16"
	assert_contains "and what the kernel does with it today" "${d8doc}" "sanitise"
	assert_contains "the reading record's own bound" "${d8doc}" "five minutes"
	assert_contains "the list of what had to be guessed" \
		"${d8doc}" "Every number that had to be guessed"
	assert_contains "and what the binary weighs" "${d8doc}" "23,9"
fi

# ---------------------------------------------------------------------------
heading "round 9: the reader stays resident, and sleep inside it is honest"

DOC9="${REPO}/docs/reader/round-9-residency.md"
PANEL="${CRATE}/libra2-ui/src/panel.rs"
HOLD="${CRATE}/libra2-ui/src/hold.rs"
STORE="${CRATE}/libra2-ui/src/store.rs"
INPUT="${CRATE}/inkhub-platform-linux/src/input.rs"
APPSRS="${CRATE}/libra2-ui/src/apps.rs"
MAIN="${CRATE}/libra2-launcher/src/lib.rs"
RDR="${CRATE}/libra2-reader/src/app.rs"

# THE MANIFEST'S CLAIM. The launcher will not signal an app that has not made
# it, because the default disposition of both signals is to kill the process.
if [ -f "${APP}/app.conf" ]; then
	assert_contains "the reader's manifest asks to stay resident" \
		"$(cat "${APP}/app.conf")" "resident=yes"
fi
if [ -f "${APPSRS}" ]; then
	appsrs="$(cat "${APPSRS}")"
	assert_contains "and the launcher parses the key" "${appsrs}" '"resident" =>'
	assert_contains "with a value that is neither word reported" \
		"${appsrs}" "is not yes or no"
	assert_contains "and the built-in Terminal can never be one" \
		"${appsrs}" "Residency is about a CHILD that holds the panel"
fi

# THE POLICY LIVES WHERE IT CAN BE TESTED. panel.rs is the module that exists
# so the hand-over can be checked off the device, and the residency wait is
# there for the same reason rather than inlined in the launch site.
if [ -f "${PANEL}" ]; then
	panel="$(cat "${PANEL}")"
	assert_contains "the residency wait is in panel.rs" "${panel}" "pub fn in_front"
	assert_contains "with the poll it looks on" "${panel}" "pub const RESIDENT_POLL"
	assert_contains "the bound on a park nobody answers" "${panel}" "pub const PARK_TRIES"
	assert_contains "and the memory floor" "${panel}" "pub const MEMORY_FLOOR_KB"
	# The memory reserve and its measured derivation stay together.
	assert_contains "which reserves the measured 128 MiB budget" \
		"${panel}" "pub const MEMORY_FLOOR_KB: u64 = 128 * 1024;"
	assert_contains "and records the measured worst case" \
		"${panel}" "119,023 KiB"
	assert_contains "MemAvailable is what it is measured against" \
		"${panel}" "MemAvailable"
	assert_contains "and a device that cannot be measured is not assumed to be fine" \
		"${panel}" "there is no number to hold a resident app against"
	assert_contains "the release word is the reason" "${panel}" "pub enum Release"
	assert_contains "and a word this build does not know still frees the panel" \
		"${panel}" "Taking the panel and treating it as back"
fi

# THE LAUNCHER'S HALF.
if [ -f "${MAIN}" ]; then
	main="$(cat "${MAIN}")"
	assert_contains "one resident at most, and a second start takes the first down" \
		"${main}" "another app was started, and one resident is the bound"
	assert_contains "the launcher holds the Child so it can reap it" \
		"${main}" "struct Resident"
	assert_contains "and it writes LIBRA2_OPEN refreshed before it signals" \
		"${main}" "fn publish_open"
	assert_contains "a stale panel file is cleared before every start" \
		"${main}" "A STALE PANEL FILE GOES BEFORE"
	assert_contains "a non-resident app is run exactly as it always was" \
		"${main}" "A NON-RESIDENT APP IS RUN EXACTLY AS IT ALWAYS WAS"
	assert_contains "the floor is measured on a parked app and not one in front" \
		"${main}" "measured on a PARKED app and never on"
	assert_contains "and the sleep the reader asked for is pm's to do" \
		"${main}" "power::PM"
	# THE CARD IS THE COST A RESUME MUST NOT PAY: handover::SETTLE is half a
	# second, and a resume is two opens and a paint.
	assert_contains "a resume draws no hand-over card" \
		"${main}" "EXCEPT ON A RESUME, and that exception is the round"
fi

# THE READER'S HALF: the hook, and the two files.
assert_file "libra2-ui/src/hold.rs is there" "${HOLD}"
if [ -f "${HOLD}" ]; then
	hold="$(cat "${HOLD}")"
	assert_contains "it names the daemon's own hook file" "${hold}" "libra2-nosuspend"
	assert_contains "and takes /run or /var/run the way everything else does" \
		"${hold}" "/var/run"
	assert_contains "a hook somebody else holds is left alone" \
		"${hold}" "already holding sleep off"
	# `self.inner.ours()` since the platform SDK extraction moved the hook
	# behind inkhub-platform; the property is the same one.
	assert_contains "and is not removed on the way out" \
		"${hold}" "if !self.inner.ours()"
	assert_contains "the panel file is written after the framebuffer is closed" \
		"${hold}" "is about to be"
	assert_contains "the launcher is found by getppid and checked" \
		"${hold}" "pub fn launcher_pid"
	assert_contains "by argv[0] and never by comm" "${hold}" "argv[0] is the first"
fi
if [ -f "${RDR}" ]; then
	rdr="$(cat "${RDR}")"
	assert_contains "the reader handles the two signals" "${rdr}" "libc::SIGUSR1, on_park"
	assert_contains "and the one that asks for the page back" "${rdr}" "libc::SIGUSR2, on_wake"
	# ROUND 37 TURNED THIS ROUND. The park used to write two engine-rendered
	# covers, two records, the session and reader.conf onto a card mounted
	# `flush` and only then hand the panel back; it now writes the position and
	# lets go.
	assert_contains "the park writes the page and then lets go" \
		"${rdr}" "parking ({}): the page, then the panel"
	assert_not_contains "and not the other way round any more" \
		"${rdr}" "parking ({}): saving the book"
	assert_contains "and ends the session there rather than at the exit" \
		"${rdr}" "end_session("
	assert_contains "the power key only arrives with the hook" \
		"${rdr}" "input::Watch::WithPower"
	assert_contains "and parks for a sleep rather than composing a face" \
		"${rdr}" "panel::Release::Sleep"
	assert_contains "a different book starts again in place" "${rdr}" "/proc/self/exe"
	assert_contains "and an orphaned reader closes rather than waiting for ever" \
		"${rdr}" "will ask for the page back"
	assert_contains "a reader with no launcher behind it still exits on Back" \
		"${rdr}" "closing the book and returning to {where_}"
fi

# THE PER-BOOK BARS, which is the item round 4 left.
if [ -f "${STORE}" ]; then
	store="$(cat "${STORE}")"
	assert_contains "the bars ride on the position file" "${store}" "pub const BARS_KEY"
	assert_contains "the first line is still the position and nothing else" \
		"${store}" "THE FIRST LINE AND NOTHING ELSE"
	assert_contains "and a book with no state of its own follows the device" \
		"${store}" "falls back to"
fi

# THE PINCH, which round 8 persisted and could not read.
if [ -f "${INPUT}" ]; then
	input="$(cat "${INPUT}")"
	assert_contains "input.rs reports a span" "${input}" "Pinch { span: i32 }"
	assert_contains "from one new field on Touch" "${input}" "second: Option<Second>"
	assert_contains "and the second contact still cannot move the first" \
		"${input}" "cannot touch"
	assert_contains "the power key is opened only by a caller that asked" \
		"${input}" "pub enum Watch"
	assert_contains "and the mid push is named and ignored" "${input}" "KEY_POWER2"
fi
if [ -f "${RDR}" ]; then
	assert_contains "the reader turns a run of spans into a font size" \
		"${rdr}" "PINCH_STEP"
	assert_contains "with a gap that ends the gesture" "${rdr}" "PINCH_GAP_MS"
	assert_contains "and the row is still the switch" "${rdr}" "!settings.pinch"
fi

# HOME'S ROW.
#
# ROUND 21 REBUILT IT and the checks turn over with it: round 9's row was one
# book beside its title in the band under a 2x2 grid, out of `face.conf`.
# Home is stock's Home now, the row is up to four plates across the top of it,
# and the records behind it are the reader's own per book
# (docs/round-21-home.md). What has NOT changed is what these lines were
# really about: the launcher composes every word, the app is found by its
# state directory, and a book that is no longer on the card is not offered.
if [ -f "${MAIN}" ]; then
	assert_contains "the launcher publishes the books the reader is in" \
		"${main}" "recents::publish_books"
	assert_contains "the app is found by its state directory and not its name" \
		"${main}" "FOUND BY ITS STATE DIRECTORY AND NOT BY ITS NAME"
	assert_contains "and the row opens the reader that wrote it" \
		"${main}" "THE READER AND NOT THE CLAIMANT"
fi
screens="${CRATE}/libra2-ui/ui/screens.slint"
if [ -f "${screens}" ]; then
	sc="$(cat "${screens}")"
	assert_contains "the row is the books there are" \
		"${sc}" "for book[i] in root.recents"
	assert_contains "and a launch notice takes the band from the cards" \
		"${sc}" 'root.notice == ""'
	# A BOOK WITH NO ARTWORK GETS THE BOOK GLYPH, and from round 9c-5 item 4
	# the glyph and the picture are BOTH always in the tree with one of them
	# hidden. They were two `if`s, and an `if` in Slint creates and destroys
	# the element: the item tree changes, and the software renderer answers a
	# changed item tree with the whole window as damage. That is a whole-panel
	# drive every time a plate arrives behind Home, which is exactly what the
	# thumbnail walk does six times on a device that has just been updated.
	assert_contains "a book with no artwork gets the book glyph" \
		"${sc}" "visible: !root.has-cover;"
	assert_contains "and a book with one gets the picture" \
		"${sc}" "visible: root.has-cover;"
	assert_not_contains "and neither is created and destroyed by an if" \
		"${sc}" "if !root.has-cover: IcBook"
fi

# THE PROBE'S SECOND LEG, which is the acceptance.
if [ -f "${PROBE}" ]; then
	probe="$(cat "${PROBE}")"
	assert_contains "the probe parks the reader" "${probe}" "kill -USR1"
	assert_contains "and asks for it back" "${probe}" "kill -USR2"
	assert_contains "and times the wake to the first frame" \
		"${probe}" "resume-to-first-frame"
	assert_contains "beside the cold start it already timed" \
		"${probe}" "open-to-first-frame"
	assert_contains "and says what its own leg does not measure" \
		"${probe}" "and not the launcher"
fi

# THE CONTRACT AND THE DOCS PAGE.
apps_md="${REPO}/docs/apps.md"
if [ -f "${apps_md}" ]; then
	amd="$(cat "${apps_md}")"
	assert_contains "the contract has a residency section" "${amd}" "### 4a. Residency"
	assert_contains "with the key an app declares it with" "${amd}" "resident=yes"
	assert_contains "the two files it is handed" "${amd}" "LIBRA2_PANEL_FILE"
	assert_contains "and the other one" "${amd}" "LIBRA2_OPEN_FILE"
	assert_contains "one resident at most" "${amd}" "One resident app at most"
	assert_contains "and the measured reserve with its number" "${amd}" "131,072 KiB"
fi

assert_file "docs/reader/round-9-residency.md is there" "${DOC9}"
if [ -f "${DOC9}" ]; then
	d9doc="$(cat "${DOC9}")"
	assert_contains "it says nothing has been on a device" \
		"${d9doc}" "NOTHING HERE HAS BEEN ON A DEVICE"
	assert_contains "it names the number the round is judged against" "${d9doc}" "5.9 s"
	assert_contains "it carries the floor's derivation" "${d9doc}" "33,180 kB"
	assert_contains "it states the power-key deviation the brief needs" \
		"${d9doc}" "the two halves of the bullet are in"
	assert_contains "and the ruling the Home row is against" "${d9doc}" "Home stays as it is"
	assert_contains "the list of what had to be guessed" \
		"${d9doc}" "What had to be guessed"
	assert_contains "and what both binaries weigh" "${d9doc}" "26,607,668"
fi

apps_md="${REPO}/docs/apps.md"
if [ -f "${apps_md}" ]; then
	assert_contains "docs/apps.md names the second app" \
		"$(cat "${apps_md}")" "mainline/apps/reader"
	# THE CONTRACT ADDITION. Two words and only two, said in the variable
	# list and again in a paragraph of its own.
	assert_contains "and the contract carries LIBRA2_OPEN_FROM" \
		"$(cat "${apps_md}")" "LIBRA2_OPEN_FROM=library|home"
	# The needle carries no backtick, because a backtick inside single quotes
	# is SC2016 to shellcheck and tests/10 runs over this file.
	assert_contains "with the two words it may take" \
		"$(cat "${apps_md}")" "was opened from My Library and"
	assert_contains "and what an app that has never heard of it does" \
		"$(cat "${apps_md}")" "the KOReader wrapper ignores it"
fi

# ---------------------------------------------------------------------------
heading "round 11: the reader's own files are on the card, and the tile opens the last book"

DOC11="${REPO}/docs/reader/round-11-durable.md"
FACE="${CRATE}/libra2-ui/src/face.rs"
RFACE="${CRATE}/libra2-ui/src/readerface.rs"
PREVIEW="${CRATE}/libra2-preview/src/main.rs"
HITTEST="${CRATE}/libra2-hittest/src/main.rs"

# THE CONTRACT'S NEW VARIABLE, in the table and in a paragraph of its own.
if [ -f "${apps_md}" ]; then
	amd="$(cat "${apps_md}")"
	assert_contains "the contract carries LIBRA2_DATA_DIR" "${amd}" "LIBRA2_DATA_DIR="
	assert_contains "with the path it takes" \
		"${amd}" "/mnt/onboard/libra2-linux/<the app's directory name>"
	assert_contains "it is created before the launch" \
		"${amd}" "The launcher creates it before the launch"
	assert_contains "and set only with the card here" \
		"${amd}" "It is set ONLY when p3 is mounted"
	assert_contains "with p3 absent it is not set at all" \
		"${amd}" "With p3 absent the variable is not set at all"
	assert_contains "the vfat facts an app has to know" "${amd}" "p3 is vfat"
	assert_contains "and which directory is for what" \
		"${amd}" "The two directories, said once so nobody has to guess"
	# The promise this round kept, so nobody re-adds it.
	assert_not_contains "the contract no longer says a future round should" \
		"${amd}" "A future round should give the contract a"
	# Section 4a: a resume sends the open file, not an environment.
	assert_contains "and the data dir is fixed for the life of the process" \
		"${amd}" "AND THE DATA DIRECTORY IS FIXED FOR THE LIFE OF THE PROCESS"
	# The exit code the launcher now reads as a sentence.
	assert_contains "exit 2 is nothing to open" "${amd}" "it is 2: NOTHING TO OPEN"
fi

# THE LAUNCHER'S HALF: the variable, the mount check, and the notice.
if [ -f "${MAIN}" ]; then
	main="$(cat "${MAIN}")"
	# ROUND 38 MOVED THE ENVIRONMENT INTO `Launchpad::command`, because an app
	# is started two ways now - a tap and a pre-open - and two hand-written
	# environments would be two contracts wearing one name. The variable and
	# the rule that gates it are the same two lines in the new place.
	assert_contains "the launcher hands the data directory over" \
		"${main}" 'cmd.env("LIBRA2_DATA_DIR", &self.data)'
	assert_contains "only when the card is mounted" "${main}" "let give_data = card_here"
	assert_contains "and says so when it is not" \
		"${main}" "is handed no data directory"
	assert_contains "the exit code comes back from the launch site" \
		"${main}" "apps::NOTHING_TO_OPEN"
	assert_contains "and exit 2 becomes a notice rather than an error" \
		"${main}" "AND EXIT 2 IS A NOTICE AND NOT AN ERROR"
	assert_contains "the book is read p3 first and p1 after it" \
		"${main}" "face::dir(card_is_mounted())"
	assert_contains "and the halt's own face is still written to p1" \
		"${main}" "fn cache_dir() -> &'static Path {"
fi
if [ -f "${APPSRS}" ]; then
	appsrs="$(cat "${APPSRS}")"
	assert_contains "the exit code has one spelling" "${appsrs}" "pub const NOTHING_TO_OPEN: i32 = 2;"
	assert_contains "and so does the sentence it puts in the band" \
		"${appsrs}" 'pub const NOTHING_TO_OPEN_NOTICE: &str = "No book yet. Tap one in My Library.";'
fi
# And the two harnesses draw it and tap it by that name rather than by a copy.
for f in "${PREVIEW}" "${HITTEST}"; do
	if [ -f "${f}" ]; then
		assert_contains "$(basename "${f}") names the sentence rather than copying it" \
			"$(cat "${f}")" "apps::NOTHING_TO_OPEN_NOTICE"
	fi
done

# THE READER'S HALF: the resolution, the warnings and the carry.
if [ -f "${STORE}" ]; then
	store="$(cat "${STORE}")"
	assert_contains "store.rs resolves the data directory" \
		"${store}" 'pub const DATA_DIR_VAR: &str = crate::platform::storage::DATA_DIR_VAR;'
	assert_contains "an empty value is no value" "${store}" "if data.is_empty()"
	assert_contains "the fallback says it in two WARNING lines" \
		"${store}" "WARNING: positions, highlights, notes and settings kept there are LOST"
	assert_contains "the carry is an allowlist and not a denylist" \
		"${store}" "AN ALLOWLIST AND NOT A DENYLIST"
	assert_contains "it copies rather than moves, for koreader's own reason" \
		"${store}" "COPIED RATHER THAN MOVED"
	assert_contains "and never over a file already on the card" \
		"${store}" "NOTHING IS EVER OVERWRITTEN"
	assert_contains "the marker makes it happen once" "${store}" "pub const MIGRATED"
fi
if [ -f "${RDR}" ]; then
	rdr="$(cat "${RDR}")"
	assert_contains "the reader says the two warnings out loud" \
		"${rdr}" "store::fallback_warnings()"
	assert_contains "and carries p1 across on the way in" "${rdr}" "store::migrate(&state, &data)"
	assert_contains "the face files go to the data directory and the cache" \
		"${rdr}" "write_face(&mut doc, &book_path, &win, &mut v, &data, &state,"
	assert_contains "and the handshake files stay on p1" "${rdr}" "hold::panel_file(&state)"
fi

# THE ONE FILE THAT STAYS, and the path S21libra2-splash has hardcoded.
SPLASH21="${REPO}/mainline/rootfs/etc/init.d/S21libra2-splash"
if [ -f "${SPLASH21}" ]; then
	assert_contains "the halt still reads the powered-off face from p1" \
		"$(cat "${SPLASH21}")" "FACE_OFF=/var/lib/libra2/reader/face-off.pgm"
fi
if [ -f "${FACE}" ] && [ -f "${RFACE}" ]; then
	assert_contains "the launcher names the data directory" \
		"$(cat "${FACE}")" 'pub const DATA_DIR: &str = "/mnt/onboard/libra2-linux/reader";'
	assert_contains "and both halves of the reader spell the halt's file the same way" \
		"$(cat "${RFACE}")" 'pub const OFF_FILE: &str = "face-off.pgm";'
fi

# NO SHIPPING FILE STILL WRITES THE MOVED FILES UNDER THE STATE DIRECTORY.
#
# Mechanical rather than by eye: every call that names a durable file must go
# through data_dir(), and state_dir() may only be reached by the two handshake
# files and by the migration's own source.
if [ -f "${STORE}" ]; then
	strays=0
	while IFS= read -r line; do
		trimmed="${line#"${line%%[![:space:]]*}"}"
		# The declaration itself, the two callers that ask for p1 only as the
		# answer of last resort, and the prose.
		case "${trimmed}" in
		"pub fn state_dir"*) : ;;
		"resolve(&env_data_dir(), &state_dir())") : ;;
		"warnings_for(&env_data_dir(), &state_dir())") : ;;
		# ROUND 37: THE PLATE IS CACHE. It is a picture the engine can make
		# again out of a book that has not changed, so it moved to p1 with
		# cover.pgm and the powered-off face; its RECORD stayed on the card.
		"thumb_file_for_in(&state_dir(), book)") : ;;
		"save_home_in(&data_dir(), &state_dir(), book, facts, cover);") : ;;
		"//"*) : ;;
		*)
			fail "libra2-ui/src/store.rs still reaches state_dir(): ${trimmed}"
			strays=$((strays + 1))
			;;
		esac
	done < <(LC_ALL=C grep "state_dir()" "${STORE}" || true)
	if [ "${strays}" -eq 0 ]; then
		pass "no durable file in store.rs is written under LIBRA2_STATE_DIR any more"
	fi
fi
# And the binary reaches for it exactly twice: the two handshake files, which
# are about a running process, and the migration's own source.
if [ -f "${RDR}" ]; then
	n_state="$(LC_ALL=C grep -c "store::state_dir()" "${RDR}" | tr -d " ")"
	assert_eq "the reader binary asks for the state directory once" "1" "${n_state}"
fi

# THE WRAPPER READS THE SAME FILE THE READER WRITES, and the two names agree.
if [ -f "${APP}/libra2-reader-launch.sh" ] && [ -f "${RFACE}" ]; then
	wrapper="$(cat "${APP}/libra2-reader-launch.sh")"
	assert_contains "the wrapper looks for the last book in the data directory" \
		"${wrapper}" "LIBRA2_DATA_DIR"
	assert_contains "and reads path= out of face.conf" "${wrapper}" 's/^path=//p'
	assert_contains "which is the name the reader writes it under" \
		"$(cat "${RFACE}")" 'pub const FACE_FILE: &str = "face.conf";'
fi

# THE WRAPPER, RUN. A face.conf, no LIBRA2_OPEN, and a stub that records what
# it was handed: the tile opens the last book read and says it came from Home.
if [ -x "${APP}/libra2-reader-launch.sh" ]; then
	root="$(mktemp -d "${TMPDIR:-/tmp}/libra2-reader-11.XXXXXX")"
	mkdir -p "${root}/app" "${root}/state" "${root}/data" "${root}/books"
	cat >"${root}/app/libra2-reader" <<-'STUB'
		#!/bin/sh
		printf 'open=%s\n' "${LIBRA2_OPEN:-}"
		printf 'open-from=%s\n' "${LIBRA2_OPEN_FROM:-}"
		printf 'data=%s\n' "${LIBRA2_DATA_DIR:-}"
	STUB
	chmod 0755 "${root}/app/libra2-reader"
	book="${root}/books/regime-change.epub"
	printf 'not really an epub\n' >"${book}"
	cat >"${root}/data/face.conf" <<-EOF
		# libra2-linux reader
		path=${book}
		title=Regime Change
		percent=21
	EOF

	run_wrapper() {
		env -u LIBRA2_OPEN -u LIBRA2_OPEN_FROM \
			LIBRA2_APP_DIR="${root}/app" \
			LIBRA2_STATE_DIR="${root}/state" \
			LIBRA2_DATA_DIR="$1" \
			LIBRA2_BOOKS_DIR="${root}/books" \
			sh "${APP}/libra2-reader-launch.sh" 2>&1
	}

	out="$(run_wrapper "${root}/data")"
	status=$?
	assert_eq "the tile launch runs the reader rather than exiting" "0" "${status}"
	assert_contains "and hands it the last book read" "${out}" "open=${book}"
	assert_contains "which came from Home and not My Library" "${out}" "open-from=home"
	assert_contains "the data directory goes through to the binary" \
		"${out}" "data=${root}/data"

	# THE FALLBACK'S FALLBACK: with no data directory the last book is still
	# found, because a device with the card away has face.conf on p1.
	mv "${root}/data/face.conf" "${root}/state/face.conf"
	out="$(run_wrapper "")"
	assert_contains "with no data directory the p1 face.conf is read" \
		"${out}" "open=${book}"

	# AND THE BOOK IS GONE: exit 2, which is a notice and not a failure.
	rm -f "${book}"
	out="$(run_wrapper "")"
	status=$?
	assert_eq "a last book that is not there any more exits 2" "2" "${status}"
	assert_contains "and says which book it was" "${out}" "is not there any more"

	# AND NO BOOK AT ALL: the same 2, with the sentence a person can act on.
	rm -f "${root}/state/face.conf"
	out="$(run_wrapper "")"
	status=$?
	assert_eq "a device that has read nothing exits 2 as well" "2" "${status}"
	assert_contains "and names My Library" "${out}" "tap a book in My Library"

	rm -rf "${root}"
fi

# THE ROUND'S OWN PAGE.
assert_file "docs/reader/round-11-durable.md is there" "${DOC11}"
if [ -f "${DOC11}" ]; then
	d11="$(cat "${DOC11}")"
	assert_contains "it says nothing has been on a device" \
		"${d11}" "NOTHING HERE HAS BEEN ON A DEVICE"
	assert_contains "it lists what an OTA preserves now" "${d11}" "What an update keeps"
	assert_contains "and what it still wipes" "${d11}" "What an update still takes"
	assert_contains "it says why the carry copies rather than moves" \
		"${d11}" "half-finished move"
fi

# ---------------------------------------------------------------------------
heading "round 10c: the Advanced sheet's own Font Face list"

# THE BOX IS A CONTROL, in both places. Round 5 gave the sheet the panel's box
# and the panel's chevron and no way in, so the sheet showed a face and could
# not change one.
if [ -f "${UI}" ]; then
	ui10c="$(cat "${UI}")"
	assert_contains "the sheet's face box opens a list" 		"${ui10c}" "root.advanced-face-list-toggled();"
	assert_contains "and a row of it picks into the draft" 		"${ui10c}" "root.advanced-face-chosen(i);"
	assert_contains "the sheet stays up behind its own list" 		"${ui10c}" 'root.panel == "advanced" || root.panel == "advfacelist"'
	assert_contains "the list is drawn only in that state" 		"${ui10c}" 'if root.panel == "advfacelist": Rectangle'
	assert_contains "at the sheet's own box, which is 322 in" 		"${ui10c}" "x: 322px - 25px;"
	assert_contains "on the panel's own pad and pitch" 		"${ui10c}" "height: 17px + 4px + (root.face-rows.length + (root.face-more ? 1 : 0)) * 92px;"
	# ONE LIST AND NOT TWO: both draw the same rows out of the same model, so
	# a face that reaches one reaches the other.
	n_rows="$(LC_ALL=C grep -c "for row\[i\] in root.face-rows: FontRowItem" "${UI}" | tr -d " ")"
	assert_eq "both lists draw the same rows model" "2" "${n_rows}"
fi

# THE GEOMETRY, off the sheet's own box rather than a second set of numbers.
if [ -f "${CRATE}/libra2-ui/src/geom.rs" ]; then
	g10c="$(cat "${CRATE}/libra2-ui/src/geom.rs")"
	assert_contains "geom.rs hangs the list off the sheet's box" 		"${g10c}" "pub fn adv_font_list(&self, rows: usize, more: bool) -> Rect"
	assert_contains "with a row for every face" 		"${g10c}" "pub fn adv_font_list_row(&self, i: usize, rows: usize, more: bool) -> Rect"
	assert_contains "and a capacity measured to the DIALOG, because it is clipped to it" 		"${g10c}" "pub fn adv_font_list_capacity(&self) -> usize"
fi

# THE DRAFT, which is the point of the round: the sheet's pick writes nothing
# until Apply, exactly as its two sliders do.
if [ -f "${RDR}" ]; then
	r10c="$(cat "${RDR}")"
	assert_contains "the sheet's box toggles its own panel state" 		"${r10c}" "Act::AdvFaceList => {"
	assert_contains "and a row of it moves the draft" "${r10c}" "v.draft.face = Some(chosen);"
	assert_contains "which Apply is what commits" 		"${r10c}" "Apply writes it."
	# AND IT NEVER WRITES THE BOOK'S RECORD: the two lines that do are the
	# panel's, in Act::FaceChosen, and there is one of each.
	n_book="$(LC_ALL=C grep -c "v.book_type.face = Some" "${RDR}" | tr -d " ")"
	assert_eq "only the panel's own pick writes the book's face" "1" "${n_book}"
fi
if [ -f "${CRATE}/libra2-reader/src/view.rs" ]; then
	v10c="$(cat "${CRATE}/libra2-reader/src/view.rs")"
	assert_contains "the sheet's list is a panel state of its own" 		"${v10c}" "AdvancedFaceList,"
	assert_contains "spelled once for the scene" "${v10c}" 'Panel::AdvancedFaceList => "advfacelist"'
	assert_contains "and one question says which record the sheet draws" 		"${v10c}" "pub fn drafting(self) -> bool"
fi
if [ -f "${TYPO}" ]; then
	assert_contains "one function turns a list row into a face" 		"$(cat "${TYPO}")" "pub fn of_row(label: &str) -> Face"
fi

# ---------------------------------------------------------------------------
heading "round 20: both page buttons are a screenshot, and it lands on the card"

DOC20="${REPO}/docs/round-20-screenshot.md"
PNG="${CRATE}/libra2-ui/src/png.rs"

assert_file "the encoder and the shot's rules are the crate's now" "${PNG}"
if [ -f "${CRATE}/libra2-reader/src/png.rs" ]; then
	fail "the reader has a png.rs of its own again - the launcher writes the same file, so there is one copy and it is libra2-ui/src/png.rs"
else
	pass "and there is no copy of it in the reader's crate"
fi
if [ -f "${PNG}" ]; then
	png20="$(cat "${PNG}")"
	# THE PATH. On the card, in a directory of its own, because p1 is wiped
	# by every flash and a picture is exactly the file somebody wants after
	# one.
	assert_contains "the shots go under the card's own mount point" "${png20}" \
		"Path::new(crate::sysfs::BOOKS_MOUNT).join(DIR_NAME)"
	assert_contains "in a directory of their own" "${png20}" \
		'DIR_NAME: &str = "screenshots"'
	# THE NAME SHAPE: the UTC moment, then what was on the glass.
	assert_contains "the stamp is the UTC moment, zero padded" "${png20}" \
		'"{:04}{:02}{:02}-{:02}{:02}{:02}"'
	assert_contains "read off the launcher's own calendar" "${png20}" \
		"crate::clock::civil(secs)"
	assert_contains "and the name is that and then what was on the glass" \
		"${png20}" 'format!("{}-{}.png", stamp(secs), tag(what))'
	# THE MOUNT CHECK, and NO WRITE ON p1. With p3 away /mnt/onboard is an
	# ordinary empty directory on the partition the next flash destroys, so
	# the refusal has to come before the directory is created - not after,
	# where it would leave the tree behind on p1 either way.
	assert_contains "the mount is asked before anything is written" "${png20}" \
		"crate::sysfs::is_mounted(&table, crate::sysfs::BOOKS_MOUNT)"
	assert_contains "and a card that is away is a refusal with a name of its own" \
		"${png20}" "NotSaved::NoCard"
	line_mount="$(LC_ALL=C grep -n "return Err(NotSaved::NoCard)" "${PNG}" | head -1 | cut -d: -f1)"
	line_dir="$(LC_ALL=C grep -n "create_dir_all" "${PNG}" | head -1 | cut -d: -f1)"
	if [ -n "${line_mount}" ] && [ -n "${line_dir}" ] && [ "${line_mount}" -lt "${line_dir}" ]; then
		pass "with the card away not even the directory is made on p1"
	else
		fail "libra2-ui/src/png.rs creates the screenshot directory before it knows the card is there"
	fi
fi

# THE CHORD ITSELF is inkhub-platform-linux/src/input.rs's, beside the page keys it is made of.
if [ -f "${INPUT}" ]; then
	i20="$(cat "${INPUT}")"
	assert_contains "one second of both buttons" "${i20}" "CHORD_HOLD_MS: u128 = 1_000"
	assert_contains "and they have to have landed together" "${i20}" \
		"CHORD_JOIN_MS: u128 = 400"
	assert_contains "the event it emits" "${i20}" "Screenshot,"
	assert_contains "the two presses it spends are swallowed per key" "${i20}" \
		"up_taken: bool,"
	assert_contains "and the wait is cut so the shot happens while the buttons are down" \
		"${i20}" "self.chord_left(std::time::Instant::now())"
fi

# THE READER'S HALF: it owns the frame, so it writes the file.
if [ -f "${RDR}" ]; then
	r20="$(cat "${RDR}")"
	assert_contains "the reader answers the chord" "${r20}" "input::Event::Screenshot => {"
	assert_contains "with the frame the panel is carrying" "${r20}" \
		"png::from_frame(frame.iter().map(|p| p.0), settings.dark)"
	assert_contains "named after the book" "${r20}" "digest[..SHOT_DIGEST]"
	assert_contains "by the front of the same digest its position file uses" \
		"${r20}" "store::digest_of(&book_path)"
	assert_contains "and the acknowledgement is a full update of that same frame" \
		"${r20}" "a GC16 full over the whole panel"
fi

assert_file "the round has a page" "${DOC20}"
if [ -f "${DOC20}" ]; then
	d20="$(cat "${DOC20}")"
	assert_contains "which names the two constants" "${d20}" "CHORD_HOLD_MS"
	assert_contains "and the path a reader will look in" "${d20}" \
		"/mnt/onboard/screenshots"
	assert_contains "and says KOReader's own screenshot is untouched" "${d20}" \
		"KOReader"
fi

# ---------------------------------------------------------------------------
heading "round 21: the reader is the system reader, and it writes Home's row"

DOC21="${REPO}/docs/round-21-home.md"
RECENTS="${CRATE}/libra2-launcher/src/recents.rs"
HOMERS="${CRATE}/libra2-launcher/src/home.rs"
HOMETAB="${CRATE}/libra2-ui/fixtures/home-bands.tab"

assert_file "the round is written down" "${DOC21}"
assert_file "the launcher's own module for Home's books" "${RECENTS}"
assert_file "and Home's geometry, in one place for three programs" "${HOMERS}"
assert_file "with stock's own bands to be compared against" "${HOMETAB}"

# THE MANIFEST KEY. Registered in full, and not a tile.
if [ -f "${APP}/app.conf" ]; then
	conf21="$(cat "${APP}/app.conf")"
	assert_contains "the reader says it is the system reader" "${conf21}" "system=yes"
	# EVERYTHING ELSE ABOUT IT IS UNCHANGED, which is the half of the ruling
	# that is easy to break: the key must not take the claims with it.
	assert_contains "and still claims what crengine takes" "${conf21}" \
		"opens=epub fb2 mobi txt html htm"
	assert_contains "and still parks on a signal" "${conf21}" "resident=yes"
fi
if [ -f "${apps_md}" ]; then
	amd21="$(cat "${apps_md}")"
	assert_contains "the contract documents the key" "${amd21}" "system=yes"
	assert_contains "and says what it is not" "${amd21}" \
		"IS NOT A PRIVILEGE"
	assert_contains "the contract carries LIBRA2_OPEN_TO" "${amd21}" "LIBRA2_OPEN_TO="
	assert_contains "with a section of its own" "${amd21}" \
		"4b. Opening a file somewhere other than its beginning"
	assert_contains "and both spellings, neither redundant" "${amd21}" \
		"BOTH SPELLINGS, and neither is redundant"
fi

# THE TWO RECORDS, and the two spellings of the plate that have to agree.
if [ -f "${STORE}" ]; then
	store21="$(cat "${STORE}")"
	assert_contains "the reader names Home's record off the same digest" \
		"${store21}" 'dir.join(format!("{}.home", digest_of(book)))'
	assert_contains "and its plate beside it" "${store21}" \
		'dir.join(format!("{}.thumb.pgm", digest_of(book)))'
	# ROUND 37 SPLIT THE PAIR: the record is durable and is carried off p1
	# with the rest, and the plate is cache and is moved the other way.
	assert_contains "the record is carried off p1 with the rest" "${store21}" \
		'if name.ends_with(".home") {'
	assert_contains "and the plate is moved the other way, into the cache" \
		"${store21}" 'is_cache_name('
fi
if [ -f "${RFACE}" ] && [ -f "${RECENTS}" ] && [ -f "${FACE}" ]; then
	rf="$(cat "${RFACE}")"
	lf="$(cat "${FACE}")"
	assert_contains "the reader fits a cover inside 256 by 339" "${rf}" \
		"pub const THUMB_W: u32 = 256;"
	assert_contains "as measured off stock's own framebuffer" "${rf}" \
		"pub const THUMB_H: u32 = 339;"
	assert_contains "and the launcher draws the same box" "${lf}" \
		"pub const THUMB_W: usize = 256;"
	assert_contains "to the same row" "${lf}" "pub const THUMB_H: usize = 339;"
	assert_contains "one renderer for both files' four keys" "${rf}" \
		"pub fn render_as(&self, headline: &str) -> String"
	assert_contains "and a cover is centred on the sheets' plate, never stretched" \
		"${rf}" "pub fn plate("
fi
if [ -f "${RECENTS}" ]; then
	rec="$(cat "${RECENTS}" "${CRATE}/libra2-ui/src/recents.rs")"
	assert_contains "the launcher finds them by their stem" "${rec}" \
		'pub const HOME_EXT: &str = ".home";'
	assert_contains "and computes no digest of its own" "${rec}" \
		"It computes no digest of its own"
	assert_contains "the row is newest first" "${rec}" \
		"out.sort_by(|a, b| b.at.cmp(&a.at)"
	assert_contains "a book that is gone is not on it" "${rec}" \
		"which is not a file here, so that"
	assert_contains "Mark as finished keeps the record it is marking" "${rec}" \
		"THE OTHER KEYS ARE KEPT"
	assert_contains "and Remove takes the book off Home and not off the card" \
		"${rec}" "fn remove_takes_the_book_off_the_row_and_not_off_the_card()"
	assert_contains "the row's own wording is stock's" "${rec}" '"{}% Read"'
fi

# OPEN-TO: one word from the launcher, and the reader decides what it means.
if [ -f "${SHEETS}" ]; then
	assert_contains "the reader owns the three landings" "$(cat "${SHEETS}")" \
		"pub enum Landing {"
fi
if [ -f "${MAIN}" ]; then
	main21="$(cat "${MAIN}")"
	assert_contains "the launcher has one spelling for the variable" "${main21}" \
		'const OPEN_TO_VAR: &str = "LIBRA2_OPEN_TO";'
	assert_contains "and writes the key for a resume as well" "${main21}" \
		"open-to={}"
fi
if [ -f "${HOLD}" ]; then
	assert_contains "the reader reads it back off the open file" \
		"$(cat "${HOLD}")" '"open-to" => to = v,'
fi

# THE MENU: five rows, and the words drawn are the acts performed.
if [ -f "${HOMERS}" ]; then
	hm="$(cat "${HOMERS}")"
	assert_contains "the menu is stock's five of seven" "${hm}" \
		'["Read now", "View Details", "Mark as finished", "Remove", "Annotations"]'
	assert_contains "and it opens beside the book it is about" "${hm}" \
		"pub fn menu_at(index: usize, rows: usize) -> (f32, f32, bool)"
fi

heading "round 23: --thumb, and the index that runs it"

DOC23="${REPO}/docs/round-23-library.md"
INDEXRS="${CRATE}/libra2-launcher/src/index.rs"
SCANRS="${CRATE}/libra2-launcher/src/scan.rs"
LIBRS="${CRATE}/libra2-launcher/src/library.rs"
COLLRS="${CRATE}/libra2-launcher/src/collections.rs"
ZIPRS="${CRATE}/libra2-ui/src/zip.rs"
EPUBRS="${CRATE}/libra2-launcher/src/epub.rs"
METARS="${CRATE}/libra2-ui/src/bookmeta.rs"
LIBUI="${CRATE}/libra2-ui/ui/library.slint"
LIBTAB="${CRATE}/libra2-ui/fixtures/library-bands.tab"

assert_file "the round is written down" "${DOC23}"
assert_file "the index" "${INDEXRS}"
assert_file "the scanner" "${SCANRS}"
assert_file "My Library's own arithmetic" "${LIBRS}"
assert_file "the collections" "${COLLRS}"
assert_file "the zip reader an EPUB needs" "${ZIPRS}"
assert_file "the package document reader over it" "${EPUBRS}"
assert_file "and the other three formats' own" "${METARS}"
assert_file "the screen" "${LIBUI}"
assert_file "with stock's own bands to be compared against" "${LIBTAB}"

# THE MODE, AND THE THREE ANSWERS IT CAN GIVE. The launcher reads all three off
# the plate and the exit status together, so the reader has to keep them apart.
READER23="${CRATE}/libra2-reader/src/app.rs"
if [ -f "${READER23}" ]; then
	r23="$(cat "${READER23}")"
	assert_contains "the reader takes --thumb" "${r23}" 'Some("--thumb") => std::process::exit(thumb(&args[1..])),'
	assert_contains "and says so in its usage line" "${r23}" \
		"libra2-reader --thumb BOOK OUT.pgm"
	assert_contains "it asks the engine for a cover inside the requested bounds" "${r23}" \
		"doc.cover(bounds.0, bounds.1)"
	assert_contains "a book with no artwork is an answer and not a failure" \
		"${r23}" "carries no artwork, so there is no cover to write."
	assert_contains "and it opens no panel, saves no position and writes no face" \
		"${r23}" "It opens no panel, reads no input, installs no signal handler"
fi
if [ -f "${RFACE}" ]; then
	rf23="$(cat "${RFACE}")"
	assert_contains "one writer for the plate, whoever asked for it" "${rf23}" \
		"pub fn write_thumb(out: &Path, w: u32, h: u32, rows: &[u8]) -> Vec<String>"
fi

# THE LAUNCHER'S HALF: it runs that mode, at the bottom of the run queue, and
# reads the plate rather than the exit code alone.
if [ -f "${SCANRS}" ]; then
	s23="$(cat "${SCANRS}")"
	assert_contains "the scanner runs the reader for a cover" "${s23}" '.arg("--thumb")'
	assert_contains "at the bottom of the run queue" "${s23}" \
		"libc::setpriority(libc::PRIO_PROCESS, child.id(), 19)"
	assert_contains "and the plate on disk is the answer, not the exit code alone" \
		"${s23}" "let wrote = plate.is_file();"
	assert_contains "a book the reader has already been in is copied, not remade" \
		"${s23}" "That plate is COPIED rather than"
	assert_contains "and the launcher still computes no digest" "${s23}" \
		"Nothing here computes a digest"
fi
if [ -f "${INDEXRS}" ]; then
	i23="$(cat "${INDEXRS}")"
	assert_contains "the index's plates are the same PGM the reader writes" \
		"${i23}" 'pub const THUMB_EXT: &str = "pgm";'
	assert_contains "and a thumbnail has three states and not two" "${i23}" \
		"NoArtwork,"
fi

# ---------------------------------------------------------------------------
heading "reader round 12: links, footnotes and the card at the foot of the page"

DOC12="${REPO}/docs/reader/round-12-links.md"
LINKS="${CRATE}/libra2-reader/src/links.rs"
GEOM="${CRATE}/libra2-ui/src/geom.rs"
READER="${CRATE}/libra2-reader/src/app.rs"

assert_file "the round's own page" "${DOC12}"
assert_file "the classification lives in its own module" "${LINKS}"

# THE THREE RULES, each named in the module and each with a test of its own.
if [ -f "${LINKS}" ]; then
	lk="$(cat "${LINKS}")"
	assert_contains "the module says where a rule belongs" \
		"${lk}" "Why the rules are here and not in the shim"
	assert_contains "epub:type noteref is rule one" "${lk}" "says_noteref"
	assert_contains "the block above the target is rule two" "${lk}" "target_is_a_note"
	assert_contains "and the superscript is rule three" "${lk}" "superscript"
	assert_contains "a link out of the book is never a note" \
		"${lk}" "fn a_link_out_of_the_book_is_never_a_note_however_it_is_dressed"
	assert_contains "each rule carries a note on its own" \
		"${lk}" "fn each_of_the_three_rules_carries_a_note_on_its_own"
	# The one decision about WHICH element is shown, which is the difference
	# between a note and forty of them.
	assert_contains "the card shows the target and not the block above it" \
		"${lk}" "fn a_note_shows_its_target_and_never_the_block_above_it"
	# Words and not substrings, which is what keeps `footnoted-passage` out.
	assert_contains "an attribute is a list of words" "${lk}" "fn words(value: &str)"
	assert_contains "and noteref marks a reference and never a note" \
		"${lk}" "fn noteref_marks_a_reference_and_never_a_note"
fi

# THE SHIM'S TWO CALLS, and the reason the record is one buffer.
if [ -f "${SHIM_H}" ]; then
	sh12="$(cat "${SHIM_H}")"
	assert_contains "the header declares the link under a point" \
		"${sh12}" "int cre_link_at(cre_view* v, int x, int y"
	assert_contains "and following one that stays in the book" \
		"${sh12}" "int cre_go_to_link(cre_view* v, const char* href);"
	assert_contains "it says why the record is one buffer" \
		"${sh12}" "WHY ONE BUFFER AND NOT SEVEN"
	assert_contains "and that an href out of the book is refused" \
		"${sh12}" "CLOSES THE DOCUMENT"
fi

# THE CARD'S GEOMETRY: composed, and it says which frames it is composed from.
if [ -f "${GEOM}" ]; then
	g12="$(cat "${GEOM}")"
	assert_contains "the card's own numbers are in the table" \
		"${g12}" "pub const NOTECARD_X: usize = DICT_X;"
	assert_contains "it says no frame carries one" \
		"${g12}" "NO FRAME IN THE STOCK SET CARRIES ONE"
	assert_contains "and which two frames it is composed from" \
		"${g12}" "the DETAILS SHEET (\`fb-113900\`) for the type"
	assert_contains "it grows with its content up to a third of the page" \
		"${g12}" "IT GROWS WITH ITS CONTENT UP TO A THIRD OF THE PAGE"
	assert_contains "and the card is measured against both frames" \
		"${g12}" "fn the_note_card_stands_on_the_dictionary_panel_and_the_details_sheet"
fi

# THE SCENE, and the one thing about it that is not a `clicked`.
if [ -f "${UI}" ]; then
	ui12="$(cat "${UI}")"
	assert_contains "the scene has the card" "${ui12}" "if root.note-card: Rectangle {"
	assert_contains "its foot row is one control" "${ui12}" "root.note-card-acted()"
	assert_contains "the paper round it puts it away" "${ui12}" "root.note-card-dismissed()"
	assert_contains "and the gesture over it carries both ends" \
		"${ui12}" "callback note-card-tapped(length, length, length, length);"
fi

# THE READER: a link is hit before the zones, and the jump reuses the chip.
if [ -f "${READER}" ]; then
	rd12="$(cat "${READER}")"
	assert_contains "a tap on a link is not a page turn" \
		"${rd12}" "A TAP ON A LINK IS NOT A PAGE TURN"
	assert_contains "and it is asked before the zones" \
		"${rd12}" "before the zones because stock asks it first"
	assert_contains "the jump goes through the engine's own link call" \
		"${rd12}" "Destination::Link(&anchor.href)"
	assert_contains "and it raises the bars so the way back can be seen" \
		"${rd12}" "The bars come up with the jump"
	assert_contains "the card comes off with the selection on a turn" \
		"${rd12}" "THE NOTE CARD GOES WITH IT"
fi

# THE FIXTURE: one book, four notes, one for each rule.
MKBOOK="${REPO}/mainline/src/crengine-shim/test/make-book.py"
if [ -f "${MKBOOK}" ]; then
	mb="$(cat "${MKBOOK}")"
	assert_contains "the links book is generated beside the other two" \
		"${mb}" "def write_links_book(out):"
	assert_contains "it carries an internal link" "${mb}" 'href="chapter-3.xhtml#target"'
	assert_contains "an external one" "${mb}" 'href="https://example.org/manual"'
	assert_contains "a modern note reference" "${mb}" 'epub:type="noteref" href="#fn1"'
	assert_contains "and an aside for it to point at" "${mb}" 'epub:type="footnote" id="fn1"'
	assert_contains "its four notes are deliberately different" \
		"${mb}" "THE FOUR NOTES ARE DELIBERATELY DIFFERENT FROM EACH OTHER"
	assert_contains "and the distance to them is the point" \
		"${mb}" "THE DISTANCE IS THE POINT"
fi

# --- round 36: one paging behaviour, and the slider's two ends ---------------
#
# The bench of build 425, in the owner's own words: "in screens with more pages
# i cannot swipe to scroll between pages (e.g. book Settings) and the right
# slider does not react to touch, Reading stats does not render the cover, just
# a blank placeholder ... Tapping the left/right buttons of the bottom bar
# slider in a book in default Reader jumps to start/end of the book".
DOC36="${REPO}/docs/round-36-paging.md"
VIEWRS="${CRATE}/libra2-reader/src/view.rs"
CHROME="${CRATE}/libra2-ui/ui/chrome.slint"

if [ -f "${CHROME}" ]; then
	ch="$(cat "${CHROME}")"
	assert_contains "one bar, and the page is what it carries" \
		"${ch}" "callback to-page(int);"
	assert_contains "a tap on the track names the page at that height" \
		"${ch}" "pure function page-at(my: length) -> int {"
	assert_contains "and a drag on the thumb is one page per thumb-height" \
		"${ch}" "+ Math.round((ta.mouse-y - root.grab-y) / root.thumb-h),"
	assert_contains "the geometry is a property, so one component serves every surface" \
		"${ch}" "in property <length> track-y: root.up-y + Theme.lib-rail-chev-up;"
	# ROUND 60 made the track the LIST's rows rather than a fixed band, so the
	# property above is derived from the list a bar is drawn beside. The
	# reader's own three surfaces hand it a track of their own and are
	# unaffected: two of them draw no chevrons at all and the third places
	# both by hand.
	assert_contains "and the list it is drawn beside is what it is derived from" \
		"${ch}" "out property <length> list-bottom: root.list-top + root.list-rows * root.list-pitch;"
	assert_contains "and a panel with a short column can leave the chevrons off" \
		"${ch}" "in property <bool> chevrons: true;"
fi

if [ -f "${VIEWRS}" ]; then
	vw="$(cat "${VIEWRS}")"
	assert_contains "the reader knows which surface a swipe belongs to" \
		"${vw}" "pub fn paged_by_swipe(v: &View) -> Option<Paged> {"
	assert_contains "and pages it through the bar's own clamp" \
		"${vw}" "pub fn page_by_swipe(v: &mut View, by: i32) -> bool {"
	assert_contains "a drag on the thumb is not a swipe" \
		"${vw}" "pub fn on_paging_bar(v: &View, g: &Geom, x: usize) -> bool {"
	assert_not_contains "and the thumb is not published twice" \
		"${vw}" "win.set_scroll_thumb_y("
fi

if [ -f "${RDR}" ]; then
	rdr36="$(cat "${RDR}")"
	assert_contains "the slider's end buttons step one page" \
		"${rdr36}" "fn step_scrub("
	assert_contains "and a held one repeats after half a second" \
		"${rdr36}" "const SCRUB_HOLD_MS: u64 = 500;"
	assert_contains "at five pages a second" "${rdr36}" "const SCRUB_REPEAT_MS: u64 = 200;"
	assert_contains "a swipe pages whatever paged surface is up" \
		"${rdr36}" "view::page_by_swipe(&mut v, by)"
	assert_contains "and the release goes off the panel when it was one" \
		"${rdr36}" "dispatch(&window, Pointer::Up, OFF_PANEL, OFF_PANEL);"
	assert_contains "the sheets' plate centres the cover Home's row hugs" \
		"${rdr36}" "face::plate(face::THUMB_W, face::THUMB_H, g.width(), g.height(), g.pixels())"
	assert_contains "widened by the harness's own call" \
		"${rdr36}" "view::Thumb::image(&px, face::THUMB_W as usize, face::THUMB_H as usize)"
fi

if [ -f "${UI}" ]; then
	ui36="$(cat "${UI}")"
	assert_contains "the two end buttons take their own presses" \
		"${ui36}" "callback slider-end(bool, int);"
	assert_not_contains "and nothing greys the |< end any more" \
		"${ui36}" "root.start-grey ? Theme.grey-soft : Theme.ink"
	assert_contains "the card is taken by touching the page it stands on" \
		"${ui36}" "callback card-released();"
	assert_contains "and a book with no artwork gets the library's own plate" \
		"${ui36}" "if !root.detail-has-cover: IcBook {"
fi

if [ -f "${DOC36}" ]; then
	d36="$(cat "${DOC36}")"
	assert_contains "the round is written down" "${d36}" "# Round 36"
	assert_contains "with every screen's before and after" "${d36}" "| Screen | Before | After |"
	assert_contains "and it says nothing has been on a device" \
		"${d36}" "Nothing here has been on a device"
else
	fail "docs/round-36-paging.md is not there"
fi

# ---------------------------------------------------------------------------
heading "round 37: the way out of a book costs the position and the panel"

DOC37="${REPO}/docs/round-37-the-way-out.md"
LOGRS="${CRATE}/inkhub-platform-linux/src/log.rs"
REFRESH="${CRATE}/libra2-ui/src/refresh.rs"
SHARERS="${CRATE}/libra2-launcher/src/share.rs"

# 1. THE ORDER. The position, then the panel, then everything else.
if [ -f "${HOLD}" ]; then
	hold37="$(cat "${HOLD}")"
	assert_contains "the way out is a list of steps rather than a comment" \
		"${hold37}" "pub enum Step {"
	assert_contains "and one of them is the panel" "${hold37}" "    Panel,"
	assert_contains "the rule is a function a test can walk" \
		"${hold37}" "pub fn panel_is_third(&self)"
	assert_contains "and it says which step got in front of the panel" \
		"${hold37}" "happened before the panel went back"
fi
if [ -f "${RDR}" ]; then
	rdr37="$(cat "${RDR}")"
	assert_contains "the park records the position first" \
		"${rdr37}" "order.did(hold::Step::Position);"
	assert_contains "then the panel" "${rdr37}" "order.did(hold::Step::Panel);"
	assert_contains "and the order is said out loud on the device" \
		"${rdr37}" "fn report_order(order: &hold::Order, what: &str)"
	# The exit is the same order, ending after the bookkeeping.
	assert_contains "the exit hands the panel back before its bookkeeping too" \
		"${rdr37}" "order.did(hold::Step::OffFace);"
fi

# 2. A COVER IS RENDERED ONCE PER BOOK, EVER.
if [ -f "${RFACE}" ]; then
	rf37="$(cat "${RFACE}")"
	assert_contains "what a book still owes is a question with an answer" \
		"${rf37}" "pub fn wanted(cache: &Path, thumb: &Path, digest: &str, last: &str) -> Wanted"
	assert_contains "and a picture that is already there is KEPT, not removed" \
		"${rf37}" "    Kept,"
	assert_contains "the facts carry which book they are about" "${rf37}" "pub digest: String,"
	assert_contains "and the file says so" "${rf37}" "digest={}"
fi
if [ -f "${RDR}" ]; then
	assert_contains "the way in may render and the way out may not" \
		"${rdr37}" "Pictures::Never"
	assert_contains "and the way in asks for what is missing" "${rdr37}" "Pictures::IfMissing"
fi

# 3. THE CACHE CLASS, AND THE CARRY THAT PUTS THE OLD FILES IN IT.
if [ -f "${STORE}" ]; then
	store37="$(cat "${STORE}")"
	assert_contains "the two pictures are a list of their own" \
		"${store37}" "pub fn is_cache_name(name: &str) -> bool"
	assert_contains "and they are carried into the cache once" \
		"${store37}" "pub fn migrate_cache(data: &Path, cache: &Path) -> Vec<String>"
	assert_contains "with a marker on the CARD, because a flash takes p1" \
		"${store37}" 'pub const CACHED: &str = ".libra2-cached";'
fi

# 4. THE POWERED-OFF FACE IS THE READER'S, AND THE LAUNCHER ONLY CHECKS IT.
if [ -f "${FACE}" ]; then
	face37="$(cat "${FACE}")"
	assert_contains "what a face was made from is a record beside it" \
		"${face37}" "pub struct Made {"
	assert_contains "and the question is two small file reads" \
		"${face37}" "pub fn off_face_is_current(from: &Path, into: &Path, options: impl Into<Options>) -> bool"
	assert_contains "the reader can read the covers switch without prefs.rs" \
		"${face37}" "pub fn covers_full_screen(path: &Path) -> bool"
fi
if [ -f "${RDR}" ]; then
	assert_contains "the reader composes the face after its first frame" \
		"${rdr37}" 'prerender_off_face(&data, &state, "after the first frame");'
	assert_contains "and again on the way out, after the panel has gone" \
		"${rdr37}" 'prerender_off_face(&data, &state, "on the way out of the book");'
	assert_contains "through the launcher's own composer and not a second one" \
		"$(cat "${CRATE}/libra2-reader/src/lib.rs")" 'pub use libra2_ui::face as facecard;'
fi

# 5. THE LAUNCHER'S RETURN COSTS ONE REPAINT AND NO WALK.
if [ -f "${SHARERS}" ]; then
	assert_contains "the card is walked only when its stamp moved" \
		"$(cat "${SHARERS}")" "pub struct Walked {"
fi
if [ -f "${MAIN}" ]; then
	main37="$(cat "${MAIN}")"
	assert_contains "the return asks whether the card moved" \
		"${main37}" "let card_moved = walked.borrow().walks() != walks_before;"
	assert_contains "and My Library re-reads the records rather than the card" \
		"${main37}" "s.rescan_or_reread(Some(&data), card_moved);"
	assert_contains "a park repaints without a flash" \
		"${main37}" "refresh::Trigger::AppPark"
fi
if [ -f "${REFRESH}" ]; then
	refresh37="$(cat "${REFRESH}")"
	assert_contains "which is a partial over every row" \
		"${refresh37}" "Weather => Refresh {"
	assert_contains "and an app that EXITED still gets its flash" \
		"${refresh37}" "Trigger::AppReturn => Reason::AppReturn,"
fi

# 6. THE STAMP.
if [ -f "${LOGRS}" ]; then
	log37="$(cat "${LOGRS}")"
	assert_contains "one helper puts a stamp on every line" "${log37}" "pub fn line() -> String"
	assert_contains "and it is the monotonic clock, so two processes compare" \
		"${log37}" "libc::CLOCK_MONOTONIC"
	assert_contains "in front of the program's name, so every grep still finds its line" \
		"${log37}" '# The stamp goes in FRONT of the program'"'"'s name'
else
	fail "inkhub-platform-linux/src/log.rs is not there"
fi
for f in "${MAIN}" "${RDR}"; do
	[ -f "${f}" ] || continue
	n_bare="$(LC_ALL=C grep -c 'eprintln!("libra2-' "${f}" || true)"
	assert_eq "no unstamped log line left in ${f##*/}" "0" "${n_bare}"
done

if [ -f "${DOC37}" ]; then
	d37="$(cat "${DOC37}")"
	assert_contains "the round is written down" "${d37}" "# Round 37"
	assert_contains "and it says nothing has been on a device" \
		"${d37}" "NOTHING HERE HAS BEEN ON A DEVICE"
else
	fail "docs/round-37-the-way-out.md is not there"
fi

# AND THE ONE THING THAT WOULD HAVE BEEN A SILENT WRONG BINARY.
BUILDRS="${REPO}/mainline/src/crengine-rs/crengine-sys/build.rs"
if [ -f "${BUILDRS}" ]; then
	assert_contains "a rebuilt engine is a rebuilt binding" \
		"$(cat "${BUILDRS}")" "cargo:rerun-if-changed={}"
fi

# ---------------------------------------------------------------------------
heading "round 38: caches, so that nothing is computed twice"

DOC38="${REPO}/docs/round-38-caches.md"
IMGCACHE="${CRATE}/libra2-launcher/src/imgcache.rs"
BOOKRS="${CRATE}/libra2-reader/src/book.rs"
STORERS="${CRATE}/libra2-ui/src/store.rs"
LIBRARYRS="${CRATE}/libra2-launcher/src/library.rs"

# 1. THE ENGINE'S DOCUMENT CACHE: where it is, how big it may be, and the two
#    shim calls it needs.
if [ -f "${SHIM_H}" ]; then
	sh38="$(cat "${SHIM_H}")"
	assert_contains "the header declares where the document cache is" 		"${sh38}" "int cre_set_cache_dir(cre_view* v, const char* path, int megabytes);"
	assert_contains "and the call that finishes one book's entry" 		"${sh38}" "int cre_finish_cache(cre_view* v, int* opened_from_cache);"
	assert_contains "it says the cache is process wide" 		"${sh38}" "PROCESS WIDE, exactly as cre_set_font_dir"
	assert_contains "and that the budget bounds the directory and not the library" 		"${sh38}" "a bound on the directory and never a bound on"
fi
if [ -f "${BOOKRS}" ]; then
	bk38="$(cat "${BOOKRS}")"
	assert_contains "the reader's budget is 48 MB" 		"${bk38}" "pub const CACHE_BUDGET_MB: u32 = 48;"
	assert_contains "and it says why that number and not KOReader's 64" 		"${bk38}" "KOReader over the same engine uses 64 MB"
	assert_contains "the cache goes under the state directory, which is cache" 		"${bk38}" "crate::store::doc_cache_dir(&crate::store::state_dir())"
	assert_contains "and a bench can turn it off to take a cold number" 		"${bk38}" "LIBRA2_READER_NO_CACHE"
	# ITEM 5, THE HYPHENATION HALF: the pattern is loaded ONCE per process, in
	# `start`, and nothing else in the reader asks for one. The count is over
	# the whole reader tree rather than this file, because a second caller
	# anywhere would be a second load.
	hyph_calls="$(
		grep -rc "set_hyphenation_language(" "${CRATE}/libra2-reader/src" 2>/dev/null |
			awk -F: '{ n += $2 } END { print n + 0 }'
	)"
	assert_eq "the hyphenation pattern is asked for exactly once per process" 		"1" "${hyph_calls}"
fi
if [ -f "${STORERS}" ]; then
	st38="$(cat "${STORERS}")"
	assert_contains "the document cache is a directory of its own" 		"${st38}" 'pub const DOC_CACHE_DIR: &str = "doccache";'
	assert_contains "and it says why it is not the state directory itself" 		"${st38}" "removeExtraFiles"
	assert_contains "with a test that neither carry can see it" 		"${st38}" "fn the_engines_document_cache_is_its_own_directory_under_the_state_directory"
fi
if [ -f "${RDR}" ]; then
	rdr38="$(cat "${RDR}")"
	assert_contains "the reader finishes this book's cache entry" 		"${rdr38}" "match doc.finish_cache() {"
	# AFTER the first frame, which is the whole of where it goes. Line numbers
	# rather than a claim: the frame's own line has to come first.
	frame_at="$(grep -n "first frame on the glass" "${RDR}" | head -1 | cut -d: -f1)"
	cache_at="$(grep -n "match doc.finish_cache()" "${RDR}" | head -1 | cut -d: -f1)"
	if [ -n "${frame_at}" ] && [ -n "${cache_at}" ] && [ "${cache_at}" -gt "${frame_at}" ]; then
		pass "and it is written after the first frame (line ${cache_at}, the frame is ${frame_at})"
	else
		fail "the cache is finished at line '${cache_at}' and the first frame at '${frame_at}'"
	fi
	# ITEM 5, THE DICTIONARY HALF: opened once per process, and the index is
	# read once with it.
	# ROUND 54 MADE IT A SHELF: one open of every dictionary this device has,
	# still exactly once, which is what keeps a broken folder on the card one
	# sentence rather than one per long press.
	dict_opens="$(LC_ALL=C grep -c "dict::Shelf::open(" "${RDR}" || true)"
	assert_eq "the dictionaries are opened exactly once per process" "1" "${dict_opens}"
fi

# 2. THE PRE-OPEN. One variable, spelled in exactly two files, and a reader
#    that starts parked takes no hook, opens no panel and draws no frame.
for f in "${MAIN}" "${RDR}"; do
	[ -f "${f}" ] || continue
	assert_contains "${f##*/} spells the pre-open's own variable" 		"$(cat "${f}")" 'const PARKED_VAR: &str = "LIBRA2_START_PARKED";'
done
parked_spellings="$(
	grep -rl "LIBRA2_START_PARKED" "${CRATE}/libra2-launcher/src" "${CRATE}/libra2-reader/src" 2>/dev/null | wc -l | tr -d ' '
)"
assert_eq "and nothing else in the crate spells it" "2" "${parked_spellings}"
if [ -f "${PANEL}" ]; then
	pn38="$(cat "${PANEL}")"
	assert_contains "the pre-open's policy is where the residency policy is" 		"${pn38}" "pub fn pre_open("
	assert_contains "and every refusal has a name" "${pn38}" "PreOpen::UnderTheFloor"
	assert_contains "with a test that walks all of them" 		"${pn38}" "fn the_current_read_is_opened_once_and_only_when_everything_allows_it"
	assert_contains "the floor it is held against is the floor that takes one down" 		"${pn38}" "kb >= MEMORY_FLOOR_KB"
fi
if [ -f "${RDR}" ]; then
	rdr38="$(cat "${RDR}")"
	assert_contains "a pre-opened reader runs at the lowest priority there is" 		"${rdr38}" "const PREOPEN_NICE: i32 = 19;"
	assert_contains "and gives it back when it is tapped" "${rdr38}" "renice(0);"
	assert_contains "it does not take the sleep hook until it is tapped" 		"${rdr38}" "A PRE-OPEN DOES NOT TAKE IT"
	assert_contains "and the panel is opened at the frame rather than at the start" 		"${rdr38}" "the panel, measured and then given straight back"
fi

# ---------------------------------------------------------------------------
heading "round 49: a document is not a book"

# ONE MODULE, COMPILED INTO BOTH SIDES, and the two spellings that have to
# agree are held here for `face.conf`'s and `cover.pgm`'s reason: the reader
# and the launcher share no module tree, and this file is where the pairs in
# this contract are checked.
OPENKIND="${CRATE}/libra2-ui/src/openkind.rs"
assert_file "there is one module that says what a book and a document are" "${OPENKIND}"
if [ -f "${OPENKIND}" ]; then
	ok49="$(cat "${OPENKIND}")"
	assert_contains "the variable is spelled once" "${ok49}" \
		'pub const KIND_VAR: &str = "LIBRA2_OPEN_KIND";'
	assert_contains "and the open file's key beside it" "${ok49}" \
		'pub const KIND_KEY: &str = "open-kind";'
	assert_contains "the two words are the only two" "${ok49}" \
		'pub const BOOK_WORD: &str = "book";'
	assert_contains "and a document is the other" "${ok49}" \
		'pub const DOCUMENT_WORD: &str = "document";'
	assert_contains "one place decides what a document costs" "${ok49}" \
		"pub fn keeps_shell_records(self) -> bool"
	assert_contains "and it imports nothing from the crate, so both sides get it" \
		"${ok49}" "Why this file imports nothing from the crate"
fi
# The module reaches the launcher, the reader and both harnesses.
for f in "${CRATE}/libra2-launcher/src/lib.rs" "${CRATE}/libra2-reader/src/lib.rs"; do
	[ -f "${f}" ] || continue
	assert_contains "${f#"${CRATE}"/} imports the shared module" "$(cat "${f}")" "pub use libra2_ui::openkind;"
done
if [ -f "${RDR}" ]; then
	rdr49="$(cat "${RDR}")"
	assert_contains "the reader trusts the launcher's word" "${rdr49}" \
		"THE READER TRUSTS THE LAUNCHER AND SAYS WHICH IT GOT"
	assert_contains "and says which one it got, in the log" "${rdr49}" \
		"openkind::said(kind, &book_path)"
	assert_contains "a document leaves the shell nothing" "${rdr49}" \
		"if !kind.keeps_shell_records() {"
	assert_contains "and the resume carries the kind off the open file" "${rdr49}" \
		"env(openkind::KIND_VAR, &req.kind)"
fi
if [ -f "${CRATE}/libra2-ui/src/hold.rs" ]; then
	assert_contains "the open file's fourth key is read on a resume" \
		"$(cat "${CRATE}/libra2-ui/src/hold.rs")" '"open-kind" => kind = v,'
fi
if [ -f "${MAIN}" ]; then
	mn49="$(cat "${MAIN}")"
	assert_contains "the launcher writes the key on every launch" "${mn49}" \
		"open-kind={}"
	assert_contains "and the variable beside LIBRA2_OPEN" "${mn49}" \
		"cmd.env(openkind::KIND_VAR, k.word());"
	assert_contains "the kind comes from the origin and the path" "${mn49}" \
		"fn open_kind(origin: openkind::Origin, path: &Path) -> openkind::Kind"
	assert_contains "and the records that are not books are dropped at the start" \
		"${mn49}" "recents::drop_documents("
fi
if [ -f "${CRATE}/libra2-ui/src/files.rs" ]; then
	assert_contains "the walk's own predicate answers about one path" \
		"$(cat "${CRATE}/libra2-ui/src/files.rs")" \
		"pub fn indexes(root: &Path, skip: &str, path: &Path) -> bool"
fi
if [ -f "${RECENTS}" ]; then
	assert_contains "and the cleanup takes the plate with the record" \
		"$(cat "${RECENTS}" "${CRATE}/libra2-ui/src/recents.rs")" \
		"pub fn drop_documents(dir: &Path, cache: &Path, is_book: impl Fn(&Path) -> bool)"
fi
if [ -f "${apps_md}" ]; then
	amd49="$(cat "${apps_md}")"
	assert_contains "the contract carries LIBRA2_OPEN_KIND" "${amd49}" \
		"LIBRA2_OPEN_KIND=book|document"
	assert_contains "with a section of its own" "${amd49}" \
		"4d. A book, or a document"
	assert_contains "and the open file's key in the worked example" "${amd49}" \
		"open-kind=book"
fi

# 3. DECODED IMAGES ONCE.
assert_file "the launcher has one decoded-image cache" "${IMGCACHE}"
if [ -f "${IMGCACHE}" ]; then
	ic="$(cat "${IMGCACHE}")"
	assert_contains "keyed by the path, the size and the modification time" 		"${ic}" "pub struct Key {"
	assert_contains "bounded by count, derived from the screens that draw them" 		"${ic}" "pub const BOUND: usize = 2 * crate::library::GRID_TILES + crate::recents::SHOWN;"
	assert_contains "and the rescan stamp empties it" "${ic}" "pub fn stamped(&mut self,"
	for t in a_picture_is_decoded_once_and_then_read_out_of_the_cache 		the_same_path_with_a_new_file_under_it_is_a_miss 		the_least_recently_used_picture_is_the_one_that_goes 		the_card_moving_empties_the_cache_and_the_first_look_does_not; do
		assert_contains "with a test for ${t}" "${ic}" "fn ${t}("
	done
fi
if [ -f "${MAIN}" ]; then
	mn38="$(cat "${MAIN}")"
	assert_contains "My Library's covers come out of it" 		"${mn38}" "self.plates.borrow_mut().get_or_insert(key,"
	assert_contains "and it says why the key is the file and not the plate number" 		"$(cat "${IMGCACHE}")" "keyed by the file"
fi
if [ -f "${RECENTS}" ]; then
	rc38="$(cat "${RECENTS}" "${CRATE}/libra2-ui/src/recents.rs")"
	assert_contains "Home's row comes out of the same store" "${rc38}" "pub struct Plates {"
	assert_contains "and the row and the stack share one fetch" 		"${rc38}" "THE PICTURES ARE FETCHED ONCE FOR BOTH MODELS"
fi

# 4. THE INDEX IN MEMORY.
if [ -f "${LIBRARYRS}" ]; then
	lb38="$(cat "${LIBRARYRS}")"
	assert_contains "opening My Library has three answers" "${lb38}" "pub enum Open {"
	assert_contains "and the rule is a function a test can walk" 		"${lb38}" "pub fn on_open(mounted: bool, moved: bool, records: bool) -> Open"
	assert_contains "with that test" 		"${lb38}" "fn opening_my_library_walks_the_card_only_when_it_has_moved"
fi
if [ -f "${SHARERS}" ]; then
	sr38="$(cat "${SHARERS}")"
	assert_contains "the stamp comparison is a function of its own" 		"${sr38}" "pub fn moved(last: Option<&Stamp>, now: Option<&Stamp>) -> bool"
fi
if [ -f "${MAIN}" ]; then
	mn38="$(cat "${MAIN}")"
	assert_contains "My Library opens from memory" "${mn38}" "s.opened(Some(&data));"
	assert_contains "and the records are re-read when something could have written one" 		"${mn38}" "fn records_may_have_moved(&mut self)"
fi

if [ -f "${DOC38}" ]; then
	d38="$(cat "${DOC38}")"
	assert_contains "the round is written down" "${d38}" "# Round 38"
	assert_contains "and it says nothing has been on a device" 		"${d38}" "NOTHING HERE HAS BEEN ON A DEVICE"
	assert_contains "it carries the engine cache's own measured numbers" "${d38}" "72,704"
	assert_contains "and the dictionary's" "${d38}" "3,021,180"
else
	fail "docs/round-38-caches.md is not there"
fi

# ---------------------------------------------------------------------------
heading "round 39b: the thumbnail is the jacket, and every frame hugs it"

# The defect, from round 39's own second pass (DEVIATIONS 452, last paragraph):
# the launcher's plate rule was right and what it was handed was wrong. The
# reader wrote every `<sha>.thumb.pgm` as the jacket centred on a paper card of
# exactly 256 by 339, so the only aspect anything downstream could read was the
# card's 0.755 and every plate came out the card's shape with the paper painted
# into the picture. Stock hugs: on screen_012 every frame is its cover's outline
# plus the hairline.
DOC39B="${REPO}/docs/round-39b-thumbnails.md"
SCREENSUI="${CRATE}/libra2-ui/ui/screens.slint"

if [ -f "${RFACE}" ]; then
	rf39="$(cat "${RFACE}")"
	assert_contains "the thumbnail is written at the jacket's own size" \
		"${rf39}" "Cover::Rendered(w, h, rows) => match pgm(w, h, rows)"
	assert_contains "and so is the one --thumb writes" \
		"${rf39}" "ROUND 39B: THE JACKET AT ITS OWN SIZE, and no paper round it."
	assert_contains "a plate from before this round is owed a rewrite" \
		"${rf39}" "pub fn is_padded_plate(path: &Path) -> bool"
	assert_contains "and the file is asked about itself, not its name" \
		"${rf39}" "thumb: !thumb.is_file() || is_padded_plate(thumb),"
	assert_contains "the signature is paper on ONE pair of edges" \
		"${rf39}" "sides != ends"
	assert_contains "with the test that walks a white border past it" \
		"${rf39}" "fn a_padded_plate_is_told_from_a_jacket_and_from_a_white_border"
fi

if [ -f "${HOMERS}" ]; then
	hm39="$(cat "${HOMERS}")"
	assert_contains "one width rule for all three surfaces" \
		"${hm39}" "pub fn plate_w(height: f32, cover: Option<(u32, u32)>) -> f32"
	assert_contains "and the slots keep their stock positions" \
		"${hm39}" "pub fn row_slot_x(i: usize) -> f32"
	assert_contains "with a narrower plate centred in one" \
		"${hm39}" "pub fn slot_plate_x(at: f32, slot: f32, plate: f32) -> f32"
	assert_contains "and the test that says so" \
		"${hm39}" "fn the_row_and_the_grid_hug_their_jackets_in_slots_that_stay_put"
fi

if [ -f "${RECENTS}" ]; then
	rc39="$(cat "${RECENTS}" "${CRATE}/libra2-ui/src/recents.rs")"
	assert_contains "the row publishes each book's own plate width" \
		"${rc39}" "cover_w: crate::home::plate_w(crate::home::COVER_H, size),"
fi
if [ -f "${LIBRARYRS}" ]; then
	lb39="$(cat "${LIBRARYRS}")"
	assert_contains "and so does My Library's grid" \
		"${lb39}" "cover_w: crate::home::plate_w(COVER_H, size),"
fi
if [ -f "${SCREENSUI}" ]; then
	sc39="$(cat "${SCREENSUI}")"
	assert_contains "the row's plate is the jacket's width, centred in the slot" \
		"${sc39}" "x: Math.round((Theme.home-cover-w - book.cover-w) / 1px / 2) * 1px;"
	assert_contains "a plate that hugs fills its frame and one that does not is fitted" \
		"${sc39}" "image-fit: root.hugs ? ImageFit.fill : ImageFit.contain;"
fi
if [ -f "${LIBUI}" ]; then
	lu39="$(cat "${LIBUI}")"
	assert_contains "the grid's tile is the jacket's width, centred in its slot" \
		"${lu39}" "x: Math.round((Theme.lib-cover-w - self.width) / 1px / 2) * 1px;"
	assert_contains "and the list row's measured box fits rather than fills" \
		"${lu39}" "hugs: false;"
fi

if [ -f "${DOC39B}" ]; then
	d39b="$(cat "${DOC39B}")"
	assert_contains "the round is written down" "${d39b}" "# Round 39b"
	assert_contains "with the band list re-measured" "${d39b}" "242..580"
	assert_contains "and it says nothing has been on a device" \
		"${d39b}" "NOTHING HERE HAS BEEN ON A DEVICE"
else
	fail "docs/round-39b-thumbnails.md is not there"
fi

# ---------------------------------------------------------------------------
heading "round 43: a page that is one image is drawn the way stock draws one"

DOC43="${REPO}/docs/reader/round-43-full-page-image.md"
SHIMH="${REPO}/mainline/src/crengine-shim/crengine_shim.h"
SHIMC="${REPO}/mainline/src/crengine-shim/crengine_shim.cpp"
SHIMTEST="${REPO}/mainline/src/crengine-shim/test/shim_test.c"
MAKEBOOK="${REPO}/mainline/src/crengine-shim/test/make-book.py"
CREDOC="${REPO}/mainline/src/crengine-rs/crengine/src/document.rs"
PAGE43="${CRATE}/libra2-reader/src/page.rs"

if [ -f "${SHIMH}" ] && [ -f "${SHIMC}" ]; then
	sh43="$(cat "${SHIMH}")"
	sc43="$(cat "${SHIMC}")"
	assert_contains "the shim answers one question about the page" "${sh43}" \
		"int cre_page_sole_image(cre_view* v, unsigned char* buf, size_t len,"
	assert_contains "and not being one image is an answer, not a failure" \
		"${sh43}" "#define CRE_ERR_NOT_ONE_IMAGE -9"
	assert_contains "a non-breaking space is whitespace" "${sc43}" "c == 0x00A0"
	assert_contains "and the node forEach cannot reach is looked at too" \
		"${sc43}" "collect_image(range->getEnd().getNode(), found.seen, found.image);"
	assert_contains "itself and not its subtree, which the first draft got wrong" \
		"${sc43}" "ITSELF AND NOT ITS"
fi

if [ -f "${CREDOC}" ]; then
	cd43="$(cat "${CREDOC}")"
	assert_contains "the binding turns the refusal into Ok(None)" "${cd43}" \
		"if rc == sys::CRE_ERR_NOT_ONE_IMAGE {"
	assert_contains "with the same shape Document::cover has" "${cd43}" \
		"pub fn page_sole_image(&mut self, width: u32, height: u32) -> Result<Option<Grey>>"
fi

if [ -f "${GEOM}" ]; then
	gm43="$(cat "${GEOM}")"
	assert_contains "the box is a measurement off stock's own capture" "${gm43}" \
		"pub const IMAGE_BOX_FROM_BOTTOM: usize = 215;"
	assert_contains "and it is not the text box" "${gm43}" "pub fn image_box(&self) -> Rect"
	assert_contains "the fit is pure, so a test can hold it to stock" "${gm43}" \
		"pub fn fit_centred(box_: Rect, iw: u32, ih: u32) -> Rect"
	assert_contains "with that test" "${gm43}" \
		"fn a_full_page_image_lands_where_stocks_does"
fi

if [ -f "${PAGE43}" ]; then
	pg43="$(cat "${PAGE43}")"
	assert_contains "the reader draws such a page itself" "${pg43}" \
		"fn draw_full_page_image("
	assert_contains "before the quantiser, so the picture is body grey too" \
		"${pg43}" "match self.draw_full_page_image(doc)"
	assert_contains "and a failure is a line, not a refusal" "${pg43}" \
		"The page stands as the engine drew it."
fi

if [ -f "${MAKEBOOK}" ] && [ -f "${SHIMTEST}" ]; then
	mb43="$(cat "${MAKEBOOK}")"
	st43="$(cat "${SHIMTEST}")"
	assert_contains "the fixture is five chapters, one per answer" "${mb43}" \
		"def write_plates_book(out):"
	assert_contains "with a plate at stock's own 0.665" "${mb43}" "PLATE_W = 532"
	assert_contains "and the headless test walks all five" "${st43}" \
		"const int want_ok[5] = { 1, 1, 0, 0, 0 };"
	assert_contains "finding the book beside the one it was given" "${st43}" \
		"book-plates.epub"
fi

if [ -f "${DOC43}" ]; then
	d43="$(cat "${DOC43}")"
	assert_contains "the round is written down" "${d43}" "# Round 43"
	assert_contains "with the drawn box against stock's" "${d43}" "828x1245"
	assert_contains "and it says nothing has been on a device" \
		"${d43}" "NOTHING HERE HAS BEEN ON A DEVICE"
else
	fail "docs/reader/round-43-full-page-image.md is not there"
fi

# ---------------------------------------------------------------------------
heading "round 44: the chapter opener, and the body face is the device's"

DOC44="${REPO}/docs/reader/round-44-chapter-opener.md"
TYPO44="${CRATE}/libra2-ui/src/typography.rs"
VIEW44="${CRATE}/libra2-reader/src/view.rs"

if [ -f "${SHIMC}" ] && [ -f "${SHIMH}" ]; then
	sc44="$(cat "${SHIMC}")"
	sh44="$(cat "${SHIMH}")"
	assert_contains "the body face is one rule on body and p" "${sc44}" \
		"body, p { font-family: "
	assert_contains "and the round says why it is no longer the universal selector" \
		"${sc44}" "ROUND 44 CHANGED THE FONT RULE, AND BOTH HALVES OF IT."
	assert_contains "the family is named rather than inherited" "${sc44}" \
		"the value is the FAMILY NAME rather than"
	# Round 44's promotion is GONE and round 44b's block below is where the
	# three assertions that stood here went. What is still round 44's, and is
	# still true, is that a border is a style and a width and that the count is
	# a number a caller can read.
	assert_contains "a border is a style AND a width" "${sc44}" \
		"static bool has_border(const css_style_ref_t& style)"
	assert_contains "and the count is a number a caller can read" "${sh44}" \
		"int cre_inline_borders(cre_view* v, int* out);"
fi

if [ -f "${TYPO44}" ]; then
	ty44="$(cat "${TYPO44}")"
	assert_contains "only Publisher Default appends no rule" "${ty44}" \
		"let face_chosen = !matches!(t.face, Some(Face::Publisher));"
	assert_contains "the dropdown shows the face in force, by name" "${ty44}" \
		"pub fn shown_face(&self, device: &Typography, fallback: &str) -> Face"
	assert_contains "the ruling is written down where the policy is" "${ty44}" \
		"ROUND 44 CHANGED THE FACE, AND ONLY THE FACE"
	assert_contains "with the test that walks all three answers" "${ty44}" \
		"fn the_body_face_is_the_devices_and_publisher_default_is_the_way_back"
fi

if [ -f "${VIEW44}" ]; then
	vw44="$(cat "${VIEW44}")"
	assert_contains "and the list ticks the same row the dropdown shows" \
		"${vw44}" "t.shown_face(&self.device_type, &self.fallback)"
fi

if [ -f "${MAKEBOOK}" ] && [ -f "${SHIMTEST}" ]; then
	mb44="$(cat "${MAKEBOOK}")"
	st44="$(cat "${SHIMTEST}")"
	assert_contains "the fixture carries the bench book's own CSS" "${mb44}" \
		"border-bottom: double 7px #bdbec0"
	assert_contains "with a heading whose margin-top is the 10 per cent" "${mb44}" \
		"margin-top: 10%;"
	assert_contains "and one with no margin at all, so the 10 per cent is a subtraction" \
		"${mb44}" ".h2d { font-family:"
	assert_contains "the prose carries no descender, so a baseline is findable" \
		"${mb44}" "THE PROSE CARRIES NO DESCENDER AND NO COMMA"
	assert_contains "the headless test measures the numeral and the baseline" \
		"${st44}" "opener-margin-top-10-percent"
	assert_contains "and says why the four pixel test is the bench's" "${st44}" \
		"REPORTED AND NOT"
fi

if [ -f "${DOC44}" ]; then
	d44="$(cat "${DOC44}")"
	assert_contains "the round is written down" "${d44}" "# Round 44"
	assert_contains "with what the engine did with the 10 per cent" "${d44}" \
		"opener-margin-top-10-percent: 108"
	assert_contains "and with the inline padding" "${d44}" \
		"opener-inline-top-padding: 43"
	assert_contains "and the target it does not meet, said out loud" "${d44}" \
		"THE FOUR PIXEL TARGET IS NOT MET"
	assert_contains "and that page numbers are not a target" "${d44}" \
		"adobe-pages=off"
	assert_contains "and it says nothing has been on a device" \
		"${d44}" "NOTHING HERE HAS BEEN ON A DEVICE"
else
	fail "docs/reader/round-44-chapter-opener.md is not there"
fi

# ---------------------------------------------------------------------------
heading "round 44b: the inline border is drawn, and the padding is on the line"

DOC44B="${REPO}/docs/reader/round-44b-inline-borders.md"
PATCH44B="${REPO}/mainline/src/crengine-shim/patches/0001-inline-borders-are-drawn.patch"
BUILDCRE="${REPO}/scripts/in-container/build-crengine.sh"

# THE POINT OF THIS BLOCK. Round 44 drew an inline border by making the span a
# box, and a box wraps its own text: the bench's part title came out with the
# word "Part" broken in half. Round 44b takes the promotion out and changes the
# ENGINE, which is a first for this repository, so what is checked here is that
# the change is carried as a patch the build applies to a pinned checkout, that
# nothing is left promoting anything, and that the fixture and the headless
# test measure the page the round was sent back for.

assert_file "the engine patch is in the shim's own tree" "${PATCH44B}"
if [ -f "${PATCH44B}" ]; then
	pt="$(cat "${PATCH44B}")"
	assert_contains "it patches the line layout" "${pt}" "crengine/src/lvtextfm.cpp"
	assert_contains "and the render, where the border styles are read" "${pt}" \
		"crengine/src/lvrend.cpp"
	assert_contains "it draws one line fragment at a time" "${pt}" \
		"DrawInlineFragmentBorder"
	assert_contains "it gives the padding its space on the line" "${pt}" \
		"applyInlinePaddings"
	assert_contains "and the fragment rule is pure, so it can be tested" "${pt}" \
		"lvtextInlineFragmentBox"
fi

if [ -f "${BUILDCRE}" ]; then
	bc="$(cat "${BUILDCRE}")"
	assert_contains "the build applies the patches" "${bc}" \
		'git -c safe.directory='
	assert_contains "after putting the checkout back to the pin, so it is idempotent" \
		"${bc}" 'checkout --quiet -- .'
	assert_contains "and a patch that will not apply is fatal" "${bc}" \
		"would not apply to crengine-ng at"
fi

if [ -f "${SHIMC}" ] && [ -f "${SHIMH}" ]; then
	sc44b="$(cat "${SHIMC}")"
	sh44b="$(cat "${SHIMH}")"
	assert_contains "the shim counts bordered spans and does nothing to them" \
		"${sc44b}" "static int count_inline_borders(ldomNode* node)"
	assert_not_contains "the promotion is gone" "${sc44b}" "promote_inline_borders"
	assert_not_contains "and so is the style attribute it wrote" "${sc44b}" \
		'display: inline-block;'
	assert_not_contains "and the second render it needed" "${sc44b}" \
		"forceReinitStyles"
	assert_contains "and the header says where the drawing went" "${sh44b}" \
		"mainline/src/crengine-shim/patches"
fi

if [ -f "${MAKEBOOK}" ] && [ -f "${SHIMTEST}" ]; then
	mb44b="$(cat "${MAKEBOOK}")"
	st44b="$(cat "${SHIMTEST}")"
	assert_contains "the fixture carries the part title's own CSS" "${mb44b}" \
		"padding-bottom: 1em; padding-left: 2.7em;"
	assert_contains "and the two spans of the bench's own h1" "${mb44b}" \
		'<span class="heading_break">WHIRLWIND</span>'
	assert_contains "and says where the 556 px comes from" "${mb44b}" \
		"leaving 556"
	assert_contains "the fragment rule is tested without a book" "${st44b}" \
		"lvtextInlineFragmentBox(100, 100, 60, 1, 1, 1, 20"
	assert_contains "at one fragment, two fragments and both ends of a line" \
		"${st44b}" "fragment-at-line-end"
	assert_contains "the part title is measured in ink" "${st44b}" \
		"opener-part-line-widths"
	assert_contains "with a rule under each fragment" "${st44b}" \
		"opener-part-rule-bands"
	assert_contains "and a rule wider than its own text by the span's padding" \
		"${st44b}" "opener-part-rule-%d-wider-by"
	assert_contains "and why cre_word_at cannot answer this" "${st44b}" \
		"still comes back whole"
fi

assert_file "the round is written down" "${DOC44B}"
if [ -f "${DOC44B}" ]; then
	d44b="$(cat "${DOC44B}")"
	assert_contains "it names the round" "${d44b}" "# Round 44b"
	assert_contains "and re-takes round 44's vertical numbers" "${d44b}" \
		"opener-inline-top-padding: 1"
	assert_contains "and the numeral's rule is still 455 px" "${d44b}" \
		"x 406..861"
	assert_contains "and the part title's two lines are measured" "${d44b}" \
		"opener-part-line-widths: 262 39"
	assert_contains "and the one thing the round could not give, said out loud" \
		"${d44b}" "THE WHOLE PART TITLE IS NOT ONE PAGE"
	assert_contains "and it says nothing has been on a device" "${d44b}" \
		"NOTHING HERE HAS BEEN ON A DEVICE"
fi

# ---------------------------------------------------------------------------
heading "round 58: the turn answers at once"

TURN="${CRATE}/libra2-reader/src/turn.rs"
DOC58="${REPO}/docs/reader/round-58-the-turn.md"
assert_file "the turn's own arithmetic is a module of its own" "${TURN}"
if [ -f "${TURN}" ]; then
	t58="$(cat "${TURN}")"
	# THE BRIEF'S TARGET IS A CONSTANT AND NOT A COMMENT, and the poll is
	# spent out of it: 250 of look and 350 of frame. At round 4's 500 the
	# target left 100 ms for a frame that costs about 260 on this device.
	assert_contains "the target is 600 ms from the daemon's write" "${t58}" \
		"pub const ANSWER_MS: u128 = 600;"
	assert_contains "the look at the file is 250 ms of it" "${t58}" \
		"pub const POLL_MS: i32 = 250;"
	assert_contains "a half turn is a repaint" "${t58}" "Kind::Repaint"
	assert_contains "and a quarter turn is a reflow" "${t58}" "Kind::Reflow"
	assert_contains "the page as it stands is fitted rather than cropped" "${t58}" \
		"pub fn letterbox("
	assert_contains "and its marks come with it" "${t58}" "pub fn moved("
fi

if [ -f "${CRATE}/libra2-reader/src/app.rs" ]; then
	rs58="$(cat "${CRATE}/libra2-reader/src/app.rs")"
	assert_contains "the reader carries the turn as a module of its own" \
		"$(cat "${CRATE}/libra2-reader/src/lib.rs")" 'pub mod turn;'
	assert_contains "and its Auto rotate wait IS the turn's own poll" "${rs58}" \
		"const AUTO_ROTATE_WAIT_MS: i32 = turn::POLL_MS;"
	# THE TWO FRAMES OF A TURN, and only the first of them flashes. The
	# panel is driven whole to paper when it turns, and the page that
	# replaces the letterboxed one seconds later goes down as a page turn
	# does: AUTO, partial, over what changed.
	turn_fn="$(awk '/^fn turn_panel\(/ { on = 1 } on { print } on && /^}$/ { exit }' \
		"${CRATE}/libra2-reader/src/app.rs")"
	# The CALL and not the word: the comments in that function name the
	# reasons too, so the count is taken on the qualified spelling the code
	# uses and a prose mention cannot pass for a paint.
	assert_eq "orientation uses full refresh paths" "2" \
		"$(printf '%s\n' "${turn_fn}" | LC_ALL=C grep -c 'refresh::Reason::Orientation')"
	assert_eq "orientation has no interim partial frame" "0" \
		"$(printf '%s\n' "${turn_fn}" | LC_ALL=C grep -c 'refresh::Reason::InPage')"
	assert_not_contains "so there is no second flash" "${turn_fn}" \
		"refresh::Reason::ScreenChange"
	assert_contains "the position is taken before the surface changes shape" \
		"${turn_fn}" "order.did(turn::Step::Position);"
	assert_contains "and put back after the engine has laid the book out again" \
		"${turn_fn}" "order.did(turn::Step::Back);"
	assert_contains "and the order is checked out loud rather than commented" \
		"${turn_fn}" "kept_the_position()"
fi

if [ -f "${DOC58}" ]; then
	d58="$(cat "${DOC58}")"
	assert_contains "the round note says what the doccache keys on" "${d58}" \
		"ldomDocCache"
	assert_contains "and that item 3 could not be built on it" "${d58}" \
		"cannot hold two parameter sets"
	assert_contains "and it says nothing has been on a device" "${d58}" \
		"NOTHING HERE HAS BEEN ON A DEVICE"
fi

heading "round 54 item 1: dictionaries on the card, and the .dict.dz they come in"

DICTCARD="${CRATE}/libra2-ui/fixtures/dict-card"
DOC54="${REPO}/docs/reader/round-54-dictionaries.md"
CONFRS="${CRATE}/libra2-ui/src/conf.rs"

# THE FOLDER A READER PUTS ONE IN, spelled once, and it is KOReader's own so a
# folder copied either way works as it is.
if [ -f "${DICT}" ]; then
	d54="$(cat "${DICT}")"
	assert_contains "the card's dictionaries are one folder each under dict" \
		"${d54}" 'CARD_DICT_DIR: &str = "/mnt/onboard/dict"'
	assert_contains "a compressed body is read rather than unpacked" \
		"${d54}" "struct DictZip"
	assert_contains "and the chunk table is gzip's own RA subfield" "${d54}" "RA subfield"
	assert_contains "which is read little endian, unlike the index beside it" \
		"${d54}" "fn le_int"
	assert_contains "the shelf is what a lookup asks" "${d54}" "pub struct Shelf"
	assert_contains "the book's own language decides the order" \
		"${d54}" "pub fn order(&self, book_language: &str)"
	assert_contains "and a region on the tag is the same language" \
		"${d54}" "pub fn primary_subtag"
	assert_contains "the language pair is DERIVED and says so" \
		"${d54}" "THE STARDICT SPEC HAS NO LANGUAGE FIELD"
	assert_contains "the off list is what the file keeps" "${d54}" "pub fn switched_off"
	assert_contains "and a broken folder is skipped and said once" \
		"${d54}" "fn a_folder_with_a_broken_ifo_is_skipped_and_said_once"
	assert_contains "the dictzip fixture is read a chunk at a time" \
		"${d54}" "fn a_dictzip_body_is_read_a_chunk_at_a_time"
	assert_contains "and the lookup binary searches by the FOLD alone" \
		"${d54}" "fn fold_cmp"
fi

# The inflater is the one this tree already has, with one more bound on it.
if [ -f "${ZIPRS}" ]; then
	z54="$(cat "${ZIPRS}")"
	assert_contains "one deflate decoder, with a second bound for a chunk" \
		"${z54}" "pub fn inflate_upto"
	assert_contains "and running out of bytes at a block boundary is the chunk ending" \
		"${z54}" "fn spent(&self)"
fi

# The three fixtures the round's own tests read, and the script that made the
# two that cannot be made in Rust.
assert_file "the card fixture's generator is checked in" "${DICTCARD}/make.py"
for f in plain-two/bench-plain.ifo plain-two/bench-plain.idx plain-two/bench-plain.dict \
	zipped-two/bench-zipped.ifo zipped-two/bench-zipped.idx zipped-two/bench-zipped.dict.dz \
	broken/bench-broken.ifo; do
	assert_file "the card fixture has ${f}" "${DICTCARD}/${f}"
done
# And the compressed one is a real gzip, which `file` alone can say.
if [ -f "${DICTCARD}/zipped-two/bench-zipped.dict.dz" ]; then
	magic="$(head -c 2 "${DICTCARD}/zipped-two/bench-zipped.dict.dz" | od -An -tx1 | tr -d ' \n')"
	assert_eq "and the .dict.dz begins with gzip's own two bytes" "1f8b" "${magic}"
	if command -v gzip >/dev/null 2>&1; then
		assert_ok "and gzip itself will decompress it" \
			gzip -t "${DICTCARD}/zipped-two/bench-zipped.dict.dz"
	fi
fi

# The switch, the page it is on and the file it is kept in.
if [ -f "${SETTINGS}" ]; then
	s54="$(cat "${SETTINGS}")"
	assert_contains "the sheet grows a page per screenful of dictionaries" \
		"${s54}" "pub fn pages(dicts: usize)"
	assert_contains "the band over them is DICTIONARIES" \
		"${s54}" 'BAND_DICTIONARIES: &str = "DICTIONARIES"'
	assert_contains "a switch is its own kind of row" "${s54}" "Switch,"
	assert_contains "and its press carries the folder" "${s54}" 'DICT_KEY: &str = "dictionary:"'
fi
if [ -f "${CONFRS}" ]; then
	c54="$(cat "${CONFRS}")"
	assert_contains "the file keeps the dictionaries that are OFF" \
		"${c54}" 'DICT_OFF_KEY: &str = "dictionary-off"'
	assert_contains "so a dictionary dropped on the card is on when it is found" \
		"${c54}" "THE OFF LIST AND NOT THE ON LIST"
fi
if [ -f "${RDR}" ]; then
	r54="$(cat "${RDR}")"
	assert_contains "the reader reads the book's own dc:language" "${r54}" "doc.language()"
	assert_contains "and a bench can point the card's folder somewhere else" \
		"${r54}" "LIBRA2_READER_DICTS"
fi

# ROUND 54 ITEM 2, THE SHELL'S TEXT SIZE, IS NOT HERE AND IS NOT ANYWHERE.
# It was dropped: the software renderer draws from glyphs baked at compile
# time, so three type sizes meant three sets of them, and rustc on the harness
# binaries died of memory doing it. DEVIATIONS 498 carries the measurement and
# the two runtime routes that exist. What is asserted instead is the boundary
# the item would have had to keep anyway, which is true today: the reader's
# book text is the book's own slider and nothing in the shell moves it.
if [ -f "${RDR}" ]; then
	r54b="$(cat "${RDR}")"
	assert_contains "the reader's own type is still the book's own slider" \
		"${r54b}" "font_px_override"
fi

if [ -f "${DOC54}" ]; then
	d54doc="$(cat "${DOC54}")"
	assert_contains "the round note says what a dictzip is" "${d54doc}" "full flush"
	assert_contains "and how the language pair is derived" "${d54doc}" "no language field"
	assert_contains "and that nothing has been on a device" "${d54doc}" \
		"NOTHING HERE HAS BEEN ON A DEVICE"
fi

# ---------------------------------------------------------------------------
heading "round 55: the contents with progress, and search across every book"

DOC55="${REPO}/docs/reader/round-55-contents-search.md"
WORDSRS="${CRATE}/libra2-ui/src/words.rs"
SEARCHRS="${CRATE}/libra2-launcher/src/search.rs"
SCANRS="${CRATE}/libra2-launcher/src/scan.rs"
CHAPTERRS="${CRATE}/libra2-reader/src/chapter.rs"

# --- ITEM 1: the bar under a contents row, REMOVED BY RULING -----------------
#
# Round 55 drew a bar under each contents entry; the ruling of 6 September
# 2026 ("what am I looking at under the chapter names and who asked for it?")
# took it off, because stock draws none. The one rule the round left behind
# is the chapter's length in one function, which the header band still uses.
if [ -f "${CHAPTERRS}" ]; then
	c55="$(cat "${CHAPTERRS}")"
	assert_contains "one function says how long a chapter is" \
		"${c55}" "pub fn span(pages: &[usize], i: usize, book_pages: usize)"
fi
if [ -f "${UI}" ]; then
	u55="$(cat "${UI}")"
	assert_not_contains "and no row of the contents carries a bar" "${u55}" "    bar: length,"
fi

# --- ITEM 2: the words of every book ---------------------------------------
assert_file "libra2-ui/src/words.rs is there" "${WORDSRS}"
if [ -f "${WORDSRS}" ]; then
	w55="$(cat "${WORDSRS}")"
	# THE PURE SET: it is read by the reader AND by the launcher, so it may
	# name neither the engine nor Slint nor anything else in this crate.
	bad55="$(LC_ALL=C grep -nE "^use crate::|^use (crengine|slint)" "${WORDSRS}" || true)"
	if [ -z "${bad55}" ]; then
		pass "words.rs imports nothing out of this crate, so both programs can hold it"
	else
		fail "words.rs imports something the shared set cannot have:"
		printf '%s\n' "${bad55}" | sed 's/^/          /'
	fi
	assert_contains "one file per book, under libra2-linux/index" \
		"${w55}" 'DIR: &str = "index"'
	assert_contains "and the launcher still computes no digest" \
		"${w55}" "this file computes no digest"
	assert_contains "the words are sorted and anchored, so a query is two reads" \
		"${w55}" "ANCHOR_STRIDE"
	assert_contains "a chunk is a page, and its position is what a tap goes to" \
		"${w55}" "pub struct Chunk"
	assert_contains "the header carries the book's size and time, so a stale index shows" \
		"${w55}" "pub fn describes(&self, size: u64, mtime: i64)"
	assert_contains "the budget is a total and the oldest is evicted" \
		"${w55}" "pub fn evict_to(&mut self, budget: u64)"
	assert_contains "an index of a book that has gone goes with it" \
		"${w55}" "pub fn retain(&mut self, on_card: &[PathBuf])"
	assert_contains "every word asked for must be in the book" \
		"${w55}" "EVERY WORD MUST BE THERE"
	assert_contains "the whole round trip is tested" \
		"${w55}" "fn a_book_is_written_and_one_word_finds_its_passage"
	assert_contains "including a word longer than an anchor's key" \
		"${w55}" "fn words_longer_than_an_anchor_are_still_found"
	assert_contains "a finished run is taken in without reading the directory again" \
		"${w55}" "A HEADER IS ONLY READ WHEN IT HAS TO BE"
fi
if [ -f "${CRATE}/libra2-reader/tests/reader-pure.rs" ]; then
	pure55="$(cat "${CRATE}/libra2-reader/tests/reader-pure.rs")"
	assert_contains "libra2-reader/tests/reader-pure.rs pulls words in" "${pure55}" "::words;"
fi

# THE READER WRITES THEM, because the engine is the only thing that can turn a
# book into text, and it names the file because it is the one with a digest.
if [ -f "${RDR}" ]; then
	r55="$(cat "${RDR}")"
	assert_contains "the reader has a third mode" "${r55}" 'Some("--words") => std::process::exit(words'
	assert_contains "which takes a DIRECTORY and names the file itself" \
		"${r55}" "let name = store::digest_of(&book_path);"
	assert_contains "a chunk is a page, from its position to the next page's" \
		"${r55}" "doc.range_text(mark, next)"
	assert_contains "and the usage line says all three modes" \
		"${r55}" "libra2-reader --words BOOK DIR"
	# AND THE OTHER HALF OF THE ROUND ON THIS SIDE: a book opened AT a place.
	assert_contains "the reader lands at a place as well as at a sheet" \
		"${r55}" "fn land_at_position"
	assert_contains "on a cold start" "${r55}" "let land_at = sheets::position(&open_to)"
	assert_contains "and on a resume" "${r55}" "land_at = sheets::position(&req.to)"
fi

# AND IT REALLY RUNS. The fixture book indexed by the armv7 binary under qemu,
# with the file read back by the same reader that wrote it: the name, the magic
# line, the book it says it is of, and the size of the whole thing, which is
# the figure the round note's budget is derived from.
WORDS_WORK="/tmp/libra2-reader-words-$$"
if [ ! -f "${RD}" ]; then
	: # already reported above
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	missing "qemu-arm-static is not in this image, so --words cannot be run"
elif [ ! -d "${PREVIEW_FONTS}" ] || [ ! -f "${PREVIEW_BOOK}" ] || [ ! -d "${PREVIEW_DATA}" ]; then
	missing "the test book or the engine data are not in the build volume (./mainline/build-crengine.sh)"
else
	rm -rf "${WORDS_WORK}"
	mkdir -p "${WORDS_WORK}/index" "${WORDS_WORK}/state"
	if LIBRA2_READER_FONTS="${PREVIEW_FONTS}" \
		LIBRA2_READER_DATA="${PREVIEW_DATA}" \
		LIBRA2_READER_STATE_DIR="${WORDS_WORK}/state" \
		qemu-arm-static "${RD}" --words "${PREVIEW_BOOK}" "${WORDS_WORK}/index" \
		>"${WORDS_WORK}/log.txt" 2>&1; then
		pass "the reader indexed the fixture book with no panel under it"
	else
		fail "--words would not run:"
		sed 's/^/          /' "${WORDS_WORK}/log.txt" | head -10
	fi
	wlog="$(cat "${WORDS_WORK}/log.txt" 2>/dev/null || true)"
	assert_contains "and said how many pages it read" "${wlog}" "indexed "
	# IT WRITES NOTHING ABOUT THE READER, which is `--thumb`'s own rule:
	# indexing a book nobody has opened must not make the device think
	# somebody has opened it. The engine's own cache and the settings file it
	# reads are not that and are left alone here.
	left="$(find "${WORDS_WORK}/state" -name '*.pos' -o -name 'face.conf' -o -name '*.home' 2>/dev/null | wc -l | tr -d ' ')"
	assert_eq "and it saved no position and wrote no record" "0" "${left}"
	wfile="$(find "${WORDS_WORK}/index" -type f | head -1)"
	if [ -n "${wfile}" ]; then
		wname="$(basename "${wfile}")"
		if printf '%s' "${wname}" | LC_ALL=C grep -qE '^[0-9a-f]{64}$'; then
			pass "the file is named after the book's own digest"
		else
			fail "the index file is called ${wname}, which is not a digest"
		fi
		assert_eq "it begins with the magic line" "libra2-words 1" \
			"$(head -1 "${wfile}")"
		assert_contains "and says which book it is of" \
			"$(sed -n '2,12p' "${wfile}")" "${PREVIEW_BOOK}"
		wbytes="$(wc -c <"${wfile}" | tr -d ' ')"
		bookbytes="$(wc -c <"${PREVIEW_BOOK}" | tr -d ' ')"
		printf '          the index is %s bytes for a book of %s\n' "${wbytes}" "${bookbytes}"
		# A BOUND AND NOT A MEASUREMENT: the index holds the book's own text
		# once, so it is the same order of magnitude as the book and never a
		# multiple of it. Ten times over would mean something is being written
		# twice.
		if [ "${wbytes}" -gt 0 ] && [ "${wbytes}" -lt $((bookbytes * 10)) ]; then
			pass "and it is the same order of size as the book it is of"
		else
			fail "the index is ${wbytes} bytes for a book of ${bookbytes}"
		fi
	else
		fail "--words wrote no file"
	fi
	rm -rf "${WORDS_WORK}"
fi

if [ -f "${SHEETS}" ]; then
	s55b="$(cat "${SHEETS}")"
	assert_contains "a place in the book travels in open-to, told by its slash" \
		"${s55b}" "pub fn position(word: &str) -> Option<&str>"
	assert_contains "and it is not one of the three destinations" \
		"${s55b}" "fn a_place_in_the_book_travels_as_the_word_the_contract_already_has"
fi
if [ -f "${REPO}/docs/apps.md" ]; then
	apps55="$(cat "${REPO}/docs/apps.md")"
	assert_contains "docs/apps.md carries the fourth kind of destination" \
		"${apps55}" "a PLACE"
	assert_contains "and says a leading slash is what tells it apart" \
		"${apps55}" "LEADING SLASH"
fi

# THE HOUSEKEEPING RUNS IT, after the covers, one book at a time, at nice 19.
if [ -f "${SCANRS}" ]; then
	sc55="$(cat "${SCANRS}")"
	assert_contains "the words are a third kind of job" "${sc55}" "    Words,"
	assert_contains "and they come after the covers" "${sc55}" "AND THE WORDS LAST (round 55)"
	assert_contains "a book tried once this session is not tried again" \
		"${sc55}" "pub tried: Vec<PathBuf>"
	assert_contains "a full shelf stops the round rather than thrashing" \
		"${sc55}" "self.shelf.of(&book.path).is_some() || self.shelf.has_room()"
	assert_contains "the run is niced to the bottom of the queue" \
		"${sc55}" "fn begin_words"
	assert_contains "and the launcher finds the file by looking for a new name" \
		"${sc55}" "self.words.shelf.take_new()"
fi

# THE PAGE, and the one thing on it that reads the card.
if [ -f "${SEARCHRS}" ]; then
	se55="$(cat "${SEARCHRS}")"
	assert_contains "IN BOOKS is the fourth band" "${se55}" 'Kind::InBook => "IN BOOKS"'
	assert_contains "and it comes last, because five rows fit above the board" \
		"${se55}" "IN BOOKS IS LAST"
	assert_contains "a row of it opens the book at the word" \
		"${se55}" "BookAt(PathBuf, String)"
	assert_contains "the sweep runs a slice a pass, where the loop is" \
		"${se55}" "pub const SWEEP_SLICE"
	assert_contains "typing does not read the card" "${se55}" "WHAT IT DOES NOT DO IS READ THE CARD"
	assert_contains "and the folding is one rule now" "${se55}" "pub use crate::words::fold;"
	assert_contains "the fourth band is tested over a real index" \
		"${se55}" "fn the_words_inside_the_books_are_the_last_band_and_the_commit_key_asks_for_them"
fi
if [ -f "${SHEETS}" ]; then
	s55c="$(cat "${SHEETS}")"
	assert_contains "and a result quotes a passage by one rule as well" \
		"${s55c}" "crate::words::snippet(paragraph, needle, SNIPPET)"
fi
if [ -f "${CRATE}/libra2-ui/ui/keyboard.slint" ]; then
	kb55="$(cat "${CRATE}/libra2-ui/ui/keyboard.slint")"
	assert_contains "the commit key is its own question" "${kb55}" "callback committed();"
	assert_contains "and Go is what raises it" "${kb55}" "accepted => { root.committed(); }"
fi
if [ -f "${CRATE}/libra2-launcher/src/library.rs" ]; then
	lib55="$(cat "${CRATE}/libra2-launcher/src/library.rs")"
	assert_contains "My Library says how far the indexing has got" \
		"${lib55}" "pub fn indexing_line(done: usize, total: usize)"
	assert_contains "and never over a fault" "${lib55}" "IT NEVER STANDS OVER A FAULT"
fi

if [ -f "${DOC55}" ]; then
	d55="$(cat "${DOC55}")"
	assert_contains "the round note measures the index" "${d55}" "bytes per book"
	assert_contains "and the query" "${d55}" "Query time"
	assert_contains "and says nothing has been on a device" \
		"${d55}" "NOTHING HERE HAS BEEN ON A DEVICE"
else
	fail "docs/reader/round-55-contents-search.md is missing"
fi

heading "round 58b: the relayout itself, and one draw"

DOC58B="${REPO}/docs/reader/round-58b-the-relayout.md"
PATCH58B="${REPO}/mainline/src/crengine-shim/patches/0002-the-node-storage-is-a-setting-and-its-traffic-is-counted.patch"
assert_file "the round note carries the measurement table" "${DOC58B}"
assert_file "the engine's change is a patch and not an edit" "${PATCH58B}"

if [ -f "${PATCH58B}" ]; then
	p58b="$(cat "${PATCH58B}")"
	# THE FOUR FILES IT TOUCHES, and what each is for: the public declaration,
	# the private one the two storage files share, the setting and the
	# counters, and the two calls that are the compressor and the cache file.
	assert_contains "it declares the setting in a public header" "${p58b}" \
		"crengine/include/lvtinynodecollection.h"
	assert_contains "and the counters where the storage can reach them" "${p58b}" \
		"crengine/src/lvtinydom/lvtinydom_private.h"
	assert_contains "the storage's size becomes a setting" "${p58b}" \
		"void setNodeStorageSize(lUInt32 bytes);"
	assert_contains "with the build's own DOC_BUFFER_SIZE as its default" "${p58b}" \
		"_nodeStorageSize = DOC_BUFFER_SIZE"
	assert_contains "and the chunk write is timed where it happens" "${p58b}" \
		"crengine/src/lvtinydom/ldomtextstoragechunk.cpp"
	assert_contains "which is a count and a clock and changes no decision" "${p58b}" \
		"noteNodeStorageWrite"
	assert_contains "and the read back beside it" "${p58b}" "noteNodeStorageRead"
	# AND WHERE THE RENDER'S OWN TIME WENT, which is what the table asked for
	# once it had said the storage was not the cost.
	assert_contains "the render's four phases are timed where they happen" "${p58b}" \
		"crengine/src/lvtinydom/ldomdocument.cpp"
	assert_contains "the styles are one of them" "${p58b}" "RENDER_PHASE_STYLES"
	assert_contains "and the formatter another" "${p58b}" "RENDER_PHASE_FORMAT"
fi

if [ -f "${SHIMH}" ]; then
	h58b="$(cat "${SHIMH}")"
	for fn in cre_set_storage_mb cre_storage_traffic cre_render_phases; do
		assert_contains "the shim declares ${fn}" "${h58b}" "${fn}("
	done
	assert_contains "the storage call says when it has to be called" "${h58b}" \
		"read when a DOCUMENT IS CONSTRUCTED"
	assert_contains "and what the traffic is for" "${h58b}" \
		"leaves the formatter's own share of it"
fi

if [ -f "${TURN}" ]; then
	t58b="$(cat "${TURN}")"
	# ITEM 3: one draw when one draw is enough, decided from a measurement
	# rather than from an assumption about long books.
	assert_contains "a page's own cost is a constant and not a guess" "${t58b}" \
		"pub const PAGE_MS: u128 = 280;"
	assert_contains "the decision is a function" "${t58b}" "pub fn draws(_c: Cost) -> Draws"
	assert_contains "and it is made of what this book last cost" "${t58b}" \
		"pub relayout_ms: Option<u128>,"
	assert_contains "an unmeasured book also presents one settled frame" "${t58b}" \
		"assert_eq!(draws(Cost { waited_ms: 0, relayout_ms: None, other_layout_ready: false }), Draws::Once);"
	# ITEM 4: a turn during a relayout.
	assert_contains "a turn that arrives during a relayout is recorded" "${t58b}" \
		"pub struct Wanted<T>"
	assert_contains "the last one wins" "${t58b}" "THE LAST ONE WINS"
	assert_contains "and a turn given up says so in the order" "${t58b}" "    Again,"
fi

if [ -f "${CRATE}/libra2-reader/src/app.rs" ]; then
	rs58b="$(cat "${CRATE}/libra2-reader/src/app.rs")"
	# The measuring verb, which is how the round's table was taken and is not
	# behind a feature that ships differently.
	assert_contains "the reader can be asked what a turn of a book costs" "${rs58b}" \
		'Some("--relayout") => std::process::exit(relayout(&args[1..])),'
	assert_contains "and it writes nothing at all" "${rs58b}" \
		"not the position, not \`face.conf\`,"
	assert_contains "the turn decides how many frames it is worth" "${turn_fn}" \
		"let draws = turn::draws(cost);"
	assert_contains "and remembers what the relayout cost" "${turn_fn}" \
		"v.relayout_ms = Some(relayout);"
	assert_contains "the device is looked at again before the engine is called" \
		"${turn_fn}" "order.did(turn::Step::Again);"
	assert_contains "where the relayout's own time went is in the log" \
		"${turn_fn}" "ms of styles, {rend} ms of render methods"
fi

if [ -f "${STORERS}" ]; then
	st58b="$(cat "${STORERS}")"
	assert_contains "the relayout is kept in the book's own sidecar" "${st58b}" \
		'pub const RELAYOUT_KEY: &str = "relayout";'
	assert_contains "and read back from it" "${st58b}" "pub fn load_relayout("
	assert_contains "it is written with the position and never on its own" "${st58b}" \
		"IT IS WRITTEN WITH THE POSITION AND NEVER ON ITS OWN"
fi

if [ -f "${BOOKRS}" ]; then
	bk58b="$(cat "${BOOKRS}")"
	assert_contains "the node storage budget is a constant with a reason" "${bk58b}" \
		"pub const STORAGE_MB: u32"
	assert_contains "and the engine is told it before the open" "${bk58b}" \
		"engine.set_storage_mb(s.storage_mb)"
fi

if [ -f "${DOC58B}" ]; then
	d58b="$(cat "${DOC58B}")"
	assert_contains "the round note carries the four settings" "${d58b}" \
		"LIBRA2_READER_STORAGE_MB"
	assert_contains "and it splits the render from the storage" "${d58b}" \
		"the formatter"
	assert_contains "and says which figures came off the device" "${d58b}" \
		"ON THE DEVICE"
fi

# ---------------------------------------------------------------------------
heading "round 58c: two layouts of one book, and the styles a rotation cannot change"

DOC58C="${REPO}/docs/reader/round-58c-two-layouts.md"
PATCH58C="${REPO}/mainline/src/crengine-shim/patches/0003-the-styles-a-rotation-cannot-change-and-a-second-document.patch"
ASIDERS="${REPO}/mainline/src/crengine-rs/crengine/src/aside.rs"
assert_file "the round note carries the before and after tables" "${DOC58C}"
assert_file "the engine's change is a patch and not an edit" "${PATCH58C}"
assert_file "the second layout is a module of its own in the binding" "${ASIDERS}"

if [ -f "${PATCH58C}" ]; then
	p58c="$(cat "${PATCH58C}")"
	# ITEM 1: THE STYLES A ROTATION CANNOT CHANGE. checkRenderContext answered
	# one bool over six fields, so render could not tell a page that changed
	# shape from a book whose styles changed. It says which now.
	assert_contains "it changes the render's own file" "${p58c}" \
		"crengine/src/lvtinydom/ldomdocument.cpp"
	assert_contains "and declares the bits in the document's header" "${p58c}" \
		"crengine/include/ldomdocument.h"
	assert_contains "the page size has bits of its own" "${p58c}" \
		"RENDER_CONTEXT_PAGE_SIZE"
	assert_contains "the check reports which of the six moved" "${p58c}" \
		"bool checkRenderContext(int* changed"
	assert_contains "and the render skips the styles when only the size did" "${p58c}" \
		"bool page_size_only ="
	assert_contains "it says why no style can depend on the width" "${p58c}" \
		"NOT ONE COMPUTED STYLE IN A BOOK DEPENDS ON HOW WIDE THE PAGE IS"
	assert_contains "and where a viewport length is resolved instead" "${p58c}" \
		"lengthToPx"
	assert_contains "the render methods are kept, with the reason" "${p58c}" \
		"initNodeRendMethodRecursive() below is NOT skipped"
	assert_contains "the formatted text cache is cleared in both cases" "${p58c}" \
		"IN BOTH CASES"
	assert_contains "and a document that has never been rendered keeps nothing" \
		"${p58c}" "has no styles to keep"
	# ITEM 2: A DOCUMENT THAT MAY NOT HAVE A CACHE FILE, because the cache is
	# one file per BOOK and two layouts of one book would share it.
	assert_contains "a document can be refused a cache file" "${p58c}" \
		"_docCacheAllowed"
	assert_contains "and the reason is that the cache is keyed on the book" \
		"${p58c}" "TWO documents of ONE book map to ONE cache file"
	assert_contains "both places a cache file is made are gated" "${p58c}" \
		"Not opening a cache file: this document may not have one"
	assert_contains "including the one that creates it" "${p58c}" \
		"Not creating a cache file: this document may not have one"
	assert_contains "the view carries it to the document it builds" "${p58c}" \
		"setDocumentCacheAllowed"
fi

if [ -f "${SHIMH}" ]; then
	h58c="$(cat "${SHIMH}")"
	assert_contains "the shim declares cre_set_document_cache" "${h58c}" \
		"cre_set_document_cache("
	assert_contains "and says why a caller would ever turn it off" "${h58c}" \
		"TWO documents of ONE book map to ONE"
	assert_contains "and that it costs a parse" "${h58c}" \
		"PARSES its book"
fi

if [ -f "${ASIDERS}" ]; then
	as58c="$(cat "${ASIDERS}")"
	assert_contains "the second layout is a type" "${as58c}" "pub struct Aside"
	assert_contains "it can be put where the front one is" "${as58c}" \
		"pub fn go_to_position"
	assert_contains "it says why it lives inside the engine" "${as58c}" \
		"Why it lives inside the engine"
	assert_contains "and that it has no cache file" "${as58c}" \
		"It has no document cache"
	assert_contains "and no thread of its own" "${as58c}" \
		"It is on the caller's own thread"
fi

if [ -f "${TURN}" ]; then
	t58c="$(cat "${TURN}")"
	assert_contains "the reader knows what the other layout is" "${t58c}" \
		"pub enum Other"
	assert_contains "open and owing a layout is not ready" "${t58c}" "    Owed((usize, usize))"
	assert_contains "a setting change costs the layout and not the document" \
		"${t58c}" "pub fn went_stale"
	assert_contains "the decision hears about it" "${t58c}" \
		"pub other_layout_ready: bool,"
	assert_contains "and names which of the three reasons it was" "${t58c}" \
		"pub enum Because"
	assert_contains "a ready layout is not weighed against the budget" "${t58c}" \
		"A READY LAYOUT IS NOT WEIGHED AGAINST THE BUDGET"
	assert_contains "the memory is measured against the residency floor" "${t58c}" \
		"pub fn room_for_a_second_layout"
	assert_contains "and a device that cannot measure it has no room" "${t58c}" \
		"cannot measure available memory for a second layout"
	assert_contains "the idle wait is round 52's own ten seconds" "${t58c}" \
		"pub const SECOND_LAYOUT_IDLE_MS: u128 = 10_000;"
fi

if [ -f "${CRATE}/libra2-reader/src/app.rs" ]; then
	rs58c="$(cat "${CRATE}/libra2-reader/src/app.rs")"
	assert_contains "the turn swaps to the other layout when there is one" \
		"${turn_fn}" "match doc.swap_aside()"
	assert_contains "and a swap does not measure this book's relayout" "${turn_fn}" \
		"if !swapped {"
	assert_contains "the document left behind is the other layout now" "${turn_fn}" \
		"(true, _) => turn::Other::Ready(was),"
	assert_contains "and one that could not swap owes a layout" "${turn_fn}" \
		"(false, true) => turn::Other::Owed(was),"
	assert_contains "the stamp names why the turn drew what it drew" "${turn_fn}" \
		"draws.as_str()"
	assert_contains "the second layout is opened at idle" "${rs58c}" \
		"turn::SECOND_LAYOUT_IDLE_MS"
	assert_contains "guarded by the residency floor" "${rs58c}" \
		"turn::room_for_a_second_layout("
	assert_contains "and a device without the room says so" "${rs58c}" \
		"no second layout of this book:"
	assert_contains "a park gives the second layout back" "${rs58c}" \
		"the second layout of this book is given back with the panel"
	assert_contains "the measuring verb can take both layouts" "${rs58c}" \
		"libra2-reader --relayout BOOK [TURNS] [--two]"
fi

if [ -f "${CRATE}/libra2-reader/src/view.rs" ]; then
	v58c="$(cat "${CRATE}/libra2-reader/src/view.rs")"
	assert_contains "the view carries what the other layout is" "${v58c}" \
		"pub other: crate::turn::Other,"
fi

if [ -f "${BOOKRS}" ]; then
	bk58c="$(cat "${BOOKRS}")"
	assert_contains "the second layout is opened through one function" "${bk58c}" \
		"pub fn open_aside("
	assert_contains "and laid out again through another" "${bk58c}" \
		"pub fn lay_out_aside("
	assert_contains "it takes the same seven settings as the first" "${bk58c}" \
		"typeset_for!(crengine::Aside<'_>);"
fi

if [ -f "${DOC58C}" ]; then
	d58c="$(cat "${DOC58C}")"
	assert_contains "the round note says the figures came off the device" "${d58c}" \
		"ON THE DEVICE"
	assert_contains "it carries the styles going to nothing" "${d58c}" \
		"0 ms of styles"
	assert_contains "and what two layouts cost in memory" "${d58c}" \
		"42,228"
	assert_contains "and what the second layout costs to open" "${d58c}" \
		"parses"
fi

# ---------------------------------------------------------------------------
style_files=()
while IFS= read -r f; do
	style_files+=("${f}")
done < <(
	find "${APP}" -type f 2>/dev/null
	find "${CRATE}/libra2-reader/src" -type f 2>/dev/null
	# Round 4's own: the chrome, the reference it is compared against, and the
	# docs page that carries the table.
	printf '%s\n' "${CRATE}/libra2-reader/src/app.rs" "${CRATE}/libra2-reader/tests/reader-pure.rs" \
		"${BUILD_READER}" "${DOC}" "$0" "${UI}" "${TAB}" "${DOC4}" "${DOC5}" \
		"${DOC6}" "${DOC7}" "${DOC8}" "${DOC9}" "${DOC11}" "${DOC12}" "${DOC20}" "${FACE}" \
		"${DOC21}" "${RECENTS}" "${HOMERS}" "${HOMETAB}" \
		"${DOC23}" "${INDEXRS}" "${SCANRS}" "${LIBRS}" "${COLLRS}" "${ZIPRS}" \
		"${DOC36}" "${CHROME}" \
		"${DOC37}" "${LOGRS}" "${SHARERS}" "${REFRESH}" \
		"${DOC38}" "${IMGCACHE}" "${BOOKRS}" "${STORERS}" "${LIBRARYRS}" \
		"${EPUBRS}" "${METARS}" "${LIBUI}" "${LIBTAB}" \
		"${DOC39B}" "${SCREENSUI}" \
		"${DOC43}" "${SHIMH}" "${SHIMC}" "${SHIMTEST}" "${MAKEBOOK}" "${CREDOC}" "${PAGE43}" \
		"${DOC44}" "${TYPO44}" "${VIEW44}" \
		"${DOC44B}" "${PATCH44B}" "${BUILDCRE}" \
		"${REPO}/docs/round-45-owners-fonts.md" \
		"${REPO}/installer/harvest-kobo-fonts.sh" \
		"${REPO}/tests/54b-kobo-fonts-harvest.sh" \
		"${CRATE}/libra2-ui/src/refresh.rs" "${PNG}" \
		"${PANEL}" "${INPUT}" "${APPSRS}" "${PROBE}" \
		"${DOC58}" "${DOC58B}" "${PATCH58B}" \
		"${DOC54}" "${DICTCARD}/make.py" "${CONFRS}" "${REPO}/tests/89d-dictionary.sh" \
		"${OPENKIND}" \
		"${DOC55}" "${WORDSRS}" "${SEARCHRS}" "${SCANRS}" "${CRATE}/libra2-launcher/src/library.rs" \
		"${CRATE}/libra2-ui/ui/keyboard.slint" "${REPO}/docs/apps.md"
)
strays=0
for f in "${style_files[@]}"; do
	case "${f}" in *.md) ;; *) continue ;; esac
	[ -f "${f}" ] || continue
	if LC_ALL=C grep -q $'\xe2\x80\x94' "${f}"; then
		fail "an em-dash reached ${f#"${REPO}"/}"
		strays=$((strays + 1))
	fi
done
if [ "${strays}" -eq 0 ]; then
	pass "no em-dash in the documentation checked by this round"
fi

finish

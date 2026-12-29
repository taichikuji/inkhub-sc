#!/usr/bin/env bash
#
# Round 41c: somewhere to write things down.
#
# Seven questions, and they are separate on purpose because each can be true
# while the others are false:
#
#   1. Is there an app? A directory with a manifest the contract accepts and a
#      wrapper that is POSIX sh, checks the contract's own variables and draws
#      nothing.
#   2. Is it gated? The binary is a ninth [[bin]] in the launcher's crate
#      behind a cargo feature, and every existing build must be exactly what it
#      was.
#   3. Are the file rules in one place, and is that place pure? What a note is
#      CALLED is the half of this app a reader lives with afterwards on their
#      own computer, and being right about it is a property of functions the
#      crate's ordinary `cargo test` can walk.
#   4. Does it share round 31's folder without disturbing round 31's markers?
#      That is the bargain the two features were given when they were put in
#      one folder, and this side of it is "written whole, never per key, and
#      not at all when nothing moved".
#   5. Is the list My Library's register, and does the editor use the reader's
#      own board, on BOTH surfaces?
#   6. Does it ship as an app image, and does the release offer it without
#      anybody typing its name into the pipeline?
#   7. And the two things that rode with the round: the board that lays itself
#      out on any surface, and the row, the sheet and the confirmation that
#      took one.
#
# The halves that need artefacts SKIP when they are not there
# (./mainline/build-notes.sh, ./mainline/mkp1.sh). Run ./test.sh --strict to
# turn those skips into failures.
#
# It is 89i and not 90 because test.sh sends [0-8]*.sh to stage 1 and 9*.sh to
# the privileged loop-device stage, and nothing here needs a loop device. It
# sits after 89h because that is the order the rounds happened in.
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

APP="${REPO}/mainline/apps/notes"
CRATE="${REPO}/mainline/src/libra2-launcher2"
BUILDER="${REPO}/scripts/in-container/build-p1-image.sh"
BUILD_NOTES="${REPO}/mainline/build-notes.sh"
RELEASE="${REPO}/tools/release.sh"
DOC="${REPO}/docs/round-41c-notes.md"
CONTRACT="${REPO}/docs/apps.md"
PLAN="${REPO}/docs/plans/round-31-kobo-asks.md"
UI="${CRATE}/libra2-ui/ui/notes.slint"
LIST_UI="${CRATE}/libra2-ui/ui/list.slint"
KEYBOARD_UI="${CRATE}/libra2-ui/ui/keyboard.slint"
SCREENS_UI="${CRATE}/libra2-ui/ui/screens.slint"
ICONS_UI="${CRATE}/libra2-ui/ui/icons.slint"
STORE="${CRATE}/libra2-notes/src/notestore.rs"
APPRS="${CRATE}/libra2-notes/src/notesapp.rs"
VIEW="${CRATE}/libra2-notes/src/notesview.rs"
UIRS="${CRATE}/libra2-notes/src/notesui.rs"
BIN="${CRATE}/libra2-notes/src/lib.rs"
HITTEST="${CRATE}/libra2-hittest/src/main.rs"
PREVIEW="${CRATE}/libra2-preview/src/main.rs"
KEYBOARD="${CRATE}/libra2-ui/src/keyboard.rs"
APPSRS="${CRATE}/libra2-ui/src/apps.rs"
BUILDRS="${CRATE}/libra2-notes/build.rs"
CARGO="${CRATE}/libra2-notes/Cargo.toml"
WORKSPACE="${CRATE}/Cargo.toml"

# ---------------------------------------------------------------------------
heading "the app, held to the contract that admits it"

assert_file "mainline/apps/notes/app.conf exists" "${APP}/app.conf"
assert_file "and the wrapper it names" "${APP}/libra2-notes-launch.sh"
assert_file "and the licence text, which a card app must carry" "${APP}/LICENCE"
assert_file "and the file that says it goes on the card" "${APP}/payload.conf"

if [ -f "${APP}/app.conf" ]; then
	app_name="$(sed -n 's/^name=//p' "${APP}/app.conf" | head -1)"
	app_exec="$(sed -n 's/^exec=//p' "${APP}/app.conf" | head -1)"
	app_icon="$(sed -n 's/^icon=//p' "${APP}/app.conf" | head -1)"
	app_cat="$(sed -n 's/^category=//p' "${APP}/app.conf" | head -1)"
	app_ver="$(sed -n 's/^version=//p' "${APP}/app.conf" | head -1)"
	app_lic="$(sed -n 's/^licence=//p' "${APP}/app.conf" | head -1)"
	assert_eq "it is called Notes" "Notes" "${app_name}"
	assert_eq "and names its wrapper" "libra2-notes-launch.sh" "${app_exec}"
	assert_eq "and asks for the notes glyph" "notes" "${app_icon}"
	assert_eq "and is filed under Tools, beside the Calculator" "Tools" "${app_cat}"
	assert_ne "and it names its own version" "" "${app_ver}"
	assert_eq "and its licence is the crate's own" "GPL-2.0-or-later" "${app_lic}"
	# IT CLAIMS NOTHING, and that is the interesting one: this app writes
	# Markdown and is the obvious claimant for .md. A claim is how a file
	# ANYWHERE on the card is handed to an app, and this app's whole boundary is
	# that it works in one folder.
	assert_eq "it claims no format, not even the one it writes" "" \
		"$(sed -n 's/^opens=//p' "${APP}/app.conf" | head -1)"
	assert_contains "and the manifest says why" "$(cat "${APP}/app.conf")" \
		"Notes are opened from Notes."
	assert_eq "and it is a row in My Apps, not a system app" "" \
		"$(sed -n 's/^system=//p' "${APP}/app.conf" | head -1)"
	assert_eq "and sleep preserves the editor through residency" "yes" \
		"$(sed -n 's/^resident=//p' "${APP}/app.conf" | head -1)"
fi

if [ -f "${APP}/LICENCE" ] && [ -f "${REPO}/LICENSE" ]; then
	if cmp -s "${APP}/LICENCE" "${REPO}/LICENSE"; then
		pass "the licence text is the repository's own GPL-2.0, byte for byte"
	else
		fail "the app ships a licence text that is not this project's"
	fi
fi

if [ -f "${APP}/payload.conf" ]; then
	p="$(cat "${APP}/payload.conf")"
	assert_eq "the image it is packed into is named after the app" "notes.img" \
		"$(sed -n 's/^PAYLOAD_IMAGE=//p' "${APP}/payload.conf" | head -1)"
	assert_eq "and there is no build cache to fetch" "" \
		"$(sed -n 's/^PAYLOAD_DIR=//p' "${APP}/payload.conf" | head -1)"
	assert_eq "and no upstream stamp to pin" "" \
		"$(sed -n 's/^PAYLOAD_STAMP=//p' "${APP}/payload.conf" | head -1)"
	assert_contains "and it says why an app under a megabyte is on the card" "${p}" \
		"an app on the card is an app a reader ASKED for"
fi

if [ -f "${APP}/libra2-notes-launch.sh" ]; then
	assert_ok "the wrapper parses under the shell that will run it" \
		sh -n "${APP}/libra2-notes-launch.sh"
	if [ -x "${APP}/libra2-notes-launch.sh" ]; then
		pass "and it is executable, which the launcher requires"
	else
		fail "the wrapper is not executable, so the launcher would skip the app"
	fi
	w="$(cat "${APP}/libra2-notes-launch.sh")"
	assert_contains "it takes the app directory from the contract" "${w}" 'LIBRA2_APP_DIR'
	assert_contains "and makes the state directory the contract promises" "${w}" \
		'LIBRA2_STATE_DIR'
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and execs, so no shell is left holding the framebuffer" \
		"${w}" 'exec "${notes}"'
	# IT OPENS WITH NO CARD. The page says so in words, which is the Files
	# app's own rule about the same situation.
	assert_contains "a card that is not there is a line in the log, not a refusal" \
		"${w}" "the page says so"
	assert_eq "and fbink is named only in the comment that forbids it" "0" \
		"$(grep fbink "${APP}/libra2-notes-launch.sh" | grep -cv '^#')"
fi

# ---------------------------------------------------------------------------
heading "the gate: a ninth binary, and every other build unchanged"

# ROUND 50: THE GATE IS A CRATE, NOT A FEATURE. Each app is its own workspace
# member now, so the cargo feature that used to turn its [[bin]] on inside the
# launcher's package has nothing left to gate: `-p libra2-notes` names it, and a
# build that does not name it does not build it.
if [ -f "${CARGO}" ]; then
	c="$(cat "${CARGO}")"
	assert_contains "the app is its own crate" "${c}" 'name = "libra2-notes"'
	assert_contains "and it depends on the shared crate and nothing else of ours" \
		"${c}" 'libra2-ui = { path = "../libra2-ui" }'
fi
if [ -f "${WORKSPACE}" ]; then
	assert_contains "the workspace lists it as a member" "$(cat "${WORKSPACE}")" \
		'"libra2-notes",'
fi

if [ -f "${BUILDRS}" ]; then
	b="$(cat "${BUILDRS}")"
	assert_contains "ui/notes.slint is compiled as a root of its own" "${b}" \
		'compile_with_config("ui/notes.slint"'
	# THE ORDER RULE IS GONE BECAUSE THE PROBLEM IS. Until round 50 one build
	# script compiled every root in the tree and slint::include_modules!()
	# expanded to the LAST of them, so every other root had to come first or
	# the launcher would have got the wrong module - and every app binary
	# carried the whole launcher UI to make three by-path modules type-check.
	# This build script compiles this app's root and no other.
	assert_eq "and it is the only root this crate compiles" "1" \
		"$(grep -c 'compile_with_config(' "${BUILDRS}")"
	assert_not_contains "so ui/app.slint is not in it" "${b}" 'ui/app.slint'
fi

assert_file "the app's generated module is reached by name" "${UIRS}"
if [ -f "${UIRS}" ]; then
	assert_contains "and by the name slint-build gives it" "$(cat "${UIRS}")" \
		'include!(concat!(env!("OUT_DIR"), "/notes.rs"))'
fi

if [ -f "${BUILD_NOTES}" ]; then
	bn="$(cat "${BUILD_NOTES}")"
	assert_contains "the build script names the crate" "${bn}" '-p libra2-notes'
	assert_not_contains "and no feature, because there is none left to name" \
		"${bn}" '--features'
	assert_contains "and refuses a binary that is not static armv7" "${bn}" \
		'is not a statically linked 32 bit ARM binary'
	assert_contains "and requires the link to close" "${bn}" '--undefined-only'
	assert_contains "and runs the crate's own tests before it cross builds anything" \
		"${bn}" 'cargo test --offline --locked -j 1 -p libra2-notes'
	assert_contains "and says where the app image comes from, which is not itself" \
		"${bn}" 'the app image is the p1 build'
	if [ -x "${BUILD_NOTES}" ]; then
		pass "and it is executable"
	else
		fail "mainline/build-notes.sh is not executable"
	fi
fi

# THE LAUNCHER'S OWN BUILD NAMES NO FEATURE, which is the whole of what keeps
# the shipped binary what it was.
if [ -f "${REPO}/mainline/build-launcher2.sh" ]; then
	assert_eq "and mainline/build-launcher2.sh names no feature at all" "0" \
		"$(grep -c -- '--features' "${REPO}/mainline/build-launcher2.sh")"
fi

# ---------------------------------------------------------------------------
heading "what a note is called, and cargo test walks it"

if [ -f "${BIN}" ]; then
	m="$(cat "${BIN}")"
	assert_contains "the store is declared by Notes' own crate root" "${m}" 'mod notestore;'
	assert_contains "and the state with it" "${m}" 'mod notesapp;'
	assert_contains "and its generated window module" "${m}" 'mod notesview;'
fi

if [ -f "${STORE}" ]; then
	s="$(cat "${STORE}")"
	assert_contains "the folder is round 31's own" "${s}" \
		'pub const FOLDER: &str = "/mnt/onboard/libra2-linux/notes";'
	assert_contains "a note is a .md and never a dot file" "${s}" \
		'pub fn is_note_name(name: &str) -> bool'
	assert_contains "the title is the first line, or the file name" "${s}" \
		'pub fn title_of(text: &str, file_name: &str) -> String'
	assert_contains "and the line under it is the first line of body text" "${s}" \
		'pub fn body_line(text: &str) -> String'
	assert_contains "the first line slugs to the name" "${s}" \
		'pub fn slug(title: &str) -> String'
	assert_contains "at most forty characters, counted in characters" "${s}" \
		'pub const SLUG_MAX: usize = 40;'
	assert_contains "a note with no first line is named after the minute" "${s}" \
		'format!("note-{y:04}-{m:02}-{d:02}-{hh:02}{mm:02}")'
	assert_contains "a clash gets -2, -3, with no cap on the number" "${s}" \
		'pub fn unique_name(stem: &str, taken: &[String]) -> String'
	assert_contains "and a rename keeps the extension" "${s}" \
		'pub fn with_ext(typed: &str) -> String'
	assert_contains "the list is a directory read, so a file dropped in appears" "${s}" \
		'pub fn list(dir: &Path) -> std::io::Result<Vec<Note>>'
	assert_contains "sorted by modified, newest first" "${s}" \
		'b.mtime.cmp(&a.mtime)'
	assert_contains "and the date is this device's one date formatter" "${s}" \
		'crate::files::fmt_date(self.mtime)'
fi

if [ -f "${APPRS}" ]; then
	a="$(cat "${APPRS}")"
	assert_contains "a row's menu is Rename, Delete, Share" "${a}" \
		'pub const ALL: [RowAction; 3] = [RowAction::Rename, RowAction::Delete, RowAction::Share];'
	assert_contains "and Share is a sentence rather than a dialogue" "${a}" \
		'pub const SHARE_LINE: &str ='
	assert_contains "which names the folder and the Wi-Fi share" "${a}" \
		'the Wi-Fi share serves that folder.'
	assert_contains "the sort is Modified" "${a}" 'pub const SORT_LABEL: &str = "Modified";'
	assert_contains "the overflow is the one way to a new note" "${a}" \
		'pub const OVERFLOW_LABELS: [&str; 1] = [NEW_NOTE];'
	assert_contains "and the app has no New note row left to be the other" "${a}" \
		'it is the ONE WAY IN'
	assert_contains "a pass that moved nothing owes the panel nothing" "${a}" \
		'pub fn frame_between(before: &Shown, after: &Shown) -> Frame'
	assert_contains "and a screen change is cleaned rather than partial" "${a}" \
		'before.screen != after.screen'
	assert_contains "the list is stood on a count of reads, not copied twice a pass" \
		"${a}" 'pub scans: u64,'
	assert_contains "and the note being typed is the window's, not this side's" \
		"${a}" 'NEITHER IS THE TEXT BEING TYPED'
fi

# ---------------------------------------------------------------------------
heading "round 31's folder, and round 31's markers"

if [ -f "${PLAN}" ]; then
	assert_contains "the plan says the export and this app share a folder" \
		"$(cat "${PLAN}")" "Round 41c's Notes lists every Markdown file under the notes folder"
fi

if [ -f "${STORE}" ]; then
	s="$(cat "${STORE}")"
	assert_contains "the markers are named where the side that must not disturb them is" \
		"${s}" 'pub const EXPORT_BEGIN: &str ='
	assert_contains "and the end marker with it" "${s}" 'pub const EXPORT_END: &str ='
	assert_contains "a comment line is never a title and never the line under one" \
		"${s}" 'pub fn is_comment_line(line: &str) -> bool'
	# WRITTEN WHOLE AND RENAMED INTO PLACE, which is the atomic half.
	assert_contains "a note is written whole and renamed into place" "${s}" \
		'pub fn save(dir: &Path, name: &str, text: &str) -> Result<(), String>'
	assert_contains "and nothing at all is added to it" "${s}" \
		'Not a trailing newline, not a normalised line ending, nothing.'
	assert_contains "the round trip is asserted byte for byte" "${s}" \
		'fn a_file_with_the_export_s_markers_in_it_survives_a_round_trip_byte_for_byte'
	assert_contains "and a marker is never shown where a title belongs" "${s}" \
		'fn round_31_s_markers_are_never_the_title_and_never_the_line_under_it'
fi

if [ -f "${APPRS}" ]; then
	assert_contains "and a note nobody touched is not written at all" "$(cat "${APPRS}")" \
		'if text == self.loaded {'
fi

if [ -f "${BIN}" ]; then
	b="$(cat "${BIN}")"
	assert_contains "the pause is two seconds, from the LAST key" "${b}" \
		'const SAVE_PAUSE: Duration = Duration::from_secs(2);'
	assert_contains "and it is restarted by every keystroke" "${b}" \
		'save_at = Some(Instant::now() + SAVE_PAUSE);'
	assert_contains "the way out of the editor is a save" "${b}" \
		'THE WAY OUT OF THE EDITOR IS A SAVE'
	assert_contains "and so is the way out of the app" "${b}" 'THE LAST SAVE, on the way out'
	assert_eq "nothing writes the card per keystroke" "0" \
		"$(grep -c 'a.save(&typed' <<<"$(grep -A 2 'Act::Key' "${BIN}")")"
fi

# ---------------------------------------------------------------------------
heading "My Library's register, the reader's board, and both ways up"

if [ -f "${UI}" ]; then
	u="$(cat "${UI}")"
	assert_contains "the list is ui/list.slint's own row" "${u}" \
		'import { ListingRow, Dots, LibChip, LibMenu, MenuRow } from "list.slint";'
	assert_contains "the board is the reader's own" "${u}" \
		'import { Keyboard, KeyCap, RenameSheet } from "keyboard.slint";'
	assert_contains "and the confirmation is the one this device has" "${u}" \
		'import { ConfirmDelete } from "screens.slint";'
	assert_contains "every width comes off the surface it was handed" "${u}" \
		"width: root.surface-w;"
	assert_contains "and the band's top arrives from Rust" "${u}" \
		"top: root.keyboard-top;"
	assert_contains "the editor is a multi-line input in the body serif" "${u}" \
		"single-line: false;"
	assert_contains "wrapped to the page" "${u}" "wrap: word-wrap;"
	assert_contains "and it takes the focus, which is what raises the board" "${u}" \
		"init => { self.focus(); }"
	assert_contains "the caret is a rule and never a blinking one" "${u}" \
		"text-cursor-width: 3px;"
	# NO GREY FILL ANYWHERE ON THIS APP'S PAGE (round 41c-2). Round 41c drew
	# the New note row in stock's own Add books box, 300 by 120 of
	# `grey-fill`; that row is gone entirely as of round 41c-3 and this is the
	# rule it left behind, because nothing on this device is a grey box.
	assert_eq "no grey fill is left anywhere on this app's page" "0" \
		"$(grep -c 'background: Theme.grey-fill;' "${UI}")"
	# AND THERE IS ONE WAY TO A NEW NOTE (round 41c-3). The bench:
	# "we have new note twice in the screen, the button is redundant and
	# occupies unnecessary real estate", then "leave the dots button, remove
	# the row". So the row's property, its callback and its words are gone
	# from the window, and the notes begin at the list's own top.
	assert_eq "the New note row has no property left in the window" "0" \
		"$(grep -c 'in property <string> new-note' "${UI}")"
	assert_eq "and no callback" "0" "$(grep -c 'callback new-note-pressed' "${UI}")"
	assert_contains "the notes begin at the list's own top" "${u}" \
		"y: Math.round((root.list-top + i * Theme.lib-list-row) / 1px) * 1px;"
	assert_contains "and a row's index is its own place in the model" "${u}" \
		"index: i;"
	# AND THE GLYPHS A READER CAN TYPE ARE DECLARED, which is the fault this
	# app is the worst place on the device for.
	assert_contains "every character the board can type is declared" "${u}" \
		"THIS APP IS THE WORST PLACE ON THE DEVICE FOR THAT FAULT"
	# Five in round 41c, and eight since round 41c-2 added the Read view's own
	# three: the slope and the weight of the body serif, and the display serif
	# at the second heading size. The other three `visible: false` elements in
	# this file are measurements rather than declarations - the two words of the
	# Edit and Read toggle, and the run the hit test measures against the
	# renderer - so the count is of the declarations alone.
	assert_eq "at every face and size a reader's own words reach the glass" "8" \
		"$(grep -c 'text: "£' "${UI}")"
fi

# The three components that took a surface this round, each defaulting to
# Theme's own page so every other caller in this tree passes nothing.
if [ -f "${LIST_UI}" ]; then
	l="$(cat "${LIST_UI}")"
	assert_contains "a list row takes a surface width" "${l}" \
		"in property <length> surface-w: Theme.page-w;"
	assert_contains "and its own list top" "${l}" \
		"in property <length> list-top: Theme.lib-list-top;"
	assert_contains "and the right-hand end moves with the edge" "${l}" \
		"root.surface-w - (Theme.page-w - Theme.lib-content-right)"
	assert_contains "and the app plate draws the notes glyph" "${l}" \
		"if root.icon == 8: IcNotes {"
fi
if [ -f "${KEYBOARD_UI}" ]; then
	k="$(cat "${KEYBOARD_UI}")"
	assert_contains "the rename sheet takes a surface and a box top" "${k}" \
		"in property <length> box-y: Theme.rename-y;"
	assert_contains "and the field is in the box's own frame" "${k}" \
		"y: Theme.field-y - Theme.rename-y;"
fi
if [ -f "${SCREENS_UI}" ]; then
	sc="$(cat "${SCREENS_UI}")"
	assert_contains "the confirmation takes one too" "${sc}" \
		"in property <length> box-y: Theme.confirm-y;"
	assert_contains "and a title, so it can ask about a note" "${sc}" \
		'in property <string> title: root.is-dir ? "Delete this folder?" : "Delete this file?";'
fi
if [ -f "${ICONS_UI}" ]; then
	assert_contains "there is a notes glyph" "$(cat "${ICONS_UI}")" \
		"export component IcNotes inherits Glyph {"
fi
if [ -f "${APPSRS}" ]; then
	assert_contains "and the manifest can ask for it by name" "$(cat "${APPSRS}")" \
		'"notes" => 8,'
fi

if [ -f "${APPRS}" ]; then
	a="$(cat "${APPRS}")"
	assert_contains "the list block hangs off the page head by one shift" "${a}" \
		'pub const HEAD_SHIFT: f32 = 25.0;'
	assert_contains "and every row on it is derived from the surface" "${a}" \
		'pub fn slots(surface_h: f32) -> usize'
	assert_contains "and every row of a page is a note" "${a}" \
		'AND EVERY ONE OF THEM IS A NOTE SINCE ROUND 41c-3'
	assert_eq "so nothing counts a page as one row short" "0" \
		"$(grep -c 'notes_per_page' "${APPRS}")"
	assert_contains "and the rail is My Library's rail moved down" "${a}" \
		'pub fn rail(sw: f32, sh: f32)'
fi

if [ -f "${KEYBOARD}" ]; then
	k="$(cat "${KEYBOARD}")"
	assert_contains "the board lays itself out on a surface of any shape" "${k}" \
		'pub fn layout_on(strip: bool, w: i32, h: i32) -> Vec<KeyDef>'
	assert_contains "and layout() is that with the panel's own portrait" "${k}" \
		'layout_on(strip, PANEL_W, PANEL_H)'
	assert_contains "the half column is divided out first, so no row is short" "${k}" \
		'pub const fn half_w_on(w: i32) -> i32'
	assert_contains "and what is left over goes to the last target" "${k}" \
		'pub const fn spare_on(w: i32) -> i32'
	assert_contains "the portrait is asserted to be exactly what it was" "${k}" \
		'fn the_portrait_is_exactly_what_it_was_before_the_surface_was_a_parameter'
	assert_contains "and the landscape targets tile the band with no gaps" "${k}" \
		'fn the_landscape_targets_tile_the_band_with_no_gaps_and_no_overlaps'
fi

if [ -f "${VIEW}" ]; then
	v="$(cat "${VIEW}")"
	assert_contains "a repeater gets a new model only when the count changed" "${v}" \
		"if showing.row_count() != fresh.len()"
	assert_contains "and the rows that moved are written in place" "${v}" \
		"showing.set_row_data(i, row);"
	assert_contains "the app's one paint is the one hittest counts" "${v}" "pub fn draw("
	assert_contains "the note being typed is never published over" "${v}" \
		"IT DOES NOT PUBLISH THE NOTE BEING TYPED"
	assert_contains "and the commit key says what the key will do" "${v}" \
		'pub const COMMIT_NEWLINE: &str = "New line";'
fi

if [ -f "${BIN}" ]; then
	b="$(cat "${BIN}")"
	assert_contains "the app follows all four ways up" "${b}" \
		"fn rotation_of(o: orient::Orientation) -> fb::Rotation"
	assert_contains "and a turn is a relayout rather than a second design" "${b}" \
		"A TURN IS A RELAYOUT"
	assert_contains "one keystroke puts one cap down and runs the key's effect" "${b}" \
		"ONE KEYSTROKE, ONE PANEL UPDATE"
	assert_contains "the page keys turn a page, or move the caret by a line" "${b}" \
		"fn caret_by_a_line"
	assert_eq "and fbink is named only in the comment that forbids it" "0" \
		"$(grep fbink "${BIN}" | grep -cv '^//')"
	assert_eq "every line it writes goes through the stamped logger" "0" \
		"$(grep -c 'eprintln!("libra2-' "${BIN}")"
fi

# The two harnesses drive the app's own screen, not a copy of it.
if [ -f "${HITTEST}" ]; then
	h="$(cat "${HITTEST}")"
	assert_contains "the hit test taps the list the app lays out" "${h}" \
		"notesview::publish(&win, &mut a, swf, shf)"
	assert_contains "and every key of the board on both surfaces" "${h}" \
		"every key of the board answers for itself"
	assert_contains "and it counts what one keystroke damages" "${h}" \
		"one keystroke, and what it damages"
	assert_contains "against a bound of 15 per cent of it" "${h}" \
		"a keystroke is two small partials over the page"
fi
if [ -f "${PREVIEW}" ]; then
	p="$(cat "${PREVIEW}")"
	assert_contains "the shots are of the app's own window" "${p}" "fn shoot_notes("
	assert_contains "and every row in them is read off a folder" "${p}" \
		"EVERY ROW IN THESE SHOTS COMES OFF A FOLDER"
	assert_contains "one of the notes is an annotation export" "${p}" \
		"notestore::EXPORT_BEGIN"
fi

# ---------------------------------------------------------------------------
heading "the image, and the release that offers it"

if [ -f "${BUILDER}" ]; then
	b="$(cat "${BUILDER}")"
	assert_contains "the p1 build looks for the binary" "${b}" \
		'notes_bin="/out/notes/libra2-notes"'
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and skips the app rather than the image when it is missing" \
		"${b}" 'app SKIPPED: ${app} (${app_name}) - no notes binary'
	assert_contains "and names the one command that fixes it" "${b}" \
		'./mainline/build-notes.sh, and rebuild with ./mainline/mkp1.sh.'
	assert_contains "and says in the provenance whether it went on the card" "${b}" \
		'# Notes: ON THE CARD'
	assert_contains "and lists the build script beside the others" "${b}" \
		'./mainline/build-notes.sh                       Notes'
fi

# THE OFFER LIST IS NOT A LIST ANYBODY TYPES.
if [ -f "${RELEASE}" ]; then
	r="$(cat "${RELEASE}")"
	assert_contains "the release reads the p1 manifest's own card-app lines" "${r}" \
		"s/^# Card app"
	assert_contains "and composes apps_offered from them" "${r}" \
		'manifest["artefacts"]["apps_offered"] = " ".join(apps)'
	# The word "notes" is all over this script already and always means the
	# RELEASE notes, so the check is the app's own two names: neither the
	# binary nor the image is typed anywhere in the pipeline.
	assert_eq "and it names neither this app's binary nor its image" "0" \
		"$(grep -c -e 'libra2-notes' -e 'notes\.img' "${RELEASE}")"
fi

out_bin="${REPO}/out/notes/libra2-notes"
if [ -f "${out_bin}" ]; then
	pass "out/notes/libra2-notes is built ($(wc -c <"${out_bin}" | tr -d " ") bytes)"
else
	missing "out/notes/libra2-notes is not built (./mainline/build-notes.sh)"
fi

out_img="${REPO}/out/notes.img"
if [ -f "${out_img}" ]; then
	pass "out/notes.img is built ($(wc -c <"${out_img}" | tr -d " ") bytes of ext4)"
	manifest="${REPO}/out/p1-manifest.txt"
	if [ -f "${manifest}" ]; then
		line="$(grep '^# Card app' "${manifest}" | grep notes || true)"
		if [ -n "${line}" ]; then
			pass "and the p1 manifest records it for the release"
		else
			fail "out/notes.img exists and the p1 manifest does not account for it"
		fi
	fi
else
	missing "out/notes.img is not built (./mainline/mkp1.sh)"
fi

# ---------------------------------------------------------------------------
heading "the house style, over everything this round added"

style_files=()
while IFS= read -r f; do
	style_files+=("${f}")
done < <(
	find "${APP}" -type f -not -name LICENCE 2>/dev/null
	find "${CRATE}/libra2-notes/src" -type f 2>/dev/null
	printf '%s\n' "${BIN}" "${UI}" "${BUILD_NOTES}" "${DOC}" "$0"
)
strays=0
for f in "${style_files[@]}"; do
	[ -f "${f}" ] || continue
	if LC_ALL=C grep -q $'\xe2\x80\x94' "${f}"; then
		fail "an em-dash reached ${f#"${REPO}"/}"
		strays=$((strays + 1))
	fi
done
if [ "${strays}" -eq 0 ]; then
	pass "no em-dash in any of the ${#style_files[@]} files this round added"
fi

# THE PRODUCT NAME LIVES IN ONE FILE ON THE IMAGE and nowhere else.
named=0
for f in "${APP}/app.conf" "${APP}/libra2-notes-launch.sh" "${UI}" "${BIN}"; do
	[ -f "${f}" ] || continue
	if grep -qi 'inkhub' "${f}"; then
		fail "the product name reached ${f#"${REPO}"/}"
		named=$((named + 1))
	fi
done
if [ "${named}" -eq 0 ]; then
	pass "and the product name is in none of this app's shipping files"
fi

# ---------------------------------------------------------------------------
heading "the round is written down"

assert_file "docs/round-41c-notes.md exists" "${DOC}"
if [ -f "${DOC}" ]; then
	d="$(cat "${DOC}")"
	assert_contains "the survey is in it" "${d}" "## 1. The survey"
	assert_contains "and what a note is called" "${d}" "## 3. What a note is called"
	assert_contains "and the bargain with round 31's export" "${d}" \
		"## 4. Round 31's folder, and round 31's markers"
	assert_contains "and what one keystroke costs" "${d}" \
		"## 6. One keystroke, one update"
	assert_contains "and what it does not do" "${d}" "## 9. What it does not do"
fi

if [ -f "${CONTRACT}" ]; then
	assert_contains "the contract knows the ninth glyph" "$(cat "${CONTRACT}")" \
		"terminal, calculator, chess, sudoku, tiles,"
fi

finish

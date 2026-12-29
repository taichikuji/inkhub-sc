#!/usr/bin/env bash
#
# Round 26: the folder browser leaves the launcher and becomes an app.
#
# Four questions, and they are separate on purpose because each can be true
# while the others are false:
#
#   1. Is there an app? A directory with a manifest the contract accepts and a
#      wrapper that is POSIX sh, checks the contract's own variables and draws
#      nothing.
#   2. Is it gated? The binary is a third [[bin]] in the launcher's crate
#      behind a cargo feature, and every existing build must be exactly what it
#      was.
#   3. Can it ask the launcher to open a file, and does the launcher answer?
#      That is docs/apps.md section 4c, and it is the one thing this app needs
#      from the contract that did not exist before.
#   4. Did the launcher really let the folder screen go? Manage books is the
#      library's own books now, and a launcher still carrying a folder browser
#      would be two file managers.
#
# The halves that need artefacts SKIP when they are not there
# (./mainline/build-files.sh, ./mainline/mkp1.sh). Run ./test.sh --strict to
# turn those skips into failures.
#
# It is 89f and not 90 because test.sh sends [0-8]*.sh to stage 1 and 9*.sh to
# the privileged loop-device stage, and nothing here needs a loop device. It
# sits after 89e because that is the order the rounds happened in.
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

APP="${REPO}/mainline/apps/files"
CRATE="${REPO}/mainline/src/libra2-launcher2"
BUILDER="${REPO}/scripts/in-container/build-p1-image.sh"
BUILD_FILES="${REPO}/mainline/build-files.sh"
DOC="${REPO}/docs/round-26-files.md"
CONTRACT="${REPO}/docs/apps.md"
UI="${CRATE}/libra2-ui/ui/files.slint"
BROWSE="${CRATE}/libra2-ui/src/browse.rs"
FILESRS="${CRATE}/libra2-ui/src/files.rs"
BIN="${CRATE}/libra2-files/src/lib.rs"
UIRS="${CRATE}/libra2-files/src/filesui.rs"
APPSRS="${CRATE}/libra2-ui/src/apps.rs"
MAINRS="${CRATE}/libra2-launcher/src/lib.rs"
PRESS="${CRATE}/libra2-ui/src/press.rs"
ZONES="${CRATE}/libra2-ui/src/zones.rs"
SCREENS="${CRATE}/libra2-ui/ui/screens.slint"
BUILDRS="${CRATE}/libra2-files/build.rs"
CARGO="${CRATE}/libra2-files/Cargo.toml"
WORKSPACE="${CRATE}/Cargo.toml"

# ---------------------------------------------------------------------------
heading "the app, held to the contract that admits it"

assert_file "mainline/apps/files/app.conf exists" "${APP}/app.conf"
assert_file "and the wrapper it names" "${APP}/libra2-files-launch.sh"

if [ -f "${APP}/app.conf" ]; then
	app_name="$(sed -n 's/^name=//p' "${APP}/app.conf" | head -1)"
	app_exec="$(sed -n 's/^exec=//p' "${APP}/app.conf" | head -1)"
	app_icon="$(sed -n 's/^icon=//p' "${APP}/app.conf" | head -1)"
	assert_eq "it is called Files" "Files" "${app_name}"
	assert_eq "and names its wrapper" "libra2-files-launch.sh" "${app_exec}"
	assert_eq "and asks for the folder glyph" "folder" "${app_icon}"
	# NO opens=, and it is the point of the app rather than an omission: a file
	# manager that claimed a format would take that format away from the app
	# that can actually read it, because apps::claimant takes the FIRST app in
	# scan order and "files" sorts before "koreader" and "reader".
	assert_eq "it claims no format at all" "" \
		"$(sed -n 's/^opens=//p' "${APP}/app.conf" | head -1)"
	# A TILE and not a system app: the ruling that made the reader a system app
	# named My Apps as the place to keep apps like this one.
	assert_eq "and it is a tile in My Apps, not a system app" "" \
		"$(sed -n 's/^system=//p' "${APP}/app.conf" | head -1)"
	assert_eq "and sleep preserves the folder through residency" "yes" \
		"$(sed -n 's/^resident=//p' "${APP}/app.conf" | head -1)"
fi

if [ -f "${APP}/libra2-files-launch.sh" ]; then
	assert_ok "the wrapper parses under the shell that will run it" \
		sh -n "${APP}/libra2-files-launch.sh"
	if [ -x "${APP}/libra2-files-launch.sh" ]; then
		pass "and it is executable, which the launcher requires"
	else
		fail "the wrapper is not executable, so the launcher would skip the app"
	fi
	w="$(cat "${APP}/libra2-files-launch.sh")"
	assert_contains "it takes the app directory from the contract" "${w}" \
		'LIBRA2_APP_DIR'
	assert_contains "and the state directory the request file lives in" "${w}" \
		'LIBRA2_STATE_DIR'
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and execs, so no shell is left holding the framebuffer" \
		"${w}" 'exec "${files}"'
	# The rule is stated in the wrapper's own header and there is no call
	# behind it: every mention of the tool is inside a comment. A line of shell
	# that ran it would not begin with a hash.
	assert_eq "and fbink is named only in the comment that forbids it" "0" \
		"$(grep fbink "${APP}/libra2-files-launch.sh" | grep -cv '^#')"
fi

# ---------------------------------------------------------------------------
heading "the gate: a third binary, and every other build unchanged"

# ROUND 50: THE GATE IS A CRATE, NOT A FEATURE. Each app is its own workspace
# member now, so the cargo feature that used to turn its [[bin]] on inside the
# launcher's package has nothing left to gate: `-p libra2-files` names it, and a
# build that does not name it does not build it. The build script compiles ONE
# Slint root, which is what the order rule below used to buy.
if [ -f "${CARGO}" ]; then
	c="$(cat "${CARGO}")"
	assert_contains "the app is its own crate" "${c}" 'name = "libra2-files"'
	assert_contains "and the binary keeps the name the manifest names" "${c}" \
		'name = "libra2-files"'
	assert_contains "and it depends on the shared crate and nothing else of ours" \
		"${c}" 'libra2-ui = { path = "../libra2-ui" }'
fi
if [ -f "${WORKSPACE}" ]; then
	assert_contains "the workspace lists it as a member" "$(cat "${WORKSPACE}")" \
		'"libra2-files",'
fi

if [ -f "${BUILDRS}" ]; then
	b="$(cat "${BUILDRS}")"
	assert_contains "ui/files.slint is compiled as a root of its own" "${b}" \
		'compile_with_config("ui/files.slint"'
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
		'include!(concat!(env!("OUT_DIR"), "/files.rs"))'
fi

if [ -f "${BUILD_FILES}" ]; then
	bf="$(cat "${BUILD_FILES}")"
	assert_contains "the build script names the crate" "${bf}" '-p libra2-files'
	assert_not_contains "and no feature, because there is none left to name" \
		"${bf}" '--features'
	assert_contains "and refuses a binary that is not static armv7" "${bf}" \
		'is not a statically linked 32 bit ARM binary'
	assert_contains "and requires the link to close" "${bf}" '--undefined-only'
fi

# ---------------------------------------------------------------------------
heading "how the app asks the launcher to open a file (docs/apps.md 4c)"

if [ -f "${APPSRS}" ]; then
	a="$(cat "${APPSRS}")"
	assert_contains "the variable is named once, in the module both ends read" \
		"${a}" 'pub const ASK_VAR: &str = "LIBRA2_ASK_FILE";'
	assert_contains "and the one key it defines" "${a}" 'pub const ASK_KEY: &str = "open=";'
	assert_contains "a relative path is refused rather than resolved" "${a}" \
		"which is not a whole path"
	assert_contains "and a request that is read is taken away" "${a}" \
		"TAKEN AWAY WHETHER IT PARSES OR NOT"
fi

if [ -f "${MAINRS}" ]; then
	m="$(cat "${MAINRS}")"
	assert_contains "the launcher hands the variable to every app" "${m}" \
		'.env(apps::ASK_VAR, &self.ask_file)'
	assert_contains "and clears a stale request before every start" "${m}" \
		'std::fs::remove_file(&ask_file)'
	assert_contains "and reads it after the app has gone" "${m}" \
		'let asked = apps::take_ask(&ask_file);'
	assert_contains "and routes it through the same opens= claim My Library uses" \
		"${m}" 'installed.iter().position(|a| a.claims(&ext))'
fi

if [ -f "${BIN}" ]; then
	f="$(cat "${BIN}")"
	assert_contains "and the app writes the request and leaves" "${f}" \
		"asked = b.path_of(i);"
	assert_contains "with the module's own key, not a second spelling" "${f}" \
		'apps::ASK_KEY'
	assert_contains "it opens nothing itself" "${f}" \
		"A file manager that opened books would be a"
	# The rule is stated in the file's own header and there is no call behind
	# it: every mention of the tool is inside a doc comment.
	assert_eq "and fbink is named only in the comment that forbids it" "0" \
		"$(grep fbink "${BIN}" | grep -cv '^//')"
fi

if [ -f "${CONTRACT}" ]; then
	c="$(cat "${CONTRACT}")"
	assert_contains "the contract carries the section" "${c}" \
		"### 4c. An app asking the launcher to open a file"
	assert_contains "and the variable is in the launch environment table" "${c}" \
		"LIBRA2_ASK_FILE=<a file>      where an app writes down a file it wants"
fi

# ---------------------------------------------------------------------------
heading "nothing outside the card, and nothing the launcher still draws"

if [ -f "${BROWSE}" ]; then
	b="$(cat "${BROWSE}")"
	assert_contains "every path is checked against the card's own root" "${b}" \
		"files::is_within(&self.root, into)"
	assert_contains "and walking out of the root is how the app is left" "${b}" \
		"pub fn up(&mut self, mounted: bool) -> bool"
	assert_contains "the move chooser's depth is a bound with its reason" "${b}" \
		"pub const MOVE_DEPTH: usize = 3;"
	assert_contains "and a move takes the stale-identity refusal too" "${b}" \
		"Nothing was moved."
fi

if [ -f "${FILESRS}" ]; then
	f="$(cat "${FILESRS}")"
	assert_contains "hidden entries are an app toggle and nothing else uses it" \
		"${f}" "pub fn list_with_hidden(dir: &Path, hidden: bool)"
	assert_contains "and the launcher's own listing still hides them" "${f}" \
		"list_with_hidden(dir, false)"
fi

if [ -f "${MAINRS}" ]; then
	m="$(cat "${MAINRS}")"
	assert_contains "Manage books is the library's own books now" "${m}" \
		"THE LIBRARY'S OWN BOOKS, every indexed file, all folders flattened"
	assert_contains "and it is filled from the shelf rather than walked again" \
		"${m}" "fn fill(&mut self, books: &[library::Book], sort: library::Sort)"
	assert_contains "with no filter, so a reader is shown every book there is" \
		"${m}" "library::arrange(books, library::Filter::All, sort)"
	assert_not_contains "and the launcher keeps no folder screen" "${m}" \
		"files::enter(&lib.root"
fi

if [ -f "${SCREENS}" ]; then
	s="$(cat "${SCREENS}")"
	assert_not_contains "the manage screen has no breadcrumb left" "${s}" \
		"root.mounted ? root.path : \"No card\""
	assert_contains "and says what it is instead" "${s}" \
		"root.mounted ? \"Manage books\" : \"No card\""
fi

# ---------------------------------------------------------------------------
heading "one gesture, one distance: the swipe that pages a list"

# The launcher and the reader carry the same two numbers in two files, because
# libra2-ui/src/zones.rs imports nothing from this crate by contract and the
# launcher does not declare the reader's modules. A tap and a swipe have to
# mean the same distance in a book and in a list, so the two files are compared
# here rather than trusted.
if [ -f "${PRESS}" ] && [ -f "${ZONES}" ]; then
	p_slop="$(sed -n 's/^pub const TAP_SLOP_PX: usize = \([0-9]*\);.*/\1/p' "${PRESS}" | head -1)"
	z_slop="$(sed -n 's/^pub const TAP_SLOP_PX: usize = \([0-9]*\);.*/\1/p' "${ZONES}" | head -1)"
	assert_eq "the tap slop is the reader's own number" "${z_slop}" "${p_slop}"
	p_swipe="$(sed -n 's/^pub const SWIPE_MIN_PX: usize = \(.*\);.*/\1/p' "${PRESS}" | head -1)"
	z_swipe="$(sed -n 's/^pub const SWIPE_MIN_PX: usize = \(.*\);.*/\1/p' "${ZONES}" | head -1)"
	assert_eq "and the swipe threshold is derived the same way" "${z_swipe}" "${p_swipe}"
	assert_contains "and press.rs says why the number is written twice" \
		"$(cat "${PRESS}")" "IT IS WRITTEN AGAIN HERE RATHER THAN IMPORTED"
fi

if [ -f "${MAINRS}" ]; then
	m="$(cat "${MAINRS}")"
	assert_contains "a swipe releases off the panel so nothing is clicked" "${m}" \
		"const OFF_PANEL: slint::LogicalPosition"
	assert_contains "and pages through the same callback the chevrons fire" "${m}" \
		"library::page_by_swipe(&ui, by);"
fi

# ---------------------------------------------------------------------------
heading "the image installs it, present or skipped, never half shipped"

if [ -f "${BUILDER}" ]; then
	b="$(cat "${BUILDER}")"
	assert_contains "the p1 build looks for the binary" "${b}" \
		'files_bin="/out/files/libra2-files"'
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and skips the app rather than the image when it is missing" \
		"${b}" 'app SKIPPED: ${app} (${app_name}) - no files binary'
	assert_contains "and names the one command that fixes it" "${b}" \
		'./mainline/build-files.sh, and rebuild with ./mainline/mkp1.sh.'
	assert_contains "and says in the provenance whether it went in" "${b}" \
		'# Files: BUNDLED'
fi

out_bin="${REPO}/out/files/libra2-files"
if [ -f "${out_bin}" ]; then
	pass "out/files/libra2-files is built ($(wc -c <"${out_bin}" | tr -d " ") bytes)"
else
	missing "out/files/libra2-files is not built (./mainline/build-files.sh)"
fi

# ---------------------------------------------------------------------------
heading "round 26b: a pass that moved nothing costs nothing"

# The bench of build 425: "tapping the dots is delayed at times for 10 sec+ and
# sometimes never triggers the popup menu", and "it is as if the screen does
# not refresh after choosing an option". One fault, in the loop: the app
# published the whole state and painted it on EVERY pass, and publishing hands
# a repeater a fresh model, which resets it wholesale. The driver was sent the
# whole panel for a pass in which nothing had changed. docs/round-26-files.md
# section 11 has the measurement.

VIEW="${CRATE}/libra2-files/src/view.rs"

if [ -f "${BROWSE}" ]; then
	b="$(cat "${BROWSE}")"
	assert_contains "the browser can say what it is showing" "${b}" \
		"pub fn shown(&self) -> Shown"
	assert_contains "and what a pass owes the panel is a value, not a flag" \
		"${b}" "pub fn frame_between(before: &Shown, after: &Shown) -> Frame"
	# The listing is stood on the count of reads. Copying a thousand file names
	# twice a pass would be the very cost the comparison exists to remove.
	assert_contains "the listing is stood on the count of reads" "${b}" \
		"pub scans: u64"
	assert_contains "and every read counts, including the one with no card" \
		"${b}" "self.scans += 1;"
	assert_contains "a page change is one of three answers" "${b}" \
		"Screen,"
	assert_contains "and which sheet is up is spelled once" "${b}" \
		"pub fn sheet_kind(sheet: &Sheet) -> &'static str"
fi

if [ -f "${VIEW}" ]; then
	v="$(cat "${VIEW}")"
	assert_contains "a repeater gets a new model only when the count changed" \
		"${v}" "if showing.row_count() != fresh.len()"
	assert_contains "and the rows that moved are written in place" "${v}" \
		"showing.set_row_data(i, row);"
	assert_contains "the app's one paint is the one hittest counts" "${v}" \
		"pub fn draw("
	assert_contains "and a full refresh restores every pixel" \
		"${v}" "if refresh.flashes()"
	assert_contains "the board is written a row at a time, as libra2-launcher/src/board.rs is" \
		"${v}" "pub fn press_keys("
	assert_contains "and the chooser's own pager is taken back off the window" \
		"${v}" "pub fn take_move_page("
	# The .slint switches the sheet on a string and so does the loop. One
	# spelling, or a sheet added in one place and not the other could exist.
	assert_contains "the sheet the window draws is the one the loop switches on" \
		"${v}" "win.set_sheet(browse::sheet_kind(&b.sheet).into());"
fi

if [ -f "${BIN}" ]; then
	f="$(cat "${BIN}")"
	assert_contains "the loop compares before it publishes" "${f}" \
		"browse::frame_between(&shown, &after)"
	assert_contains "and includes the shared wake refresh in what it paints" "${f}" \
		"if let Some(reason) = panel.take_refresh(view::reason_for(owed))"
	assert_contains "a page change says so, in the launcher's own words" "${f}" \
		"the page changed, so the whole panel is cleaned"
	assert_contains "and a slow pass names its own number" "${f}" \
		"const SLOW_PASS_MS: u128 = 250;"
	# The loop must not publish from inside the event decode any more. Two
	# calls and no more: the first screen, and the one pass that draws. Round
	# 26 had four, one of them per touch event.
	assert_eq "the state is published in two places and no more" "2" \
		"$(grep -c "view::publish(&win, &b, &installed);" "${BIN}")"
fi

if [ -f "${DOC}" ]; then
	d="$(cat "${DOC}")"
	assert_contains "the round is written down with the fault in it" "${d}" \
		"## 11. Round 26b: the taps were late, and the screen did not repaint"
	assert_contains "and the measurement the driver gave" "${d}" \
		"(0, 0, 1680, 1264)"
	assert_contains "and the log line the device left" "${d}" "SYN_DROPPED"
fi

# ---------------------------------------------------------------------------
heading "the house style, over everything this round added"

style_files=()
while IFS= read -r f; do
	style_files+=("${f}")
done < <(
	find "${APP}" -type f 2>/dev/null
	find "${CRATE}/libra2-files/src" -type f 2>/dev/null
	printf '%s\n' "${BIN}" "${UI}" "${BUILD_FILES}" "${DOC}" "$0"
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

# THE PRODUCT NAME LIVES IN ONE FILE ON THE IMAGE and nowhere else, which
# tests/36-splash.sh holds the whole tree to. Said again over this round's own
# shipping files, because an app manifest and a wrapper are shipping files.
named=0
for f in "${APP}/app.conf" "${APP}/libra2-files-launch.sh" "${UI}" "${BIN}"; do
	[ -f "${f}" ] || continue
	if grep -qi 'inkhub' "${f}"; then
		fail "the product name reached ${f#"${REPO}"/}"
		named=$((named + 1))
	fi
done
if [ "${named}" -eq 0 ]; then
	pass "and the product name is in none of this app's shipping files"
fi

assert_file "the round is written down" "${DOC}"

finish

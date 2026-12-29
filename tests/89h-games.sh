#!/usr/bin/env bash
#
# Round 41b: the Games. And round 41d, which adds two more of them and asks
# every one of the same questions again plus one of its own, about the word
# list Five letters is derived from.
#
# Eight questions, and they are separate on purpose because each can be true
# while the others are false:
#
#   1. Are there three apps? A directory each with a manifest the contract
#      accepts and a wrapper that is POSIX sh, checks the contract's own
#      variables and draws nothing.
#   2. Are they gated? Each binary is a [[bin]] in the launcher's crate behind
#      a cargo feature of its own, and every existing build must be exactly
#      what it was.
#   3. Is the engine somebody else's, pinned, and licensed where a reader can
#      see it? GNU Chess is a separate program under a separate licence and
#      this is where that is held to.
#   4. Are the rules pure, and does the crate's ordinary `cargo test` walk
#      them? A chess board's whole worth is that it is right, a sudoku's is
#      that it has one answer, and 2048's is the merge rule.
#   5. Do they lay out both ways up, off one table each, with nothing typed
#      into the .slint?
#   6. Do they ship as app images, and does the release offer them without
#      anybody typing their names into the pipeline?
#   7. Is the word list DERIVED, at build time, from the database this image
#      already carries, by rules a fixture can hold the tool to?
#   8. And is the round written down?
#
# The halves that need artefacts SKIP when they are not there
# (./mainline/build-chess.sh and its neighbours, ./mainline/mkp1.sh). Run
# ./test.sh --strict to turn those skips into failures.
#
# It is 89h and not 90 because test.sh sends [0-8]*.sh to stage 1 and 9*.sh to
# the privileged loop-device stage, and nothing here needs a loop device. It
# sits after 89g because that is the order the rounds happened in.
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

CRATE="${REPO}/mainline/src/libra2-launcher2"
BUILDER="${REPO}/scripts/in-container/build-p1-image.sh"
RELEASE="${REPO}/tools/release.sh"
DOC="${REPO}/docs/round-41b-games.md"
DOC_D="${REPO}/docs/round-41d-games.md"
WORDTOOL="${REPO}/tools/wordnet-five-letters.py"
WORDFIXTURE="${REPO}/tests/fiveletters"
CONTRACT="${REPO}/docs/apps.md"
LOCK="${REPO}/mainline/gnuchess.lock"
BUILD_GNUCHESS="${REPO}/mainline/build-gnuchess.sh"
KEYBOARD_UI="${CRATE}/libra2-ui/ui/keyboard.slint"
LIST_UI="${CRATE}/libra2-ui/ui/list.slint"
ICONS_UI="${CRATE}/libra2-ui/ui/icons.slint"
APPSRS="${CRATE}/libra2-ui/src/apps.rs"
MAINRS="${CRATE}/libra2-launcher/src/lib.rs"
# ROUND 50: one build script and one manifest per app, because each app is
# its own workspace member. The paths are derived in the loops below.
WORKSPACE="${CRATE}/Cargo.toml"
HITTEST="${CRATE}/libra2-hittest/src/main.rs"
PREVIEW="${CRATE}/libra2-preview/src/main.rs"
FONT="${CRATE}/libra2-ui/fonts/NotoSansSymbols2-Regular.ttf"
OFL="${CRATE}/libra2-ui/fonts/NotoSansSymbols2-OFL.txt"

# ---------------------------------------------------------------------------
heading "three apps, each held to the contract that admits it"

for app in chess sudoku 2048; do
	dir="${REPO}/mainline/apps/${app}"
	assert_file "mainline/apps/${app}/app.conf exists" "${dir}/app.conf"
	assert_file "and the wrapper it names" "${dir}/libra2-${app}-launch.sh"
	assert_file "and the licence text, which a card app must carry" "${dir}/LICENCE"
	assert_file "and the file that says it goes on the card" "${dir}/payload.conf"

	if [ -f "${dir}/app.conf" ]; then
		cat_val() { sed -n "s/^$1=//p" "${dir}/app.conf" | head -1; }
		assert_ne "${app}: it names itself" "" "$(cat_val name)"
		assert_eq "${app}: and names its own wrapper" \
			"libra2-${app}-launch.sh" "$(cat_val exec)"
		# EVERY ONE OF THE THREE IS A GAME, which is what round 41b is: the
		# Games tab of My Apps had no app in it until this round and
		# therefore was not a tab at all.
		assert_eq "${app}: and is filed under Games" "Games" "$(cat_val category)"
		# The version is not decoration: for a card app of ours it is what the
		# image's own app-version is composed from.
		assert_ne "${app}: and names its own version" "" "$(cat_val version)"
		assert_eq "${app}: and its licence is the crate's own" \
			"GPL-2.0-or-later" "$(cat_val licence)"
		assert_ne "${app}: and says in one line what it is for" "" "$(cat_val blurb)"
		assert_ne "${app}: and asks for a glyph by name" "" "$(cat_val icon)"
		# None of them claims a format: there is no file on this device a game
		# can open, and an app that claimed one would take it from the app that
		# can read it.
		assert_eq "${app}: it claims no format at all" "" "$(cat_val opens)"
		assert_eq "${app}: and it is a row in My Apps, not a system app" "" \
			"$(cat_val system)"
		assert_eq "${app} uses shared sleep residency" "yes" "$(cat_val resident)"
	fi

	if [ -f "${dir}/LICENCE" ] && [ -f "${REPO}/LICENSE" ]; then
		if cmp -s "${dir}/LICENCE" "${REPO}/LICENSE"; then
			pass "${app}: the licence text is the repository's own GPL-2.0, byte for byte"
		else
			fail "${app} ships a licence text that is not this project's"
		fi
	fi

	if [ -f "${dir}/payload.conf" ]; then
		assert_eq "${app}: the image it is packed into is named after the app" \
			"${app}.img" "$(sed -n 's/^PAYLOAD_IMAGE=//p' "${dir}/payload.conf" | head -1)"
		# ROUND 41a'S CHANGE TO WHAT payload.conf CAN MEAN: everything in these
		# apps is ours, so there is no cache to fetch and no stamp to pin.
		assert_eq "${app}: and there is no build cache to fetch" "" \
			"$(sed -n 's/^PAYLOAD_DIR=//p' "${dir}/payload.conf" | head -1)"
		assert_eq "${app}: and no upstream stamp to pin" "" \
			"$(sed -n 's/^PAYLOAD_STAMP=//p' "${dir}/payload.conf" | head -1)"
	fi

	w="${dir}/libra2-${app}-launch.sh"
	if [ -f "${w}" ]; then
		assert_ok "${app}: the wrapper parses under the shell that will run it" \
			sh -n "${w}"
		if [ -x "${w}" ]; then
			pass "${app}: and it is executable, which the launcher requires"
		else
			fail "${app}: the wrapper is not executable, so the launcher would skip the app"
		fi
		t="$(cat "${w}")"
		assert_contains "${app}: it takes the app directory from the contract" \
			"${t}" 'LIBRA2_APP_DIR'
		assert_contains "${app}: and makes the state directory the contract promises" \
			"${t}" 'LIBRA2_STATE_DIR'
		# A GAME WRITES, AND WHAT IT WRITES GOES ON THE CARD. That is the one
		# thing every app in this round does that the Calculator does not:
		# LIBRA2_DATA_DIR is the contract's durable home and LIBRA2_STATE_DIR
		# is cache-class by design.
		assert_contains "${app}: and the durable home on the card, because it saves a game" \
			"${t}" 'LIBRA2_DATA_DIR'
		# shellcheck disable=SC2016  # a literal to grep for, not an expansion
		assert_contains "${app}: and execs, so no shell is left holding the framebuffer" \
			"${t}" 'exec "${'
		assert_eq "${app}: and fbink is named only in the comment that forbids it" "0" \
			"$(grep fbink "${w}" | grep -cv '^#')"
	fi
done

# ---------------------------------------------------------------------------
heading "the gates: three more binaries, and every other build unchanged"

# ROUND 50: THE GATE IS A CRATE, NOT A FEATURE. Each game is its own workspace
# member, so the cargo feature that used to turn its [[bin]] on inside the
# launcher's package has nothing left to gate: `-p libra2-chess` names it, and
# a build that does not name it does not build it. `game2048` is gone with the
# rest, and the package is `libra2-2048` for the reason the feature was not
# `2048`: a cargo package name reaches Rust as an identifier.
for binname in libra2-chess libra2-sudoku libra2-2048; do
	cargo_toml="${CRATE}/${binname}/Cargo.toml"
	assert_file "${binname} has a manifest of its own" "${cargo_toml}"
	if [ -f "${cargo_toml}" ]; then
		c="$(cat "${cargo_toml}")"
		assert_contains "${binname}: the app is its own crate" "${c}" \
			"name = \"${binname}\""
		assert_contains "${binname}: and depends on the shared crate and nothing else of ours" \
			"${c}" 'libra2-ui = { path = "../libra2-ui" }'
	fi
	if [ -f "${WORKSPACE}" ]; then
		assert_contains "${binname}: the workspace lists it as a member" \
			"$(cat "${WORKSPACE}")" "\"${binname}\","
	fi
done

# THE ORDER RULE IS GONE BECAUSE THE PROBLEM IS. Until round 50 one build
# script compiled every root in the tree and slint::include_modules!() expanded
# to the LAST of them, so every other root had to come first or the launcher
# would have got the wrong module - and every app binary carried the whole
# launcher UI to make three by-path modules type-check. Each build script now
# compiles its own crate's root and no other.
for pair in "libra2-chess:chess" "libra2-sudoku:sudoku" "libra2-2048:2048"; do
	member="${pair%%:*}"
	root="${pair##*:}"
	buildrs="${CRATE}/${member}/build.rs"
	assert_file "${member} has a build script of its own" "${buildrs}"
	if [ -f "${buildrs}" ]; then
		b="$(cat "${buildrs}")"
		assert_contains "ui/${root}.slint is compiled as a root of its own" "${b}" \
			"compile_with_config(\"ui/${root}.slint\""
		assert_eq "and it is the only root that crate compiles" "1" \
			"$(grep -c 'compile_with_config(' "${buildrs}")"
		assert_not_contains "so ui/app.slint is not in it" "${b}" 'ui/app.slint'
	fi
done

for app in chess sudoku 2048; do
	# THE MODULE PREFIX IS NOT THE APP'S NAME for 2048, whose modules are
	# `tiles*`. Written as a case rather than as one inside a command
	# substitution: a `)` inside $( ) closes the substitution, so the one-line
	# version of this expanded to a path with the case statement in it and
	# these three assertions failed for a year without saying why.
	case "${app}" in
	chess) uidir=chess ;;
	sudoku) uidir=sudoku ;;
	*) uidir=tiles ;;
	esac
	uirs="${CRATE}/libra2-${app}/src/${uidir}ui.rs"
	assert_file "${app}: the generated module is reached by name" "${uirs}"
	if [ -f "${uirs}" ]; then
		assert_contains "${app}: and by the name slint-build gives it" "$(cat "${uirs}")" \
			"include!(concat!(env!(\"OUT_DIR\"), \"/${app}.rs\"))"
	fi
done

for app in chess sudoku 2048; do
	bs="${REPO}/mainline/build-${app}.sh"
	assert_file "mainline/build-${app}.sh exists" "${bs}"
	if [ -f "${bs}" ]; then
		t="$(cat "${bs}")"
		assert_contains "${app}: the build script names the crate" "${t}" "-p libra2-${app}"
		assert_not_contains "${app}: and no feature, because there is none left to name" \
			"${t}" '--features'
		assert_contains "${app}: and refuses a binary that is not static armv7" "${t}" \
			'is not a statically linked 32 bit ARM binary'
		assert_contains "${app}: and requires the link to close" "${t}" '--undefined-only'
		assert_contains "${app}: and runs the pure tests before it cross builds anything" \
			"${t}" 'cargo test --offline --locked'
		assert_contains "${app}: and says where the app image comes from, which is not itself" \
			"${t}" 'the app image is the p1 build'
	fi
done

# THE LAUNCHER'S OWN BUILD NAMES NO FEATURE, which is the whole of what keeps
# the shipped binary what it was.
if [ -f "${REPO}/mainline/build-launcher2.sh" ]; then
	assert_eq "and mainline/build-launcher2.sh names no feature at all" "0" \
		"$(grep -c -- '--features' "${REPO}/mainline/build-launcher2.sh")"
fi

# ---------------------------------------------------------------------------
heading "the engine is somebody else's, pinned, and its licence ships"

assert_file "mainline/gnuchess.lock pins the engine" "${LOCK}"
if [ -f "${LOCK}" ]; then
	l="$(cat "${LOCK}")"
	assert_contains "it says which engine and why, rather than only which" "${l}" \
		"GNU Chess 6.2.9"
	assert_contains "and names the two it was chosen over" "${l}" "Stockfish"
	assert_contains "and says what licence it is under" "${l}" "GPL-3.0-or-later"
	record="$(grep -v '^[[:space:]]*#' "${LOCK}" | grep -v '^[[:space:]]*$' | head -1)"
	sha="$(printf '%s\n' "${record}" | awk '{ print $3 }')"
	url="$(printf '%s\n' "${record}" | awk '{ print $4 }')"
	if printf '%s' "${sha}" | grep -qE '^[0-9a-f]{64}$'; then
		pass "and pins it by the SHA-256 of a released tarball"
	else
		fail "the lock's hash is not a SHA-256: ${sha}"
	fi
	case "${url}" in
	https://ftp.gnu.org/gnu/chess/*) pass "and fetches it from the GNU project itself" ;;
	*) fail "the lock fetches the engine from ${url}, which is not ftp.gnu.org" ;;
	esac
fi

assert_file "mainline/build-gnuchess.sh builds it" "${BUILD_GNUCHESS}"
if [ -f "${BUILD_GNUCHESS}" ]; then
	g="$(cat "${BUILD_GNUCHESS}")"
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "it verifies the tarball against the pin" "${g}" \
		'is ${got}, the pin is ${sha}'
	assert_contains "and refuses a binary that is not static armv7" "${g}" \
		'is not a statically linked 32 bit ARM binary'
	assert_contains "and requires the link to close" "${g}" '--undefined-only'
	# THE ONE CROSS-BUILD FACT THIS ENGINE NEEDS, measured rather than guessed.
	assert_contains "and tells configure that glibc's malloc(0) returns a pointer" "${g}" \
		'ac_cv_func_malloc_0_nonnull=yes'
	# AND IT PLAYS A MOVE ON THE BENCH, under qemu-user, before it is published.
	assert_contains "and asks the engine for a move under qemu before publishing it" \
		"${g}" 'qemu-arm-static'
	assert_contains "and greps the answer, which is where the dialect was measured" \
		"${g}" 'My move is'
	assert_contains "and it is a script of its own because it needs the network" "${g}" \
		'IT NEEDS THE NETWORK AND THE p1 BUILD MUST NOT'
fi

# THE TWO LICENCE TEXTS SIT SIDE BY SIDE INSIDE THE CHESS APP.
assert_file "the engine's GPL-3.0 ships inside the app" \
	"${REPO}/mainline/apps/chess/LICENCE.gnuchess"
if [ -f "${REPO}/mainline/apps/chess/LICENCE.gnuchess" ]; then
	assert_contains "and it is version 3" \
		"$(head -3 "${REPO}/mainline/apps/chess/LICENCE.gnuchess")" "Version 3"
fi
assert_file "and the piece font's Open Font Licence with it" \
	"${REPO}/mainline/apps/chess/LICENCE.NotoSansSymbols2"
if [ -f "${REPO}/mainline/apps/chess/LICENCE.NotoSansSymbols2" ]; then
	assert_contains "and it is the SIL OFL" \
		"$(cat "${REPO}/mainline/apps/chess/LICENCE.NotoSansSymbols2")" \
		"SIL Open Font License, Version 1.1"
fi

# AND THE FONT IS IN THE TREE, WITH ITS LICENCE BESIDE IT.
assert_file "the piece font is in the crate" "${FONT}"
assert_file "and its licence is beside it" "${OFL}"
if [ -f "${CRATE}/libra2-ui/ui/chess.slint" ]; then
	u="$(cat "${CRATE}/libra2-ui/ui/chess.slint")"
	# IMPORTED BY THIS ROOT AND NOT BY theme.slint, so the launcher carries not
	# one byte of it.
	assert_contains "the font is imported by the chess root alone" "${u}" \
		'import "../fonts/NotoSansSymbols2-Regular.ttf";'
	assert_eq "and never by the theme, which every root shares" "0" \
		"$(grep -c 'NotoSansSymbols2' "${CRATE}/libra2-ui/ui/theme.slint")"
	assert_contains "and the survey that chose it is written down" "${u}" \
		"Chess Merida and Chess Alpha"
fi

# ---------------------------------------------------------------------------
heading "the rules are pure, and cargo test walks them"

if [ -f "${MAINRS}" ]; then
	m="$(cat "${MAINRS}")"
	for mod in chessboard chessengine chessgame chesslayout chesspaint \
		sudokugrid sudokugen sudokugame sudokulayout sudokupaint \
		tilesboard tilesgame tileslayout tilespaint; do
		case "${mod}" in
			chess*) member=chess ;; sudoku*) member=sudoku ;; tiles*) member=2048 ;;
			blocks*) member=blocks ;; five*) member=fiveletters ;;
		esac
		root_text="$(cat "${CRATE}/libra2-${member}/src/lib.rs")"
		declaration="mod ${mod};"
		case "${mod}" in sudokugrid | sudokugen) declaration="pub use libra2_ui::${mod};" ;; esac
		assert_contains "${mod} is declared or re-exported by its app crate" "${root_text}" \
			"${declaration}"
	done
	# And the window modules are NOT, because they cannot be: they name
	# generated Slint modules of roots the launcher does not compile. Nor is
	# the pipe, which has a process in it.
	for mod in chessview sudokuview tilesview chesspipe; do
		assert_not_contains "and ${mod} is not, because it cannot be" "${m}" "mod ${mod};"
	done
fi

BOARD="${CRATE}/libra2-chess/src/chessboard.rs"
if [ -f "${BOARD}" ]; then
	b="$(cat "${BOARD}")"
	# PERFT IS THE WHOLE PROOF, and the five positions are named because each
	# breaks a different naive generator.
	assert_contains "the generator is held to the published perft counts" "${b}" \
		"pub fn perft(p: &Position, depth: u32) -> u64"
	assert_contains "from the starting position, to depth four" "${b}" \
		"assert_eq!(perft(&p, 4), 197_281);"
	assert_contains "and Kiwipete, which is the castling position" "${b}" \
		"assert_eq!(perft(&p, 3), 97_862);"
	assert_contains "and the en passant endgame" "${b}" \
		"assert_eq!(perft(&p, 4), 43_238);"
	assert_contains "and the promotion position" "${b}" \
		"assert_eq!(perft(&p, 3), 9_467);"
	assert_contains "and the one that catches a rook taken on its corner" "${b}" \
		"assert_eq!(perft(&p, 3), 62_379);"
	assert_contains "a move that leaves the mover in check is not offered" "${b}" \
		"pub fn legal_moves(&self) -> Vec<Move>"
	assert_contains "and castling asks all four of its questions" "${b}" \
		"fn castles(&self, from: u8, mine: Colour, out: &mut Vec<Move>)"
	assert_contains "a pawn may become any of four, and the knight is not a joke" "${b}" \
		"ALL FOUR, and the knight is not a joke"
	assert_contains "and the twelve glyphs are named once" "${b}" \
		"pub const PIECE_GLYPHS: &str"
fi

ENGINE="${CRATE}/libra2-chess/src/chessengine.rs"
if [ -f "${ENGINE}" ]; then
	e="$(cat "${ENGINE}")"
	assert_contains "the pipe is a trait, so the tests drive a stub" "${e}" \
		"pub trait Talker {"
	assert_contains "and the stub is what the brief asked for" "${e}" \
		"pub struct Stub {"
	assert_contains "the engine is held in force mode all the way through" "${e}" \
		"FORCE ALL THE WAY THROUGH"
	# BOTH SPELLINGS OF "I PLAYED", which is this round's measured surprise.
	assert_contains "both spellings of the engine's answer are read" "${e}" \
		'for lead in ["move ", "My move is : ", "My move is: "]'
	assert_contains "and the move number line is deliberately not one of them" "${e}" \
		"a parser that took both would"
	assert_contains "and both spellings of a refusal" "${e}" \
		'for lead in ["Illegal move", "Invalid move"]'
	assert_contains "one undo takes back two plies" "${e}" \
		"pub fn take_back(&mut self, plies: u32)"
	assert_contains "and there are three strengths and not a slider" "${e}" \
		"THREE AND NOT A SLIDER"
fi

GRID="${CRATE}/libra2-ui/src/sudokugrid.rs"
GEN="${CRATE}/libra2-ui/src/sudokugen.rs"
if [ -f "${GRID}" ]; then
	g="$(cat "${GRID}")"
	assert_contains "how many ways a grid finishes is asked with a cap" "${g}" \
		"pub fn count_solutions(grid: &Grid, cap: usize) -> usize"
	assert_contains "and the cap is the question rather than a limit" "${g}" \
		"THE CAP IS NOT AN ARBITRARY LIMIT"
	assert_contains "the two rules a person uses are told apart" "${g}" \
		"pub fn by_singles(grid: &Grid) -> Singles"
fi
if [ -f "${GEN}" ]; then
	g="$(cat "${GEN}")"
	assert_contains "uniqueness is asked after every single clue removed" "${g}" \
		"ONE ANSWER, ASKED AFTER EVERY SINGLE REMOVAL"
	assert_contains "and it is asked with the cap that settles it at two" "${g}" \
		"count_solutions(&givens, 2) == 1"
	assert_contains "a level is a floor and a technique, not a number" "${g}" \
		"pub fn technique(self) -> Option<Singles>"
	assert_contains "and there are five of them" "${g}" \
		"pub const ALL: [Level; 5]"
	assert_contains "nothing retries and nothing gives up after so many attempts" "${g}" \
		"here retries, nothing here gives up after a number of attempts"
	assert_contains "and the two middle floors were measured rather than chosen" "${g}" \
		"THE FLOORS ARE NOT DECORATION AND THE MIDDLE THREE WERE MEASURED"
fi

TILES="${CRATE}/libra2-2048/src/tilesboard.rs"
if [ -f "${TILES}" ]; then
	t="$(cat "${TILES}")"
	assert_contains "the merge rule says where it came from" "${t}" \
		"Gabriele Cirulli's, MIT"
	assert_contains "and what was reused is the rule rather than the code" "${t}" \
		"what is reused is the RULE rather than the code"
	# ONE TEST PER SENTENCE OF THE RULE.
	for n in one two three four five; do
		assert_contains "rule ${n} is a test of its own" "${t}" "fn rule_${n}_"
	done
	assert_contains "a tile made by a merge cannot merge again in the same move" "${t}" \
		"RULE 3 IS THIS \`j += 2\` AND NOTHING ELSE"
	assert_contains "and the swipe reader is a pure function" "${t}" \
		"pub fn swipe_of(dx: i32, dy: i32, least: i32) -> Option<Direction>"
fi

# ---------------------------------------------------------------------------
heading "one table each, both ways up, and nothing typed into the .slint"

for pair in "chess:chesslayout" "sudoku:sudokulayout" "2048:tileslayout"; do
	app="${pair%%:*}"
	case "${app}" in
	chess) src="${CRATE}/libra2-chess/src/chesslayout.rs" ;;
	sudoku) src="${CRATE}/libra2-sudoku/src/sudokulayout.rs" ;;
	*) src="${CRATE}/libra2-2048/src/tileslayout.rs" ;;
	esac
	assert_file "${app}: the layout is one module" "${src}"
	if [ -f "${src}" ]; then
		t="$(cat "${src}")"
		assert_contains "${app}: it is laid out from the surface it is handed" "${t}" \
			"pub fn lay_out("
		assert_contains "${app}: the margins are the board's own" "${t}" \
			"pub const SIDE: i32 = 52;"
		assert_contains "${app}: and so is the smallest target a finger needs" "${t}" \
			"pub const EDGE_MIN: i32 = 101;"
		assert_contains "${app}: a surface it cannot take is refused in a sentence" "${t}" \
			"return Err(format!("
		# THE TURN CHANGES THE ARRANGEMENT AND NOT ONLY THE NUMBERS, which is
		# what a square board on a panel that is not square costs. The flag is
		# called after what moves: the Chess board's controls, and the other
		# two screens' caps.
		case "${app}" in
		chess) beside="controls_beside" ;;
		*) beside="caps_beside" ;;
		esac
		assert_contains "${app}: and the landscape is a different arrangement" "${t}" \
			"${beside}"
	fi
done

for ui in chess sudoku 2048; do
	f="${CRATE}/libra2-ui/ui/${ui}.slint"
	assert_file "ui/${ui}.slint exists" "${f}"
	if [ -f "${f}" ]; then
		u="$(cat "${f}")"
		# THE CAPS ARE THE BOARD'S OWN, which is what round 41b lifted out of
		# ui/keyboard.slint's Keyboard for.
		assert_contains "${ui}: it draws no control of its own" "${u}" \
			'import { KeyCaps, KeyCap } from "keyboard.slint";'
		assert_contains "${ui}: every width comes off the surface it was handed" "${u}" \
			"width: root.surface-w;"
		# NOTHING ON THESE PAGES IS GREY, which is a waveform decision.
		assert_eq "${ui}: and no rule on the page is Theme's grey" "0" \
			"$(grep -c 'Theme.grey-rule' "${f}")"
		# THE FONT SIZES ARE LITERALS AND NEVER TERNARIES, which is round 41a's
		# own measurement about what the renderer can fold.
		assert_eq "${ui}: so no font-size on this page is a ternary" "0" \
			"$(grep -c 'font-size:.*?' "${f}")"
	fi
done

# THE CAPS CAME OUT OF THE BOARD, and Keyboard is now that component plus its
# band. Both halves are asserted, because a copy would pass the first alone.
if [ -f "${KEYBOARD_UI}" ]; then
	k="$(cat "${KEYBOARD_UI}")"
	assert_contains "the caps are a component of their own" "${k}" \
		"export component KeyCaps inherits Rectangle {"
	assert_contains "and Keyboard is that component plus its band" "${k}" \
		"KeyCaps {"
	assert_contains "and it says why it was lifted out" "${k}" \
		"THE CAPS, AND NOTHING AROUND THEM"
	# ONE ANSWER TO WHAT A KEY LOOKS LIKE: the drawing appears once.
	assert_eq "and the key drawing appears exactly once in the file" "1" \
		"$(grep -c 'property <bool> inverted: k.pressed' "${KEYBOARD_UI}")"
fi

# The three tile glyphs, and the first three in the set that are about neither
# the card, the device nor a piece of stationery.
if [ -f "${ICONS_UI}" ]; then
	i="$(cat "${ICONS_UI}")"
	for glyph in IcChess IcSudoku IcTiles; do
		assert_contains "there is a ${glyph} glyph" "${i}" \
			"export component ${glyph} inherits Glyph {"
	done
fi
if [ -f "${LIST_UI}" ]; then
	l="$(cat "${LIST_UI}")"
	assert_contains "and the app plate draws the chess one" "${l}" \
		"if root.icon == 5: IcChess {"
	assert_contains "and the sudoku one" "${l}" "if root.icon == 6: IcSudoku {"
	assert_contains "and the tiles one" "${l}" "if root.icon == 7: IcTiles {"
fi
if [ -f "${APPSRS}" ]; then
	a="$(cat "${APPSRS}")"
	assert_contains "and a manifest can ask for chess by name" "${a}" '"chess" => 5,'
	assert_contains "and for sudoku" "${a}" '"sudoku" => 6,'
	assert_contains "and for tiles" "${a}" '"tiles" => 7,'
fi

# The two harnesses drive the apps' own screens, not copies of them.
if [ -f "${HITTEST}" ]; then
	h="$(cat "${HITTEST}")"
	assert_contains "the hit test taps the board the app lays out" "${h}" \
		"chesslayout::lay_out("
	assert_contains "and the grid the app lays out" "${h}" "sudokulayout::lay_out("
	assert_contains "and the tiles the app lays out" "${h}" "tileslayout::lay_out("
	assert_contains "every square answers for itself, both ways up" "${h}" \
		"every {way} square answers for itself"
	assert_contains "and every cell does" "${h}" "every {way} cell answers for itself"
	# 2048 IS THE ONE APP OF OURS THAT IS NOT TAPPED.
	assert_contains "a tile presses nothing at all, because nothing here is tapped" "${h}" \
		"a tile presses nothing"
	assert_contains "and a swipe off the board reads as a direction" "${h}" \
		"four swipes off the board read as four directions"
	assert_contains "one move is one partial update, which is the brief's own words" \
		"${h}" "one move is one partial update"
	assert_contains "and only a new game flashes" "${h}" \
		"a new game is the one thing that flashes"
fi
if [ -f "${PREVIEW}" ]; then
	p="$(cat "${PREVIEW}")"
	for f in shoot_chess shoot_sudoku shoot_tiles; do
		assert_contains "the shots are of the app's own window (${f})" "${p}" "fn ${f}("
	done
	assert_contains "every board in a chess shot is reached by legal moves" "${p}" \
		"EVERY POSITION IN THESE SHOTS IS REACHED BY LEGAL MOVES"
	assert_contains "every puzzle in a sudoku shot is the generator's" "${p}" \
		"EVERY PUZZLE IN THESE SHOTS IS THE GENERATOR'S"
	# ROUND 41a'S RULE: embedded is not the same as drawable.
	assert_contains "and the pieces are measured on the render rather than assumed" \
		"${p}" "the pieces, measured on the render"
	assert_contains "and the chequer with them" "${p}" "the chequer, measured on the render"
fi

# The three binaries, each held to what the round says about it.
for pair in "chess:libra2-chess" "sudoku:libra2-sudoku" "2048:libra2-2048"; do
	app="${pair%%:*}"
	bin="${CRATE}/libra2-${app}/src/lib.rs"
	assert_file "src/bin/${app}.rs exists" "${bin}"
	if [ -f "${bin}" ]; then
		t="$(cat "${bin}")"
		assert_contains "${app}: it follows all four ways up" "${t}" \
			"fn rotation_of(o: orient::Orientation) -> fb::Rotation"
		assert_contains "${app}: and a turn is a relayout" "${t}" "A TURN IS A RELAYOUT"
		assert_contains "${app}: and the game goes on the card, not on p1" "${t}" \
			'"LIBRA2_DATA_DIR", "LIBRA2_STATE_DIR"'
		assert_eq "${app}: and fbink is named nowhere at all" "0" \
			"$(grep -c fbink "${bin}")"
		# Round 37: every line this program writes is stamped.
		assert_eq "${app}: every line it writes goes through the stamped logger" "0" \
			"$(grep -c 'eprintln!("libra2-' "${bin}")"
	fi
done

if [ -f "${CRATE}/libra2-chess/src/lib.rs" ]; then
	t="$(cat "${CRATE}/libra2-chess/src/lib.rs")"
	assert_contains "chess: there is no fallback when the engine will not start" "${t}" \
		"there is no fallback and there"
	assert_contains "and a resumed game is replayed into the engine move by move" "${t}" \
		"A RESUMED GAME IS REPLAYED INTO THE ENGINE"
fi
if [ -f "${CRATE}/libra2-2048/src/lib.rs" ]; then
	t="$(cat "${CRATE}/libra2-2048/src/lib.rs")"
	assert_contains "2048: this app answers a swipe and not a tap" "${t}" \
		"This is the one app of ours that is not tapped"
fi

# ---------------------------------------------------------------------------
heading "the images, and the release that offers them"

if [ -f "${BUILDER}" ]; then
	b="$(cat "${BUILDER}")"
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "the p1 build looks for each binary" "${b}" \
		'game_bin="/out/${app}/libra2-${app}"'
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and skips the app rather than the image when one is missing" \
		"${b}" 'no ${app} binary at out/${app}/libra2-${app}'
	assert_contains "and looks for the engine as well, for the Chess app" "${b}" \
		'engine_dir="/out/gnuchess"'
	assert_contains "and skips Chess when there is nothing to play against" "${b}" \
		'no engine at out/gnuchess/gnuchess'
	assert_contains "and puts the engine's book where the engine looks for it" "${b}" \
		'share/gnuchess/smallbook.bin'
	assert_contains "and says in the provenance whether each went on the card" "${b}" \
		'# Chess: ON THE CARD'
	assert_contains "and the same for Sudoku" "${b}" '# Sudoku: ON THE CARD'
	assert_contains "and the same for 2048" "${b}" '# 2048: ON THE CARD'
fi

# THE OFFER LIST IS NOT A LIST ANYBODY TYPES.
if [ -f "${RELEASE}" ]; then
	r="$(cat "${RELEASE}")"
	assert_contains "the release reads the p1 manifest's own card-app lines" "${r}" \
		"s/^# Card app"
	# The one 2048 in that file is a byte offset in a comment about a flash
	# target, which is why the grep is for the app names and not the numbers.
	assert_eq "and names none of this round's apps, so nothing had to be added" "0" \
		"$(grep -ciE 'chess|sudoku' "${RELEASE}")"
fi

for app in chess sudoku 2048; do
	out_bin="${REPO}/out/${app}/libra2-${app}"
	if [ -f "${out_bin}" ]; then
		pass "out/${app}/libra2-${app} is built ($(wc -c <"${out_bin}" | tr -d " ") bytes)"
	else
		missing "out/${app}/libra2-${app} is not built (./mainline/build-${app}.sh)"
	fi
done

if [ -f "${REPO}/out/gnuchess/gnuchess" ]; then
	pass "out/gnuchess/gnuchess is built ($(wc -c <"${REPO}/out/gnuchess/gnuchess" | tr -d " ") bytes of GPL-3.0 engine)"
	if [ -f "${REPO}/out/gnuchess/PROVENANCE.txt" ]; then
		assert_contains "and its provenance names the pin it was built from" \
			"$(cat "${REPO}/out/gnuchess/PROVENANCE.txt")" "mainline/gnuchess.lock"
	fi
else
	missing "out/gnuchess/gnuchess is not built (./mainline/build-gnuchess.sh)"
fi

for app in chess sudoku 2048; do
	out_img="${REPO}/out/${app}.img"
	if [ -f "${out_img}" ]; then
		pass "out/${app}.img is built ($(wc -c <"${out_img}" | tr -d " ") bytes of ext4)"
		manifest="${REPO}/out/p1-manifest.txt"
		if [ -f "${manifest}" ]; then
			line="$(grep '^# Card app' "${manifest}" | grep "${app}" || true)"
			if [ -n "${line}" ]; then
				pass "and the p1 manifest records it for the release"
			else
				fail "out/${app}.img exists and the p1 manifest does not account for it"
			fi
		fi
	else
		missing "out/${app}.img is not built (./mainline/mkp1.sh)"
	fi
done

# ---------------------------------------------------------------------------
heading "round 41d: two more apps, held to the same contract"

for app in blocks fiveletters; do
	dir="${REPO}/mainline/apps/${app}"
	assert_file "mainline/apps/${app}/app.conf exists" "${dir}/app.conf"
	assert_file "and the wrapper it names" "${dir}/libra2-${app}-launch.sh"
	assert_file "and the licence text, which a card app must carry" "${dir}/LICENCE"
	assert_file "and the file that says it goes on the card" "${dir}/payload.conf"

	if [ -f "${dir}/app.conf" ]; then
		cat_val() { sed -n "s/^$1=//p" "${dir}/app.conf" | head -1; }
		assert_ne "${app}: it names itself" "" "$(cat_val name)"
		assert_eq "${app}: and names its own wrapper" \
			"libra2-${app}-launch.sh" "$(cat_val exec)"
		assert_eq "${app}: and is filed under Games" "Games" "$(cat_val category)"
		assert_ne "${app}: and names its own version" "" "$(cat_val version)"
		assert_eq "${app}: and its licence is the crate's own" \
			"GPL-2.0-or-later" "$(cat_val licence)"
		assert_ne "${app}: and says in one line what it is for" "" "$(cat_val blurb)"
		assert_eq "${app}: and asks for its own glyph by name" "${app}" "$(cat_val icon)"
		assert_eq "${app}: it claims no format at all" "" "$(cat_val opens)"
		assert_eq "${app}: and it is a row in My Apps, not a system app" "" \
			"$(cat_val system)"
		assert_eq "${app} uses shared sleep residency" "yes" "$(cat_val resident)"
	fi

	if [ -f "${dir}/LICENCE" ] && [ -f "${REPO}/LICENSE" ]; then
		if cmp -s "${dir}/LICENCE" "${REPO}/LICENSE"; then
			pass "${app}: the licence text is the repository's own GPL-2.0, byte for byte"
		else
			fail "${app} ships a licence text that is not this project's"
		fi
	fi

	if [ -f "${dir}/payload.conf" ]; then
		assert_eq "${app}: the image it is packed into is named after the app" \
			"${app}.img" "$(sed -n 's/^PAYLOAD_IMAGE=//p' "${dir}/payload.conf" | head -1)"
		assert_eq "${app}: and there is no build cache to fetch" "" \
			"$(sed -n 's/^PAYLOAD_DIR=//p' "${dir}/payload.conf" | head -1)"
	fi

	w="${dir}/libra2-${app}-launch.sh"
	if [ -f "${w}" ]; then
		assert_ok "${app}: the wrapper parses under the shell that will run it" \
			sh -n "${w}"
		if [ -x "${w}" ]; then
			pass "${app}: and it is executable, which the launcher requires"
		else
			fail "${app}: the wrapper is not executable, so the launcher would skip the app"
		fi
		t="$(cat "${w}")"
		assert_contains "${app}: it takes the app directory from the contract" \
			"${t}" 'LIBRA2_APP_DIR'
		assert_contains "${app}: and makes the state directory the contract promises" \
			"${t}" 'LIBRA2_STATE_DIR'
		assert_contains "${app}: and the durable home on the card, because it keeps a game" \
			"${t}" 'LIBRA2_DATA_DIR'
		# shellcheck disable=SC2016  # a literal to grep for, not an expansion
		assert_contains "${app}: and execs, so no shell is left holding the framebuffer" \
			"${t}" 'exec "${'
		assert_eq "${app}: and fbink is named only in the comment that forbids it" "0" \
			"$(grep fbink "${w}" | grep -cv '^#')"
	fi
done

# THE FIVE LETTERS WRAPPER CHECKS FOR ITS DATA FILE, which is the one thing
# neither of round 41b's three has: a derived list without which the app cannot
# play at all.
if [ -f "${REPO}/mainline/apps/fiveletters/libra2-fiveletters-launch.sh" ]; then
	assert_contains "fiveletters: the wrapper refuses to start without the word list" \
		"$(cat "${REPO}/mainline/apps/fiveletters/libra2-fiveletters-launch.sh")" \
		'no word list at'
fi

# ---------------------------------------------------------------------------
heading "round 41d: two more gates, and every other build unchanged"

# ROUND 50: THE GATE IS A CRATE, NOT A FEATURE, for round 41b's three games'
# reason said again.
for binname in libra2-blocks libra2-fiveletters; do
	cargo_toml="${CRATE}/${binname}/Cargo.toml"
	assert_file "${binname} has a manifest of its own" "${cargo_toml}"
	if [ -f "${cargo_toml}" ]; then
		c="$(cat "${cargo_toml}")"
		assert_contains "${binname}: the app is its own crate" "${c}" \
			"name = \"${binname}\""
		assert_contains "${binname}: and depends on the shared crate and nothing else of ours" \
			"${c}" 'libra2-ui = { path = "../libra2-ui" }'
	fi
	if [ -f "${WORKSPACE}" ]; then
		assert_contains "${binname}: the workspace lists it as a member" \
			"$(cat "${WORKSPACE}")" "\"${binname}\","
	fi
done

for root in blocks fiveletters; do
	buildrs="${CRATE}/libra2-${root}/build.rs"
	assert_file "libra2-${root} has a build script of its own" "${buildrs}"
	if [ -f "${buildrs}" ]; then
		b="$(cat "${buildrs}")"
		assert_contains "ui/${root}.slint is compiled as a root of its own" "${b}" \
			"compile_with_config(\"ui/${root}.slint\""
		assert_eq "and it is the only root that crate compiles" "1" \
			"$(grep -c 'compile_with_config(' "${buildrs}")"
		assert_not_contains "so ui/app.slint is not in it" "${b}" 'ui/app.slint'
	fi
done

# THE MODULE PREFIX IS NOT THE APP'S NAME for Five letters, whose modules are
# `five*`: the pair is the app and the prefix its modules carry.
for pair in "blocks:blocks" "fiveletters:five"; do
	app="${pair%%:*}"
	uirs="${CRATE}/libra2-${app}/src/${pair##*:}ui.rs"
	assert_file "${app}: the generated module is reached by name" "${uirs}"
	if [ -f "${uirs}" ]; then
		assert_contains "${app}: and by the name slint-build gives it" "$(cat "${uirs}")" \
			"include!(concat!(env!(\"OUT_DIR\"), \"/${app}.rs\"))"
	fi
done

for app in blocks fiveletters; do
	bs="${REPO}/mainline/build-${app}.sh"
	assert_file "mainline/build-${app}.sh exists" "${bs}"
	if [ -f "${bs}" ]; then
		t="$(cat "${bs}")"
		assert_contains "${app}: the build script names the crate" "${t}" \
			"-p libra2-${app}"
		assert_not_contains "${app}: and no feature, because there is none left to name" \
			"${t}" '--features'
		assert_contains "${app}: and refuses a binary that is not static armv7" "${t}" \
			'is not a statically linked 32 bit ARM binary'
		assert_contains "${app}: and requires the link to close" "${t}" '--undefined-only'
		assert_contains "${app}: and runs the pure tests before it cross builds anything" \
			"${t}" 'cargo test --offline --locked'
		assert_contains "${app}: and says where the app image comes from, which is not itself" \
			"${t}" 'the app image is the p1 build'
	fi
done

# ---------------------------------------------------------------------------
heading "round 41d: the rules are pure, and cargo test walks them"

if [ -f "${MAINRS}" ]; then
	m="$(cat "${MAINRS}")"
	for mod in blocksboard blocksgame blockslayout blockspaint \
		fivewords fivegame fivelayout fivepaint; do
		case "${mod}" in
			chess*) member=chess ;; sudoku*) member=sudoku ;; tiles*) member=2048 ;;
			blocks*) member=blocks ;; five*) member=fiveletters ;;
		esac
		root_text="$(cat "${CRATE}/libra2-${member}/src/lib.rs")"
		declaration="mod ${mod};"
		case "${mod}" in sudokugrid | sudokugen) declaration="pub use libra2_ui::${mod};" ;; esac
		assert_contains "${mod} is declared or re-exported by its app crate" "${root_text}" \
			"${declaration}"
	done
	# And the window modules are NOT, because they cannot be: they name
	# generated Slint modules of roots the launcher does not compile.
	for mod in blocksview fiveview; do
		assert_not_contains "and ${mod} is not, because it cannot be" "${m}" "mod ${mod};"
	done
fi

BLOCKSBOARD="${CRATE}/libra2-blocks/src/blocksboard.rs"
if [ -f "${BLOCKSBOARD}" ]; then
	b="$(cat "${BLOCKSBOARD}")"
	assert_contains "the field is ten by twenty, which the brief named" "${b}" \
		"pub const COLS: usize = 10;"
	assert_contains "and twenty" "${b}" "pub const ROWS: usize = 20;"
	assert_contains "the seven pieces are seven and are named" "${b}" \
		"pub const ALL: [Piece; 7]"
	assert_contains "the rotation is one line of arithmetic for all seven" "${b}" \
		"ONE ROTATION FOR ALL SEVEN"
	assert_contains "and the kick is ours and is written down as ours" "${b}" \
		"# The kick is ours, and it is deliberately small"
	assert_contains "a full row comes out and what was above it falls" "${b}" \
		"pub fn clear_lines(&mut self) -> usize"
	assert_contains "the hard drop asks the collision test the gravity's own question" \
		"${b}" "pub fn landing(&self, f: &Falling) -> Falling"
	assert_contains "and the swipe reader is a pure function, and it is down alone" "${b}" \
		"pub fn swipe_down(dx: i32, dy: i32, least: i32) -> bool"
	assert_contains "the field is two levels, and that is a waveform decision" "${b}" \
		"# The field is TWO LEVELS and that is a waveform decision"
fi

BLOCKSGAME="${CRATE}/libra2-blocks/src/blocksgame.rs"
if [ -f "${BLOCKSGAME}" ]; then
	b="$(cat "${BLOCKSGAME}")"
	# THE PACE IS THE BRIEF'S OWN SCHEDULE, and both ends of it are asserted
	# here as well as in the crate, because they are the two numbers the ruling
	# named.
	assert_contains "the pace schedule is a table, and it starts at 800 ms" "${b}" \
		"pub const LEVEL_MS: [u32; 10] = [800, 733, 667, 600, 533, 467, 400, 333, 267, 200];"
	assert_contains "and the level goes up every ten lines" "${b}" \
		"pub const LINES_PER_LEVEL: u32 = 10;"
	assert_contains "the bag is a bag and it says why" "${b}" \
		"# The bag, and why it is a bag rather than a die"
	assert_contains "a pause is part of the saved game, not part of the app" "${b}" \
		"# A pause is a state of the game and not a state of the app"
	assert_contains "and a device that slept under the game pauses it" "${b}" \
		"pub fn device_slept(wall_ms: u128, monotonic_ms: u128) -> bool"
fi

FIVEWORDS="${CRATE}/libra2-fiveletters/src/fivewords.rs"
if [ -f "${FIVEWORDS}" ]; then
	b="$(cat "${FIVEWORDS}")"
	assert_contains "a word is five lower-case letters and the rule is one line" "${b}" \
		"pub fn eligible(word: &str) -> bool"
	assert_contains "the list is derived at build time and not read at run time" "${b}" \
		"# Where the list comes from, and when"
	assert_contains "a list that has drifted is refused whole" "${b}" \
		"pub fn load(text: &str) -> Result<Words, String>"
	assert_contains "the day is whole days from the epoch in UTC" "${b}" \
		"pub fn day_of(epoch_secs: i64) -> i64"
	assert_contains "and the day's word walks the list by a stride coprime with it" "${b}" \
		"pub fn step_for(len: usize) -> usize"
fi

FIVEGAME="${CRATE}/libra2-fiveletters/src/fivegame.rs"
if [ -f "${FIVEGAME}" ]; then
	b="$(cat "${FIVEGAME}")"
	assert_contains "the marking is two passes and it says why" "${b}" \
		"# The marking is two passes and it has to be"
	assert_contains "and the repeated-letter edge is the example in the head" "${b}" \
		"answer \`bobby\`"
	assert_contains "there are six guesses" "${b}" "pub const GUESSES: usize = 6;"
	assert_contains "the three marks are ordered, so a cap's mark never goes back" "${b}" \
		"pub enum Mark {"
	assert_contains "and the answer is never written to the card" "${b}" \
		"THE ANSWER IS NOT WRITTEN DOWN"
fi

# ---------------------------------------------------------------------------
heading "round 41d: one table each, both ways up, nothing typed into the .slint"

# THE MODULE PREFIX IS NOT THE APP'S NAME for Five letters, whose modules are
# `five*`: the pair is the app and the prefix its modules carry.
for pair in "blocks:blocks" "fiveletters:five"; do
	app="${pair%%:*}"
	src="${CRATE}/libra2-${app}/src/${pair##*:}layout.rs"
	assert_file "${app}: the layout is one module" "${src}"
	if [ -f "${src}" ]; then
		t="$(cat "${src}")"
		assert_contains "${app}: it is laid out from the surface it is handed" "${t}" \
			"pub fn lay_out("
		assert_contains "${app}: the margins are the board's own" "${t}" \
			"pub const SIDE: i32 = 52;"
		assert_contains "${app}: and so is the smallest target a finger needs" "${t}" \
			"pub const EDGE_MIN: i32 = 101;"
		assert_contains "${app}: a surface it cannot take is refused in a sentence" "${t}" \
			"return Err(format!("
		assert_contains "${app}: and the landscape is a different arrangement" "${t}" \
			"caps_beside"
	fi
done

# THE FIELD'S ZONE IS THE LAYOUT'S, so the app and the harness cannot disagree
# about which rectangle goes down two level.
if [ -f "${CRATE}/libra2-blocks/src/blockslayout.rs" ]; then
	assert_contains "blocks: the two-tone zone is the layout's own rectangle" \
		"$(cat "${CRATE}/libra2-blocks/src/blockslayout.rs")" \
		"pub fn field_zone(&self) -> (usize, usize, usize, usize)"
fi
if [ -f "${CRATE}/libra2-blocks/src/blocksview.rs" ]; then
	v="$(cat "${CRATE}/libra2-blocks/src/blocksview.rs")"
	assert_contains "blocks: the damage is cut on the field's boundary" "${v}" \
		"zones.split(*rect)"
	assert_contains "and the inside of it is blitted through the quantiser" "${v}" \
		"p.rect_quantised(frame, lw, *x, *y, *w, *h, *mode);"
	assert_contains "and the outside of it is not" "${v}" \
		"twotone::Quantise::Off"
fi
# THE FIVE LETTERS BOARD IS THE READER'S OWN KEYBOARD, not one of this app's.
if [ -f "${CRATE}/libra2-fiveletters/src/fivelayout.rs" ]; then
	l="$(cat "${CRATE}/libra2-fiveletters/src/fivelayout.rs")"
	assert_contains "fiveletters: the board it is typed on is libra2-ui/src/keyboard.rs's" "${l}" \
		"keyboard::Keyboard::on_surface(COMMIT, self.w, self.h)"
	assert_contains "and the commit key says what it does" "${l}" \
		'pub const COMMIT: &str = "Enter";'
fi

for ui in blocks fiveletters; do
	f="${CRATE}/libra2-ui/ui/${ui}.slint"
	assert_file "ui/${ui}.slint exists" "${f}"
	if [ -f "${f}" ]; then
		u="$(cat "${f}")"
		assert_contains "${ui}: it draws no cap of its own" "${u}" \
			'from "keyboard.slint";'
		assert_contains "${ui}: every width comes off the surface it was handed" "${u}" \
			"width: root.surface-w;"
		assert_eq "${ui}: and no rule on the page is Theme's grey" "0" \
			"$(grep -c 'Theme.grey-rule' "${f}")"
		assert_eq "${ui}: so no font-size on this page is a ternary" "0" \
			"$(grep -c 'font-size:.*?' "${f}")"
	fi
done

# ONE ANSWER TO WHAT A KEY LOOKS LIKE, still: round 41d added a mark to the
# keyboard's caps and did it WITHOUT touching the shared component.
if [ -f "${KEYBOARD_UI}" ]; then
	assert_eq "and the key drawing still appears exactly once in keyboard.slint" "1" \
		"$(grep -c 'property <bool> inverted: k.pressed' "${KEYBOARD_UI}")"
fi
if [ -f "${CRATE}/libra2-ui/ui/fiveletters.slint" ]; then
	assert_contains "fiveletters: the outline mark is this app's own rectangle" \
		"$(cat "${CRATE}/libra2-ui/ui/fiveletters.slint")" "export struct Ring {"
fi

# The two tile glyphs.
if [ -f "${ICONS_UI}" ]; then
	i="$(cat "${ICONS_UI}")"
	for glyph in IcBlocks IcFiveLetters; do
		assert_contains "there is a ${glyph} glyph" "${i}" \
			"export component ${glyph} inherits Glyph {"
	done
fi
if [ -f "${LIST_UI}" ]; then
	l="$(cat "${LIST_UI}")"
	assert_contains "and the app plate draws the blocks one" "${l}" \
		"if root.icon == 9: IcBlocks {"
	assert_contains "and the five letters one" "${l}" \
		"if root.icon == 10: IcFiveLetters {"
fi
if [ -f "${APPSRS}" ]; then
	a="$(cat "${APPSRS}")"
	assert_contains "and a manifest can ask for blocks by name" "${a}" '"blocks" => 9,'
	assert_contains "and for fiveletters" "${a}" '"fiveletters" => 10,'
fi

# The two harnesses drive the apps' own screens, not copies of them.
if [ -f "${HITTEST}" ]; then
	h="$(cat "${HITTEST}")"
	assert_contains "the hit test taps the field the app lays out" "${h}" \
		"blockslayout::lay_out("
	assert_contains "and the board the app lays out" "${h}" "fivelayout::lay_out("
	assert_contains "a tap on the field turns the piece" "${h}" \
		"a tap on the field turns the piece"
	assert_contains "and only a swipe down is a drop" "${h}" \
		"only a swipe down off the field is a drop"
	# THE PANEL COMPARISON, which is the brief's own words for this round.
	assert_contains "one step of gravity is one update" "${h}" \
		"one step of gravity is one update"
	assert_contains "and it is the fast two-level waveform" "${h}" \
		"and it is the fast two-level waveform, not a flash"
	assert_contains "and it covers the field's rectangle and no more" "${h}" \
		"and it covers the field's own rectangle and no more"
	assert_contains "and a whole game of steps never flashes" "${h}" \
		"and every step of a long game is a two-level partial"
	assert_contains "and the waveform is read off what the driver was handed" "${h}" \
		"mxcfb::WAVEFORM_MODE_DU"
	# AND THE KEYBOARD IS THE READER'S OWN, tapped key by key.
	assert_contains "every key of the reader's board answers for itself" "${h}" \
		"every key of the reader's board answers for itself"
	assert_contains "and the caps take the board's own marks" "${h}" \
		"a letter in the right place fills its cap"
fi
if [ -f "${PREVIEW}" ]; then
	p="$(cat "${PREVIEW}")"
	for f in shoot_blocks shoot_five; do
		assert_contains "the shots are of the app's own window (${f})" "${p}" "fn ${f}("
	done
	assert_contains "every field in a blocks shot is played to" "${p}" \
		"EVERY FIELD IN THESE SHOTS IS REACHED BY PLAYING"
	assert_contains "and every mark in a five letters shot is the app's own" "${p}" \
		"EVERY MARK IN THESE SHOTS IS THE APP'S OWN"
fi

# The two binaries, each held to what the round says about it.
for app in blocks fiveletters; do
	bin="${CRATE}/libra2-${app}/src/lib.rs"
	assert_file "src/bin/${app}.rs exists" "${bin}"
	if [ -f "${bin}" ]; then
		t="$(cat "${bin}")"
		assert_contains "${app}: it follows all four ways up" "${t}" \
			"fn rotation_of(o: orient::Orientation) -> fb::Rotation"
		assert_contains "${app}: and a turn is a relayout" "${t}" "A TURN IS A RELAYOUT"
		assert_contains "${app}: and what it keeps goes on the card, not on p1" "${t}" \
			'"LIBRA2_DATA_DIR", "LIBRA2_STATE_DIR"'
		assert_eq "${app}: and fbink is named nowhere at all" "0" \
			"$(grep -c fbink "${bin}")"
		assert_eq "${app}: every line it writes goes through the stamped logger" "0" \
			"$(grep -c 'eprintln!("libra2-' "${bin}")"
	fi
done

if [ -f "${CRATE}/libra2-blocks/src/lib.rs" ]; then
	t="$(cat "${CRATE}/libra2-blocks/src/lib.rs")"
	assert_contains "blocks: the page keys move the piece, which the brief asked for" \
		"${t}" "THE PAGE KEYS MOVE THE PIECE"
	assert_contains "and a game that is put down is paused" "${t}" \
		"# A game that is put down is PAUSED"
	assert_contains "and the card is not written five times a second" "${t}" \
		"NOT EVERY STEP"
fi
if [ -f "${CRATE}/libra2-fiveletters/src/lib.rs" ]; then
	t="$(cat "${CRATE}/libra2-fiveletters/src/lib.rs")"
	assert_contains "fiveletters: there is no word list built into the binary" "${t}" \
		"There is no fallback list built in"
	assert_contains "and yesterday's guesses are not played against today's word" "${t}" \
		"A SAVED DAY THAT IS NOT TODAY IS YESTERDAY'S GAME"
fi

# ---------------------------------------------------------------------------
heading "round 41d: the word list is derived, and the rules are held to a fixture"

assert_file "tools/wordnet-five-letters.py exists" "${WORDTOOL}"
if [ -f "${WORDTOOL}" ]; then
	t="$(cat "${WORDTOOL}")"
	assert_contains "it reads WordNet's own index and data files" "${t}" \
		'POS_FILES = (("n", "noun"), ("v", "verb"), ("a", "adj"))'
	assert_contains "and the three rules are written down beside the code" "${t}" \
		"THE RULES, and each of them is a line of \`derive\` below."
	assert_contains "and the proper-noun rule needs the data files, which it says" "${t}" \
		"NOT A PROPER NOUN"
	assert_contains "and it writes the count into the file it writes" "${t}" \
		'"# words=%d" % len(words)'
fi

if [ -d "${WORDFIXTURE}" ]; then
	pass "the fixture the rules are held to is there"
else
	fail "no tests/fiveletters: the tool's rules are held to nothing"
fi
for f in index.noun data.noun index.verb data.verb index.adj data.adj README.md; do
	assert_file "and it carries ${f}" "${WORDFIXTURE}/${f}"
done

if [ -f "${WORDTOOL}" ] && [ -d "${WORDFIXTURE}" ] && command -v python3 >/dev/null 2>&1; then
	list="$(mktemp)"
	if python3 "${WORDTOOL}" --wordnet "${WORDFIXTURE}" --out "${list}" --quiet; then
		got="$(grep -v '^#' "${list}" | tr '\n' ' ' | sed 's/ $//')"
		assert_eq "the tool derives exactly the words the fixture's rules allow" \
			"abbey brace china crane eerie erase vivid" "${got}"
		assert_contains "and writes its own count into the file" \
			"$(cat "${list}")" "# words=7"
		# EACH RULE, SAID THE OTHER WAY ROUND. Every one of these is in the
		# fixture and every one of them has to be absent from the list.
		for gone in book chapter dog_ear x-ray hot wales welsh aptly; do
			if grep -qx "${gone}" "${list}"; then
				fail "the word list holds ${gone}, which one of the three rules excludes"
			else
				pass "and ${gone} is not in it"
			fi
		done
	else
		fail "tools/wordnet-five-letters.py failed on tests/fiveletters"
	fi
	rm -f "${list}"
else
	skip "no python3 here, so the word list tool cannot be run"
fi

# ---------------------------------------------------------------------------
heading "round 41d: the images, and the release that offers them"

if [ -f "${BUILDER}" ]; then
	b="$(cat "${BUILDER}")"
	assert_contains "the p1 build looks for both new binaries as it does for the others" \
		"${b}" 'chess | sudoku | minesweeper | solitaire | 2048 | blocks | fiveletters)'
	assert_contains "and derives the word list from WordNet at image build time" "${b}" \
		'tools/wordnet-five-letters.py'
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and skips Five letters when there is no database to derive from" \
		"${b}" 'no WordNet database at ${wn_src}'
	assert_contains "and there is ONE definition of where that database is" "${b}" \
		'wn_src=/build/reader/src/wordnet'
	assert_eq "and it is written once" "1" \
		"$(grep -c '^wn_src=/build/reader/src/wordnet$' "${BUILDER}")"
	assert_contains "and says in the provenance whether Blocks went on the card" "${b}" \
		'# Blocks: ON THE CARD'
	assert_contains "and the same for Five letters, with its word count" "${b}" \
		'# Five letters: ON THE CARD'
fi

if [ -f "${RELEASE}" ]; then
	assert_eq "and the release names neither of this round's apps, so nothing had to be added" \
		"0" "$(grep -ciE 'blocks|fiveletters' "${RELEASE}")"
fi

for app in blocks fiveletters; do
	out_bin="${REPO}/out/${app}/libra2-${app}"
	if [ -f "${out_bin}" ]; then
		pass "out/${app}/libra2-${app} is built ($(wc -c <"${out_bin}" | tr -d " ") bytes)"
	else
		missing "out/${app}/libra2-${app} is not built (./mainline/build-${app}.sh)"
	fi
	out_img="${REPO}/out/${app}.img"
	if [ -f "${out_img}" ]; then
		pass "out/${app}.img is built ($(wc -c <"${out_img}" | tr -d " ") bytes of ext4)"
		manifest="${REPO}/out/p1-manifest.txt"
		if [ -f "${manifest}" ]; then
			line="$(grep '^# Card app' "${manifest}" | grep "${app}" || true)"
			if [ -n "${line}" ]; then
				pass "and the p1 manifest records it for the release"
			else
				fail "out/${app}.img exists and the p1 manifest does not account for it"
			fi
		fi
	else
		missing "out/${app}.img is not built (./mainline/mkp1.sh)"
	fi
done

# ---------------------------------------------------------------------------
heading "the house style, over everything these rounds added"

style_files=()
while IFS= read -r f; do
	style_files+=("${f}")
done < <(
	find "${REPO}/mainline/apps/chess" "${REPO}/mainline/apps/sudoku" \
		"${REPO}/mainline/apps/2048" "${REPO}/mainline/apps/blocks" \
		"${REPO}/mainline/apps/fiveletters" -type f -not -name 'LICENCE*' 2>/dev/null
	find "${CRATE}/libra2-chess/src" "${CRATE}/libra2-sudoku/src" \
		"${CRATE}/libra2-2048/src" "${CRATE}/libra2-blocks/src" \
		"${CRATE}/libra2-fiveletters/src" -type f 2>/dev/null
	printf '%s\n' \
		"${CRATE}/libra2-chess/src/lib.rs" "${CRATE}/libra2-sudoku/src/lib.rs" \
		"${CRATE}/libra2-2048/src/lib.rs" "${CRATE}/libra2-blocks/src/lib.rs" \
		"${CRATE}/libra2-fiveletters/src/lib.rs" \
		"${CRATE}/libra2-ui/ui/chess.slint" "${CRATE}/libra2-ui/ui/sudoku.slint" "${CRATE}/libra2-ui/ui/2048.slint" \
		"${CRATE}/libra2-ui/ui/blocks.slint" "${CRATE}/libra2-ui/ui/fiveletters.slint" \
		"${REPO}/mainline/build-chess.sh" "${REPO}/mainline/build-sudoku.sh" \
		"${REPO}/mainline/build-2048.sh" "${REPO}/mainline/build-blocks.sh" \
		"${REPO}/mainline/build-fiveletters.sh" "${WORDTOOL}" \
		"${BUILD_GNUCHESS}" "${LOCK}" "${DOC}" "${DOC_D}" "$0"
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
# SHIPPING files, because an app manifest, a wrapper, a .slint and a binary are
# all shipping files. This script is not one of them and is not in the list, for
# the obvious reason that the name has to be written down here to grep for it.
named=0
while IFS= read -r f; do
	[ -f "${f}" ] || continue
	if grep -qi 'inkhub' "${f}"; then
		fail "the product name reached ${f#"${REPO}"/}"
		named=$((named + 1))
	fi
done < <(
	find "${REPO}/mainline/apps/chess" "${REPO}/mainline/apps/sudoku" \
		"${REPO}/mainline/apps/2048" "${REPO}/mainline/apps/blocks" \
		"${REPO}/mainline/apps/fiveletters" -type f -not -name 'LICENCE*' 2>/dev/null
	find "${CRATE}/libra2-chess/src" "${CRATE}/libra2-sudoku/src" \
		"${CRATE}/libra2-2048/src" "${CRATE}/libra2-blocks/src" \
		"${CRATE}/libra2-fiveletters/src" -type f 2>/dev/null
	printf '%s\n' \
		"${CRATE}/libra2-chess/src/lib.rs" "${CRATE}/libra2-sudoku/src/lib.rs" \
		"${CRATE}/libra2-2048/src/lib.rs" "${CRATE}/libra2-blocks/src/lib.rs" \
		"${CRATE}/libra2-fiveletters/src/lib.rs" \
		"${CRATE}/libra2-ui/ui/chess.slint" "${CRATE}/libra2-ui/ui/sudoku.slint" "${CRATE}/libra2-ui/ui/2048.slint" \
		"${CRATE}/libra2-ui/ui/blocks.slint" "${CRATE}/libra2-ui/ui/fiveletters.slint"
)
if [ "${named}" -eq 0 ]; then
	pass "and the product name is in none of this round's shipping files"
fi

# ---------------------------------------------------------------------------
heading "the round is written down"

assert_file "docs/round-41b-games.md exists" "${DOC}"
if [ -f "${DOC}" ]; then
	d="$(cat "${DOC}")"
	assert_contains "the survey is in it, and it came back with three answers" "${d}" \
		"## 1. The survey came first, and it came back with three different answers"
	assert_contains "and perft is named as the whole proof" "${d}" \
		"Perft is the whole proof"
	assert_contains "and the engine's own dialect, measured" "${d}" \
		"The engine's own dialect was MEASURED, not assumed"
	assert_contains "and the generator's two separate properties" "${d}" \
		"## 4. Sudoku: two properties, and they are separate"
	assert_contains "and the four sentences of the merge rule" "${d}" \
		"## 5. 2048: four sentences, and each one is a test"
	assert_contains "and the font, chosen and then measured" "${d}" \
		"## 7. The pieces come out of a font, and the font was chosen and then measured"
	assert_contains "and what the knockout under a piece is for" "${d}" \
		"the screen is knocked out from under a piece"
fi

assert_file "docs/round-41d-games.md exists" "${DOC_D}"
if [ -f "${DOC_D}" ]; then
	d="$(cat "${DOC_D}")"
	assert_contains "the survey is in it, and it came back the way 2048's did" "${d}" \
		"## 1. The survey, and why there is no engine to reuse"
	assert_contains "and the field's waveform is measured rather than asserted" "${d}" \
		"## 3. The field is driven with the fast waveform, and this is the measurement"
	assert_contains "and the pace schedule is written out" "${d}" \
		"## 4. The pace is a table, and the table is the brief's own"
	assert_contains "and the word list's three rules are in it" "${d}" \
		"## 6. The word list: three rules, derived at build time"
	assert_contains "and how the day's word is picked" "${d}" \
		"## 7. The day's word is a full cycle and not a hash"
	assert_contains "and the repeated-letter edge, worked through" "${d}" \
		"## 8. The marking is two passes, and the second one is why"
fi

if [ -f "${CONTRACT}" ]; then
	c="$(cat "${CONTRACT}")"
	# Round 41c added a ninth glyph to the same line, so the three are
	# asserted by their own names rather than by the whole line they happened
	# to end at the time this was written.
	assert_contains "the contract knows the three new glyphs" "${c}" \
		"terminal, calculator, chess, sudoku, tiles,"
	assert_contains "and round 41d's two" "${c}" \
		"notes, blocks, fiveletters"
	assert_contains "and that Games is a tab now something is filed under it" "${c}" \
		"the first round to"
	assert_contains "and that an app may carry a second program under another licence" \
		"${c}" "an app may carry a second program under"
fi

finish

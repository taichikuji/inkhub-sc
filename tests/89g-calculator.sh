#!/usr/bin/env bash
#
# Round 41a: the first app of ours that is not about books.
#
# Six questions, and they are separate on purpose because each can be true
# while the others are false:
#
#   1. Is there an app? A directory with a manifest the contract accepts and a
#      wrapper that is POSIX sh, checks the contract's own variables and draws
#      nothing.
#   2. Is it gated? The binary is a fifth [[bin]] in the launcher's crate
#      behind a cargo feature, and every existing build must be exactly what it
#      was.
#   3. Is the arithmetic in one place, and is that place pure? A calculator's
#      whole worth is that it is right, and being right is a property of
#      functions the crate's ordinary `cargo test` can walk.
#   4. Does it lay out both ways up, off one table, with nothing typed into
#      the .slint?
#   5. Does it ship as an app image, and does the release offer it without
#      anybody typing its name into the pipeline?
#   6. And the two things that rode with the round: the launcher's own lock
#      check, and the second line on a system app's row in My Apps.
#
# The halves that need artefacts SKIP when they are not there
# (./mainline/build-calculator.sh, ./mainline/mkp1.sh). Run ./test.sh --strict
# to turn those skips into failures.
#
# It is 89g and not 90 because test.sh sends [0-8]*.sh to stage 1 and 9*.sh to
# the privileged loop-device stage, and nothing here needs a loop device. It
# sits after 89f because that is the order the rounds happened in.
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

APP="${REPO}/mainline/apps/calculator"
CRATE="${REPO}/mainline/src/libra2-launcher2"
BUILDER="${REPO}/scripts/in-container/build-p1-image.sh"
BUILD_CALC="${REPO}/mainline/build-calculator.sh"
RELEASE="${REPO}/tools/release.sh"
DOC="${REPO}/docs/round-41a-calculator.md"
CONTRACT="${REPO}/docs/apps.md"
UI="${CRATE}/libra2-ui/ui/calculator.slint"
KEYBOARD_UI="${CRATE}/libra2-ui/ui/keyboard.slint"
CHROME_UI="${CRATE}/libra2-ui/ui/chrome.slint"
LIST_UI="${CRATE}/libra2-ui/ui/list.slint"
ICONS_UI="${CRATE}/libra2-ui/ui/icons.slint"
ENGINE="${CRATE}/libra2-calculator/src/calcengine.rs"
PAD="${CRATE}/libra2-calculator/src/calcpad.rs"
PAINT="${CRATE}/libra2-calculator/src/calcpaint.rs"
VIEW="${CRATE}/libra2-calculator/src/calcview.rs"
UIRS="${CRATE}/libra2-calculator/src/calcui.rs"
BIN="${CRATE}/libra2-calculator/src/lib.rs"
HITTEST="${CRATE}/libra2-hittest/src/main.rs"
PREVIEW="${CRATE}/libra2-preview/src/main.rs"
APPSRS="${CRATE}/libra2-ui/src/apps.rs"
POWERRS="${CRATE}/libra2-launcher/src/power.rs"
MAINRS="${CRATE}/libra2-launcher/src/lib.rs"
BUILDRS="${CRATE}/libra2-calculator/build.rs"
CARGO="${CRATE}/libra2-calculator/Cargo.toml"
WORKSPACE="${CRATE}/Cargo.toml"
LAYOUT="${REPO}/layout.conf"

# ---------------------------------------------------------------------------
heading "the app, held to the contract that admits it"

assert_file "mainline/apps/calculator/app.conf exists" "${APP}/app.conf"
assert_file "and the wrapper it names" "${APP}/libra2-calculator-launch.sh"
assert_file "and the licence text, which a card app must carry" "${APP}/LICENCE"
assert_file "and the file that says it goes on the card" "${APP}/payload.conf"

if [ -f "${APP}/app.conf" ]; then
	app_name="$(sed -n 's/^name=//p' "${APP}/app.conf" | head -1)"
	app_exec="$(sed -n 's/^exec=//p' "${APP}/app.conf" | head -1)"
	app_icon="$(sed -n 's/^icon=//p' "${APP}/app.conf" | head -1)"
	app_cat="$(sed -n 's/^category=//p' "${APP}/app.conf" | head -1)"
	app_ver="$(sed -n 's/^version=//p' "${APP}/app.conf" | head -1)"
	app_lic="$(sed -n 's/^licence=//p' "${APP}/app.conf" | head -1)"
	assert_eq "it is called Calculator" "Calculator" "${app_name}"
	assert_eq "and names its wrapper" "libra2-calculator-launch.sh" "${app_exec}"
	assert_eq "and asks for the calculator glyph" "calculator" "${app_icon}"
	assert_eq "and is filed under Tools" "Tools" "${app_cat}"
	# The version is not decoration: for a card app of ours it is what the
	# image's own app-version is composed from, so a manifest without one is a
	# build failure rather than a row with a size on it.
	assert_ne "and it names its own version" "" "${app_ver}"
	assert_eq "and its licence is the crate's own" "GPL-2.0-or-later" "${app_lic}"
	# It opens nothing: there is no file on this device a calculator can open,
	# and an app that claimed a format would take it from the app that can.
	assert_eq "it claims no format at all" "" \
		"$(sed -n 's/^opens=//p' "${APP}/app.conf" | head -1)"
	assert_eq "and it is a row in My Apps, not a system app" "" \
		"$(sed -n 's/^system=//p' "${APP}/app.conf" | head -1)"
	assert_eq "and sleep preserves the calculation through residency" "yes" \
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
	assert_eq "the image it is packed into is named after the app" "calculator.img" \
		"$(sed -n 's/^PAYLOAD_IMAGE=//p' "${APP}/payload.conf" | head -1)"
	# NO PAYLOAD_DIR, and that is round 41a's change to what payload.conf can
	# mean: everything in this app is ours, so there is no cache to fetch, no
	# upstream stamp to pin and no first-start seed to plant.
	assert_eq "and there is no build cache to fetch" "" \
		"$(sed -n 's/^PAYLOAD_DIR=//p' "${APP}/payload.conf" | head -1)"
	assert_eq "and no upstream stamp to pin" "" \
		"$(sed -n 's/^PAYLOAD_STAMP=//p' "${APP}/payload.conf" | head -1)"
	assert_contains "and it says why an app under a megabyte is on the card" "${p}" \
		"an app on the card is an app a reader ASKED for"
fi

if [ -f "${APP}/libra2-calculator-launch.sh" ]; then
	assert_ok "the wrapper parses under the shell that will run it" \
		sh -n "${APP}/libra2-calculator-launch.sh"
	if [ -x "${APP}/libra2-calculator-launch.sh" ]; then
		pass "and it is executable, which the launcher requires"
	else
		fail "the wrapper is not executable, so the launcher would skip the app"
	fi
	w="$(cat "${APP}/libra2-calculator-launch.sh")"
	assert_contains "it takes the app directory from the contract" "${w}" \
		'LIBRA2_APP_DIR'
	assert_contains "and makes the state directory the contract promises" "${w}" \
		'LIBRA2_STATE_DIR'
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and execs, so no shell is left holding the framebuffer" \
		"${w}" 'exec "${calculator}"'
	# The rule is stated in the wrapper's own header and there is no call
	# behind it: every mention of the tool is inside a comment.
	assert_eq "and fbink is named only in the comment that forbids it" "0" \
		"$(grep fbink "${APP}/libra2-calculator-launch.sh" | grep -cv '^#')"
fi

# ---------------------------------------------------------------------------
heading "the gate: a fifth binary, and every other build unchanged"

# ROUND 50: THE GATE IS A CRATE, NOT A FEATURE. Each app is its own workspace
# member now, so the cargo feature that used to turn its [[bin]] on inside the
# launcher's package has nothing left to gate: `-p libra2-calculator` names it, and a
# build that does not name it does not build it.
if [ -f "${CARGO}" ]; then
	c="$(cat "${CARGO}")"
	assert_contains "the app is its own crate" "${c}" 'name = "libra2-calculator"'
	assert_contains "and it depends on the shared crate and nothing else of ours" \
		"${c}" 'libra2-ui = { path = "../libra2-ui" }'
fi
if [ -f "${WORKSPACE}" ]; then
	assert_contains "the workspace lists it as a member" "$(cat "${WORKSPACE}")" \
		'"libra2-calculator",'
fi

if [ -f "${BUILDRS}" ]; then
	b="$(cat "${BUILDRS}")"
	assert_contains "ui/calculator.slint is compiled as a root of its own" "${b}" \
		'compile_with_config("ui/calculator.slint"'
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
		'include!(concat!(env!("OUT_DIR"), "/calculator.rs"))'
fi

if [ -f "${BUILD_CALC}" ]; then
	bc="$(cat "${BUILD_CALC}")"
	assert_contains "the build script names the crate" "${bc}" '-p libra2-calculator'
	assert_not_contains "and no feature, because there is none left to name" \
		"${bc}" '--features'
	assert_contains "and refuses a binary that is not static armv7" "${bc}" \
		'is not a statically linked 32 bit ARM binary'
	assert_contains "and requires the link to close" "${bc}" '--undefined-only'
	assert_contains "and runs the crate's own tests before it cross builds anything" \
		"${bc}" 'cargo test --offline --locked -j 1 -p libra2-calculator'
	assert_contains "and says where the app image comes from, which is not itself" \
		"${bc}" 'the app image is the p1 build'
fi

# THE LAUNCHER'S OWN BUILD NAMES NO FEATURE, which is the whole of what keeps
# the shipped binary what it was.
if [ -f "${REPO}/mainline/build-launcher2.sh" ]; then
	assert_eq "and mainline/build-launcher2.sh names no feature at all" "0" \
		"$(grep -c -- '--features' "${REPO}/mainline/build-launcher2.sh")"
fi

# ---------------------------------------------------------------------------
heading "the arithmetic is pure, and cargo test walks it"

if [ -f "${BIN}" ]; then
	m="$(cat "${BIN}")"
	# Round 50 moved the app and its generated UI into their own crate.
	assert_contains "the engine is declared by Calculator's crate root" "${m}" 'mod calcengine;'
	assert_contains "and the pad with it" "${m}" 'mod calcpad;'
	assert_contains "and the panel comparison" "${m}" 'mod calcpaint;'
	assert_contains "and its own generated window module" "${m}" 'mod calcview;'
fi

if [ -f "${ENGINE}" ]; then
	e="$(cat "${ENGINE}")"
	assert_contains "an operator folds everything that binds at least as tightly" \
		"${e}" "if top.precedence() < op.precedence()"
	assert_contains "a divide by zero is named before the division happens" "${e}" \
		"if self == Op::Div && b == 0.0"
	assert_contains "and an overflow is a fault rather than an infinity" "${e}" \
		"fn finite(v: f64) -> Result<f64, Fault>"
	assert_contains "a fault is cleared by the next press, so no key goes dead" \
		"${e}" "A FAULT IS CLEARED BY WHATEVER COMES NEXT"
	assert_contains "percent reads the operator in front of it" "${e}" \
		"Some(&(left, Op::Add)) | Some(&(left, Op::Sub)) => left * v / 100.0"
	assert_contains "the typed length is the number's own precision" "${e}" \
		"pub const TYPED_DIGITS: usize = 15;"
	assert_contains "and the shown length is what the arithmetic can stand behind" \
		"${e}" "pub const SHOWN_DIGITS: usize = 12;"
	assert_contains "there is one place a number becomes characters" "${e}" \
		"pub fn format_number(v: f64) -> String"
	assert_contains "and the line above the display is tokens, not a sentence" \
		"${e}" "pub fn tokens(&self) -> Vec<Token>"
	# THE MEASURED SURPRISE OF THE ROUND. U+2212 is embedded and does not draw.
	assert_contains "the subtraction mark is the ASCII hyphen, with the measurement" \
		"${e}" "AND THE SUBTRACTION MARK IS THE ASCII HYPHEN"
	assert_contains "and a test names the three characters that do not draw" "${e}" \
		"fn every_mark_is_a_character_this_renderer_actually_inks"
fi

# THE FONTS DO HAVE THE GLYPH, which is what makes the finding worth writing
# down: this is not a font that is missing a character, it is a renderer that
# will not draw one it embedded. Checked by parsing the cmap of every face this
# image ships, the way ui/app.slint's own coverage block was checked.
if command -v python3 >/dev/null 2>&1 && [ -d "${CRATE}/libra2-ui/fonts" ]; then
	cmap="$(mktemp)"
	cat >"${cmap}" <<'PY'
import os, struct, sys
def has(path, cps):
    d = open(path, "rb").read()
    off = None
    for i in range(struct.unpack(">H", d[4:6])[0]):
        rec = 12 + i * 16
        if d[rec:rec + 4] == b"cmap":
            off = struct.unpack(">II", d[rec + 8:rec + 16])[0]
    if off is None:
        return None
    best = None
    for i in range(struct.unpack(">H", d[off + 2:off + 4])[0]):
        p = off + 4 + i * 8
        sub = off + struct.unpack(">HHI", d[p:p + 8])[2]
        if struct.unpack(">H", d[sub:sub + 2])[0] == 4:
            best = sub
    if best is None:
        return None
    segx2 = struct.unpack(">H", d[best + 6:best + 8])[0]
    seg = segx2 // 2
    ends = [struct.unpack(">H", d[best + 14 + 2 * i:best + 16 + 2 * i])[0] for i in range(seg)]
    so = best + 16 + segx2
    starts = [struct.unpack(">H", d[so + 2 * i:so + 2 * i + 2])[0] for i in range(seg)]
    return {cp: any(s <= cp <= e for s, e in zip(starts, ends)) for cp in cps}

fonts = sys.argv[1]
faces = ["NotoSans-Regular.ttf", "NotoSerif-Regular.ttf"]
missing = []
for f in faces:
    p = os.path.join(fonts, f)
    if not os.path.exists(p):
        missing.append(f + " is not there")
        continue
    got = has(p, [0x2212, 0x2d, 0xd7, 0xf7])
    for cp in (0x2212, 0x2d, 0xd7, 0xf7):
        if not got[cp]:
            missing.append("%s has no U+%04X" % (f, cp))
print(";".join(missing) if missing else "all present")
PY
	assert_eq "both faces the app draws in do have U+2212, U+002D, U+00D7 and U+00F7" \
		"all present" "$(python3 "${cmap}" "${CRATE}/libra2-ui/fonts")"
	rm -f "${cmap}"
fi

if [ -f "${VIEW}" ]; then
	v="$(cat "${VIEW}")"
	# The repeater gets a new model only when it has to have one, which is the
	# Files app's own measurement said again over 24 keys instead of 7 rows.
	assert_contains "a repeater gets a new model only when the count changed" "${v}" \
		"if showing.row_count() != fresh.len()"
	assert_contains "and the caps that moved are written in place" "${v}" \
		"showing.set_row_data(i, row);"
	assert_contains "the app's one paint is the one hittest counts" "${v}" \
		"pub fn draw("
	assert_contains "and a pad has no modifier that latches" "${v}" \
		"locked: false,"
fi

if [ -f "${PAINT}" ]; then
	p="$(cat "${PAINT}")"
	assert_contains "a pass that moved nothing owes the panel nothing" "${p}" \
		"pub fn frame_between(before: &Shown, after: &Shown) -> Frame"
	assert_contains "and no press on this pad ever asks for a flash" "${p}" \
		"TWO ANSWERS AND NOT THREE"
	assert_contains "and the cap under a finger is part of what is compared" "${p}" \
		"pub down: i32,"
fi

# ---------------------------------------------------------------------------
heading "one table, both ways up, and nothing typed into the .slint"

if [ -f "${PAD}" ]; then
	p="$(cat "${PAD}")"
	assert_contains "the pad is laid out from the surface it is handed" "${p}" \
		"pub fn lay_out(w: i32, h: i32) -> Result<Pad, String>"
	assert_contains "a surface it cannot take is refused in a sentence" "${p}" \
		"is narrower than the"
	assert_contains "the margins are the board's own" "${p}" "pub const SIDE: i32 = 52;"
	assert_contains "and so is the smallest target a finger needs" "${p}" \
		"pub const EDGE_MIN: i32 = 101;"
	assert_contains "the backspace borrows the board's own mark" "${p}" \
		"crate::keyboard::GLYPH_BACKSPACE"
	assert_contains "one key is emphasised, and it is the equals" "${p}" \
		"filled: *key == Key::Equals"
	assert_contains "and both of the panel's surfaces are named" "${p}" \
		"pub const LANDSCAPE: (i32, i32) = (1680, 1264);"
fi

if [ -f "${UI}" ]; then
	u="$(cat "${UI}")"
	assert_contains "the .slint draws no key of its own" "${u}" \
		'import { Keyboard, KeyCap } from "keyboard.slint";'
	assert_contains "every width comes off the surface it was handed" "${u}" \
		"width: root.surface-w;"
	assert_contains "and the band's top arrives from Rust" "${u}" \
		"top: root.pad-top;"
	# TWO ELEMENTS AND NOT ONE CONDITIONAL SIZE: the software renderer bakes
	# glyphs at the sizes it can FOLD out of a font-size binding, and a
	# conditional size folds to nothing at all.
	assert_contains "the fault is a second element, not a switched font size" "${u}" \
		"if root.fault: Text {"
	assert_eq "so no font-size on this page is a ternary" "0" \
		"$(grep -c 'font-size:.*?' "${UI}")"
	assert_contains "and the coverage block says what does not draw" "${u}" \
		"THE SUBTRACTION MARK IS NOT HERE"
fi

# The three components that took a surface width, each defaulting to Theme's
# own page so every other caller in this tree passes nothing and is unchanged.
if [ -f "${KEYBOARD_UI}" ]; then
	assert_contains "the board's band takes a surface width" "$(cat "${KEYBOARD_UI}")" \
		"in property <length> surface-w: Theme.page-w;"
fi
if [ -f "${CHROME_UI}" ]; then
	c="$(cat "${CHROME_UI}")"
	assert_contains "the status strip takes one too" "${c}" \
		"in property <length> surface-w: Theme.page-w;"
	assert_contains "and its cluster moves with the right-hand edge" "${c}" \
		"property <length> shift: root.surface-w - Theme.page-w;"
	assert_contains "and the light slot accounts for the optional charge label" "${c}" \
		"centre: Theme.bar-slot-light + root.shift - root.charge-space;"
fi

# The fifth tile glyph, and the first that is not about the card or the device.
if [ -f "${ICONS_UI}" ]; then
	assert_contains "there is a calculator glyph" "$(cat "${ICONS_UI}")" \
		"export component IcCalculator inherits Glyph {"
fi
if [ -f "${LIST_UI}" ]; then
	assert_contains "and the app plate draws it" "$(cat "${LIST_UI}")" \
		"if root.icon == 4: IcCalculator {"
fi
if [ -f "${APPSRS}" ]; then
	assert_contains "and the manifest can ask for it by name" "$(cat "${APPSRS}")" \
		'"calculator" => 4,'
fi

if [ -f "${BIN}" ]; then
	b="$(cat "${BIN}")"
	assert_contains "the app follows all four ways up" "${b}" \
		"fn rotation_of(o: orient::Orientation) -> fb::Rotation"
	assert_contains "and a turn is a relayout rather than a second design" "${b}" \
		"A TURN IS A RELAYOUT"
	assert_contains "one press puts one cap down and runs the key's effect" "${b}" \
		"ONE PRESS, ONE PANEL UPDATE"
	assert_contains "and the cap goes back up once, on the board's own number" \
		"${b}" "press::IDLE"
	assert_eq "and fbink is named only in the comment that forbids it" "0" \
		"$(grep fbink "${BIN}" | grep -cv '^//')"
	# Round 37: every line this program writes is stamped, which means say!
	# and never a bare eprintln.
	assert_eq "every line it writes goes through the stamped logger" "0" \
		"$(grep -c 'eprintln!("libra2-' "${BIN}")"
fi

# The two harnesses drive the app's own screen, not a copy of it.
if [ -f "${HITTEST}" ]; then
	h="$(cat "${HITTEST}")"
	assert_contains "the hit test taps the pad the app lays out" "${h}" \
		"calcpad::lay_out(sw as i32, sh as i32)"
	assert_contains "and it taps every key on both surfaces" "${h}" \
		"every {way} key answers for itself"
	assert_contains "and counts what the driver is handed for one press" "${h}" \
		"a press is one update"
fi
if [ -f "${PREVIEW}" ]; then
	p="$(cat "${PREVIEW}")"
	assert_contains "the shots are of the app's own window" "${p}" \
		"fn shoot_calculator("
	assert_contains "and every number in them is the engine's own answer" "${p}" \
		"THE SUM IN EVERY SHOT IS WORKED OUT BY THE ENGINE"
fi

# ---------------------------------------------------------------------------
heading "the image, and the release that offers it"

if [ -f "${BUILDER}" ]; then
	b="$(cat "${BUILDER}")"
	assert_contains "the p1 build looks for the binary" "${b}" \
		'calculator_bin="/out/calculator/libra2-calculator"'
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and skips the app rather than the image when it is missing" \
		"${b}" 'app SKIPPED: ${app} (${app_name}) - no calculator binary'
	assert_contains "and names the one command that fixes it" "${b}" \
		'./mainline/build-calculator.sh, and rebuild with ./mainline/mkp1.sh.'
	assert_contains "and says in the provenance whether it went on the card" "${b}" \
		'# Calculator: ON THE CARD'
	# ROUND 41a'S CHANGE TO WHAT payload.conf CAN MEAN.
	assert_contains "a card app need not have a payload cache" "${b}" \
		"ROUND 41a: A CARD APP NEED NOT HAVE A PAYLOAD CACHE"
	# shellcheck disable=SC2016  # a literal to grep for, not an expansion
	assert_contains "and its version comes from the manifest when it has no pin" \
		"${b}" 'card_app_upstream="${payload_stamp:-${app_version}}"'
	assert_contains "and a card app with neither is a build failure" "${b}" \
		"nothing can say what version its image is"
fi

# THE OFFER LIST IS NOT A LIST ANYBODY TYPES. tools/release.sh reads the p1
# manifest's own "# Card app" lines and fills apps_offered from them, so an app
# reaches Add apps because the build made an image for it.
if [ -f "${RELEASE}" ]; then
	r="$(cat "${RELEASE}")"
	assert_contains "the release reads the p1 manifest's own card-app lines" "${r}" \
		"s/^# Card app"
	assert_contains "and composes apps_offered from them" "${r}" \
		'manifest["artefacts"]["apps_offered"] = " ".join(apps)'
	assert_eq "and names no app of its own, so nothing had to be added for this one" \
		"0" "$(grep -c 'calculator' "${RELEASE}")"
fi

out_bin="${REPO}/out/calculator/libra2-calculator"
if [ -f "${out_bin}" ]; then
	pass "out/calculator/libra2-calculator is built ($(wc -c <"${out_bin}" | tr -d " ") bytes)"
else
	missing "out/calculator/libra2-calculator is not built (./mainline/build-calculator.sh)"
fi

out_img="${REPO}/out/calculator.img"
if [ -f "${out_img}" ]; then
	pass "out/calculator.img is built ($(wc -c <"${out_img}" | tr -d " ") bytes of ext4)"
	manifest="${REPO}/out/p1-manifest.txt"
	if [ -f "${manifest}" ]; then
		line="$(grep '^# Card app' "${manifest}" | grep calculator || true)"
		if [ -n "${line}" ]; then
			pass "and the p1 manifest records it for the release"
		else
			fail "out/calculator.img exists and the p1 manifest does not account for it"
		fi
	fi
else
	missing "out/calculator.img is not built (./mainline/mkp1.sh)"
fi

# ---------------------------------------------------------------------------
heading "one sleep at a time: the launcher's own lock check (round 14q item 3)"

if [ -f "${POWERRS}" ] && [ -f "${LAYOUT}" ]; then
	p="$(cat "${POWERRS}")"
	# ONE SPELLING OF THE NAME. layout.conf is where the system names it and
	# the launcher must not have a second opinion about which file it is.
	assert_eq "the launcher looks for the file layout.conf names" \
		"$(sed -n 's/^POWER_PM_LOCK_NAME=//p' "${LAYOUT}" | head -1)" \
		"$(sed -n 's/^pub const PM_LOCK: &str = "\(.*\)";.*/\1/p' "${POWERRS}" | head -1)"
	assert_contains "it parses the line pm actually writes" "${p}" \
		"pub struct PmLockLine {"
	assert_contains "and asks /proc whether the pid is still there" "${p}" \
		"proc_dir.join(held.pid.to_string()).is_dir()"
	assert_contains "a stale lock is not a holder" "${p}" \
		"Stale { pid: i32, line: String }"
	assert_contains "and anything that is not a pid is nobody" "${p}" \
		"if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit())"
fi

if [ -f "${MAINRS}" ]; then
	m="$(cat "${MAINRS}")"
	assert_contains "the park path asks before it starts pm" "${m}" \
		"power::pm_lock(&run_dir, std::path::Path::new(power::PROC))"
	assert_contains "and a live holder means no pm and no face" "${m}" \
		"so no second {} is started and no face is"
	assert_contains "and the started branch names what the lock was" "${m}" \
		"stale, left behind by pid {pid} which is not running"
fi

if [ -f "${HITTEST}" ]; then
	h="$(cat "${HITTEST}")"
	assert_contains "the hit test asserts both branches with a fixture lock" "${h}" \
		"fn pm_lock_check(fail: &mut i32)"
	assert_contains "and the branch that must not fire is named" "${h}" \
		"a live pm holds it: no second pm and no face"
fi

# ---------------------------------------------------------------------------
heading "a system app's row says one thing once"

if [ -f "${APPSRS}" ]; then
	a="$(cat "${APPSRS}")"
	assert_contains "the second line is the words a build put there" "${a}" \
		'pub const SYSTEM_META: &str = "Built in";'
	assert_contains "and it says why it is not the category over again" "${a}" \
		"TWO WORDS AND NOT THE CATEGORY AGAIN"
	# The three answers and their order are unchanged; only the third's words.
	assert_contains "the version still beats the size" "${a}" \
		"if !version.is_empty() {"
	assert_contains "and the size still beats the words" "${a}" \
		"Some(bytes) => crate::files::fmt_size(bytes),"
	# AND IT IS NOT ANY CATEGORY'S OWN WORD, asserted rather than eyeballed.
	for band in READING TOOLS GAMES SYSTEM; do
		if [ "$(sed -n 's/^pub const SYSTEM_META: &str = "\(.*\)";.*/\1/p' "${APPSRS}" | head -1)" = "${band}" ]; then
			fail "the meta line is ${band}, which is a category's own word"
		fi
	done
	pass "and it is none of READING, TOOLS, GAMES or SYSTEM"
fi

if [ -f "${REPO}/docs/round-40d-my-apps-list.md" ]; then
	assert_contains "and round 40d's known wart is written up as closed" \
		"$(cat "${REPO}/docs/round-40d-my-apps-list.md")" \
		"RULED ON, 6 September 2026, and closed in round 41a"
fi

# ---------------------------------------------------------------------------
heading "the house style, over everything this round added"

style_files=()
while IFS= read -r f; do
	style_files+=("${f}")
done < <(
	find "${APP}" -type f -not -name LICENCE 2>/dev/null
	find "${CRATE}/libra2-calculator/src" -type f 2>/dev/null
	printf '%s\n' "${BIN}" "${UI}" "${BUILD_CALC}" "${DOC}" "$0"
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
for f in "${APP}/app.conf" "${APP}/libra2-calculator-launch.sh" "${UI}" "${BIN}"; do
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

assert_file "docs/round-41a-calculator.md exists" "${DOC}"
if [ -f "${DOC}" ]; then
	d="$(cat "${DOC}")"
	assert_contains "the survey is in it, and it came back empty" "${d}" \
		"## 1. The survey came first, and came back empty"
	assert_contains "and the measurement that cost the round its minus sign" "${d}" \
		"## 8. The subtraction mark is the ASCII hyphen, and it was not meant to be"
	assert_contains "and where the release picks the image up" "${d}" \
		"the offer list is derived from the build's own"
	assert_contains "and the two things that rode with the round" "${d}" \
		"## 11. Two things that rode with this round"
fi

if [ -f "${CONTRACT}" ]; then
	c="$(cat "${CONTRACT}")"
	# Round 41b added three more glyphs to the same line, so the fifth is
	# asserted by its own name rather than by the whole line it happened to
	# end at the time it was written.
	assert_contains "the contract knows the fifth glyph" "${c}" \
		"terminal, calculator,"
	assert_contains "and that a card app of ours names its own version" "${c}" \
		"Round 41a: it is also what a CARD app of ours"
	assert_contains "and that payload.conf can name an image and no cache" "${c}" \
		"a payload.conf that names only"
fi

finish

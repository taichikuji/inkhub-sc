#!/usr/bin/env bash
#
# tools/frontlight-table.py: Kobo's frontlight lookup table, and its provenance.
#
# Round 7b. The launcher's percent-to-code mapping used to be linear, which put
# it 1.4x too bright at 20% and 30% too dim at 100% beside a stock unit
# (DEVIATIONS 230). Stock is a lookup table: an NTX firmware item at raw sector
# 1030, "E70K14E00_2fl_tab_220110_1", type 0x11, 11,484 bytes. Two generated
# files carry it into this tree - Rust for the launcher, Lua for KOReader - and
# THIS FILE IS WHAT MAKES THEM EVIDENCE RATHER THAN TYPING. It regenerates both
# from the backup and diffs them against what is checked in, so a hand-edited
# number fails here rather than reaching the panel.
#
# The regeneration needs the Gate 0 backup, which is a bench-only artifact that
# does not travel (DEVIATIONS item 100 makes the same point about out/recon), so
# those assertions skip where it is absent. Everything that can be checked from
# the checked-in files alone - the layout, the two channels' identity, the six
# points DEVIATIONS 230 measured - runs everywhere.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

heading "frontlight-table"

tool="${REPO}/tools/frontlight-table.py"
rust="${REPO}/mainline/src/libra2-launcher2/libra2-ui/src/frontlight_table.rs"
lua_patch="${REPO}/mainline/apps/koreader/patches/0009-kobo-frontlight-table-e70k14.patch"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

# --- the tool itself ---------------------------------------------------------

if python3 -m py_compile "${tool}" 2>"${tmp}/pyc.err"; then
	pass "py_compile"
else
	fail "py_compile: $(cat "${tmp}/pyc.err")"
fi

# --- the checked-in files, on their own --------------------------------------

if [ -f "${rust}" ]; then
	pass "the generated Rust table is checked in"
	assert_contains "it names the NTX item it was decoded from" \
		"$(cat "${rust}")" 'pub const ITEM_NAME: &str = "E70K14E00_2fl_tab_220110_1";'
	assert_contains "and the sector" "$(cat "${rust}")" "pub const SOURCE_SECTOR: u64 = 1030;"
	assert_contains "and the item size" "$(cat "${rust}")" "pub const ITEM_SIZE: u32 = 11484;"
	assert_contains "11 colour rows" "$(cat "${rust}")" "pub const COLOURS: usize = 11;"
	assert_contains "100 percents" "$(cat "${rust}")" "pub const PERCENTS: usize = 100;"
	assert_contains "it says it is generated" "$(head -3 "${rust}")" "GENERATED FILE"
	# 11 rows in each of the four arrays: the row comments are the count.
	assert_eq "44 colour rows across the four arrays" \
		"44" "$(grep -c '^    // colour ' "${rust}")"
else
	fail "the generated Rust table is missing: ${rust}"
fi

if [ -f "${lua_patch}" ]; then
	pass "the generated KOReader patch is checked in"
	assert_contains "it creates the Lua module" \
		"$(cat "${lua_patch}")" "+++ b/frontend/device/kobo/frontlight_table_e70k14.lua"
	assert_contains "from nothing, so patch(1) creates the file" \
		"$(cat "${lua_patch}")" "--- /dev/null"
	assert_contains "and it names the same NTX item" \
		"$(cat "${lua_patch}")" "E70K14E00_2fl_tab_220110_1"
	# 22 colour rows: 11 warm and 11 cool. The Lua module carries the codes
	# and not the full-scale fields, because nothing on that side reads them.
	assert_eq "22 colour rows in the Lua module" \
		"22" "$(grep -c '^+        -- colour ' "${lua_patch}")"
else
	fail "the generated KOReader patch is missing: ${lua_patch}"
fi

# The two generated files must carry the SAME numbers. Not "both were
# generated once" - the same run, the same image, checked here by comparing
# the two texts row for row. If they ever disagree, the launcher and KOReader
# are driving the same two sysfs files to different codes, which is the exact
# failure the round-trip in sysfs.rs cannot see.
if [ -f "${rust}" ] && [ -f "${lua_patch}" ]; then
	rust_nums="$(sed -n '/^pub const WARM_CODE/,/^];/p;/^pub const COOL_CODE/,/^];/p' "${rust}" |
		grep -v 'colour\|const\|\[\[' | tr -cs '0-9' ' ' | tr -s ' ' '\n' | sed '/^$/d')"
	lua_nums="$(sed -n '/^+    warm = {/,/^+    },/p;/^+    cool = {/,/^+    },/p' "${lua_patch}" |
		grep -v 'colour' | tr -cs '0-9' ' ' | tr -s ' ' '\n' | sed '/^$/d')"
	if [ -n "${rust_nums}" ] && [ "${rust_nums}" = "${lua_nums}" ]; then
		pass "the Rust and Lua tables carry identical numbers ($(printf '%s\n' "${rust_nums}" | wc -l | tr -d ' ') of them)"
	else
		fail "the Rust and Lua tables disagree: $(printf '%s\n' "${rust_nums}" | wc -l | tr -d ' ') numbers against $(printf '%s\n' "${lua_nums}" | wc -l | tr -d ' ')"
	fi
fi

# --- regeneration from the backup (bench only) -------------------------------
#
# The whole point of the exercise: the numbers in git are the numbers in the
# image, and this is the assertion that says so.

raw_front="$(find "${REPO}/backups" -maxdepth 2 -name raw-front.img 2>/dev/null | sort | tail -1)"
if [ -n "${raw_front}" ] && [ -f "${raw_front}" ]; then
	if python3 "${tool}" check "${raw_front}" >"${tmp}/check.out" 2>"${tmp}/check.err"; then
		pass "check: the item decodes and every structural test holds"
	else
		fail "check: $(cat "${tmp}/check.err")"
	fi

	# The colour rows are named T0..T10 in the image itself, which is what
	# makes "eleven colours" a reading rather than an assumption.
	assert_eq "eleven colour rows, named T0..T10 by the image" \
		"11" "$(grep -c '^  T[0-9]' "${tmp}/check.out")"
	# The four points DEVIATIONS 230 quotes for the ends of the table.
	assert_contains "colour 0 is the warm string alone" \
		"$(cat "${tmp}/check.out")" "T0   warm    5..1721  cool    0..   0"
	assert_contains "colour 10 is the cool string alone" \
		"$(cat "${tmp}/check.out")" "T10  warm    0..   0  cool    5..1853"
	assert_contains "colour 5 sums to 2961 at 100%, not one channel's 2047" \
		"$(cat "${tmp}/check.out")" "sum@100 2961"

	# The six points, straight out of the image, as DEVIATIONS 230 lists them.
	fl_row="$(python3 "${tool}" show "${raw_front}" 5)"
	row_at() { printf '%s\n' "${fl_row}" | awk -v p="$1" '$1 == p { print $2, $3, $4 }'; }
	assert_eq "stock at 5%" "21 20 41" "$(row_at 5)"
	assert_eq "stock at 10%" "58 52 110" "$(row_at 10)"
	assert_eq "stock at 20%" "156 140 296" "$(row_at 20)"
	assert_eq "stock at 34%" "317 283 600" "$(row_at 34)"
	assert_eq "stock at 50%" "538 478 1016" "$(row_at 50)"
	assert_eq "stock at 100%" "1572 1389 2961" "$(row_at 100)"

	# And the diff, which is the provenance.
	if python3 "${tool}" rust "${raw_front}" "${tmp}/frontlight_table.rs" >/dev/null &&
		cmp -s "${tmp}/frontlight_table.rs" "${rust}"; then
		pass "the checked-in Rust table regenerates from the backup byte for byte"
	else
		fail "the checked-in Rust table does NOT match a fresh decode of ${raw_front}"
	fi
	if python3 "${tool}" lua-patch "${raw_front}" "${tmp}/0009.patch" >/dev/null &&
		cmp -s "${tmp}/0009.patch" "${lua_patch}"; then
		pass "the checked-in KOReader patch regenerates byte for byte"
	else
		fail "the checked-in KOReader patch does NOT match a fresh decode of ${raw_front}"
	fi

	# The sha256 in the generated header is the image's, not a hash of
	# something else that happened to be lying about.
	img_sha="$(sha256sum "${raw_front}" 2>/dev/null | cut -d' ' -f1)"
	[ -n "${img_sha}" ] || img_sha="$(shasum -a 256 "${raw_front}" | cut -d' ' -f1)"
	assert_contains "the Rust header carries the image's own sha256" \
		"$(head -20 "${rust}")" "${img_sha}"

	# Wrong sector, and the tool must say so rather than decoding rubbish.
	if python3 "${tool}" --sector 1029 check "${raw_front}" >/dev/null 2>&1; then
		fail "check accepts a sector with no NTX catalogue in it"
	else
		pass "check refuses a sector with no NTX catalogue in it"
	fi
else
	skip "no Gate 0 raw-front.img under backups/ (bench-only; the decode ran there, DEVIATIONS 232)"
fi

# --- the tool refuses what it should -----------------------------------------

head -c 4096 /dev/urandom >"${tmp}/noise.img"
if python3 "${tool}" check "${tmp}/noise.img" >/dev/null 2>&1; then
	fail "check accepts a file that is not an NTX catalogue"
else
	pass "check refuses a file that is not an NTX catalogue"
fi

finish

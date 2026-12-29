#!/usr/bin/env bash
#
# tests/74-koreader-seeds.sh - the three settings this image seeds into
# KOReader, and the plugin they used to be seeded from.
#
# ROUND 25 IS WHY THIS FILE HAS THIS NAME. It was 74-simpleui-plugin.sh, and
# it held the pin, the licence and the behaviour of the SimpleUI plugin that
# rode in the KOReader payload from round 7j. The plugin is gone: our own Home
# and My Library do the job it was carrying, it was 7 MB of a 97 MB payload,
# and DEVIATIONS 350 measured it at 1.7 s of a 5.9 s warm launch
# (docs/koreader-port.md section 8).
#
# What did NOT go with it is what this file is about now. Three of its seeded
# defaults were KOReader's own keys all along - the flashing menus, the plugins
# that cannot do anything on this device, and the face a sleeping book shows -
# and patches 0016, 0017 and 0019 kept them, in a file of ours,
# frontend/libra2seed.lua, called from reader.lua. Two of them were about the
# plugin and only about the plugin, 0011's update check and 0013's first start,
# and they left with it.
#
# Four things, in the order a failure would matter:
#
#   1. The plugin really is gone: no pin, no download, no staging, nothing in
#      the assembled tree, and nothing in the first-start seed.
#   2. The three surviving patches are in the set, under names that say what
#      they do, and each one lands in the seed module beside the others.
#   3. The assembled cache, where this machine has one, carries the applied
#      result and both upstream ends each seed depends on. The cache is
#      gitignored and a machine that has never run the fetch script simply has
#      not got one, so that half SKIPS with the one action named.
#   4. Suspend: patch 0010's ruling and patch 0018's answer to it, which is
#      the pair that gives a book its own sleep and therefore a sleep screen
#      to seed.
#
# No pipeline ends in `grep -q` anywhere below: see the note in tests/lib.sh.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

koapp="${REPO}/mainline/apps/koreader"
pinconf="${koapp}/payload.conf"
kofetch="${REPO}/scripts/fetch-koreader.sh"
kotree="${OUT}/dl/koreader/app-tree"
seedmod="${kotree}/koreader/frontend/libra2seed.lua"

heading "round 25: the plugin is gone, root and branch"

# The pin first: a version with no sha256 beside it was the thing the 5c-2
# payload rule existed to prevent, and a pin left behind for a plugin nothing
# downloads is a download waiting to be re-enabled by accident.
assert_file "the payload's own conf is still the app's payload.conf" "${pinconf}"
pin="$(cat "${pinconf}" 2>/dev/null || true)"
for key in SIMPLEUI_VERSION SIMPLEUI_URL SIMPLEUI_SHA256 SIMPLEUI_SIZE \
	SIMPLEUI_LICENCE SIMPLEUI_LICENCE_URL SIMPLEUI_LICENCE_SHA256 \
	SIMPLEUI_EXT; do
	assert_not_contains "payload.conf carries no ${key}" "${pin}" "${key}="
done

fetch="$(cat "${kofetch}" 2>/dev/null || true)"
# The code, not the comments: the fetch script keeps a paragraph saying what
# left and why, which is the record and must not fail this.
# shellcheck disable=SC2001  # a regex sed handles it and bash expansion does not
fetch_code="$(sed 's/#.*//' <<<"${fetch}")"
assert_not_contains "the fetch script downloads no plugin zip" "${fetch_code}" \
	"SIMPLEUI_URL"
assert_not_contains "and unpacks no plugin zip" "${fetch_code}" \
	"SIMPLEUI_ZIP"
assert_not_contains "and lays no plugin licence into a shipped directory" \
	"${fetch_code}" "SIMPLEUI_LICENCE"
assert_contains "and it says where the plugin went" "${fetch}" \
	"THE SIMPLEUI PLUGIN IS GONE"
# And it refuses a stale cache that still has one, rather than shipping it.
# shellcheck disable=SC2016  # the line of the script under test, quoted verbatim
assert_contains "it refuses a cache that still carries the plugin" "${fetch}" \
	'[ ! -d "${plugin_dir}/simpleui.koplugin" ]'

# The two patches that only ever configured the plugin left with it.
for gone in 0011-simpleui-no-auto-update-check.patch \
	0013-simpleui-first-start-configured.patch \
	0016-simpleui-seed-avoid-flashing-ui.patch \
	0017-simpleui-seed-plugins-disabled.patch \
	0019-simpleui-seed-sleep-screen.patch; do
	if [ -e "${koapp}/patches/${gone}" ]; then
		fail "${gone} is still in the patch set"
	else
		pass "${gone} is not in the patch set"
	fi
done
# Nothing left in the series patches a file of the plugin's.
sui_targets=""
for pfile in "${koapp}"/patches/*.patch; do
	[ -f "${pfile}" ] || continue
	case "$(grep '^+++ ' "${pfile}" 2>/dev/null || true)" in
	*simpleui*) sui_targets="${sui_targets} $(basename "${pfile}")" ;;
	esac
done
if [ -z "${sui_targets}" ]; then
	pass "no patch in the series targets a plugin file any more"
else
	fail "these still patch the plugin:${sui_targets}"
fi

if [ -d "${kotree}" ]; then
	if [ -e "${kotree}/koreader/plugins/simpleui.koplugin" ]; then
		fail "cache: the assembled tree still carries simpleui.koplugin"
	else
		pass "cache: the assembled tree carries no simpleui.koplugin"
	fi
	if [ -e "${kotree}/koreader-seed/home/settings/simpleui" ]; then
		fail "cache: the first-start seed still carries the plugin's settings"
	else
		pass "cache: and the first-start seed carries none of its settings"
	fi
	seeded_settings="$(cat "${kotree}/koreader-seed/home/settings.reader.lua" 2>/dev/null || true)"
	assert_not_contains "cache: and nothing seeds its home screen any more" \
		"${seeded_settings}" "homescreen_simpleui"
	assert_file "cache: the seed module is in the tree instead" "${seedmod}"
	assert_contains "cache: and reader.lua calls it" \
		"$(cat "${kotree}/koreader/reader.lua" 2>/dev/null || true)" \
		'require("libra2seed").apply()'
else
	skip "no KOReader payload cache on this machine (scripts/fetch-koreader.sh, needs network)"
fi

# The record: the port memo is where the removal is written down, and it is
# the same section that used to be the plugin's own.
memo25="$(cat "${REPO}/docs/koreader-port.md" 2>/dev/null || true)"
assert_contains "the memo's section 8 is the record of the removal" "${memo25}" \
	"## 8. The SimpleUI plugin, and why it is gone"
assert_contains "and it says what the payload weighed before and after" \
	"${memo25}" "90,460 KiB"
assert_contains "and which three settings outlived the plugin" "${memo25}" \
	"frontend/libra2seed.lua"

heading "round 7j-2: suspend was unreachable, and round 17a reached it again"

p0010="${koapp}/patches/0010-kobo-device-no-suspend.patch"
assert_file "patch 0010 (no suspend) is in the set" "${p0010}"

b0010="$(cat "${p0010}" 2>/dev/null || true)"
assert_contains "0010 patches the kobo device table" "${b0010}" \
	"--- a/frontend/device/kobo/device.lua"
assert_contains "0010 sets canSuspend = no" "${b0010}" "+    canSuspend = no,"
assert_contains "0010 cites the parked-suspend round" "${b0010}" "DEVIATIONS 172"
assert_contains "0010 cites the launcher's inert Sleep button" "${b0010}" \
	"DEVIATIONS 242"
# The reason this went on the device and not on SimpleUI's own file: the
# Dispatcher route has to close with it, or a gesture binding still gets there.
assert_contains "0010 says why the device table and not the plugin" "${b0010}" \
	"dispatcher.lua:87"

# ROUND 17a. 0010 stays in the series and 0018 supersedes it by flipping the
# same line. Both halves are asserted: the ruling, and what answered it. 0010's
# premise was that suspend was UNVALIDATED, not that it was wrong, and
# DEVIATIONS 376 answers exactly that - the device suspends to RAM and the power
# key wakes it - so a series that still said no would be lying about the
# hardware.
assert_contains "0010 now says it is superseded, and by which patch" "${b0010}" \
	"SUPERSEDED BY 0018"
p0018="${koapp}/patches/0018-kobo-device-suspend-on-mainline.patch"
assert_file "patch 0018 (suspend on mainline) is in the set" "${p0018}"
b0018="$(cat "${p0018}" 2>/dev/null || true)"
assert_contains "0018 patches the same device table" "${b0018}" \
	"--- a/frontend/device/kobo/device.lua"
assert_contains "0018 turns 0010's line back to yes" "${b0018}" \
	"+    canSuspend = yes,"
assert_contains "and removes the no it replaces" "${b0018}" \
	"-    canSuspend = no,"
assert_contains "0018 cites the round that answered 0010's premise" "${b0018}" \
	"DEVIATIONS 376"
# The three wirings, each load-bearing on its own: without the first,
# Kobo:suspend aborts on every attempt on a kernel that has no Kobo knob;
# without the second, nothing sleeps a book; without the third, the cover is
# still a dropped event.
assert_contains "0018 makes state-extended optional" "${b0018}" \
	"+local function flagSleepMode(value)"
assert_contains "and says what upstream did instead, and why it was right there" \
	"${b0018}" "Upstream ABORTS the suspend"
assert_contains "0018 puts the power key back in the scan mask" "${b0018}" \
	"C.INPUT_POWER_BUTTON"
assert_contains "0018 maps the EV_SW cover onto Kobo's own SleepCover key" \
	"${b0018}" "if ev.type == C.EV_SW and ev.code == 0 then"
# The finding the round went looking for, recorded where the next person will
# look: KOReader does NOT map EV_SW itself, and upstream's own answer to that
# shape of hardware is the reMarkable's four-line hall sensor mangling.
assert_contains "0018 records that KOReader drops EV_SW unmapped" "${b0018}" \
	"handleGenericEv"
assert_contains "and cites upstream's own precedent for the fix" "${b0018}" \
	"hallSensorMangling"
# INPUT_SLEEP_COVER must NOT come back with it: FBInk classifies only EV_KEY
# KEY_H/KEY_F1 as a sleep cover, so the flag could only ever match a node this
# board does not have.
plus0018="$(grep '^+' <<<"${b0018}" | grep -v '^+++' || true)"
assert_not_contains "and the sleep-cover flag stays out of the mask" \
	"${plus0018}" "bit.bor(C.INPUT_TOUCHSCREEN, C.INPUT_TABLET, C.INPUT_POWER_BUTTON, C.INPUT_SLEEP_COVER"

# Round 17a's second patch: the face a sleeping book shows.
p0019="${koapp}/patches/0019-seed-sleep-screen.patch"
assert_file "patch 0019 (the sleep screen) is in the set" "${p0019}"
b0019="$(cat "${p0019}" 2>/dev/null || true)"
assert_contains "0019 writes into the seed module 0016 makes" "${b0019}" \
	"--- a/frontend/libra2seed.lua"
assert_not_contains "and touches no file of the plugin's" "${b0019}" \
	"a/plugins/simpleui.koplugin"
assert_contains "0019 seeds the type that means a file I chose" "${b0019}" \
	'+            G_reader_settings:saveSetting("screensaver_type", "document_cover")'
assert_contains "at the splash the p1 build writes" "${b0019}" \
	'+    local SPLASH_IMAGE = "/usr/share/libra2-linux/splash.png"'
assert_contains "with no word printed over the mark" "${b0019}" \
	'+            G_reader_settings:makeFalse("screensaver_show_message")'
assert_contains "and behind a marker of ours, so a reader's own choice wins" \
	"${b0019}" '+    local SCREENSAVER_SEEDED = "libra2_screensaver_seeded"'
# The wrong key, named so it cannot come back: image_file is the INTERNAL field
# that path fills in, not a screensaver_type in this release, and setting it
# would fall through to random_image and draw KOReader's own koreader.png.
assert_not_contains "and never the type that does not exist" "${b0019}" \
	'saveSetting("screensaver_type", "image_file")'

if [ -d "${kotree}" ]; then
	kobodev="${kotree}/koreader/frontend/device/kobo/device.lua"
	assert_file "cache: the kobo device file is there" "${kobodev}"
	# The whole point is WHERE it lands: the Kobo base still says yes and
	# KoboIo overrides it. Asserting the string alone would pass if a future
	# patch put it on the base class and turned suspend off for nothing.
	koboio="$(sed -n '/^local KoboIo = Kobo:extend{/,/^}/p' "${kobodev}" 2>/dev/null || true)"
	# Round 17a: the table says yes again, and the point is still WHERE.
	# Asserting the string alone would pass if a future patch put it on the
	# Kobo base class and turned suspend on for every model.
	assert_contains "cache: patch 0018 is applied, on the KoboIo table" \
		"${koboio}" "canSuspend = yes,"
	assert_not_contains "cache: and 0010's no is gone from it" \
		"${koboio}" "canSuspend = no,"
	assert_contains "cache: and it carries this round's reason with it" \
		"${koboio}" "inside a book, KOReader owns sleep"

	# The sleep screen, as it lands. It is seeded in the same file as the
	# other two and nothing on this image phones home for it.
	cfg="$(cat "${seedmod}" 2>/dev/null || true)"
	assert_contains "cache: patch 0019 is applied, the sleep face is the splash" \
		"${cfg}" 'G_reader_settings:saveSetting("screensaver_type", "document_cover")'
	assert_contains "cache: at the file the p1 build writes" "${cfg}" \
		'local SPLASH_IMAGE = "/usr/share/libra2-linux/splash.png"'
else
	skip "no KOReader payload cache on this machine: patch 0018 is asserted in the tree only where there is one"
fi
heading "round 9c-3: the menus do not flash black, and the reader can put it back"

# The finding is DEVIATIONS 333 and docs/koreader-port.md section 12: a menu
# open leaves KOReader as "flashui", which on the Kobo Mark 7 table is AUTO
# with a FULL update, and this tree's driver answers an AUTO full with GC16.
# Patch 0016 seeds KOReader's own avoid_flashing_ui instead of touching either
# the refresh path or the driver.
p0016="${koapp}/patches/0016-seed-avoid-flashing-ui.patch"
assert_file "patch 0016 (avoid_flashing_ui seeded) is in the set" "${p0016}"
b0016="$(cat "${p0016}" 2>/dev/null || true)"

# ROUND 25: it creates the seed module and calls it from reader.lua, rather
# than editing a plugin's own first-run defaults. Both halves are asserted,
# because a patch that made the file and never called it would seed nothing
# and nothing else would notice.
assert_contains "0016 creates the seed module" "${b0016}" \
	"+++ b/frontend/libra2seed.lua"
assert_contains "and calls it from reader.lua" "${b0016}" \
	"+require(\"libra2seed\").apply()"
assert_contains "and it is reader.lua it patches to do that" "${b0016}" \
	"--- a/reader.lua"
assert_not_contains "and it patches no file of the plugin's" "${b0016}" \
	"a/plugins/simpleui.koplugin"
assert_contains "0016 seeds the key true" "${b0016}" \
	'+            G_reader_settings:saveSetting(FLASH_KEY, true)'
assert_contains "and the key is KOReader's own" "${b0016}" \
	'+    local FLASH_KEY = "avoid_flashing_ui"'
# The gate is a marker of ours, not the absent key itself, and the patch has
# to say why: the menu item toggles with flipNilOrFalse, which DELETES the key
# when it is true, so "off" for this setting is an absent key and an
# absent-key seed would undo the reader's choice on the next start.
assert_contains "0016 gates the seed on a marker of ours" "${b0016}" \
	'+    local FLASH_SEEDED = "libra2_avoid_flashing_ui_seeded"'
assert_contains "and writes the marker before the key" "${b0016}" \
	'+        G_reader_settings:saveSetting(FLASH_SEEDED, true)'
assert_contains "and says why an absent-key seed is wrong for this one" \
	"${b0016}" "flipNilOrFalse"
# It has to run before anything else reads a setting, which is the whole
# reason the call is in reader.lua and not in a plugin: plugins_disabled is
# one of the three keys and PluginLoader reads that before it loads a plugin.
assert_contains "0016 puts the call where nothing has read a setting yet" \
	"${b0016}" "before anything else reads a setting"
# The mechanism it relies on, named so a future KOReader that moved it fails
# here rather than on the glass.
assert_contains "0016 names the downgrade it depends on" "${b0016}" \
	"downgrades flashui to ui"
# And the half that must NOT change: the periodic full refresh is the scrub.
assert_contains "0016 leaves the flashing full refresh alone" "${b0016}" \
	"names GC16 for that explicitly"
# The driver is a separate question and a separate series. A hunk against the
# kernel would mean this patch quietly grew a second half.
assert_not_contains "0016 does not touch the driver" "${b0016}" \
	"--- a/drivers/"
assert_contains "0016 records the open kernel question instead" "${b0016}" \
	"DEVIATIONS 333"

if [ -d "${kotree}" ]; then
	cfg3="$(cat "${seedmod}" 2>/dev/null || true)"
	assert_contains "cache: patch 0016 is applied, the key is seeded" "${cfg3}" \
		'G_reader_settings:saveSetting(FLASH_KEY, true)'
	assert_contains "cache: and the seed happens once, behind the marker" \
		"${cfg3}" 'if G_reader_settings:hasNot(FLASH_SEEDED) then'
	# 0016, 0017 and 0019 all write into this one file, in that order. The
	# fetch script dies on a rejected hunk, but a silently reordered one would
	# still assemble, so all three are asserted here together.
	assert_contains "cache: 0017's seed is in the same file" "${cfg3}" \
		'local PLUGINS_KEY = "plugins_disabled"'
	assert_contains "cache: and 0019's" "${cfg3}" \
		'local SCREENSAVER_SEEDED = "libra2_screensaver_seeded"'
	# One flush at the end, and only when a key was actually written: a start
	# that changes nothing must not fsync a file on the card.
	assert_contains "cache: and it flushes once, only when something changed" \
		"${cfg3}" "if wrote then"

	# The key belongs to KOReader, not to us. If upstream renames it, the seed
	# becomes a no-op that nothing else would notice, so both ends are pinned:
	# the reader that acts on it, and the menu item that turns it off.
	uimgr="${kotree}/koreader/frontend/ui/uimanager.lua"
	einkmenu="${kotree}/koreader/frontend/ui/elements/screen_eink_opt_menu_table.lua"
	assert_file "cache: uimanager.lua is there" "${uimgr}"
	assert_file "cache: the e-ink settings menu is there" "${einkmenu}"
	uim="$(cat "${uimgr}" 2>/dev/null || true)"
	eink="$(cat "${einkmenu}" 2>/dev/null || true)"
	assert_contains "cache: KOReader still reads the key we seed" "${uim}" \
		'if G_reader_settings:isTrue("avoid_flashing_ui") then'
	assert_contains "cache: and still downgrades flashui to ui" "${uim}" \
		'logger.dbg("_refresh: downgraded flashui refresh to", mode)'
	assert_contains "cache: the reader can still turn it off" "${eink}" \
		'_("Avoid mandatory black flashes in UI")'
	assert_contains "cache: through the toggle that deletes the key" "${eink}" \
		'G_reader_settings:flipNilOrFalse("avoid_flashing_ui")'
else
	skip "no KOReader payload cache on this machine: patch 0016 is asserted in the tree only where there is one"
fi

memo12="$(cat "${REPO}/docs/koreader-port.md" 2>/dev/null || true)"
assert_contains "the memo records the round" "${memo12}" \
	"## 12. The menus stopped flashing"
assert_contains "and what the menu open actually sends" "${memo12}" \
	"AUTO with a FULL update"
assert_contains "and that the setting stays the reader's" "${memo12}" \
	"Avoid mandatory black flashes in UI"
dev333="$(cat "${REPO}/DEVIATIONS.md" 2>/dev/null || true)"
assert_contains "DEVIATIONS carries the item" "${dev333}" "### 333."
assert_contains "with the open kernel question left open" "${dev333}" \
	"whether an AUTO full update from any app should resolve to GL16"
heading "the plugin scan: what cannot do anything here does not get loaded"

# DEVIATIONS 350 measured a 5.9 s warm launch with about 1.5 s of it in the
# plugin scan, and 5.2 s with 27 switched off by hand. Patch 0017 seeds 26 of
# that 27 into KOReader's own plugins_disabled, once, behind a marker of
# ours, so a reader who turns one back on in KOReader's plugin menu keeps it.
# calibre is the one that came back off the list and stays on, because its
# wireless connection is how a lot of people put books on a reader without a
# cable (DEVIATIONS 363). The list, the reasons and the measurement are
# DEVIATIONS 352 and docs/koreader-port.md section 13.
p0017="${koapp}/patches/0017-seed-plugins-disabled.patch"
assert_file "patch 0017 (plugins_disabled seeded) is in the set" "${p0017}"
b0017="$(cat "${p0017}" 2>/dev/null || true)"

# The 26 and the 11, written out here rather than read out of the patch: a
# test that derives the policy from the thing under test asserts nothing.
seed_off=(
	kosync wallabag cloudstorage exporter
	httpinspector SSH terminal texteditor
	timesync
	autoturn autodim autostandby keepalive
	batterystat systemstat
	readtimer perceptionexpander qrclipboard vocabbuilder
	japanese externalkeyboard bookshortcuts coverimage
	docsettingtweak movetoarchive hello
)
keep_on=(
	coverbrowser calibre gestures hotkeys profiles statistics
	newsdownloader opds archiveviewer autowarmth
	# Round 17a: un-pruned, and ON. It is the idle timer inside a book, and
	# koreader-launch.sh writes its two timeouts from power.conf before every
	# start so the launcher's Energy saving rows govern the book too
	# (DEVIATIONS 377). It was not on either list before, because it was not
	# in the payload at all.
	autosuspend
)

assert_contains "0017 writes into the seed module 0016 makes" "${b0017}" \
	"--- a/frontend/libra2seed.lua"
# The three seed patches land in ONE file and in numeric order, so "beside the
# other seeded defaults" is a property `patch` enforces rather than a claim in
# a header. The fetch script's loop is a plain sorted glob, so the order is the
# names', and 0017's and 0019's hunks carry ten lines of context that include
# their predecessor's lines. That is what this asserts, without re-running the
# patch: each of the two later patches quotes the earlier one as context.
assert_contains "0017's hunk carries 0016's seed as context" "${b0017}" \
	"if G_reader_settings:hasNot(FLASH_SEEDED) then"
assert_not_contains "as context and not as an addition" "${b0017}" \
	"+    if G_reader_settings:hasNot(FLASH_SEEDED) then"
assert_contains "and 0019's carries 0017's" "${b0019}" \
	"G_reader_settings:saveSetting(PLUGINS_KEY, disabled)"
assert_not_contains "the same way" "${b0019}" \
	"+            G_reader_settings:saveSetting(PLUGINS_KEY, disabled)"
assert_not_contains "and touches no file of the plugin's" "${b0017}" \
	"a/plugins/simpleui.koplugin"
assert_contains "0017 writes KOReader's own key" "${b0017}" \
	'+    local PLUGINS_KEY = "plugins_disabled"'
assert_contains "0017 gates the seed on a marker of ours" "${b0017}" \
	'+    local PLUGINS_SEEDED = "libra2_plugins_disabled_seeded"'
assert_contains "and the seed happens once, behind it" "${b0017}" \
	'+    if G_reader_settings:hasNot(PLUGINS_SEEDED) then'
assert_contains "and the marker is written before the names" "${b0017}" \
	'+            G_reader_settings:saveSetting(PLUGINS_SEEDED, true)'
# The table is keyed by name with true values, which is the shape
# PluginLoader:_discover reads. A false would be a name it never looks at.
assert_contains "a seeded name is written true" "${b0017}" \
	'+                    disabled[name] = true'
assert_contains "and only a name the table has never carried" "${b0017}" \
	'+                if disabled[name] == nil then'
# The same finding as patch 0016, on a second key: the plugin menu DELETES the
# name to turn a plugin back on, so "on" is an absent name and a seed that
# re-checked every start would undo the reader's choice on the next one.
assert_contains "0017 says why an absent-name seed is wrong for this key" \
	"${b0017}" "DELETES the name"
# The name compared is the directory's, not _meta.lua's. SSH is the proof.
assert_contains "0017 names the rule that makes the name" "${b0017}" \
	'entry:sub(1, -10)'
assert_contains "and the one capital it produces" "${b0017}" "SSH.koplugin"
# ROUND 25: the seed DOES take effect on the start that writes it now, because
# 0016 calls it from reader.lua rather than from a plugin's own init. The patch
# has to say which, rather than let somebody measure the wrong start.
assert_contains "0017 says the effect begins on the start that writes it" \
	"${b0017}" "THE EFFECT BEGINS ON THE START THAT WRITES THE SEED"
assert_contains "0017 carries the measurement it rests on" "${b0017}" \
	"DEVIATIONS 350"
assert_contains "with the launch it was measured against" "${b0017}" "5.9 s"
assert_contains "and the launch with these off" "${b0017}" "5.2 s"
# A seed, not a prune: every plugin still ships and still shows in the menu.
assert_contains "0017 deletes no plugin" "${b0017}" "NOTHING IS DELETED"
assert_contains "and names the menu that puts one back" "${b0017}" \
	"Plugin management"
# Fail loud: a plugins_disabled that is not a table is said out loud and
# nothing is written, marker included, so the next start says it again.
assert_contains "a damaged plugins_disabled is said out loud" "${b0017}" \
	'+            logger.err("libra2-linux:", PLUGINS_KEY, "is a", type(disabled),'
assert_contains "and nothing is seeded when it is" "${b0017}" \
	"so no plugin was seeded off"
# It has to land beside 0016's seed, which is why 0016's marker is a CONTEXT
# line in this patch: the five seeding patches are one policy in one place.
assert_contains "0017 seeds beside patch 0016's seed" "${b0017}" \
	"if G_reader_settings:hasNot(FLASH_SEEDED) then"
# The loader is upstream's and stays upstream's. A hunk against it would mean
# this patch quietly grew a second half.
assert_not_contains "0017 does not touch the plugin loader" "${b0017}" \
	"--- a/frontend/pluginloader.lua"
assert_contains "0017 records the item that holds the list" "${b0017}" \
	"DEVIATIONS 352"
# calibre came back off the seeded list: its wireless connection is how a lot
# of people put books on a reader, and it wants nothing from this image.
assert_contains "0017 records the item that put calibre back on" "${b0017}" \
	"DEVIATIONS 363"
assert_contains "and says why calibre stays on" "${b0017}" \
	"without a cable"
assert_not_contains "and does not seed calibre off" "${b0017}" \
	'+        "calibre",'
assert_contains "so the account group now starts at kosync" "${b0017}" \
	'+        "kosync", "wallabag", "cloudstorage", "exporter",'

# One line of reason per plugin, in the patch, for every one of the 26. A
# shipped default should have to explain itself and this is 26 of them.
for n in "${seed_off[@]}"; do
	if grep -qE "^  ${n} +[A-Za-z]" <<<"${b0017}"; then
		pass "0017 says why ${n} is off"
	else
		fail "0017 seeds ${n} off with no reason line beside it"
	fi
done

if [ -d "${kotree}" ]; then
	suicfg4="${seedmod}"
	cfg4="$(cat "${suicfg4}" 2>/dev/null || true)"
	assert_contains "cache: patch 0017 is applied, the key is seeded" "${cfg4}" \
		'G_reader_settings:saveSetting(PLUGINS_KEY, disabled)'
	assert_contains "cache: and the seed happens once, behind the marker" \
		"${cfg4}" 'if G_reader_settings:hasNot(PLUGINS_SEEDED) then'
	assert_contains "cache: 0016 still applies alongside it" "${cfg4}" \
		'G_reader_settings:saveSetting(FLASH_KEY, true)'

	# The list as it lands in the tree, which is the thing that ships. Read
	# out of the assembled file rather than out of the patch, so a hunk that
	# applied at an offset into the wrong function would still be caught.
	list="$(sed -n '/local NEVER_APPLICABLE = {/,/^    }/p' "${suicfg4}" 2>/dev/null || true)"
	if [ -n "${list}" ]; then
		pass "cache: the seeded list is in the assembled tree"
	else
		fail "cache: no NEVER_APPLICABLE list in the assembled libra2seed.lua"
	fi
	missing=""
	for n in "${seed_off[@]}"; do
		grep -qE "\"${n}\"" <<<"${list}" || missing="${missing} ${n}"
	done
	if [ -z "${missing}" ]; then
		pass "cache: all ${#seed_off[@]} names are in it"
	else
		fail "cache: the seeded list is missing:${missing}"
	fi
	wrongly=""
	for n in "${keep_on[@]}"; do
		if grep -qE "\"${n}\"" <<<"${list}"; then wrongly="${wrongly} ${n}"; fi
	done
	if [ -z "${wrongly}" ]; then
		pass "cache: and none of the ${#keep_on[@]} that stay on"
	else
		fail "cache: these are seeded off and must not be:${wrongly}"
	fi

	# Every plugin in the payload is in exactly one of the two lists. This is
	# what stops a KOReader bump from shipping a new plugin nobody decided
	# about, in either direction.
	unaccounted=""
	plugcount=0
	for d in "${kotree}"/koreader/plugins/*.koplugin; do
		[ -d "${d}" ] || continue
		b="$(basename "${d}")"
		n="${b%.koplugin}"
		plugcount=$((plugcount + 1))
		found=""
		for m in "${seed_off[@]}" "${keep_on[@]}"; do
			[ "${m}" = "${n}" ] && found=yes
		done
		[ -n "${found}" ] || unaccounted="${unaccounted} ${n}"
	done
	if [ -z "${unaccounted}" ]; then
		pass "cache: every one of the ${plugcount} plugins is in one list or the other"
	else
		fail "cache: nothing decides about:${unaccounted}"
	fi
	if [ "${plugcount}" = "$((${#seed_off[@]} + ${#keep_on[@]}))" ]; then
		pass "cache: and the two lists are the whole of it, ${plugcount} plugins"
	else
		fail "cache: ${plugcount} plugins on disk, $((${#seed_off[@]} + ${#keep_on[@]})) in the lists"
	fi
	# The two that would be silent failures if they went: the cover display
	# KOReader's own file browser reads comes from coverbrowser, and SSH is the
	# only name whose capital matters.
	assert_file "cache: coverbrowser is still there" \
		"${kotree}/koreader/plugins/coverbrowser.koplugin/main.lua"
	assert_file "cache: and SSH.koplugin is the directory that names it" \
		"${kotree}/koreader/plugins/SSH.koplugin/main.lua"

	# Both upstream ends. The key belongs to KOReader: if the loader stopped
	# reading it, or the menu stopped writing it, the seed would become a
	# no-op that nothing else would notice.
	ploader="${kotree}/koreader/frontend/pluginloader.lua"
	assert_file "cache: the plugin loader is there" "${ploader}"
	pl="$(cat "${ploader}" 2>/dev/null || true)"
	assert_contains "cache: the loader still reads the key we seed" "${pl}" \
		'local plugins_disabled = G_reader_settings:readSetting("plugins_disabled", {})'
	assert_contains "cache: and still takes the name from the directory" "${pl}" \
		'local plugin_name = entry:sub(1, -10)'
	assert_contains "cache: and still skips main.lua for a named plugin" "${pl}" \
		'mainfile = metafile'
	assert_contains "cache: the reader can still turn one back on" "${pl}" \
		'plugins_disabled[plugin.name] = nil'
	assert_contains "cache: through the menu that then asks for a restart" \
		"${pl}" 'UIManager:askForRestart()'
	# It is read once per start, before any plugin loads, which is why the
	# seed cannot take effect on the start that writes it.
	assert_contains "cache: the key is read before anything is loaded" "${pl}" \
		'local t = self:_discover()'
else
	skip "no KOReader payload cache on this machine: patch 0017 is asserted in the tree only where there is one"
fi

memo13="$(cat "${REPO}/docs/koreader-port.md" 2>/dev/null || true)"
assert_contains "the memo records the round" "${memo13}" \
	"## 13. The plugin scan"
assert_contains "with what the scan costs" "${memo13}" \
	"**1.5 s**"
assert_contains "and that the effect begins at the next start" "${memo13}" \
	"next start"
assert_contains "and that one tap puts any of them back" "${memo13}" \
	"Plugin management"
dev352="$(cat "${REPO}/DEVIATIONS.md" 2>/dev/null || true)"
assert_contains "DEVIATIONS carries the item" "${dev352}" "### 352."
assert_contains "with the measurement the list rests on" "${dev352}" \
	"0.7 s"
heading "round 8e: en-GB is the environment, not a seeded setting"

# It cannot be a seeded setting and work on the FIRST start, which is the
# start this is about: reader.lua reads the language setting before any
# plugin loads, and on a fresh library there is no setting to read.
wrap="$(cat "${koapp}/koreader-launch.sh" 2>/dev/null || true)"
assert_contains "the wrapper sets the house language" "${wrap}" \
	'LANGUAGE="en_GB"'
assert_not_contains "and nothing seeds a language setting instead" \
	"$(cat "${koapp}"/patches/*.patch 2>/dev/null || true)" 'gdef("language"' 

finish

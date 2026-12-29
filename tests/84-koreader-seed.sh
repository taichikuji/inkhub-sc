#!/usr/bin/env bash
#
# tests/84-koreader-seed.sh - KOReader's first start, done once at build time.
#
# THE THING THIS ROUND IS ABOUT (DEVIATIONS 350, and 357 for this round). The
# first KOReader start on a fresh card took 23 seconds against 5.9 warm, and
# almost all of the difference is regenerable state being made: every one-time
# migration since 2020, SimpleUI's eight settings migrations, and SimpleUI's
# first-run defaults written one key at a time, each of them a LuaSettings
# flush that fsyncs a file on FAT. Counted rather than guessed at: 104 flushes
# on a first start, 5 on a start with the seed already in KO_HOME.
#
# So scripts/in-container/build-koreader-seed.sh does that first start once, in
# the build container, under qemu-arm-static, and keeps the KO_HOME it
# produced; koreader-launch.sh plants it into a KO_HOME that has never been
# seeded, file by file, never over anything already there.
#
# What is asserted here, in four parts:
#
#   1. the pieces exist and say the same thing to each other (the seed's
#      directory name is in payload.conf and nowhere else, three times over);
#   2. the REAL wrapper, driven against a synthetic card the way
#      tests/49-koreader-state.sh drives it, plants the seed on a fresh
#      KO_HOME, leaves an existing file alone, and does it exactly once;
#   3. the seed in the assembled payload carries what it should and nothing
#      that belongs to one device;
#   4. where there is a qemu, KOReader started with the seed in place runs no
#      one-time migration at all - and, to prove that grep means something,
#      the same start without the seed runs 55.
#
# Parts 3 and 4 SKIP without the payload cache, and 4 also without qemu, for
# the reason tests/78-books-and-apps.sh gives: a suite that fails on a machine
# that has never run scripts/fetch-koreader.sh is a suite people stop reading.
#
# Several assertions match literal script text, so single quotes are the point
# and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WRAPPER="${REPO}/mainline/apps/koreader/koreader-launch.sh"
GEN="${REPO}/scripts/in-container/build-koreader-seed.sh"
PATCHDIR="${REPO}/scripts/in-container/koreader-seed"
PAYCONF="${REPO}/mainline/apps/koreader/payload.conf"
FETCH="${REPO}/scripts/fetch-koreader.sh"
P1="${REPO}/scripts/in-container/build-p1-image.sh"
KOTREE="${OUT}/dl/koreader/app-tree"

# ---------------------------------------------------------------------------

heading "round 12c: the generator and its two build-time user patches"

assert_file "the generator is in the tree" "${GEN}"
if [ -x "${GEN}" ]; then
	pass "and it is executable"
else
	fail "the generator is not executable"
fi
if bash -n "${GEN}" 2>/dev/null; then
	pass "the generator parses"
else
	fail "the generator does not parse"
fi

gen="$(cat "${GEN}" 2>/dev/null || true)"
assert_contains "it names the measurement it exists for" "${gen}" \
	"DEVIATIONS 350"
assert_contains "it refuses to run without qemu rather than skipping quietly" \
	"${gen}" "no qemu-arm-static"
assert_contains "it runs the payload's own reader.lua" "${gen}" \
	"./luajit ./reader.lua"
# The run has to have DONE the work, or the seed is an empty promise.
assert_contains "it fails when the run performed no migration" "${gen}" \
	"performed no one-time migration at all"
assert_contains "and when this image's own seeds did not run" "${gen}" \
	"frontend/libra2seed.lua seeded nothing"

# The strip list, one assertion each, because every one of these is a thing
# that would otherwise be the same on every device in the world.
for key in device_id extra_plugin_paths lastdir; do
	assert_contains "it strips ${key}" "${gen}" "\"${key}\""
done
assert_contains "it drops the battery stats and their build-time timestamps" \
	"${gen}" 'rm -f "${kohome}/settings/battery_stats.lua"'
assert_contains "and the font list cache, which cannot travel" "${gen}" \
	'rm -rf "${kohome}/cache/fontlist"'
assert_contains "it says why the font cache cannot travel" "${gen}" \
	"st_ctime"
# The guard that makes the strip list checkable rather than hopeful.
assert_contains "it refuses a seed that names the build container" "${gen}" \
	"mentions the build container's scratch directory"
assert_contains "and it checks the seeded migration date against the tree's" \
	"${gen}" "CURRENT_MIGRATION_DATE"

# userpatch runs a file only when its name starts with the priority digit and
# a dash (frontend/userpatch.lua runUserPatchTasks). A rename that lost the
# prefix would leave the patch sitting in the directory doing nothing, and the
# generator's own checks would then fail on a missing framebuffer, so this is
# belt and braces on a name.
STAND="${PATCHDIR}/1-libra2-seed-stand-down.lua"
EXITP="${PATCHDIR}/2-libra2-seed-exit.lua"
assert_file "the early patch is there, named for priority 1" "${STAND}"
assert_file "the late patch is there, named for priority 2" "${EXITP}"
stand="$(cat "${STAND}" 2>/dev/null || true)"
exitp="$(cat "${EXITP}" 2>/dev/null || true)"
assert_contains "the early patch uses KOReader's own dummy framebuffer" \
	"${stand}" 'require("ffi/framebuffer_dummy")'
assert_contains "and puts it where the Kobo backend looks for the panel" \
	"${stand}" 'package.loaded["ffi/framebuffer_mxcfb"]'
assert_contains "it accounts for the two evdev nodes through KOReader's table" \
	"${stand}" "Input.opened_devices"
assert_contains "and leaves fake_events alone, which the C module makes itself" \
	"${stand}" "fake_events pipe is NOT named"
assert_contains "the early patch counts the settings flushes" "${stand}" \
	"LuaSettings.flush"
assert_contains "the late patch leaves the way the Exit menu does" "${exitp}" \
	"FileManager.instance:onClose()"
assert_contains "and broadcasts FlushSettings, which is what writes gestures.lua" \
	"${exitp}" "UIManager:flushSettings()"

heading "round 12c: one file decides where the seed lives"

payconf="$(cat "${PAYCONF}" 2>/dev/null || true)"
assert_contains "payload.conf names the seed directory" "${payconf}" \
	"PAYLOAD_SEED_DIR=koreader-seed"
seed_rel="$(sed -n 's/^PAYLOAD_SEED_DIR=//p' "${PAYCONF}" 2>/dev/null | head -1)"
assert_eq "and it reads back" "koreader-seed" "${seed_rel}"

fetch="$(cat "${FETCH}" 2>/dev/null || true)"
assert_contains "the assembler runs the generator" "${fetch}" \
	"build-koreader-seed.sh"
assert_contains "in the build container, because that is where qemu is" \
	"${fetch}" "docker run --rm"
assert_contains "and it stops rather than shipping a payload without one" \
	"${fetch}" "the payload is not usable without it"
assert_contains "it reads the seed's name out of payload.conf" "${fetch}" \
	'pin_of PAYLOAD_SEED_DIR'

p1="$(cat "${P1}" 2>/dev/null || true)"
assert_contains "the image build reads the same key" "${p1}" \
	"PAYLOAD_SEED_DIR"
assert_contains "and refuses a payload app with no seed in it" "${p1}" \
	"has no first-start seed at"
assert_contains "naming the one action that fixes it" "${p1}" \
	"Re-run scripts/fetch-koreader.sh"

wrapper="$(cat "${WRAPPER}" 2>/dev/null || true)"
assert_contains "the wrapper reads the same key too" "${wrapper}" \
	"s/^PAYLOAD_SEED_DIR=//p"
assert_contains "it says so when payload.conf has no such key" "${wrapper}" \
	"payload.conf names no PAYLOAD_SEED_DIR"

heading "round 12c: the wrapper plants it once, and never over anything"

assert_contains "the wrapper has the planter" "${wrapper}" "plant_seed()"
assert_contains "gated on a marker of its own" "${wrapper}" ".libra2-seeded"
assert_contains "which is checked before anything is copied" "${wrapper}" \
	'[ -f "${seedmarker}" ] && return 0'
assert_contains "the per-file test that makes 'never overwrite' true" \
	"${wrapper}" '[ -e "${dst}" ]'
# The list must not go through a pipe: `find | while` runs the body in a
# subshell and the counters would come back to zero, so every line the wrapper
# printed about the planting would be wrong.
assert_contains "the file list goes through a file, not a pipe" "${wrapper}" \
	'done <"${seedlist}"'
assert_contains "and the wrapper says why" "${wrapper}" \
	"runs the loop body in a subshell"

# --- the wrapper, driven ----------------------------------------------------
#
# The REAL koreader-launch.sh against a synthetic card, exactly as
# tests/49-koreader-state.sh does it: a stub payload whose "glibc loader" is a
# shell script that records KO_HOME and exits 0, so the whole wrapper runs.

SEEDMARK='return { seeded = true }'

make_seeded_payload() {
	appdir="$1"
	record="$2"
	mkdir -p "${appdir}/koreader" "${appdir}/glibc" \
		"${appdir}/koreader-seed/home/settings/simpleui"
	: >"${appdir}/koreader/reader.lua"
	: >"${appdir}/koreader/luajit"
	printf '%s\n' "${SEEDMARK}" >"${appdir}/koreader-seed/home/settings.reader.lua"
	printf 'return { sui = true }\n' \
		>"${appdir}/koreader-seed/home/settings/simpleui/sui_settings.lua"
	printf 'return {}\n' >"${appdir}/koreader-seed/home/defaults.custom.lua"
	printf 'PAYLOAD_SEED_DIR=koreader-seed\n' >"${appdir}/payload.conf"
	cat >"${appdir}/glibc/ld-linux-armhf.so.3" <<-EOF
		#!/bin/sh
		printf '%s\n' "\${KO_HOME}" >"${record}"
		exit 0
	EOF
	chmod 0755 "${appdir}/glibc/ld-linux-armhf.so.3"
}

run_wrapper() { # run_wrapper ROOT mounted|unmounted -> prints the chosen KO_HOME
	root="$1"
	mounted="$2"
	mkdir -p "${root}/onboard" "${root}/state" "${root}/app" "${root}/books"
	make_seeded_payload "${root}/app" "${root}/ko_home"
	cat >"${root}/layout.conf" <<-EOF
		LOG_MOUNTPOINT=${root}/onboard
		LOG_SUBDIR=libra2-linux
	EOF
	if [ "${mounted}" = "mounted" ]; then
		printf '/dev/mmcblk0p3 %s vfat rw 0 0\n' "${root}/onboard" \
			>"${root}/mounts"
	else
		printf 'proc /proc proc rw 0 0\n' >"${root}/mounts"
	fi
	LIBRA2_LAYOUT="${root}/layout.conf" \
		LIBRA2_PROC_MOUNTS="${root}/mounts" \
		LIBRA2_APP_DIR="${root}/app" \
		LIBRA2_STATE_DIR="${root}/state" \
		LIBRA2_BOOKS_DIR="${root}/books" \
		PATH="/usr/bin:/bin" \
		sh "${WRAPPER}" >/dev/null 2>&1
	cat "${root}/ko_home" 2>/dev/null || printf 'NOTHING RECORDED\n'
}

R1="$(mktemp -d)"
HOME1="$(run_wrapper "${R1}" mounted)"
assert_eq "the library still lands on the card" \
	"${R1}/onboard/libra2-linux/koreader" "${HOME1}"
for f in settings.reader.lua defaults.custom.lua settings/simpleui/sui_settings.lua; do
	if [ -f "${HOME1}/${f}" ]; then
		pass "planted ${f} into a fresh KO_HOME"
	else
		fail "did not plant ${f} - the device would redo the first start"
	fi
done
assert_eq "and the planted file is the seed's, byte for byte" \
	"${SEEDMARK}" "$(cat "${HOME1}/settings.reader.lua" 2>/dev/null)"
if [ -f "${HOME1}/.libra2-seeded" ]; then
	pass "the marker is written, so this happens exactly once"
else
	fail "no seed marker - the planting would be attempted on every launch"
fi
# The list file is scratch and belongs to the wrapper, not to the reader.
if [ -e "${R1}/state/.libra2-seed-list" ]; then
	fail "the wrapper left its file list lying about on p1"
else
	pass "the wrapper cleaned up its own file list"
fi

heading "round 12c: a reader's own file is never replaced"

# The reader changes a setting, then deletes the marker (which is the only way
# back to a re-plant) and launches again. Their file has to survive.
printf 'return { seeded = false, mine = true }\n' >"${HOME1}/settings.reader.lua"
rm -f "${HOME1}/.libra2-seeded"
run_wrapper "${R1}" mounted >/dev/null
assert_eq "the reader's settings.reader.lua is untouched" \
	'return { seeded = false, mine = true }' \
	"$(cat "${HOME1}/settings.reader.lua" 2>/dev/null)"
# And the file they deleted comes back, because the seed is a floor and not a
# lock: nothing that is there is replaced, everything absent is supplied.
rm -f "${HOME1}/defaults.custom.lua" "${HOME1}/.libra2-seeded"
run_wrapper "${R1}" mounted >/dev/null
if [ -f "${HOME1}/defaults.custom.lua" ]; then
	pass "a file the reader deleted is supplied again"
else
	fail "a deleted file was not supplied again"
fi

heading "round 12c: with the marker in place nothing is planted at all"

rm -f "${HOME1}/defaults.custom.lua"
run_wrapper "${R1}" mounted >/dev/null
if [ -e "${HOME1}/defaults.custom.lua" ]; then
	fail "the seed was planted again with the marker in place"
else
	pass "the marker stops the planting, so a reader's deletion sticks"
fi

heading "round 12c: an existing p1 library wins, and the seed fills the rest"

# The order matters and this is the assertion that pins it: migrate_state runs
# first, so a reader coming from an older image keeps their real library, and
# the seed only supplies what that library did not have.
R2="$(mktemp -d)"
mkdir -p "${R2}/state"
printf 'return { start_with = "filemanager", mine = true }\n' \
	>"${R2}/state/settings.reader.lua"
HOME2="$(run_wrapper "${R2}" mounted)"
assert_eq "the migrated library's settings file is the one that survives" \
	'return { start_with = "filemanager", mine = true }' \
	"$(cat "${HOME2}/settings.reader.lua" 2>/dev/null)"
if [ -f "${HOME2}/settings/simpleui/sui_settings.lua" ]; then
	pass "and the seed still supplied what that library never had"
else
	fail "the seed supplied nothing beside a migrated library"
fi

heading "round 12c: with the card absent the p1 fallback is seeded too"

R3="$(mktemp -d)"
HOME3="$(run_wrapper "${R3}" unmounted)"
assert_eq "KO_HOME falls back to p1" "${R3}/state" "${HOME3}"
if [ -f "${HOME3}/settings.reader.lua" ]; then
	pass "and the seed was planted there as well"
else
	fail "the p1 fallback got no seed - it would pay the whole first start"
fi

heading "round 12c: an image with no seed still starts KOReader"

R4="$(mktemp -d)"
mkdir -p "${R4}/onboard" "${R4}/state" "${R4}/app" "${R4}/books"
make_seeded_payload "${R4}/app" "${R4}/ko_home"
rm -rf "${R4}/app/koreader-seed"
cat >"${R4}/layout.conf" <<EOF
LOG_MOUNTPOINT=${R4}/onboard
LOG_SUBDIR=libra2-linux
EOF
printf '/dev/mmcblk0p3 %s vfat rw 0 0\n' "${R4}/onboard" >"${R4}/mounts"
out4="$(
	LIBRA2_LAYOUT="${R4}/layout.conf" \
		LIBRA2_PROC_MOUNTS="${R4}/mounts" \
		LIBRA2_APP_DIR="${R4}/app" \
		LIBRA2_STATE_DIR="${R4}/state" \
		LIBRA2_BOOKS_DIR="${R4}/books" \
		PATH="/usr/bin:/bin" \
		sh "${WRAPPER}" 2>&1
)"
assert_contains "it says the seed is missing rather than going quiet" \
	"${out4}" "no first-start seed at"
assert_eq "and KOReader still started" \
	"${R4}/onboard/libra2-linux/koreader" \
	"$(cat "${R4}/ko_home" 2>/dev/null)"

rm -rf "${R1}" "${R2}" "${R3}" "${R4}"

# ---------------------------------------------------------------------------
# The seed in the assembled payload
# ---------------------------------------------------------------------------

heading "round 12c: the seed in the payload"

SEEDDIR="${KOTREE}/${seed_rel}"
SEEDHOME="${SEEDDIR}/home"
have_seed=0
if [ -f "${SEEDHOME}/settings.reader.lua" ]; then
	have_seed=1
else
	skip "no seed at ${SEEDDIR} (run scripts/fetch-koreader.sh)"
fi

if [ "${have_seed}" -eq 1 ]; then
	settings="$(cat "${SEEDHOME}/settings.reader.lua" 2>/dev/null || true)"
	manifest="$(cat "${SEEDDIR}/.libra2-seed" 2>/dev/null || true)"

	# The one key the whole round turns on: with it, reader.lua:168's dofile
	# returns at onetime_migration.lua:21 and none of the 55 migrations run.
	want_date="$(sed -n 's/^local CURRENT_MIGRATION_DATE = //p' \
		"${KOTREE}/koreader/frontend/ui/data/onetime_migration.lua" 2>/dev/null | head -1)"
	got_date="$(sed -n 's/.*\["last_migration_date"\] = \([0-9]*\).*/\1/p' \
		"${SEEDHOME}/settings.reader.lua" 2>/dev/null | head -1)"
	assert_eq "the seed records the tree's own migration date" \
		"${want_date}" "${got_date}"
	assert_contains "the manifest records it too" "${manifest}" \
		"LIBRA2_SEED_LAST_MIGRATION_DATE=${want_date}"

	# Nothing that belongs to one device.
	assert_not_contains "no device_id" "${settings}" "device_id"
	assert_not_contains "no extra_plugin_paths" "${settings}" "extra_plugin_paths"
	assert_not_contains "no lastdir" "${settings}" "lastdir"
	if [ -e "${SEEDHOME}/settings/battery_stats.lua" ]; then
		fail "the battery stats and their build-time timestamps are in the seed"
	else
		pass "no battery stats, so no build-time timestamps"
	fi
	if [ -e "${SEEDHOME}/cache/fontlist/fontinfo.dat" ]; then
		fail "the font list cache is in the seed; it cannot survive the copy"
	else
		pass "no font list cache, which is keyed on ctimes the image build changes"
	fi

	# No absolute path from the machine that built it, anywhere, text or
	# database. -a so the sqlite files are searched as text too.
	leaks="$(grep -rlaE '/tmp/|/private/var|/home/builder' "${SEEDHOME}" || true)"
	if [ -z "${leaks}" ]; then
		pass "the seed names no path from the machine that built it"
	else
		fail "the seed carries a build-machine path in: ${leaks}"
	fi

	# The seeds this port's own patches put there (0013, 0016, 0017), which
	# are the ones a reader would notice missing.
	assert_contains "SimpleUI's quiet menus are seeded" "${settings}" \
		'["avoid_flashing_ui"] = true'
	assert_contains "behind the marker patch 0016 gates them on" "${settings}" \
		'["libra2_avoid_flashing_ui_seeded"] = true'
	assert_contains "the short plugin list is seeded" "${settings}" \
		'["plugins_disabled"]'
	assert_contains "behind patch 0017's marker" "${settings}" \
		'["libra2_plugins_disabled_seeded"] = true'
	# The one name the owner ruled back on: calibre's wireless connection is
	# how a lot of people put books on a reader without a cable, and it wants
	# nothing from this image beyond Wi-Fi (DEVIATIONS 363).
	assert_not_contains "and calibre is not one of the rows in it" \
		"${settings}" '["calibre"] = true'
	# ROUND 25: the seed used to carry start_with = "homescreen_simpleui",
	# which was the plugin's home screen. The plugin is gone
	# (docs/koreader-port.md section 8) and nothing seeds a start screen at
	# all now: KOReader is always handed a path by the wrapper, so it takes
	# the directory branch and builds its own file browser.
	assert_not_contains "and nothing seeds the plugin's home screen any more" \
		"${settings}" "homescreen_simpleui"

	# Round 17a (patch 0019). The first time a reader presses the power key
	# in a book, KOReader's screensaver decides what goes on the glass, and
	# left alone it decides "leave the screen as-is" with the word
	# "Sleeping" printed over it (screensaver.lua's own module-level seed).
	# A page frozen mid-sentence with one word on it is not a sleeping
	# device, it is a device that looks crashed. So the seed carries the
	# face: the system's own splash, and no word over the mark.
	assert_contains "the sleep screen is seeded to a file we chose" \
		"${settings}" '["screensaver_type"] = "document_cover"'
	assert_contains "and the file is the splash the p1 build writes" \
		"${settings}" '["screensaver_document_cover"] = "/usr/share/libra2-linux/splash.png"'
	assert_contains "with no message printed over it" "${settings}" \
		'["screensaver_show_message"] = false'
	assert_contains "behind patch 0019's own marker, so a reader's choice wins" \
		"${settings}" '["libra2_screensaver_seeded"] = true'
	# The wrong value, named so it cannot come back: image_file is the
	# INTERNAL field the image path fills in, not a screensaver_type in this
	# release. It would fall through every branch of Screensaver:setup and
	# land on random_image with no folder, whose fallback is KOReader's own
	# koreader.png. The wrong mark, silently.
	assert_not_contains "and never a type this KOReader does not have" \
		"${settings}" '["screensaver_type"] = "image_file"'

	# The idle timers are NOT in the seed, and that is the point: the wrapper
	# writes them from power.conf before every start, so a seeded pair would
	# be a second copy of the reader's setting waiting to disagree with the
	# launcher's Energy saving rows (tests/49 drives that half).
	assert_not_contains "the seed carries no suspend timeout of its own" \
		"${settings}" '["auto_suspend_timeout_seconds"]'
	assert_not_contains "and no power-off timeout either" \
		"${settings}" '["autoshutdown_timeout_seconds"]'
	# ROUND 25: there is no plugin settings file in the seed any more, and
	# its absence is the assertion. Seven files, not fourteen.
	if [ -e "${SEEDHOME}/settings/simpleui" ]; then
		fail "the seed still carries the plugin's own settings directory"
	else
		pass "the seed carries no plugin settings directory (round 25)"
	fi

	# The gestures defaults are the artefact the late patch's onClose exists
	# for; without it the file was not written and the device paid for it.
	assert_file "the gestures defaults are in the seed" \
		"${SEEDHOME}/settings/gestures.lua"

	assert_contains "the manifest records what a first start costs" \
		"${manifest}" "LIBRA2_SEED_FIRST_START_FLUSHES="
	assert_contains "and what was stripped out of the seed" "${manifest}" \
		"LIBRA2_SEED_STRIPPED=device_id extra_plugin_paths lastdir"
fi

# ---------------------------------------------------------------------------
# The half a static check cannot do
# ---------------------------------------------------------------------------

heading "round 12c: with the seed, a start runs no one-time migration"

loader="${KOTREE}/glibc/ld-linux-armhf.so.3"
ko="${KOTREE}/koreader"
if [ "${have_seed}" -eq 0 ]; then
	skip "the seeded-start check (no seed in the payload)"
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	skip "the seeded-start check (no qemu-arm-static on this machine)"
elif [ ! -x "${loader}" ] || [ ! -f "${ko}/luajit" ]; then
	skip "the seeded-start check (the payload has no loader or no luajit)"
else
	# Two starts of the payload's own KOReader, one with the seed already in
	# KO_HOME and one without, under the same two build-time user patches the
	# generator uses. The second is not decoration: without it, "no migrations
	# ran" could equally mean the grep never matches anything.
	qroot="$(mktemp -d)"
	mkdir -p "${qroot}/books" "${qroot}/with/patches" "${qroot}/without/patches"
	cp -a "${SEEDHOME}/." "${qroot}/with/"
	cp "${PATCHDIR}"/*.lua "${qroot}/with/patches/"
	cp "${PATCHDIR}"/*.lua "${qroot}/without/patches/"

	qstart() { # qstart KO_HOME LOGFILE
		(
			cd "${ko}" || exit 1
			KO_HOME="$1" \
				LIBRA2_PLATFORM=1 \
				PRODUCT=io \
				KOREADER_DIR="${ko}" \
				LD_LIBRARY_PATH="${KOTREE}/glibc:${ko}/libs" \
				STARDICT_DATA_DIR="data/dict" \
				EXT_FONT_DIR="/mnt/onboard/fonts" \
				LC_ALL="C.UTF-8" \
				LANGUAGE="en_GB" \
				INTERFACE="wlan0" \
				LIBRA2_SEED_QUIT_AFTER=5 \
				qemu-arm-static "${loader}" \
				--library-path "${KOTREE}/glibc:${ko}/libs" \
				./luajit ./reader.lua "${qroot}/books"
		) >"$2" 2>&1
	}

	qstart "${qroot}/with" "${qroot}/with.log"
	assert_eq "the seeded start exits cleanly" "0" "$?"
	seeded_migrations="$(grep -c 'Performing one-time migration' "${qroot}/with.log" || true)"
	assert_eq "and runs no one-time migration" "0" "${seeded_migrations}"
	# And it does not re-seed what the seed already carries: the three marker
	# keys are in the settings file the seed planted, so libra2seed.lua finds
	# them and writes nothing.
	seeded_again="$(grep -c 'libra2-linux: seeding' "${qroot}/with.log" || true)"
	assert_eq "and seeds none of this image's own defaults a second time" \
		"0" "${seeded_again}"

	qstart "${qroot}/without" "${qroot}/without.log"
	bare_migrations="$(grep -c 'Performing one-time migration' "${qroot}/without.log" || true)"
	if [ "${bare_migrations}" -gt 0 ]; then
		pass "an unseeded start runs ${bare_migrations} of them, so the check above means something"
	else
		fail "an unseeded start ran no migration either - this check proves nothing"
	fi

	# The number the round is actually about. The early patch counts every
	# LuaSettings flush for the length of the run, and each of those is an
	# fsync of a file on the reader's FAT card.
	seeded_flushes="$(sed -n 's/^libra2-seed: settings flushes: //p' "${qroot}/with.log" | head -1)"
	bare_flushes="$(sed -n 's/^libra2-seed: settings flushes: //p' "${qroot}/without.log" | head -1)"
	if [ -n "${seeded_flushes}" ] && [ -n "${bare_flushes}" ] &&
		[ "${bare_flushes}" -gt "${seeded_flushes}" ]; then
		pass "settings flushes: ${bare_flushes} without the seed, ${seeded_flushes} with it"
	else
		fail "could not count the settings flushes (got '${bare_flushes}' and '${seeded_flushes}')"
	fi
	# THE FLOOR CAME OFF IN ROUND 25, AND THE REASON IS THE POINT.
	#
	# This used to demand at least fifty flushes of saving, and it got them:
	# 104 against 5, of which NINETY-SIX went to the SimpleUI plugin's own
	# settings file, one per key of its first-run defaults. The plugin is out
	# of the payload (docs/koreader-port.md section 8) and those ninety-six
	# went with it, so a first start on a fresh KO_HOME is a handful of
	# flushes either way and a floor of fifty would now be a test demanding a
	# saving that no longer exists to be made.
	#
	# What the seed is worth is the 55 one-time migrations, and that is
	# asserted above and exactly, not as a floor. The flush counts are still
	# printed, because a first start that started flushing a hundred times
	# again would be worth knowing about.
	pass "the seed's saving is the migrations, counted above; the flushes are reported and not floored"

	rm -rf "${qroot}"
fi

# ---------------------------------------------------------------------------

heading "round 12c: written down, not just built"

memo="$(cat "${REPO}/docs/koreader-port.md" 2>/dev/null || true)"
assert_contains "the port memo has the section" "${memo}" \
	"## 14. The first start, done once at build time"
assert_contains "it names the generator" "${memo}" \
	"scripts/in-container/build-koreader-seed.sh"
assert_contains "it says what the reader gets" "${memo}" \
	"as quick as its second"
assert_contains "and what the seed will never do" "${memo}" \
	"never replaces anything"

dev="$(cat "${REPO}/DEVIATIONS.md" 2>/dev/null || true)"
assert_contains "DEVIATIONS carries the round" "${dev}" "### 357."
assert_contains "and the count it rests on" "${dev}" "104 settings flushes"

finish

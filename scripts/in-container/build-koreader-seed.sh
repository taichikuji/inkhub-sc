#!/usr/bin/env bash
#
# scripts/in-container/build-koreader-seed.sh - do KOReader's first start here,
# once, so a reader's device does not have to do it.
#
# THE MEASUREMENT THIS EXISTS FOR (DEVIATIONS 350, bench, dev unit, build 246).
# The first KOReader start after a card wipe took 23 seconds against 5.9 warm.
# The 17 seconds in between are not the reader's books being indexed: they are
# regenerable state being made for the first time. KOReader runs every one-time
# migration since 2020, and every settings write on that path is a LuaSettings
# flush, which fsyncs a file on a FAT partition on eMMC.
#
# Counted here rather than estimated, by wrapping LuaSettings:flush for the
# length of the run. Round 12c measured 104 flushes on a first start, 96 of
# them to the SimpleUI plugin's own settings file, against 5 with this seed in
# KO_HOME. Round 25 took SimpleUI out of the payload (docs/koreader-port.md
# section 8), so those 96 are gone with it and what is left is KOReader's own
# first start: this script reports the number every run rather than repeating
# a figure that has moved.
#
# WHAT THIS SCRIPT DOES. It runs the payload's own KOReader once, under
# qemu-arm-static, with KO_HOME pointed at a scratch directory, and keeps what
# that produced. Not a list of keys somebody typed out: the real reader.lua,
# the real migration file, the real plugin scan, the real seed our own
# frontend/libra2seed.lua writes (patches 0016, 0017 and 0019). Two
# KOReader user patches (scripts/in-container/koreader-seed/) stand the panel
# and the two evdev nodes down and ask UIManager to leave once the first screen
# is up; both are deleted out of the result. The headers of those two files
# have the argument for each stand-in.
#
# WHAT IT STRIPS, AND WHY EACH ONE. Three keys and one file:
#
#   device_id            reader.lua:42-46 writes a random uuid on the first
#                        start. Shipping one would give every device on earth
#                        the same identity. KOReader writes a fresh one when
#                        the key is absent, which is exactly what we want.
#   extra_plugin_paths   PluginLoader writes KO_HOME/plugins/ into it when the
#                        key is absent (frontend/pluginloader.lua:193-198), so
#                        the seed would carry the build container's scratch
#                        path. Absent, the device writes its own.
#   lastdir              the directory the file manager was showing, which here
#                        is the scratch books folder.
#   auto_suspend_timeout_seconds and autoshutdown_timeout_seconds
#                        autosuspend.koplugin's two idle timers, which its init
#                        writes into the settings file from its own defaults -
#                        fifteen minutes and three days - because
#                        LuaSettings:readSetting(key, default) stores the
#                        default when the key is absent. Those two numbers
#                        belong to the reader's power.conf and to nothing else:
#                        koreader-launch.sh writes them from that file before
#                        every start, so the launcher's Energy saving rows
#                        govern the book (DEVIATIONS 377). Shipping upstream's
#                        pair in the seed would be a second copy of a setting
#                        this round exists to have only one of, sitting in the
#                        image where somebody would eventually read it as the
#                        answer. auto_standby_timeout_seconds is NOT stripped:
#                        it is -1, standby is off, and that is what we want.
#   settings/battery_stats.lua
#                        two CLOCK_MONOTONIC timestamps taken in the build
#                        container. The plugin ships disabled (patch 0017) and
#                        the numbers would be meaningless to a reader who
#                        turned it on.
#
# AND WHAT IT REFUSES TO SHIP. cache/fontlist/fontinfo.dat, KOReader's font
# list cache, does not travel and this is measured rather than assumed:
# FontList keys every entry on the font file's st_ctime
# (frontend/fontlist.lua:150) and every copy of the payload gives those files
# new ctimes. Timed in this container: the scan is 0.028 s with a cache the
# tree's own ctimes match and 0.087 s after the tree is copied, which is the
# same as no cache at all. The reader's own /mnt/onboard/fonts is a second
# reason: it is different on every card. So the font scan stays on the device
# and this script says so instead of shipping a cache that would be thrown
# away.
#
# The last thing it does is refuse to write a seed that mentions its own
# scratch directory anywhere, in text or in a database.
#
# Usage: build-koreader-seed.sh [PAYLOAD_TREE]   (default /out/dl/koreader/app-tree)
set -euo pipefail

die() {
	printf 'build-koreader-seed: error: %s\n' "$*" >&2
	exit 1
}
say() {
	printf '==> %s\n' "$*"
}

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
patchsrc="${here}/koreader-seed"
tree="${1:-/out/dl/koreader/app-tree}"
ko="${tree}/koreader"
loader="${tree}/glibc/ld-linux-armhf.so.3"

[ -d "${tree}" ] || die "no payload tree at ${tree} (run scripts/fetch-koreader.sh)"
[ -f "${ko}/reader.lua" ] || die "${tree} has no koreader/reader.lua"
[ -f "${ko}/luajit" ] || die "${tree} has no koreader/luajit"
[ -x "${loader}" ] || die "${tree} has no glibc/ld-linux-armhf.so.3"
[ -d "${patchsrc}" ] || die "no ${patchsrc} - the two build-time user patches live there"

command -v qemu-arm-static >/dev/null 2>&1 ||
	die "no qemu-arm-static. This step runs the payload's own ARM luajit and
has to be run inside the build container (docker/Dockerfile installs it)."

# The seed's own name inside the payload comes from payload.conf, so the
# wrapper, the image build and this script all read one file rather than
# carrying three copies of a directory name.
pinconf="${LIBRA2_PAYLOAD_CONF:-/repo/mainline/apps/koreader/payload.conf}"
[ -f "${pinconf}" ] || die "no ${pinconf} - PAYLOAD_SEED_DIR lives there"
seed_rel="$(sed -n 's/^PAYLOAD_SEED_DIR=//p' "${pinconf}" | head -1)"
[ -n "${seed_rel}" ] || die "${pinconf} names no PAYLOAD_SEED_DIR="

seed="${tree}/${seed_rel}"

scratch="$(mktemp -d)"
trap 'rm -rf "${scratch}"' EXIT
kohome="${scratch}/ko_home"
books="${scratch}/books"
log="${scratch}/first-start.log"
mkdir -p "${kohome}/patches" "${books}"
cp "${patchsrc}"/*.lua "${kohome}/patches/"

# --- the first start ----------------------------------------------------------

# The same environment koreader-launch.sh exports on the device, so the run
# that produces the seed is the run the device would have made. PRODUCT=io is
# the Libra 2's codename (kobo/device.lua getCodeName), LANGUAGE=en_GB is the
# house language the wrapper sets, and the argument is a directory because the
# wrapper always passes one (the books folder, or the file a reader tapped).
say "running KOReader's first start under qemu-arm-static"
set +e
(
	cd "${ko}" || exit 1
	KO_HOME="${kohome}" \
		LIBRA2_PLATFORM=1 \
		PRODUCT=io \
		KOREADER_DIR="${ko}" \
		LD_LIBRARY_PATH="${tree}/glibc:${ko}/libs" \
		STARDICT_DATA_DIR="data/dict" \
		EXT_FONT_DIR="/mnt/onboard/fonts" \
		LC_ALL="C.UTF-8" \
		LANGUAGE="en_GB" \
		INTERFACE="wlan0" \
		LIBRA2_SEED_QUIT_AFTER="${LIBRA2_SEED_QUIT_AFTER:-5}" \
		qemu-arm-static "${loader}" \
		--library-path "${tree}/glibc:${ko}/libs" \
		./luajit ./reader.lua "${books}"
) >"${log}" 2>&1
rc=$?
set -e
[ "${rc}" -eq 0 ] || {
	tail -30 "${log}" >&2
	die "the first start exited ${rc}; the tail of its log is above"
}

# It has to have DONE the work, or the seed is an empty promise. Both counts
# are read out of KOReader's own log lines rather than inferred from the files.
ko_migrations="$(grep -c 'Performing one-time migration' "${log}" || true)"
# Round 25: the second count used to be SimpleUI's eight settings migrations,
# which were the proof that a plugin's init had run. The plugin is gone and the
# thing that has to have run in its place is our own seed, so the proof is its
# own log lines: patch 0017's is the one that must appear, because it is the
# only one of the three whose value is a table the settings file can be read
# for afterwards.
seed_lines="$(grep -c 'libra2-linux: seeding' "${log}" || true)"
[ "${ko_migrations}" -gt 0 ] ||
	die "the run performed no one-time migration at all - it did not reach reader.lua:168"
[ "${seed_lines}" -gt 0 ] ||
	die "frontend/libra2seed.lua seeded nothing - reader.lua did not call it, so
the payload's patches 0016, 0017 and 0019 are not in this tree"
say "the run performed ${ko_migrations} KOReader migrations and wrote ${seed_lines} of this image's own seeds"
grep '^libra2-seed: ' "${log}" | sed 's/^/    /' || true

# The artefacts the timer has to have waited for. Named one at a time so a
# short LIBRA2_SEED_QUIT_AFTER fails here, loudly, with the file in the
# message, rather than shipping a seed with a hole in it.
for f in settings.reader.lua \
	defaults.custom.lua \
	settings/gestures.lua \
	settings/statistics.sqlite3 \
	settings/bookinfo_cache.sqlite3; do
	[ -f "${kohome}/${f}" ] ||
		die "the first start produced no ${f}. Raise LIBRA2_SEED_QUIT_AFTER
(currently ${LIBRA2_SEED_QUIT_AFTER:-5} seconds) and run this again."
done

# --- strip --------------------------------------------------------------------

say "stripping the keys that belong to one device and not to an image"
# Through KOReader's own LuaSettings, so what comes out is byte-for-byte the
# format KOReader wrote and will read back.
(
	cd "${ko}" || exit 1
	KO_HOME="${kohome}" \
		LD_LIBRARY_PATH="${tree}/glibc:${ko}/libs" \
		qemu-arm-static "${loader}" \
		--library-path "${tree}/glibc:${ko}/libs" \
		./luajit -e '
			require("setupkoenv")
			local LuaSettings = require("luasettings")
			local s = LuaSettings:open(os.getenv("KO_HOME") .. "/settings.reader.lua")
			for _, k in ipairs({"device_id", "extra_plugin_paths", "lastdir",
			                    "auto_suspend_timeout_seconds",
			                    "autoshutdown_timeout_seconds"}) do
				s:delSetting(k)
			end
			s:flush()
		'
) >/dev/null || die "could not strip the per-device keys out of settings.reader.lua"

rm -rf "${kohome}/patches"
rm -f "${kohome}/settings/battery_stats.lua"
# Empty after the migrations, and it could not be used if it were not: the
# header has the ctime measurement.
rm -rf "${kohome}/cache/fontlist"
# LuaSettings:backup renames a settings file to .old when it is more than a
# minute old; nothing here is, but a stray backup would be dead weight in the
# payload and on p1.
find "${kohome}" -name '*.old' -delete

# Every file LuaSettings writes starts with a comment naming its own absolute
# path (frontend/util.lua writeToFile, lua_dofile_ready). That path is this
# container's scratch directory, and it is the only place the scratch directory
# survives in the text. Rewritten to the seed-relative name: the line is a
# comment, KOReader replaces it with the real path on the first save, and the
# seed is left with no absolute path in it at all.
while IFS= read -r f; do
	rel="${f#"${kohome}/"}"
	tmp="${f}.rewrite"
	{
		printf -- '-- %s\n' "${rel}"
		tail -n +2 "${f}"
	} >"${tmp}"
	mv -f "${tmp}" "${f}"
done < <(find "${kohome}" -type f -name '*.lua')

# --- the guard ----------------------------------------------------------------

# The two idle timers, checked rather than assumed. autosuspend.koplugin writes
# its own defaults into the settings file at init, so a strip step that stopped
# working would ship fifteen minutes and three days into every image and
# nothing would say so until a reader noticed their book sleeping at a time
# they never chose.
for k in auto_suspend_timeout_seconds autoshutdown_timeout_seconds; do
	if grep -q "\[\"${k}\"\]" "${kohome}/settings.reader.lua"; then
		die "the seed still carries ${k}; that number is power.conf's and the
wrapper writes it before every start (DEVIATIONS 377)"
	fi
done

# A seed that names the machine it was built on is a bug that would only show
# up on a reader's device. -a so a database is searched as text too.
leaks="$(grep -rlaF "${scratch}" "${kohome}" || true)"
[ -z "${leaks}" ] ||
	die "the seed mentions the build container's scratch directory in: ${leaks}"

# --- write it out -------------------------------------------------------------

rm -rf "${seed}" "${seed}.tmp"
mkdir -p "${seed}.tmp"
cp -a "${kohome}" "${seed}.tmp/home"

ko_version="$(sed -n 's/^LIBRA2_KOREADER_VERSION=//p' "${tree}/.libra2-payload" 2>/dev/null | head -1)"
migration_date="$(sed -n 's/^local CURRENT_MIGRATION_DATE = //p' \
	"${ko}/frontend/ui/data/onetime_migration.lua" | head -1)"
[ -n "${migration_date}" ] ||
	die "could not read CURRENT_MIGRATION_DATE out of the tree's onetime_migration.lua"
seeded_date="$(sed -n 's/.*\["last_migration_date"\] = \([0-9]*\).*/\1/p' \
	"${seed}.tmp/home/settings.reader.lua" | head -1)"
[ "${seeded_date}" = "${migration_date}" ] ||
	die "the seed's last_migration_date is '${seeded_date}', the tree's is '${migration_date}'"

files="$(find "${seed}.tmp/home" -type f | wc -l | tr -d ' ')"
bytes="$(du -sk "${seed}.tmp/home" | cut -f1)"
flushes="$(sed -n 's/^libra2-seed: settings flushes: //p' "${log}" | head -1)"

{
	echo "LIBRA2_SEED_KOREADER_VERSION=${ko_version}"
	echo "LIBRA2_SEED_LAST_MIGRATION_DATE=${migration_date}"
	echo "LIBRA2_SEED_KOREADER_MIGRATIONS=${ko_migrations}"
	echo "LIBRA2_SEED_LIBRA2_SEEDS=${seed_lines}"
	echo "LIBRA2_SEED_FIRST_START_FLUSHES=${flushes:-unknown}"
	echo "LIBRA2_SEED_FILES=${files}"
	echo "LIBRA2_SEED_STRIPPED=device_id extra_plugin_paths lastdir auto_suspend_timeout_seconds autoshutdown_timeout_seconds settings/battery_stats.lua cache/fontlist"
	echo "LIBRA2_SEED_BUILT=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
} >"${seed}.tmp/.libra2-seed"

mv "${seed}.tmp" "${seed}"
say "seed ready: ${seed}/home (${files} files, ${bytes} KiB)"
say "it takes ${flushes:-?} settings flushes off a fresh device's first start"

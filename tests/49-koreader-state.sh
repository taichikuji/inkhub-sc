#!/usr/bin/env bash
#
# Where KOReader keeps the reader's library, and whether a p1 flash can take it.
#
# The bug this file exists for: KO_HOME was LIBRA2_STATE_DIR on p1, and
# docs/apps.md declares everything there cache-class and its loss on a p1
# rebuild deliberate. Collections, history, reading statistics and every
# setting the reader had changed were therefore destroyed by every
# `fastboot flash rootfs`, silently, with nothing in the system considering it
# an error. The wrapper now puts KO_HOME on p3.
#
# These assertions drive the REAL mainline/apps/koreader/koreader-launch.sh
# against a synthetic card, rather than asserting about a copy of its logic -
# the same choice tests/43-input-helper.sh makes for the input decoder. The
# payload is a stub whose "glibc loader" records the environment it was handed
# and exits 0, so the wrapper runs its whole path, start to finish, without
# needing KOReader or an ARM machine.
#
# Several assertions match literal script text, so single quotes are the point
# and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WRAPPER="${REPO}/mainline/apps/koreader/koreader-launch.sh"

# ---------------------------------------------------------------------------

heading "the wrapper is there and parses"

if [ -f "${WRAPPER}" ]; then
	pass "koreader-launch.sh exists"
else
	fail "koreader-launch.sh is missing"
	finish
	exit 1
fi

if sh -n "${WRAPPER}" 2>/dev/null; then
	pass "koreader-launch.sh parses under the shell that will run it"
else
	fail "koreader-launch.sh does not parse"
fi

heading "the p1 state directory is no longer KO_HOME"

if grep -q '^KO_HOME="\${state}"' "${WRAPPER}"; then
	fail 'KO_HOME is still the p1 state directory - a flash still eats the library'
else
	pass 'KO_HOME is no longer bound straight to the p1 state directory'
fi

if grep -q 'LIBRA2_STATE_DIR' "${WRAPPER}"; then
	pass 'the p1 state directory is still used (the log belongs there)'
else
	fail 'LIBRA2_STATE_DIR vanished entirely - the log has nowhere to go'
fi

# ---------------------------------------------------------------------------
# A stub payload. The wrapper checks for reader.lua, luajit and the glibc
# loader before it does anything else, then execs the loader; making the loader
# a script that records its environment turns the whole wrapper into something
# a test can run.

make_payload() {
	appdir="$1"
	record="$2"
	mkdir -p "${appdir}/koreader" "${appdir}/glibc"
	: >"${appdir}/koreader/reader.lua"
	: >"${appdir}/koreader/luajit"
	cat >"${appdir}/glibc/ld-linux-armhf.so.3" <<-EOF
		#!/bin/sh
		# Stand-in for the glibc loader: record what the wrapper set up, and
		# succeed, so the wrapper takes its normal exit path.
		printf '%s\n' "\${KO_HOME}" >"${record}"
		exit 0
	EOF
	chmod 0755 "${appdir}/glibc/ld-linux-armhf.so.3"
}

# run_wrapper ROOT MOUNTED [DATA_DIR] -> prints the KO_HOME the wrapper chose
#
# ROOT is a scratch directory standing in for the whole device: ROOT/onboard is
# p3, ROOT/state is the p1 state directory. MOUNTED says whether the synthetic
# /proc/mounts claims p3 is up. DATA_DIR, when given, is the contract's own
# LIBRA2_DATA_DIR, which the launcher sets only when the card is really there
# (round 22, docs/apps.md section 4).
run_wrapper() {
	root="$1"
	mounted="$2"
	data="${3:-}"

	mkdir -p "${root}/onboard" "${root}/state" "${root}/app" "${root}/books"
	make_payload "${root}/app" "${root}/ko_home"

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
		LIBRA2_DATA_DIR="${data}" \
		PATH="/usr/bin:/bin" \
		sh "${WRAPPER}" >"${root}/said" 2>&1

	cat "${root}/ko_home" 2>/dev/null || printf 'NOTHING RECORDED\n'
}

# ---------------------------------------------------------------------------

heading "with the card mounted, the library lands on p3"

ROOT1="$(mktemp -d)"
GOT1="$(run_wrapper "${ROOT1}" mounted)"
assert_eq "KO_HOME is the card's own directory" \
	"${ROOT1}/onboard/libra2-linux/koreader" "${GOT1}"

if [ -d "${ROOT1}/onboard/libra2-linux/koreader" ]; then
	pass "the durable directory was created on the card"
else
	fail "the durable directory was not created"
fi

# The whole point: this path is on p3, so it is NOT under the p1 state
# directory that a flash rebuilds.
case "${GOT1}" in
"${ROOT1}/state"*) fail "KO_HOME is still inside the p1 state directory" ;;
*) pass "KO_HOME is outside the p1 state directory a flash rebuilds" ;;
esac

heading "with the card missing, it says so instead of pretending"

ROOT2="$(mktemp -d)"
GOT2="$(run_wrapper "${ROOT2}" unmounted)"
assert_eq "KO_HOME falls back to the p1 state directory" \
	"${ROOT2}/state" "${GOT2}"

# The dangerous outcome this guards against: with p3 unmounted, the mount point
# is an ordinary empty directory on p1, so writing "to the card" would silently
# write to the very partition the move exists to escape.
if [ -d "${ROOT2}/onboard/libra2-linux/koreader" ]; then
	fail "it created a library directory on an unmounted mount point"
else
	pass "nothing was written to the unmounted mount point"
fi

heading "round 22: the contract's own LIBRA2_DATA_DIR is taken when there is one"

# Reader round 11 gave the contract a durable directory and handed it to every
# app; this wrapper is the app DEVIATIONS 419 named as still working its own
# out. It takes the variable now and keeps its own resolution for a bench run,
# a probe, and any launcher older than that round.
ROOT_D="$(mktemp -d)"
HANDED="${ROOT_D}/handed-to-us"
GOT_D="$(run_wrapper "${ROOT_D}" mounted "${HANDED}")"
assert_eq "KO_HOME is the directory the launcher handed over" "${HANDED}" "${GOT_D}"
assert_contains "and one line says which of the two answered" \
	"$(cat "${ROOT_D}/said" 2>/dev/null || true)" \
	"library home: the contract's LIBRA2_DATA_DIR"
if [ -d "${HANDED}" ]; then
	pass "the library was created there"
else
	fail "nothing was created at ${HANDED}"
fi
# And the resolution it replaces is NOT also used: two library directories on
# one card is the fault this variable exists to end.
if [ -d "${ROOT_D}/onboard/libra2-linux/koreader" ]; then
	fail "it made its own directory as well as the one it was handed"
else
	pass "and nothing was made at the path it works out for itself"
fi

# With no variable, the fallback, and it says so too.
ROOT_E="$(mktemp -d)"
GOT_E="$(run_wrapper "${ROOT_E}" mounted)"
assert_eq "with no LIBRA2_DATA_DIR the wrapper works it out as it always has" \
	"${ROOT_E}/onboard/libra2-linux/koreader" "${GOT_E}"
assert_contains "and the log says that is what happened" \
	"$(cat "${ROOT_E}/said" 2>/dev/null || true)" "no LIBRA2_DATA_DIR"

# The p3 check is unchanged, and it still governs: a variable set while the
# card is away would be a library written onto the partition the next update
# replaces. The launcher does not set one then, and this wrapper does not
# believe one that arrives anyway.
ROOT_F="$(mktemp -d)"
GOT_F="$(run_wrapper "${ROOT_F}" unmounted "${ROOT_F}/handed-to-us")"
assert_eq "with the card away it is still the p1 state directory" \
	"${ROOT_F}/state" "${GOT_F}"

rm -rf "${ROOT_D}" "${ROOT_E}" "${ROOT_F}"

heading "existing state on p1 is carried across, not orphaned"

ROOT3="$(mktemp -d)"
mkdir -p "${ROOT3}/state/settings" "${ROOT3}/state/cache/cr3cache" "${ROOT3}/state/ota"
printf 'return { start_with = "filemanager" }\n' >"${ROOT3}/state/settings.reader.lua"
printf 'return { favorites = {} }\n' >"${ROOT3}/state/settings/collection.lua"
printf 'not really a database\n' >"${ROOT3}/state/settings/statistics.sqlite3"
printf 'a big regenerable blob\n' >"${ROOT3}/state/cache/cr3cache/blob"
printf 'old log line\n' >"${ROOT3}/state/koreader.log"

run_wrapper "${ROOT3}" mounted >/dev/null
NEW3="${ROOT3}/onboard/libra2-linux/koreader"

for f in settings.reader.lua settings/collection.lua settings/statistics.sqlite3; do
	if [ -f "${NEW3}/${f}" ]; then
		pass "migrated ${f}"
	else
		fail "did not migrate ${f} - that is the reader's library"
	fi
done

assert_eq "the migrated settings file kept its contents" \
	'return { start_with = "filemanager" }' \
	"$(cat "${NEW3}/settings.reader.lua" 2>/dev/null)"

heading "the regenerable bulk is not dragged onto the card"

for d in cache ota; do
	if [ -e "${NEW3}/${d}" ]; then
		fail "${d} was migrated - it is regenerable and should not be copied"
	else
		pass "${d} was not migrated"
	fi
done

if [ -e "${NEW3}/koreader.log" ]; then
	fail "the log was migrated - it is rotated noise and belongs on p1"
else
	pass "the log was not migrated"
fi

heading "nothing on the device was destroyed to do it"

for f in settings.reader.lua settings/collection.lua; do
	if [ -f "${ROOT3}/state/${f}" ]; then
		pass "the original ${f} is still on p1"
	else
		fail "the original ${f} was removed - a half-finished move loses data"
	fi
done

heading "migration happens once, and does not overwrite later edits"

# The reader changes a setting on the card, then the wrapper runs again. The
# stale p1 copy must not be copied back over it.
printf 'return { start_with = "favorites" }\n' >"${NEW3}/settings.reader.lua"
run_wrapper "${ROOT3}" mounted >/dev/null
assert_eq "a second run leaves the card's own copy alone" \
	'return { start_with = "favorites" }' \
	"$(cat "${NEW3}/settings.reader.lua" 2>/dev/null)"

if [ -f "${NEW3}/.libra2-migrated" ]; then
	pass "the migration marker is written so it runs exactly once"
else
	fail "no migration marker - the copy would be attempted on every launch"
fi

heading "a fresh device needs no migration and still gets a home"

ROOT4="$(mktemp -d)"
GOT4="$(run_wrapper "${ROOT4}" mounted)"
assert_eq "KO_HOME on a device with no previous state" \
	"${ROOT4}/onboard/libra2-linux/koreader" "${GOT4}"
if [ -f "${ROOT4}/onboard/libra2-linux/koreader/.libra2-migrated" ]; then
	pass "the marker is written even when there was nothing to migrate"
else
	fail "no marker on a fresh device - migration would be retried for ever"
fi

heading "the reasoning is written down where the next person will look"

for phrase in \
	'LuaSettings:backup' \
	'document_metadata_folder' \
	'vfat' \
	'cre_disk_cache_max_size'; do
	if grep -q "${phrase}" "${WRAPPER}"; then
		pass "the wrapper cites ${phrase}"
	else
		fail "the wrapper no longer explains ${phrase}"
	fi
done

heading "round 7f: the wrapper draws nothing and owns the exit codes"

# Comments stripped first. The wrapper explains this policy at length in prose
# now, and an explanation must not read as an invocation - the same rule
# tests/35-fbink-flags.sh applies to the init scripts and to pm.
# shellcheck disable=SC2001  # a regex sed handles it and bash expansion does not
wrapper_code="$(sed 's/#.*//' "${WRAPPER}")"

if grep -qE '\bfbink\b' <<<"${wrapper_code}"; then
	fail "the wrapper calls fbink again: $(grep -oE '\bfbink [^|;&"]*' <<<"${wrapper_code}" | head -1)"
else
	pass "the wrapper calls fbink nowhere"
fi
assert_not_contains "and the banner function is gone with it" "${wrapper_code}" \
	"banner()"

# The routing, asserted one code at a time. This is the whole contract the
# launcher and the reader depend on: 0 and 86 come home, 85 restarts a bounded
# number of times, 87 and 88 ask init.
assert_contains "87 asks init to reboot, by absolute path" "${wrapper_code}" \
	"/sbin/reboot"
assert_contains "88 asks init to power off, by absolute path" "${wrapper_code}" \
	"/sbin/poweroff"
assert_contains "86 says why it is coming back rather than going quiet" \
	"${wrapper_code}" "USBMS requested"
assert_contains "and the restart loop is still bounded" "${wrapper_code}" \
	"max_restarts=3"

# NEVER the forced applets. -f skips init, so rcK never runs: no splash, no
# clean stop of the daemons, no unmount, and on a kernel with no power-off
# handler the syscall is a no-op that only kills the caller. That is the
# failure the owner photographed.
assert_not_contains "it never runs the forced poweroff" "${wrapper_code}" \
	"poweroff -f"
assert_not_contains "and never the forced reboot" "${wrapper_code}" \
	"reboot -f"

# The findings behind that, so the next person does not have to re-measure
# them on a device that will not come back.
for phrase in \
	'quit(88)' \
	'common_settings_menu_table.lua' \
	'reparented to init'; do
	if grep -q "${phrase}" "${WRAPPER}"; then
		pass "the wrapper records ${phrase}"
	else
		fail "the wrapper no longer records ${phrase}"
	fi
done

heading "round 8e: the battery reads one file, and nothing derives a second"

# The report was 0% in KOReader. The cause was that nothing on the device
# published a state of charge at all: the bd71828 driver never read the OCV
# curve our own device tree carries, because the MFD cell it binds to has no
# firmware node. The fix is the kernel's, so that KOReader, the launcher,
# powerd and fastfetch all read ONE file. What is asserted here is that the
# two halves exist and that the KOReader half did NOT grow a second copy of
# the mapping.
KPATCH="${REPO}/mainline/patches/0023-power-supply-bd71828-capacity-from-the-monitored-battery.patch"
P0012="${REPO}/mainline/apps/koreader/patches/0012-kobo-powerd-loud-about-a-missing-capacity.patch"

assert_file "the kernel patch is in the tree" "${KPATCH}"
kp="$(cat "${KPATCH}" 2>/dev/null || true)"
assert_contains "it patches the bd71828 power driver" "${kp}" \
	"--- a/drivers/power/supply/bd71828-power.c"
assert_contains "it adds the capacity property" "${kp}" \
	"+	POWER_SUPPLY_PROP_CAPACITY,"
assert_contains "it computes it from the monitored battery's own curve" "${kp}" \
	"power_supply_batinfo_ocv2cap"
# The whole bug in one line: without the parent's fwnode the core never finds
# monitored-battery, and battery_info stays NULL.
assert_contains "and it falls back to the PMIC node the cell does not carry" \
	"${kp}" "dev_fwnode(pdev->dev.parent)"
# Absent, not zero. A battery reporting a plausible 0% is one somebody's
# low-battery policy will act on.
assert_contains "a board with no curve gets an error, not a plausible zero" \
	"${kp}" "ENODATA"

assert_file "the KOReader patch is in the set" "${P0012}"
b0012="$(cat "${P0012}" 2>/dev/null || true)"
assert_contains "0012 patches the kobo powerd" "${b0012}" \
	"--- a/frontend/device/kobo/powerd.lua"
assert_contains "0012 stops the silent zero" "${b0012}" \
	"unchecked_read_int_file"
assert_contains "and says so in the log" "${b0012}" "logger.warn"
# The thing this patch must NOT do. A percentage derived here would be a third
# copy of one table on the device; patch 0002's header states the rule.
assert_not_contains "0012 does not derive a percentage of its own" "${b0012}" \
	"ocv-capacity-table-0 itself, the way"
assert_not_contains "and reads no device tree" "${b0012}" \
	"+.*proc/device-tree"

# en-GB, and why it is the environment and not a seeded setting: on a fresh
# library there is no setting to seed, and reader.lua reads it before any
# plugin loads.
if grep -q '^LANGUAGE="en_GB"' "${WRAPPER}"; then
	pass "the wrapper sets the house language"
else
	fail "the wrapper no longer sets LANGUAGE=en_GB"
fi
if grep -q 'LC_ALL LANGUAGE' "${WRAPPER}"; then
	pass "and exports it, which is the half that is easy to forget"
else
	fail "LANGUAGE is set but not exported - KOReader would never see it"
fi
for phrase in \
	'reader.lua:56' \
	'frontend/gettext.lua:488-497'; do
	if grep -q "${phrase}" "${WRAPPER}"; then
		pass "the wrapper cites ${phrase}"
	else
		fail "the wrapper no longer explains ${phrase}"
	fi
done

if [ -d "${OUT}/dl/koreader/app-tree" ]; then
	kopowerd="${OUT}/dl/koreader/app-tree/koreader/frontend/device/kobo/powerd.lua"
	assert_file "cache: the kobo powerd is there" "${kopowerd}"
	pw="$(cat "${kopowerd}" 2>/dev/null || true)"
	assert_contains "cache: patch 0012 is applied" "${pw}" \
		"libra2_no_capacity_warned"
	assert_not_contains "cache: and the silent read is gone" "${pw}" \
		"return self:read_int_file(self.batt_capacity_file)"
	# It still returns a number. BasePowerD:getCapacity and every battery
	# widget in the tree assume one, so a nil here is a crash, not a gap.
	assert_contains "cache: it still returns a number when the file is absent" \
		"${pw}" "return 0"
else
	skip "no KOReader payload cache on this machine: patch 0012 is asserted in the tree only where there is one"
fi

memo8e="$(cat "${REPO}/docs/koreader-port.md" 2>/dev/null || true)"
assert_contains "the port memo records the measured numbers" "${memo8e}" \
	"voltage_now\` 4188000"
assert_contains "and that no device tree change was needed" "${memo8e}" \
	"No device tree change was needed"
apps8e="$(cat "${REPO}/docs/apps.md" 2>/dev/null || true)"
assert_contains "the app contract says how to find the pack" "${apps8e}" \
	"whose \`type\` is"
# Round 14f turned this assertion round. It used to pin "libra2-powerd does not
# run on this image", which was true from round 5a' to round 16a because
# S45libra2-power was a stub. The stub is gone, the daemon starts at boot, and
# the contract has to say the live thing rather than the parked one (DEVIATIONS
# 376). What still matters is that section 7a is not read as a promise about a
# daemon nobody has started, so the sentence is pinned either way.
assert_contains "and says the daemon behind section 7 is running" "${apps8e}" \
	"libra2-powerd runs on this image from round 14f"
assert_not_contains "and no longer says it does not" "${apps8e}" \
	"libra2-powerd does not run on this image"
# The second half of that paragraph was a fault waiting for whoever unparked
# the daemon: powerd looked for its pack by the stock kernel's node name, so
# every reading on mainline was unknown. It finds supplies by type now, and the
# contract must not still be telling app authors to expect the bug.
assert_contains "and records that the battery lookup is by type now" "${apps8e}" \
	"finds the pack, the mains and the USB"

heading "the launcher holds its own state to the same rule"

# THE SAME LESSON, APPLIED TO THE LAUNCHER. A reader's home screen - which app
# is in the reader cell, which in the terminal cell, which widget is in the
# fourth - is durable state, not cache, exactly as KOReader's library is. It
# therefore lives on the card and not on p1, and the mount is checked before
# it is trusted, because /mnt/onboard with p3 absent is an ordinary directory
# on the very partition the move exists to escape.
#
# The round trip itself, including a simulated p1 wipe, is a unit test:
# mainline/src/libra2-launcher2/libra2-ui/src/prefs.rs, home_choices_survive_a_p1_wipe.
# What is asserted here is that the wrapper's rule and the launcher's rule are
# the same rule, since the two are only ever going to drift apart in one
# direction.
PREFS="${REPO}/mainline/src/libra2-launcher2/libra2-ui/src/prefs.rs"
if [ -f "${PREFS}" ]; then
	pass "the launcher's preference store exists"
else
	fail "no prefs.rs - the home screen has nowhere durable to live"
fi
# Grepped straight off the file rather than through a pipeline. `grep -q`
# stops at the first match and the writer upstream takes SIGPIPE, which under
# `set -o pipefail` makes the whole pipeline exit 141 - a check that would
# quietly report "not found" for a pattern that is right there.
if grep -q 'is_mounted(&table' "${PREFS}"; then
	pass "it checks /proc/mounts, the same check the wrapper makes"
else
	fail "the launcher trusts the mount point without checking it is mounted"
fi

# The unmounted case is the one that matters, and the answer must be to write
# NOTHING. A file on p1 would look durable, would be destroyed by the next
# flash, and would shadow the real one when the card came back.
if grep -q 'Store { dir: None, mount: None' "${PREFS}"; then
	pass "with the card absent it saves nothing anywhere"
else
	fail "the launcher falls back to writing preferences somewhere - on p1 that is a silent loss"
fi

if grep -q 'MACHINERY: &str = "libra2-linux"' "${PREFS}"; then
	pass "and it lands under our own directory on the card, beside the library"
else
	fail "the preference file is not under the machinery directory the rest of p3 uses"
fi

# The wrapper's mount point and the launcher's have to be the same one, or a
# reader ends up with a library on the card and a home screen on p1.
if grep -q 'LOG_MOUNTPOINT:-/mnt/onboard' "${WRAPPER}"; then
	pass "the wrapper takes its mount point from layout.conf"
else
	fail "the wrapper no longer reads LOG_MOUNTPOINT"
fi
if grep -q 'BOOKS_MOUNT: &str = "/mnt/onboard"' \
	"${REPO}/mainline/src/libra2-launcher2/libra2-ui/src/sysfs.rs"; then
	pass "and the launcher means the same partition by it"
else
	fail "the launcher and the wrapper disagree about where the card is"
fi

rm -rf "${ROOT1}" "${ROOT2}" "${ROOT3}" "${ROOT4}"

# ---------------------------------------------------------------------------

heading "round 9d: KOReader is told which interface, and drives the same radio"

# Two halves of one change, and the port memo says why neither works alone
# (docs/koreader-port.md section 10): with the scripts replaced but no
# INTERFACE, every NetworkMgr state read watches eth0; with INTERFACE but
# Kobo's own scripts, device.lua:1123 tears down a connection this system
# had just made.

wroot="$(mktemp -d)"
mkdir -p "${wroot}/onboard" "${wroot}/state" "${wroot}/app/koreader" \
	"${wroot}/app/glibc" "${wroot}/books"
: >"${wroot}/app/koreader/reader.lua"
: >"${wroot}/app/koreader/luajit"
cat >"${wroot}/app/glibc/ld-linux-armhf.so.3" <<EOF
#!/bin/sh
# Stand-in for the glibc loader: dump the environment KOReader would have
# started in, which is the only place INTERFACE can be checked.
env >"${wroot}/env"
exit 0
EOF
chmod 0755 "${wroot}/app/glibc/ld-linux-armhf.so.3"
cat >"${wroot}/layout.conf" <<EOF
LOG_MOUNTPOINT=${wroot}/onboard
LOG_SUBDIR=libra2-linux
WIFI_IFACE=wlan0
EOF
printf 'proc /proc proc rw 0 0\n' >"${wroot}/mounts"

LIBRA2_LAYOUT="${wroot}/layout.conf" \
	LIBRA2_PROC_MOUNTS="${wroot}/mounts" \
	LIBRA2_APP_DIR="${wroot}/app" \
	LIBRA2_STATE_DIR="${wroot}/state" \
	LIBRA2_BOOKS_DIR="${wroot}/books" \
	PATH="/usr/bin:/bin" \
	sh "${WRAPPER}" >/dev/null 2>&1

wenv="$(cat "${wroot}/env" 2>/dev/null || true)"
# Without this, device.lua:1110 falls back to "eth0" and the control socket it
# composes is /var/run/wpa_supplicant/eth0, which is not the one
# S40libra2-wifi's -C opens.
assert_contains "the wrapper exports INTERFACE" "${wenv}" "INTERFACE=wlan0"
# It comes from layout.conf rather than being written down twice.
assert_contains "and takes it from WIFI_IFACE" "$(cat "${WRAPPER}")" \
	'INTERFACE="${WIFI_IFACE:-wlan0}"'

cat >"${wroot}/layout.conf" <<EOF
LOG_MOUNTPOINT=${wroot}/onboard
LOG_SUBDIR=libra2-linux
WIFI_IFACE=wlan9
EOF
rm -f "${wroot}/env"
LIBRA2_LAYOUT="${wroot}/layout.conf" \
	LIBRA2_PROC_MOUNTS="${wroot}/mounts" \
	LIBRA2_APP_DIR="${wroot}/app" \
	LIBRA2_STATE_DIR="${wroot}/state" \
	LIBRA2_BOOKS_DIR="${wroot}/books" \
	PATH="/usr/bin:/bin" \
	sh "${WRAPPER}" >/dev/null 2>&1
assert_contains "a different interface in layout.conf is the one KOReader gets" \
	"$(cat "${wroot}/env" 2>/dev/null || true)" "INTERFACE=wlan9"

heading "patch 0014 replaces Kobo's four WiFi scripts"

PATCH="${REPO}/mainline/apps/koreader/patches/0014-kobo-wifi-scripts-call-libra2-wifi.patch"
assert_file "the patch is in the series" "${PATCH}"
patch_text="$(cat "${PATCH}" 2>/dev/null || true)"

for f in enable-wifi.sh disable-wifi.sh obtain-ip.sh release-ip.sh; do
	assert_contains "it replaces ${f}" "${patch_text}" "+++ b/${f}"
done
# Upstream's own restore-wifi-async.sh calls ./enable-wifi.sh and
# ./obtain-ip.sh and waits for wpa_state=COMPLETED in between, which is correct
# against these replacements as it stands. A fifth rewritten script would be a
# fifth thing to keep in step for no gain.
assert_not_contains "and leaves restore-wifi-async.sh alone" "${patch_text}" \
	"+++ b/restore-wifi-async.sh"

# The whole point: one implementation of turning this radio on, whoever asked.
assert_contains "enabling goes through the helper the launcher uses" \
	"${patch_text}" "+exec /usr/sbin/libra2-wifi on"
assert_contains "and so does disabling" "${patch_text}" \
	"+exec /usr/sbin/libra2-wifi off"

# Nothing of Kobo's world may survive in the replacements: those paths and
# ioctls do not exist here, and a leftover would fail silently.
plus="$(grep '^+' <<<"${patch_text}" | grep -v '^+++' || true)"
for gone in "ntx_io" "sdio_wifi_pwr" "WIFI_MODULE" 'drivers/${PLATFORM}' \
	".kobo/wpa_supplicant.conf" "wmtWifi" "dhcpcd"; do
	if grep -qF "${gone}" <<<"${plus}"; then
		# The prose in these files names dhcpcd to say it is not here;
		# only a line that would RUN it is a failure.
		if grep -vE '^\+[[:space:]]*#' <<<"${plus}" | grep -qF "${gone}"; then
			fail "the replacements still carry Kobo's ${gone}"
		else
			pass "${gone} appears only in a comment saying it is not here"
		fi
	else
		pass "no ${gone} in the replacements"
	fi
done

# The four new files, reconstructed out of the patch and parsed by the shell
# that will run them. They are unpacked into an app payload rather than living
# in this tree, so this is the only place a bashism in them can be caught.
prooot="$(mktemp -d)"
# Kept and context lines both: a unified diff of a whole-file replacement
# still shares the lines the two files happen to have in common, and a
# reconstruction that took only the added ones would drop every "fi".
awk -v dir="${prooot}" '
	/^\+\+\+ b\// { name = substr($2, 3); next }
	/^--- a\// { next }
	/^@@/ { inhunk = 1; next }
	inhunk && name != "" && (/^[+ ]/ || $0 == "") {
		print substr($0, 2) >(dir "/" name)
	}
' "${PATCH}"
for f in enable-wifi.sh disable-wifi.sh obtain-ip.sh release-ip.sh; do
	if [ -s "${prooot}/${f}" ]; then
		if out="$(busybox sh -n "${prooot}/${f}" 2>&1)"; then
			pass "the new ${f} parses under busybox sh"
		else
			fail "the new ${f} does not parse: ${out}"
		fi
	else
		fail "could not reconstruct ${f} from the patch"
	fi
done
# The DHCP client's lifetime belongs to one owner. These two signal the udhcpc
# S40libra2-wifi started rather than starting and killing clients of their own.
assert_contains "obtain-ip asks the running client to renew" \
	"$(cat "${prooot}/obtain-ip.sh" 2>/dev/null || true)" "kill -USR1"
assert_contains "release-ip releases the lease rather than killing the client" \
	"$(cat "${prooot}/release-ip.sh" 2>/dev/null || true)" "kill -USR2"
rm -rf "${prooot}" "${wroot}"

# ---------------------------------------------------------------------------

heading "round 17a: the daemon stands down while KOReader is in front"

# THE GAP THIS CLOSES. From build 284 libra2-powerd sleeps this device on its
# own, and pm asks the launcher for the sleep card and falls back to the splash
# when it does not arrive (DEVIATIONS 376). Inside a book the launcher is parked
# in `launch` with no framebuffer, so that request always times out, the splash
# lands on top of the page, and on the way up nothing tells KOReader the panel
# changed. So while KOReader runs it owns sleep, and the way it says so is
# powerd's own nosuspend hook file, which stops a DELIBERATE sleep as well as
# the idle clock (powerd_core.c, pd_timer_hold).
#
# Driven, not read: the REAL wrapper against a synthetic card, with a stub
# loader that records whether the hook file existed at the moment it ran.

# make_sleep_payload APPDIR RECORD INHIBIT
#
# The stub loader is called TWICE per run now - once for the timer mirror and
# once for reader.lua - so it writes a numbered file per call rather than one
# file, and records the two things only it can see: the environment the mirror
# was handed, and whether the hook file was on the floor at that instant.
make_sleep_payload() {
	appdir="$1"
	record="$2"
	inhibit="$3"
	mkdir -p "${appdir}/koreader" "${appdir}/glibc"
	: >"${appdir}/koreader/reader.lua"
	: >"${appdir}/koreader/luajit"
	cat >"${appdir}/glibc/ld-linux-armhf.so.3" <<-EOF
		#!/bin/sh
		n=0
		while [ -f "${record}.\${n}" ]; do n=\$((n + 1)); done
		{
			printf 'KO_HOME=%s\n' "\${KO_HOME}"
			printf 'AUTOSUSPEND=%s\n' "\${LIBRA2_AUTOSUSPEND_SECONDS-unset}"
			printf 'AUTOSHUTDOWN=%s\n' "\${LIBRA2_AUTOSHUTDOWN_SECONDS-unset}"
			if [ -e "${inhibit}" ]; then
				printf 'INHIBIT=present\n'
			else
				printf 'INHIBIT=absent\n'
			fi
		} >"${record}.\${n}"
		exit 0
	EOF
	chmod 0755 "${appdir}/glibc/ld-linux-armhf.so.3"
}

# run_sleep_wrapper ROOT [POWER_CONF_BODY]
#
# ROOT/inhibit is the hook file, ROOT/run.0 the mirror's record and ROOT/run.1
# reader.lua's. A power.conf body is written only when one is given, so the
# "no file at all" case is a real absent file and not an empty one.
run_sleep_wrapper() {
	root="$1"
	mkdir -p "${root}/onboard/libra2-linux" "${root}/state" "${root}/app" \
		"${root}/books"
	make_sleep_payload "${root}/app" "${root}/run" "${root}/inhibit"
	cat >"${root}/layout.conf" <<-EOF
		LOG_MOUNTPOINT=${root}/onboard
		LOG_SUBDIR=libra2-linux
		POWER_INHIBIT_NAME=libra2-nosuspend
		POWER_CONF_NAME=power.conf
		POWER_SLEEP_AFTER_MINUTES=10
		POWER_POWEROFF_AFTER_MINUTES=60
	EOF
	printf '/dev/mmcblk0p3 %s vfat rw 0 0\n' "${root}/onboard" >"${root}/mounts"
	if [ "$#" -ge 2 ]; then
		printf '%s' "$2" >"${root}/onboard/libra2-linux/power.conf"
	fi
	LIBRA2_LAYOUT="${root}/layout.conf" \
		LIBRA2_PROC_MOUNTS="${root}/mounts" \
		LIBRA2_APP_DIR="${root}/app" \
		LIBRA2_STATE_DIR="${root}/state" \
		LIBRA2_BOOKS_DIR="${root}/books" \
		LIBRA2_POWER_INHIBIT_FILE="${root}/inhibit" \
		PATH="/usr/bin:/bin" \
		sh "${WRAPPER}" >/dev/null 2>&1
}

SROOT="$(mktemp -d)"
run_sleep_wrapper "${SROOT}"

# The hook has to be there for BOTH luajit runs: the mirror is the first thing
# that touches the settings file and a sleep in the middle of it is the same
# accident as a sleep in the middle of a page.
assert_contains "the hook file is held while the timer mirror runs" \
	"$(cat "${SROOT}/run.0" 2>/dev/null || true)" "INHIBIT=present"
assert_contains "and while KOReader itself runs" \
	"$(cat "${SROOT}/run.1" 2>/dev/null || true)" "INHIBIT=present"

# And gone afterwards, or the device never sleeps again until a reboot.
if [ -e "${SROOT}/inhibit" ]; then
	fail "the hook file outlived the wrapper - the device would never sleep again"
else
	pass "and it is gone once the wrapper has exited"
fi

heading "round 17a: a hold that was already there is not ours to take away"

# Something else - an install, `pm inhibit`, a person with a reason - is
# holding sleep off. Taking their hold away when KOReader exits would be worse
# than never taking one. This is libra2-update's hold_sleep_off rule, word for
# word.
SROOT2="$(mktemp -d)"
mkdir -p "${SROOT2}"
: >"${SROOT2}/inhibit"
run_sleep_wrapper "${SROOT2}"
if [ -e "${SROOT2}/inhibit" ]; then
	pass "somebody else's hook file survives the run"
else
	fail "the wrapper removed a hook file it did not create"
fi
assert_contains "and the wrapper says whose it is not" "$(cat "${WRAPPER}")" \
	"something else is already holding sleep off"

heading "round 17a: one timer setting, and it is power.conf's"

# KOReader's autosuspend plugin keeps its two timeouts in SECONDS and treats
# anything at or below zero as off, which is what its own Disable button writes
# (-1). Two settings for one behaviour is how a device comes to sleep at a time
# nobody chose, so the wrapper writes power.conf's numbers into the plugin's
# keys before every start.

# mirrored ROOT -> the AUTOSUSPEND/AUTOSHUTDOWN pair the mirror was handed
mirrored() {
	sed -n 's/^AUTOSUSPEND=//p;s/^AUTOSHUTDOWN=//p' "$1/run.0" 2>/dev/null |
		tr '\n' ' ' | sed 's/ *$//'
}

assert_eq "with no power.conf at all, layout.conf's 10 and 60 minutes" \
	"600 3600" "$(mirrored "${SROOT}")"

SR3="$(mktemp -d)"
run_sleep_wrapper "${SR3}" "$(printf 'idle_minutes = 5\npower_off_minutes=90\n')"
assert_eq "a reader's own two numbers, in seconds" \
	"300 5400" "$(mirrored "${SR3}")"

SR4="$(mktemp -d)"
run_sleep_wrapper "${SR4}" "$(printf 'idle_minutes=never\npower_off_minutes=0\n')"
# never and 0 are the same setting, and both are the plugin's own -1. 0 is not
# a fallback: it is what power.conf has meant since round 2b.
assert_eq "never and 0 are both the plugin's own off value" \
	"-1 -1" "$(mirrored "${SR4}")"

SR5="$(mktemp -d)"
run_sleep_wrapper "${SR5}" "$(printf '# a comment\r\n\nidle_minutes = 3  \r\nidle_minutes=7\n  power_off_minutes\t=\t15\n')"
# libra2-powerd's parser, rule for rule: CRLF and surrounding whitespace
# stripped, comments and blank lines skipped, tabs around the = allowed, and
# the LAST line naming a key wins. Two parsers that disagree about one file is
# how a device and a book come to sleep at different times.
assert_eq "the last line naming a key wins, CRLF and tabs and all" \
	"420 900" "$(mirrored "${SR5}")"

SR6="$(mktemp -d)"
run_sleep_wrapper "${SR6}" "$(printf 'idle_minutes=soon\npower_off_minutes=999999\n')"
# A value it cannot make sense of is said out loud and the layout.conf default
# is used, which is what libra2-powerd does with the same line rather than
# refusing to run. 999999 is outside powerd's own 0..100000 minutes.
assert_eq "a value that is not a number, and one out of range, fall to the defaults" \
	"600 3600" "$(mirrored "${SR6}")"

# The write goes through KOReader's OWN LuaSettings, never a sed at a
# serialised Lua table, and the two numbers reach it through the environment so
# that nothing read off a FAT partition is ever evaluated as Lua.
wrapper_now="$(cat "${WRAPPER}")"
assert_contains "the mirror runs KOReader's own LuaSettings" "${wrapper_now}" \
	'local LuaSettings = require("luasettings")'
assert_contains "on the settings file KO_HOME names" "${wrapper_now}" \
	'LuaSettings:open(os.getenv("KO_HOME")'
assert_contains "writing the plugin's suspend timeout" "${wrapper_now}" \
	"auto_suspend_timeout_seconds"
assert_contains "and its power-off timeout" "${wrapper_now}" \
	"autoshutdown_timeout_seconds"
assert_contains "with the numbers coming in through the environment" \
	"${wrapper_now}" 'os.getenv("LIBRA2_AUTOSUSPEND_SECONDS")'
# Only when something changed, so a start that changes nothing does not fsync a
# file on vfat for no reason.
assert_contains "and it only flushes when a value actually changed" \
	"${wrapper_now}" "if changed then s:flush() end"

rm -rf "${SROOT}" "${SROOT2}" "${SR3}" "${SR4}" "${SR5}" "${SR6}"

finish

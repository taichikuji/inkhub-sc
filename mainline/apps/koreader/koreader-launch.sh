#!/bin/sh
#
# koreader-launch.sh - run KOReader under the libra2-linux app contract.
# Round 5c-2 (docs/koreader-port.md; the contract is docs/apps.md).
#
# What this replaces: upstream's platform/kobo/koreader.sh, which is
# written for Nickel's world (pkill nickel, fbdepth bit-depth juggling,
# OTA-updater plumbing). Its two jobs we do keep are recreated here in
# contract terms: the environment KOReader needs, and the restart loop
# around its documented exit codes.
#
# The runtime: the p1 rootfs is static musl with NO dynamic loader, and
# every binary in the KOReader release is glibc-dynamic asking for
# /lib/ld-linux-armhf.so.3. The app therefore ships its own glibc under
# ./glibc (nine files, scripts/fetch-koreader.sh), and this wrapper runs
# luajit via that loader EXPLICITLY - so it works even if the build's
# /lib/ld-linux-armhf.so.3 convenience symlink is missing. The symlink
# (created by build-p1-image.sh) plus the exported LD_LIBRARY_PATH are
# what let KOReader's OWN child processes (sdcv, its bundled fbink, ...)
# run without this wrapper's help.
#
# EXIT CODES, AND WHY THIS WRAPPER OWNS THE OUTCOME RATHER THAN KOReader.
# The routing is: 0 back to the launcher, 85 restart (bounded, below),
# 86 back to the launcher with a line saying why, 87 /sbin/reboot,
# 88 /sbin/poweroff. Three findings behind it, all measured on the dev
# unit on 2026-09-01 and written up in DEVIATIONS 253.
#
#   1. KOReader's own power commands DO run. Kobo:powerOff spawns
#      "sleep 1 && poweroff -f &" and Kobo:reboot spawns
#      "sleep 1 && reboot &" (frontend/device/kobo/device.lua:1572-1588).
#      Under our explicit-loader invocation PATH is still
#      /usr/sbin:/usr/bin:/sbin:/bin, poweroff still resolves to
#      /sbin/poweroff, os.execute returns 0, and the backgrounded subshell
#      is reparented to init and finishes its chain about a second AFTER
#      luajit has exited. Neither the loader nor the backgrounding is the
#      problem.
#   2. What "poweroff -f" does not do is go through init. -f means force,
#      do not signal init (busybox 1.37 poweroff usage), so it calls
#      reboot(RB_POWER_OFF) itself. rcK never runs, S21libra2-splash never
#      draws, the daemons are never stopped, p3 is never unmounted, and
#      nothing is written to any log we own - so from the outside a
#      forced power-off and a command that never fired look identical.
#      Worse, on this hardware the machine can come straight back:
#      bd71828_power_off writes the PMIC's hibernate state and VBUS is a
#      wake source, so a device powered off with the USB cable in wakes
#      up again (DEVIATIONS 249). The property that registers the handler
#      is present on this unit and in our DTS; the round-7f brief's
#      premise that it was missing is superseded by that item.
#   3. This build of KOReader cannot ask for a reboot in a way we could
#      hear anyway. On a Kobo both the Reboot and the Power off menu items
#      end in quit(88) (frontend/ui/uimanager.lua:88 and :106); 87 is
#      emitted only by the Cervantes "Start BQ reader app" item
#      (frontend/ui/elements/common_settings_menu_table.lua:26), which
#      does not exist here. 87 is routed below for the contract's sake and
#      because another app may use it, not because KOReader sends it.
#
# So the wrapper always runs the plain busybox command, never the forced
# one: /sbin/poweroff and /sbin/reboot signal init, init runs its
# ::shutdown actions, rcK draws the splash and stops the daemons, and only
# then does the machine go. Exiting instead returns to the launcher - that
# loop IS the way back (docs/apps.md 4).
#
# NOTHING HERE DRAWS. The banner this wrapper used to paint through fbink
# is gone: it wrote in the framebuffer's native landscape while the
# launcher renders portrait, so an exit code arrived on the glass sideways
# (round 7f; the rule is DEVIATIONS 238). The launcher logs the exit code
# and repaints, and the log below is the diagnosis.

app="${LIBRA2_APP_DIR:-$(pwd)}"
ko="${app}/koreader"
loader="${app}/glibc/ld-linux-armhf.so.3"
state="${LIBRA2_STATE_DIR:-/var/lib/libra2/koreader}"
log="${state}/koreader.log"

say() {
	printf 'koreader-launch: %s\n' "$*"
	logger -t koreader-launch "$*" 2>/dev/null || true
	return 0
}

# Loud in the log and straight back to the launcher. There is nothing to
# put on the glass: the launcher owns the panel again the moment we exit,
# and it repaints.
fail() {
	say "$*"
	say "returning to the launcher"
	exit 1
}

[ -f "${ko}/reader.lua" ] ||
	fail "no payload: image was built without the KOReader cache (run scripts/fetch-koreader.sh, then mkp1)"
[ -f "${ko}/luajit" ] || fail "payload has no luajit"
[ -x "${loader}" ] || fail "payload has no glibc loader"

mkdir -p "${state}" 2>/dev/null || true
# One rotation, so the log cannot eat the state dir.
if [ -f "${log}" ] && [ "$(wc -c <"${log}" | tr -d ' ')" -gt 1048576 ]; then
	mv -f "${log}" "${log}.1" 2>/dev/null || true
fi

# --- where KOReader's library lives, and why it moved -------------------------
#
# THE BUG THIS FIXES. KO_HOME used to be LIBRA2_STATE_DIR, which is on p1, and
# docs/apps.md declares everything there cache-class and says its loss on a p1
# rebuild is BY DESIGN. That is the right rule for a scroll position and the
# wrong one for a library: every `fastboot flash rootfs` silently destroyed the
# reader's collections, history, statistics and every setting they had ever
# changed. Nothing warned, because from the contract's point of view nothing
# was wrong.
#
# WHAT WAS ACTUALLY AT RISK, stated precisely rather than dramatically. Per
# document reading position, bookmarks and highlights were NEVER at risk:
# docsettings.lua reads `document_metadata_folder` with a default of "doc"
# (frontend/docsettings.lua:102,121), so a book's sidecar is written as
# <book>.sdr NEXT TO the book - already on p3, already surviving a flash. What
# a flash did destroy is everything in KO_HOME itself:
#
#   settings.reader.lua          every global setting, and the history list
#   settings/collection.lua      Collections and Favourites (readcollection.lua:10)
#   settings/statistics.sqlite3  reading statistics (statistics.koplugin:27)
#   settings/vocabulary_builder.sqlite3
#   settings/bookinfo_cache.sqlite3   the cover browser's extracted metadata
#   styletweaks/ patches/ plugins/ clipboard/ screenshots/ data/
#
# Small in bytes, and exactly the things a reader would be upset to lose.
#
# WHY THE WHOLE DIRECTORY MOVES RATHER THAN A DURABLE HALF OF IT. The obvious
# design is to leave KO_HOME on p1 and point the durable parts at p3, keeping
# the regenerable cache off the FAT partition. It cannot be done safely, and
# the reason is one file.
#
# p3 is vfat, so no symlink can be CREATED on it - that kills "KO_HOME on p3
# with cache symlinked back to p1" outright. The mirror image, "KO_HOME on p1
# with the durable entries symlinked out to p3", works for directories, which
# nothing renames. It does NOT work for settings.reader.lua, which sits at the
# top level of KO_HOME and is the single most valuable file in it.
# LuaSettings:backup (frontend/luasettings.lua:252-266) renames that file to
# .old whenever it is more than sixty seconds old, and util.writeToFile then
# creates a fresh one with io.open(path,"wb"). A symlink there is renamed away
# and replaced by a real file on p1 the first time the settings are saved -
# and because the rename is conditional on that sixty-second age, it would
# survive some saves and not others. Intermittently losing a reader's settings
# is worse than losing them predictably, so that design is rejected outright.
#
# A copy-in/copy-out around the run was the other candidate, and it has a hole
# this wrapper cannot close. KOReader's own power-off spawns
# `sleep 1 && poweroff -f &` from inside Lua (kobo/device.lua, Kobo:powerOff)
# and that orphan survives luajit: it is reparented to init and fires about a
# second later, which is to say at an arbitrary point in whatever this wrapper
# is doing at the time (measured, round 7f; see the header). -f does not go
# through init, so nothing gets a chance to finish. A copy-out racing that is a
# copy-out that is sometimes half done, and replacing one silent data-loss path
# with another is not a fix.
#
# So KO_HOME goes to p3 whole. What that costs is the cache, and the cost is
# small and worth naming: cr3cache is bounded by cre_disk_cache_max_size, which
# defaults to 64 MB (credocument.lua:87), and DocCache prunes itself by size.
# So this puts a bounded ~64 MB regenerable cache on the partition with about
# 24 GB free instead of the one with about 222 MB free. That is the better way
# round, not a concession: p1 is the scarce partition here. It lands under our
# own machinery directory, so nothing appears in the reader's books area.
#
# The clean split, if it is ever wanted, is an eighth entry in patches/: give
# datastorage.lua a getCacheDir() honouring an environment variable and point
# the six call sites at it (doccache, credocument, fontlist, coverbrowser,
# coverimage, filemanagermenu). That is this tree's existing mechanism for
# bending KOReader, and it is the only thing that would move the cache without
# a symlink, a bind mount or a sync.

# layout.conf names the FAT partition and our directory on it, the same way
# libra2-appsync finds its drop point. Sourced rather than hardcoded so one
# file keeps deciding where p3 is.
# Both paths below are overridable for the same reason sysfs::is_mounted takes
# its /proc/mounts path as an argument rather than baking it in: it is what
# lets tests/49-koreader-state.sh drive this exact code against a synthetic
# card instead of asserting about a copy of it.
layout="${LIBRA2_LAYOUT:-/etc/libra2-linux/layout.conf}"
if [ -r "${layout}" ]; then
	# shellcheck source=/dev/null
	. "${layout}"
fi
onboard="${LOG_MOUNTPOINT:-/mnt/onboard}"
machinery="${LOG_SUBDIR:-libra2-linux}"

# THE CONTRACT ANSWERS THIS NOW, AND THIS ONLY ANSWERS IT WHEN THE CONTRACT
# DOES NOT.
#
# Reader round 11 gave docs/apps.md section 4 a `LIBRA2_DATA_DIR`: the durable
# home the launcher makes and hands an app, set ONLY when p3 is really mounted
# and the directory is really there. It exists because two apps in a row worked
# their own durable home out and this wrapper is the first of them (DEVIATIONS
# 419, which names this file). So when the launcher has said where the library
# goes, that is where it goes.
#
# The resolution below stays as the fallback, and it is not a formality: this
# wrapper is run by hand on a bench, by tools/page-turn-probe.sh, and by any
# launcher older than the round that added the variable. One line says which
# of the two answered, because "the library is not where I left it" is the
# question this log gets asked.
if [ -n "${LIBRA2_DATA_DIR:-}" ]; then
	durable="${LIBRA2_DATA_DIR}"
	say "library home: the contract's LIBRA2_DATA_DIR, ${durable}"
else
	durable="${onboard}/${machinery}/koreader"
	say "library home: worked out from ${layout}, ${durable} (no LIBRA2_DATA_DIR)"
fi

# The Wi-Fi interface, from the same file that names it for everything else.
#
# KOReader reads INTERFACE out of the environment and falls back to "eth0"
# when it is not there (frontend/device/kobo/device.lua:1110), which is what
# it did on this device until round 9d: every NetworkMgr state read looked at
# an interface that does not exist, and the control socket it composed from it
# (/var/run/wpa_supplicant/eth0) was not the one wpa_supplicant opens. With
# WIFI_IFACE exported here, that socket path is /var/run/wpa_supplicant/wlan0,
# which is exactly what S40libra2-wifi's -C gives wpa_supplicant.
#
# It is exported HERE and not written into a patch on purpose: layout.conf is
# where this device's interface name is decided, and a second copy of it inside
# the payload would be a second thing to get wrong. Patch 0014 is the other
# half of the same change - Kobo's four Wi-Fi scripts, replaced by calls into
# /usr/sbin/libra2-wifi. Neither half works without the other: docs/
# koreader-port.md section 10 has the argument.
INTERFACE="${WIFI_IFACE:-wlan0}"

# --- sleep, while a book is in front (round 17a) ------------------------------
#
# WHAT WAS WRONG. From build 284 this device sleeps on its own: libra2-powerd
# watches the input nodes, a short power press or ten idle minutes runs
# /usr/sbin/pm, and pm asks the launcher for the sleep card and falls back to
# the splash when the card does not arrive (DEVIATIONS 376). That is right on
# the launcher's own pages and wrong here. While KOReader is in front the
# launcher is parked in `launch` with no framebuffer, so pm's card request
# always times out and the splash lands on top of the page; and on the way back
# up nothing tells KOReader the panel changed, so the splash sits on the glass
# until the reader taps something. Reading is the main case of the whole sleep
# gate and it was the one case that did not work.
#
# WHAT THIS WRAPPER DOES ABOUT IT. Two things, and between them KOReader owns
# sleep for exactly as long as it is running, the way it does on every other
# Kobo:
#
#   1. it creates libra2-powerd's nosuspend hook file before luajit starts and
#      removes it on every path out, including a crash. That file is the one
#      inhibitor which stops a DELIBERATE sleep as well as the idle clock -
#      not just the timer, but the power button and the cover too
#      (powerd_core.c, pd_timer_hold and pd_decide) - so the daemon stands
#      down completely and there are never two things deciding.
#
#   2. it writes the two idle timeouts from power.conf into KOReader's own
#      autosuspend plugin before every start, so the reader sets "Sleep after"
#      and "Power off after" ONCE, on the launcher's Energy saving rows, and
#      the book obeys the same two numbers.
#
# The other half of the round is patch 0018, which gives KoboIo canSuspend back
# and wires Kobo:suspend to this kernel, and patch 0019, which seeds the sleep
# screen to the system's own splash. docs/power/sleep.md section 12 has the
# contract and the bench run that would prove it.

# The hook file, joined to /run or /var/run at run time - the choice every
# script that touches this file makes, because the stock Kobo rootfs has no
# /run (DEVIATIONS 28). Overridable for the same reason LIBRA2_LAYOUT and
# LIBRA2_PROC_MOUNTS are: it is what lets tests/49-koreader-state.sh drive this
# exact code instead of asserting about a copy of it.
if [ -d /run ]; then
	power_run_dir=/run
else
	power_run_dir=/var/run
fi
inhibit_file="${LIBRA2_POWER_INHIBIT_FILE:-${power_run_dir}/${POWER_INHIBIT_NAME:-libra2-nosuspend}}"
inhibit_ours=0

# The reader's own two numbers, from the file the launcher's Energy saving
# rows write and libra2-powerd reads (docs/apps.md section 7c). Absent means
# the defaults layout.conf carries, which are the same two numbers
# pd_config_defaults() has.
power_conf="${LIBRA2_POWER_CONF:-${onboard}/${machinery}/${POWER_CONF_NAME:-power.conf}}"
sleep_after_default="${POWER_SLEEP_AFTER_MINUTES:-10}"
power_off_after_default="${POWER_POWEROFF_AFTER_MINUTES:-60}"

# hold_sleep_off - take the hook, unless somebody else already has it.
#
# A file that was already there when this wrapper started is NOT ours and is
# left exactly where it is: something else - an install, `pm inhibit`, a
# person with a reason - is holding sleep off, and taking their hold away when
# KOReader exits would be worse than never taking one. The updater follows the
# same rule and says so at the same length (mainline/rootfs/usr/sbin/
# libra2-update, hold_sleep_off).
#
# Loud and never fatal. Refusing to open a book because a tmpfs would not take
# a zero-byte file helps nobody; what the reader would meet then is the daemon
# sleeping the device under them mid-page, and the log says so in advance.
hold_sleep_off() {
	if [ "${inhibit_ours}" = "1" ]; then
		return 0
	fi
	if [ -e "${inhibit_file}" ]; then
		say "something else is already holding sleep off, so this leaves it alone (${inhibit_file} exists)"
		return 0
	fi
	# `touch` and not `: >"${file}"`, and this is a bug that was caught rather
	# than avoided. In a POSIX shell a REDIRECTION error on a special builtin
	# is fatal to the shell: `if : >"${inhibit_file}" 2>/dev/null` does not
	# take the else branch when the file cannot be created, it exits the whole
	# script with status 2, and the 2>/dev/null does not even hide the message
	# because it is the shell's own. Measured on dash and on busybox ash: with
	# that line in, this wrapper died before KOReader started on any system
	# where /run is not writable. touch is an ordinary command, so a failure is
	# an exit status like any other.
	if touch "${inhibit_file}" 2>/dev/null; then
		inhibit_ours=1
		say "holding libra2-powerd off for this run; KOReader owns sleep while it is in front (${inhibit_file})"
	else
		say "WARNING: could not create ${inhibit_file}, so libra2-powerd may still sleep the device out from under the reader"
	fi
	return 0
}

# Invoked from a trap, which shellcheck cannot see, hence the directive.
# shellcheck disable=SC2317
release_sleep() {
	[ "${inhibit_ours}" = "1" ] || return 0
	rm -f "${inhibit_file}"
	inhibit_ours=0
	return 0
}

# conf_value KEY DEFAULT - the value power.conf gives KEY, or DEFAULT.
#
# The parser is libra2-powerd's, rule for rule, because two parsers that
# disagree about one file is how a reader ends up with a device and a book that
# sleep at different times (powerd_core.c, the pd_int_keys loop): a CRLF or any
# trailing whitespace is stripped, leading whitespace is stripped, an empty
# line or one starting with # is skipped, the split is at the FIRST '=', the
# key and the value are trimmed, and the LAST line naming a key wins.
#
# In awk rather than in shell on purpose. Trimming whitespace out of a line in
# busybox ash means either a character class in a pattern, which this tree does
# not rely on, or a pipeline, which would put the answer in a subshell.
conf_value() {
	if [ ! -r "${power_conf}" ]; then
		printf '%s\n' "$2"
		return 0
	fi
	awk -v key="$1" -v fallback="$2" '
		{
			line = $0
			sub(/\r$/, "", line)
			sub(/^[ \t]+/, "", line)
			sub(/[ \t]+$/, "", line)
			if (line == "" || substr(line, 1, 1) == "#") next
			eq = index(line, "=")
			if (eq == 0) next
			k = substr(line, 1, eq - 1)
			v = substr(line, eq + 1)
			sub(/[ \t]+$/, "", k)
			sub(/^[ \t]+/, "", v)
			sub(/[ \t]+$/, "", v)
			if (k == key) { found = v; have = 1 }
		}
		END {
			if (have == 1 && found != "") print found
			else print fallback
		}
	' "${power_conf}"
}

# timeout_seconds VALUE DEFAULT_MINUTES LABEL - minutes as autosuspend wants
# them, left in ts_out.
#
# It SETS A VARIABLE rather than printing one, which is not a style choice: it
# is loud about a value it cannot make sense of, and `say` writes to stdout, so
# in a command substitution every one of those warnings would end up inside the
# number. That is the shape of bug this tree keeps finding in pipelines
# (DEVIATIONS 208/210), arrived at from the other direction.
#
# The plugin keeps both of its timeouts in SECONDS and treats anything at or
# below zero as off, which is what its own Disable button writes: -1
# (plugins/autosuspend.koplugin/main.lua, _enabled and _enabledShutdown). So
# "never" and 0 both come out as -1 here. 0 is not a fallback either: it is
# what power.conf has meant since round 2b, and there are files in the field
# with it in.
#
# A value this cannot make sense of is said out loud and the layout.conf
# default is used, which is what libra2-powerd does with the same line rather
# than refusing to run. The range is powerd's own 0..100000 minutes.
timeout_seconds() {
	ts_value="$1"
	ts_default="$2"
	ts_label="$3"
	if [ "${ts_value}" = "never" ]; then
		ts_out="-1"
		return 0
	fi
	case "${ts_value}" in
	'' | *[!0-9]*)
		say "power.conf: ${ts_label} is \"${ts_value}\", which is neither a whole number of minutes nor the word never; using ${ts_default}"
		ts_value="${ts_default}"
		;;
	esac
	if [ "${ts_value}" -gt 100000 ]; then
		say "power.conf: ${ts_label} = ${ts_value} is outside 0..100000 minutes; using ${ts_default}"
		ts_value="${ts_default}"
	fi
	if [ "${ts_value}" -le 0 ]; then
		ts_out="-1"
	else
		ts_out="$((ts_value * 60))"
	fi
	return 0
}

# mirror_sync - one login for both readers on this card (round 30).
#
# The system reader and this one can share a reading position through
# KOReader's own sync server, and the point of the round is that a reader logs
# in ONCE. The account is the launcher's, on the card at
# ${SYNC_LAUNCHER}/${SYNC_ACCOUNT}, written by Settings, Connect over Wi-Fi,
# Reading progress sync; this puts the same three values into KOReader's own
# kosync plugin settings before every start.
#
# It is mirror_timers' shape and mirror_timers' rule: KOReader's copy is a
# MIRROR, so a reader who logs in inside KOReader keeps it for that session and
# the next start puts the launcher's account back. Two logins for one server is
# how a device comes to sync as somebody nobody chose.
#
# THE PASSWORD IS NEVER HERE. What travels is `userkey`, the MD5, which is what
# the protocol sends as x-auth-key and which is what KOReader's own doLogin
# computes before it sends anything. So this is the same value KOReader would
# have stored itself, and the password is not on this card at all.
#
# THROUGH KOREADER'S OWN LuaSettings, never from shell, for mirror_timers'
# reason: kosync.lua is a Lua table KOReader serialises, and a sed at it would
# be this tree writing a Lua parser in ash. The three values go in through the
# ENVIRONMENT and not into the text of the script, so nothing read off a FAT
# partition is ever evaluated as Lua.
#
# NO ACCOUNT IS AN ANSWER TOO. A card with no sync.conf, or one whose account
# has been logged out, clears KOReader's own key - because one logout serves
# both as well, and a KOReader still pushing to an account the reader has left
# would be the one thing this round must not do.
#
# Loud and not fatal, for mirror_timers' reason.
mirror_sync() {
	ms_account="${onboard}/${LOG_SUBDIR}/${SYNC_LAUNCHER_SUBDIR}/${SYNC_ACCOUNT_NAME}"
	ms_server=""
	ms_user=""
	ms_key=""
	if [ -r "${ms_account}" ]; then
		ms_server="$(sed -n 's/^[[:blank:]]*server[[:blank:]]*=[[:blank:]]*//p' \
			"${ms_account}" | head -n 1 | tr -d '\r')"
		ms_user="$(sed -n 's/^[[:blank:]]*username[[:blank:]]*=[[:blank:]]*//p' \
			"${ms_account}" | head -n 1 | tr -d '\r')"
		ms_key="$(sed -n 's/^[[:blank:]]*userkey[[:blank:]]*=[[:blank:]]*//p' \
			"${ms_account}" | head -n 1 | tr -d '\r')"
	fi
	LIBRA2_SYNC_SERVER="${ms_server}" \
		LIBRA2_SYNC_USERNAME="${ms_user}" \
		LIBRA2_SYNC_USERKEY="${ms_key}" \
		LIBRA2_SYNC_DEFAULT="${SYNC_DEFAULT_SERVER}" \
		LIBRA2_SYNC_SETTINGS="${SYNC_KOREADER_SETTINGS_SUBDIR}/${SYNC_KOREADER_SETTINGS_NAME}" \
		"${loader}" --library-path "${LD_LIBRARY_PATH}" \
		./luajit -e '
			require("setupkoenv")
			local lfs = require("libs/libkoreader-lfs")
			local LuaSettings = require("luasettings")
			local home = os.getenv("KO_HOME")
			local rel = os.getenv("LIBRA2_SYNC_SETTINGS")
			local dir = rel:match("(.*)/") or "."
			lfs.mkdir(home .. "/" .. dir)
			local s = LuaSettings:open(home .. "/" .. rel)
			local t = s:readSetting("settings", {})
			local user = os.getenv("LIBRA2_SYNC_USERNAME")
			local key = os.getenv("LIBRA2_SYNC_USERKEY")
			local server = os.getenv("LIBRA2_SYNC_SERVER")
			local default = os.getenv("LIBRA2_SYNC_DEFAULT")
			if user == "" then user = nil end
			if key == "" then key = nil end
			-- The public server is KOReaders own default, and it reaches it
			-- through api.json rather than through custom_server. Writing it
			-- in would be this device disagreeing with KOReader about a
			-- string they already agree on.
			if server == "" or server == default then server = nil end
			local want = { username = user, userkey = key, custom_server = server }
			local changed = false
			for k, v in pairs(want) do
				if t[k] ~= v then t[k] = v; changed = true end
			end
			-- Sync while reading, so that KOReaders half of the account
			-- behaves the way the system readers half does.
			if key ~= nil and t.auto_sync ~= true then
				t.auto_sync = true
				changed = true
			end
			if changed then
				s:saveSetting("settings", t)
				s:flush()
			end
			print("libra2: kosync " .. (changed and "written" or "already agreed") ..
			      ": user=" .. tostring(user) ..
			      " server=" .. tostring(server or default))
		' >>"${log}" 2>&1 ||
		say "WARNING: could not write the sync account into ${KO_HOME}/${SYNC_KOREADER_SETTINGS_SUBDIR}/${SYNC_KOREADER_SETTINGS_NAME}; KOReader keeps whatever it had"
	return 0
}

# mirror_timers - write those two numbers into KOReader's own settings file.
#
# ONE TIMER SETTING, NOT TWO. KOReader's autosuspend plugin ships and is on
# (round 17a un-pruned it), and it keeps its timeouts in settings.reader.lua
# under auto_suspend_timeout_seconds and autoshutdown_timeout_seconds. Left
# alone it would use its own defaults - fifteen minutes and three days - so a
# reader who set "Sleep after" to five minutes would watch their book sleep at
# fifteen. This mirrors power.conf into those two keys before every start, so
# there is one place to set the timers and it is the launcher's page.
#
# It is a mirror and it says so: a reader who changes the timeout inside
# KOReader's own Auto power save menu keeps it for that session, and the next
# start puts power.conf's number back. That is deliberate rather than
# overlooked - two settings for one behaviour is how a device comes to sleep at
# a time nobody chose - and docs/apps.md section 7c and docs/power/sleep.md
# section 12 both say it in the reader's own words.
#
# THROUGH KOREADER'S OWN LuaSettings, never from shell. settings.reader.lua is
# a Lua table that KOReader serialises, and a sed at it would be this tree
# writing a Lua parser in ash. This is the same route the build-time seed uses
# for exactly the same reason (scripts/in-container/build-koreader-seed.sh, the
# strip step): the payload's own luajit, its own setupkoenv, its own
# LuaSettings, so what comes out is byte-for-byte the format KOReader wrote and
# will read back.
#
# The two numbers go in through the ENVIRONMENT and not into the text of the
# script, so nothing this wrapper read off a FAT partition is ever evaluated as
# Lua.
#
# It only flushes when something actually changed, which keeps a start that
# changes nothing from fsyncing a file on vfat for no reason.
#
# Loud and not fatal, for hold_sleep_off's reason: a book that will not open
# because a settings write failed is worse than a book whose idle timer is
# still yesterday's, and the log says which happened.
mirror_timers() {
	LIBRA2_AUTOSUSPEND_SECONDS="$1" \
		LIBRA2_AUTOSHUTDOWN_SECONDS="$2" \
		"${loader}" --library-path "${LD_LIBRARY_PATH}" \
		./luajit -e '
			require("setupkoenv")
			local LuaSettings = require("luasettings")
			local s = LuaSettings:open(os.getenv("KO_HOME") .. "/settings.reader.lua")
			local want = {
				auto_suspend_timeout_seconds = tonumber(os.getenv("LIBRA2_AUTOSUSPEND_SECONDS")),
				autoshutdown_timeout_seconds = tonumber(os.getenv("LIBRA2_AUTOSHUTDOWN_SECONDS")),
			}
			local changed = false
			for k, v in pairs(want) do
				if v == nil then error("libra2: no seconds given for " .. k) end
				if s:readSetting(k) ~= v then
					s:saveSetting(k, v)
					changed = true
				end
			end
			if changed then s:flush() end
			print("libra2: autosuspend " .. (changed and "written" or "already agreed") ..
			      ": suspend=" .. want.auto_suspend_timeout_seconds ..
			      "s poweroff=" .. want.autoshutdown_timeout_seconds .. "s")
		' >>"${log}" 2>&1 ||
		say "WARNING: could not write the idle timers into ${KO_HOME}/settings.reader.lua; the book keeps whatever it had"
	return 0
}

# Is p3 actually there? This check is the whole difference between a durable
# library and a silent lie. With p3 unmounted, /mnt/onboard is an ordinary
# empty directory on p1, so writing the library "to p3" would put it on the
# very partition the move exists to escape - and it would look like it had
# worked. Field 2 of /proc/mounts is the mount point.
p3_mounted() {
	awk -v m="${onboard}" '$2 == m { found = 1 } END { exit !found }' \
		"${LIBRA2_PROC_MOUNTS:-/proc/mounts}" 2>/dev/null
}

# migrate_state OLD NEW - carry an existing p1 library across, once.
#
# Copied rather than moved, and the original is left where it is. This runs on
# a device that already holds the only copy of somebody's collections, so the
# one unacceptable outcome is a half-finished move. A marker file makes it
# happen exactly once; cache and ota are skipped because they are regenerable
# and are the only bulky things in there.
migrate_state() {
	old="$1"
	new="$2"
	marker="${new}/.libra2-migrated"

	[ -f "${marker}" ] && return 0
	mkdir -p "${new}" 2>/dev/null || {
		say "cannot create ${new} - not migrating"
		return 1
	}
	if [ ! -d "${old}" ]; then
		: >"${marker}" 2>/dev/null || true
		return 0
	fi

	copied=0
	for entry in "${old}"/*; do
		[ -e "${entry}" ] || continue
		base="$(basename "${entry}")"
		case "${base}" in
		cache | ota) continue ;;
		# The log belongs with the cache: it is rotated, it is noise, and
		# it is the one thing in here that is written every second.
		koreader.log | koreader.log.1) continue ;;
		esac
		[ -e "${new}/${base}" ] && continue
		# cp -r, not cp -a: the destination is vfat, which carries no
		# ownership and no permission bits, so -a only produces warnings
		# about things it cannot preserve.
		if cp -r "${entry}" "${new}/${base}" 2>/dev/null; then
			copied=$((copied + 1))
		else
			say "could not migrate ${base} - it stays at ${old}"
		fi
	done

	: >"${marker}" 2>/dev/null || true
	if [ "${copied}" -gt 0 ]; then
		say "migrated ${copied} item(s) of library state from ${old} to ${new}"
		say "the originals were left at ${old} on purpose; nothing was deleted"
	fi
	return 0
}

# plant_seed SEEDHOME KOHOME - lay the build's first start into a fresh KO_HOME.
#
# WHAT THE SEED IS. KOReader's own first start, done once in the build
# container instead of once on every device that is set up
# (scripts/in-container/build-koreader-seed.sh; the measurement it exists for
# is DEVIATIONS 350, which timed a first start after a card wipe at 23 seconds
# against 5.9 warm; round 12c counted 104 settings flushes on that first start
# against 5 with this seed in place). The seed is a KO_HOME as KOReader left
# it: settings.reader.lua with every one-time migration already recorded as
# done, SimpleUI's own settings with its migrations run and its first-run
# defaults written, the gestures defaults, and the empty databases. It carries
# no font cache and the generator's header says why.
#
# ONLY INTO A FRESH KO_HOME, AND NEVER OVER ANYTHING. Two guards, and both are
# needed:
#
#   the marker, .libra2-seeded, so this happens exactly once. Without it a
#   reader who deleted a settings file to get KOReader's own default back
#   would have ours put in front of them again on the next start, which is the
#   lock the def()/gdef() contract exists to avoid (DEVIATIONS 333).
#
#   the per-file test, so a KO_HOME that already has a file keeps it, whole.
#   The unit is the file and not the key, because this is busybox ash and a
#   key-level merge would mean parsing Lua here. It comes to the same thing:
#   a file that survives keeps every key it has, and KOReader writes any key it
#   is missing itself, exactly as it does today.
#
# IT RUNS AFTER migrate_state, WHICH IS THE ORDER THAT MATTERS. A reader coming
# from an older image has their real library copied onto the card first; the
# seed then fills only what is still absent. Their settings.reader.lua wins,
# and KOReader runs whichever migrations that library actually needs.
plant_seed() {
	seedhome="$1"
	kohome="$2"
	seedmarker="${kohome}/.libra2-seeded"

	[ -f "${seedmarker}" ] && return 0
	if [ ! -d "${seedhome}" ]; then
		# Loud, not fatal. An image built before round 12c has no seed and
		# KOReader still starts perfectly well; it just pays for its own
		# first start the way it always did.
		say "no first-start seed at ${seedhome}; KOReader will do its own first start"
		return 0
	fi
	mkdir -p "${kohome}" 2>/dev/null || {
		say "cannot create ${kohome} - not planting the first-start seed"
		return 1
	}

	# find, not a glob: the seed is a tree several directories deep and it is
	# each file's relative path that has to be reproduced under KO_HOME.
	#
	# The list goes through a FILE and not a pipe on purpose. `find | while`
	# runs the loop body in a subshell, so the two counters below would come
	# back to zero the moment the loop ended and every line this prints would
	# be a lie. The list lives on p1, beside the log, because that directory
	# is ours and exists by here.
	seedlist="${state}/.libra2-seed-list"
	find "${seedhome}" -type f >"${seedlist}" 2>/dev/null || {
		say "cannot list ${seedhome} - not planting the first-start seed"
		rm -f "${seedlist}"
		return 1
	}

	planted=0
	kept=0
	while IFS= read -r src; do
		[ -n "${src}" ] || continue
		rel="${src#"${seedhome}/"}"
		dst="${kohome}/${rel}"
		if [ -e "${dst}" ]; then
			kept=$((kept + 1))
			continue
		fi
		mkdir -p "$(dirname "${dst}")" 2>/dev/null || true
		# cp -p, not cp -a: the card is vfat, which carries no ownership
		# and no permission bits, so -a only produces warnings about what
		# it cannot preserve.
		if cp -p "${src}" "${dst}" 2>/dev/null; then
			planted=$((planted + 1))
		else
			say "could not plant ${rel} into ${kohome}"
		fi
	done <"${seedlist}"
	rm -f "${seedlist}"

	: >"${seedmarker}" 2>/dev/null || true
	say "first start: planted ${planted} file(s) from ${seedhome}, left ${kept} already there"
	return 0
}

if p3_mounted; then
	migrate_state "${state}" "${durable}"
	KO_HOME="${durable}"
	say "library state: ${KO_HOME} (on the card, survives a p1 flash)"
else
	# Loud, and not fatal. Refusing to open a reader because a partition is
	# missing helps nobody, but a reader whose settings are about to be
	# thrown away by the next flash should be told so rather than find out
	# afterwards.
	KO_HOME="${state}"
	say "WARNING: ${onboard} is not mounted, so the library falls back to ${KO_HOME} on p1"
	say "WARNING: collections, history and settings kept there are LOST on the next p1 flash"
fi

# The seed's directory name comes from payload.conf, which ships in this app's
# own directory, so the wrapper, the image build and the assembler all read one
# file rather than carrying three copies of a name. Absent, plant_seed says so
# in the log and KOReader does its own first start.
seedconf="${app}/payload.conf"
seeddir=""
if [ -r "${seedconf}" ]; then
	seeddir="$(sed -n 's/^PAYLOAD_SEED_DIR=//p' "${seedconf}" | head -1)"
fi
if [ -n "${seeddir}" ]; then
	plant_seed "${app}/${seeddir}/home" "${KO_HOME}"
else
	say "payload.conf names no PAYLOAD_SEED_DIR; KOReader will do its own first start"
fi

# The contract environment in, KOReader's environment out:
#   KO_HOME          settings, collections, history and caches. Set above,
#                    on p3, so a p1 flash cannot take the reader's library
#                    with it; the long comment there has the whole argument
#   LIBRA2_PLATFORM  our probe patch's gate (patches/0001)
#   PRODUCT=io       the Libra 2 codename; getCodeName reads the env
#                    first (kobo/device.lua:1160) and :1807 dispatches
#                    "io" to the KoboIo table - no stock files needed
#   LD_LIBRARY_PATH  the shipped glibc + KOReader's own libs, inherited
#                    by every child it spawns
#   INTERFACE        the Wi-Fi interface, set above from layout.conf's
#                    WIFI_IFACE. Without it KOReader watches eth0
# STARDICT_DATA_DIR and EXT_FONT_DIR mirror upstream koreader.sh
# (:158,:161); the books live where the contract says they live.
#
# LANGUAGE=en_GB is the house language, set HERE and not in a settings file,
# because of when KOReader reads it. reader.lua:56 reads the `language`
# SETTING and applies it; before that line runs, `require("gettext")` has
# already consulted the environment, in the order LANGUAGE, LC_ALL,
# LC_MESSAGES, LANG (frontend/gettext.lua:488-497). So:
#
#   - a seeded setting would only take effect on the SECOND start, because
#     on the first one the settings file does not exist yet;
#   - the environment takes effect on the first start, which is the one
#     this round is about;
#   - and it does not overrule anybody. A reader who picks a language in
#     Settings writes the `language` setting, and reader.lua applies that
#     AFTER gettext has read the environment, so their choice wins on
#     every start from then on.
#
# LC_ALL stays "C.UTF-8" for byte handling, and cannot do this job: gettext
# would look for l10n/C.UTF-8 and find nothing. l10n/en_GB/koreader.mo does
# ship in the payload. SimpleUI carries its own catalogues and has no en_GB
# among them, so the plugin's own strings stay as its source English; only
# KOReader's are localised.
LIBRA2_PLATFORM=1
PRODUCT=io
KOREADER_DIR="${ko}"
LD_LIBRARY_PATH="${app}/glibc:${ko}/libs"
STARDICT_DATA_DIR="data/dict"
EXT_FONT_DIR="/mnt/onboard/fonts"
LC_ALL="C.UTF-8"
LANGUAGE="en_GB"
export KO_HOME LIBRA2_PLATFORM PRODUCT KOREADER_DIR LD_LIBRARY_PATH \
	STARDICT_DATA_DIR EXT_FONT_DIR LC_ALL LANGUAGE INTERFACE

cd "${ko}" || fail "cannot cd into the payload"

# The hook goes on HERE, immediately before the FIRST luajit - which is the
# timer mirror below, not reader.lua - and comes off on every path out of this
# script.
#
# EXIT covers the ordinary return and the 87/88 branches at the bottom; INT,
# TERM and HUP cover a kill and a hangup. The one path it cannot cover is
# KOReader's own `poweroff -f`, which is not reached because the wrapper routes
# 88 through /sbin/poweroff instead (see the header) - and if it ever were, the
# file lives on a tmpfs the next boot does not have.
hold_sleep_off
trap 'release_sleep' EXIT
trap 'release_sleep; exit 1' INT TERM HUP

# The two idle timers, from power.conf into KOReader, before KOReader starts.
# After the cd, because the Lua run below is the payload's own luajit with the
# payload's own package paths, and after KO_HOME is exported, because that is
# the settings file it opens.
sleep_after="$(conf_value idle_minutes "${sleep_after_default}")"
power_off_after="$(conf_value power_off_minutes "${power_off_after_default}")"
timeout_seconds "${sleep_after}" "${sleep_after_default}" "idle_minutes"
suspend_seconds="${ts_out}"
timeout_seconds "${power_off_after}" "${power_off_after_default}" "power_off_minutes"
shutdown_seconds="${ts_out}"
say "idle timers from ${power_conf}: sleep after ${sleep_after}, power off after ${power_off_after}"
mirror_timers "${suspend_seconds}" "${shutdown_seconds}"
# AND THE SYNC ACCOUNT, round 30: one login serves both readers on this card.
mirror_sync

# No "Loading KOReader" banner here, and no banner anywhere else either.
#
# It drew through fbink, which writes in the framebuffer's NATIVE landscape
# orientation, so it flashed a landscape screen for about a second on every
# launch, between the portrait launcher and KOReader's own portrait first
# frame. Round 6c took the same view of the boot splash and the wifi status
# line: on e-ink the panel holds its last frame with no power, so there is no
# blank gap for a reassuring message to fill, and the next thing the reader
# sees should be the app itself.
#
# Round 7f finished the job. The error banners used to be argued for on the
# grounds that by the time one fires something has already gone wrong and a
# sideways screen is the least of it. That argument lost: the one the owner
# actually met was "KOReader exited / code 88" lying on its side across a grey
# field after asking the device to power off, which explained nothing and
# looked like a crash. Every one of them is a line in the log now.

books="${LIBRA2_BOOKS_DIR:-/mnt/onboard/books}"
mkdir -p "${books}" 2>/dev/null || true

# What KOReader opens: one file, or the books directory.
#
# LIBRA2_OPEN is the app contract's "open THIS" (docs/apps.md section 4). My
# Library sets it when a reader taps a file the manifest's opens= line claims;
# a tile launch does not set it at all, so the plain `[ -n ]` below is the
# whole test. reader.lua takes either a file or a directory as its one
# argument, so nothing else has to change.
#
# The file is checked HERE rather than trusted. The launcher listed it a moment
# ago and a card can be pulled or rewritten between the listing and the tap, and
# handing reader.lua a path that has gone is a KOReader that opens on an error
# instead of on the reader's book.
target="${books}"
if [ -n "${LIBRA2_OPEN:-}" ]; then
	if [ -f "${LIBRA2_OPEN}" ]; then
		target="${LIBRA2_OPEN}"
		say "opening ${target}"
	else
		say "LIBRA2_OPEN=${LIBRA2_OPEN} is not there any more; opening ${books}"
	fi
fi

# A bounded restart loop. It used to be `while rc -eq 85` with 85 resetting
# the crash counter, so ANY exit path returning 85 relaunched KOReader for
# ever and there was no way back to the launcher - which is what "KOReader
# does not exit" looks like from the outside. The contract's rule is that the
# user is never trapped outside the launcher, so restarts are now counted and
# capped whatever the reason.
restarts=0
max_restarts=3
crashes=0
rc=85
while [ "${rc}" -eq 85 ]; do
	if [ "${restarts}" -ge "${max_restarts}" ]; then
		say "KOReader asked to restart ${restarts} times; returning to the launcher"
		rc=0
		break
	fi
	start="$(date +%s)"
	say "starting KOReader (log: ${log})"
	"${loader}" --library-path "${LD_LIBRARY_PATH}" \
		./luajit ./reader.lua "${target}" >>"${log}" 2>&1
	rc=$?
	say "KOReader exited rc=${rc}"
	[ "${rc}" -eq 85 ] && restarts=$((restarts + 1))
	# A crash (not a menu action) that comes back too fast counts toward
	# a bail-out, the koreader.sh crash-counter idea at contract size:
	# never trap the user outside the launcher.
	case "${rc}" in
	0 | 85 | 86 | 87 | 88) crashes=0 ;;
	*)
		if [ "$(($(date +%s) - start))" -lt 20 ]; then
			crashes=$((crashes + 1))
			[ "${crashes}" -ge 3 ] && break
			rc=85
		fi
		;;
	esac
done

# The routing. Absolute paths and the plain applets, never the -f ones: see
# the header. Both of these signal init and return straight away, so the lines
# after them do run; init's ::shutdown actions (rcK, and S21libra2-splash
# inside it) are what actually take the machine down.
case "${rc}" in
87)
	say "reboot requested; asking init through /sbin/reboot"
	/sbin/reboot || say "/sbin/reboot failed - back to the launcher instead"
	;;
88)
	say "poweroff requested; asking init through /sbin/poweroff"
	/sbin/poweroff || say "/sbin/poweroff failed - back to the launcher instead"
	;;
86) say "USBMS requested; no such machinery on libra2-linux - back to the launcher" ;;
0) say "back to the launcher" ;;
esac

exit "${rc}"

#!/bin/sh
#
# page-turn-probe.sh - round 7d's measuring stick: the page turn, timed stage
# by stage, on the device, the same way twelve times.
#
# It measures KOReader by default and our own reader with --app reader
# (reader round 3). One instrument, two subjects, the same twelve injected key
# presses and the same stage table, because a page turn that is only ever
# measured against itself is not measured at all.
#
# DEVIATIONS 231 diagnosed the one-second page turn with an ad-hoc harness
# run by hand. This is that harness, written down, so every deliverable in
# round 7d is measured against the same instrument rather than against a
# reconstruction of it. Run it once before a change and once after; the two
# stage tables are the argument.
#
# WHAT IT DOES, and why each part is there:
#
#   0. Never powers the device off, and must not be made to. KOReader's own
#      exit code 88 runs "poweroff -f" from inside Lua, and on this build a
#      power-off does not stay off while the USB cable is attached, which it
#      always is here because RNDIS is the only network. The probe drives page
#      keys and nothing else, so it cannot reach that menu; do not add a leg
#      that can.
#   1. SIGSTOPs the launcher for the duration. The launcher redraws on
#      every input event it sees, and its redraws land in the same trace
#      as KOReader's. Stopped rather than killed, because inittab
#      respawns it and a respawn mid-run is a second reader on the panel.
#      KILLED at the end rather than SIGCONTed, and that is not tidiness:
#      it is the only thing that gives the owner their screen back. See
#      the note on the latch below.
#   1a. THE LATCH, AND WHY THE LAUNCHER HAS TO DIE. KOReader's first
#      MXCFB_SEND_UPDATE latches the driver into explicit mode (patch
#      0012), which makes the deferred-io auto-refresh passive: from then
#      on the panel is driven only by ioctls. On a kernel without patch
#      0015 that latch releases only when the LAST opener of /dev/fb0
#      closes it, and the launcher is a long-lived opener by design. The
#      launcher drops the node for apps IT starts, but this script starts
#      KOReader by hand, behind the launcher's back, so the launcher is
#      still holding /dev/fb0 when the probe's KOReader exits, the count
#      falls to one rather than zero, the latch is never released, and
#      the glass stays frozen on the reader's last page until a power
#      cycle. The owner found it exactly that way after the round 7d
#      post-flash run. Killing the launcher drops the count to zero, the
#      driver logs its release line, inittab respawns the launcher, and
#      the reopen redraws the grid. The script checks for that release
#      line and says so loudly if it is missing.
#   2. Starts the reader by hand. By hand, and NOT through the app's
#      launch wrapper, for two reasons that are both about the
#      measurement: KOReader's -d is what puts the "mxc_update: ... (WFM: n
#      & UPD: n)" lines in its log, which is the only independent witness
#      to what the client ASKED for, and the launch script's restart loop
#      would silently relaunch a crashed reader in the middle of a run.
#      The environment below mirrors each wrapper exactly; that
#      duplication is deliberate and is the cost of not going through it.
#      For --app reader the environment is the app contract's own
#      (LIBRA2_OPEN, LIBRA2_FB, LIBRA2_BOOKS_DIR, LIBRA2_STATE_DIR), which
#      is all that binary reads.
#   3. Arms the kernel's epdc-trace (the 0010 instrument) BEFORE the reader
#      starts, and takes an uptime mark at the exec. The first damage line
#      after that mark is the reader's first frame, and the gap between
#      them is the "open to first frame" this prints and writes to
#      open-to-first-frame in the capture. It is the number the reader
#      survey cares about most after the turn itself, and arming early
#      costs the stage table nothing: tools/page-turn-report.py drops
#      every trace line before T0, which is written after the settle.
#   4. Injects page turns on the page-key evdev node. Writing an EV_KEY
#      event to /dev/input/eventN reaches input_inject_event() and is
#      delivered to every reader of that node exactly as a real key press
#      is (evdev.c:525-535); the kernel applies its own CLOCK_MONOTONIC
#      timestamp at delivery, which is the same clock the trace's t=
#      values come from.
#   5. Brackets each injection with a /proc/uptime read taken by the shell
#      builtin `read`, immediately before and immediately after the write.
#      The original harness recorded one read and no width, so a slow
#      injection would have inflated every press-to-damage silently. The
#      bracket cannot do that: the report prints its width (10 to 20 ms
#      here, the cost of the one fork the write needs), so a bad one is
#      visible rather than baked in.
#
#      DO NOT correlate the press marks with KOReader's own debug log.
#      Its "key event => ... time:" values run about 0.31 s AHEAD of the
#      trace on this device, and that is not latency: KOReader takes the
#      evdev timestamp on CLOCK_REALTIME, the kernel's trace uses
#      CLOCK_MONOTONIC, and with no RTC battery the system clock is set
#      from a zeroed RTC part way into boot, leaving realtime =
#      monotonic + 0.31 s for the life of the boot. Measured directly:
#      /proc/uptime reads X.69 at the instant `date +%s` steps to X+1.
#      The offset differs per boot (it was +0.305 s on the DEVIATIONS 231
#      run), so it cannot be subtracted from a constant either. The marks
#      here and the trace are both monotonic, which is the whole point.
#   6a. With --app reader, PARKS the reader and asks for it back, and times
#      the wake to the first frame after it: "resume to first frame" in the
#      capture, beside "open to first frame". That pair IS reader round 9's
#      acceptance - a cold start against a resident one - and DEVIATIONS 350's
#      5.9 s for KOReader is the third number to read them against.
#   7. Captures dmesg, KOReader's log, the cpufreq stats and the clock
#      tree either side of the run.
#
# It writes NOTHING to the device outside its own output directory, and it
# changes no persistent state: the trace parameter is disarmed again, KOReader
# is stopped, and the launcher is killed so that inittab brings back a fresh
# one holding a fresh /dev/fb0.
#
# The turns are six forward then six back, so the book ends where it
# started and a second run measures the same twelve renders.
#
# Usage:
#   page-turn-probe.sh [--app NAME] [--turns N] [--gap SECONDS] [--out DIR]
#                      [--book PATH] [--label TEXT] [--settle SECONDS]
#                      [--cache on|off]
#
#   --app NAME     koreader (default) or reader, the built-in one
#   --turns N      total turns, half forward, half back (default 12)
#   --gap N        seconds between turns (default 7)
#   --settle N     seconds to let the reader finish opening (default 25 for
#                  koreader, 10 for reader, which opens in about a second)
#   --park-settle N  seconds to let a parked reader come back (default 5;
#                  --app reader only, see step 6b)
#   --book PATH    the book to open (default: the one book in the books
#                  directory, and it refuses if there is more than one)
#   --out DIR      capture directory (default /tmp/page-turn.<epoch>)
#   --label TEXT   a line recorded in the capture, for "before"/"after"
#   --cache on|off the engine's document cache, round 38. `on` is the default
#                  and is what the device ships with: the second open of a book
#                  reads a serialised document out of /var/lib/libra2/reader/
#                  doccache instead of parsing it. `off` sets
#                  LIBRA2_READER_NO_CACHE=1, which is the ONLY way to take a
#                  cold number on a unit that has already opened the book, and
#                  it is what the "before" leg of round 38 is measured with.
#                  --app reader only; KOReader has a cache of its own and this
#                  does not touch it.
#
#                  So the three legs of round 38 are:
#                    --cache off --label 'cold'    parses the whole book
#                    --cache on  --label 'fill'    parses it and writes the cache
#                    --cache on  --label 'warm'    reads the cache
#                  and `resume-to-first-frame` is the same in all three: a
#                  resume pays for none of it either way.
#
# The table is produced on the bench, this device has no python3:
#   python3 tools/page-turn-report.py DIR
#
# POSIX sh, busybox-clean.
set -u

me="page-turn-probe.sh"
turns=12
gap=7
settle=""
# The resumed leg's settle. Five seconds where the cold one is ten, and the
# whole point of the leg is that it should not need one of them: a resume is
# two opens and a paint, and the number this round is judged on is what the
# trace says rather than what this waits.
park_settle=5
which_app=koreader
# Round 38: the engine's document cache, on unless a leg asks for it off.
cache=on
book=""
outdir=""
label=""
param=/sys/module/mxc_epdc_drm/parameters/update_trace
cpufreq=/sys/devices/system/cpu/cpu0/cpufreq

while [ $# -gt 0 ]; do
	case "$1" in
	--app)
		which_app="${2:?--app needs a value}"
		shift 2
		;;
	--turns)
		turns="${2:?--turns needs a value}"
		shift 2
		;;
	--gap)
		gap="${2:?--gap needs a value}"
		shift 2
		;;
	--settle)
		settle="${2:?--settle needs a value}"
		shift 2
		;;
	--park-settle)
		park_settle="${2:?--park-settle needs a value}"
		shift 2
		;;
	--book)
		book="${2:?--book needs a value}"
		shift 2
		;;
	--out)
		outdir="${2:?--out needs a value}"
		shift 2
		;;
	--label)
		label="${2:?--label needs a value}"
		shift 2
		;;
	--cache)
		cache="${2:?--cache needs on or off}"
		shift 2
		;;
	-h | --help)
		sed -n '2,/^# POSIX/p' "$0" | sed 's/^# \{0,1\}//'
		exit 0
		;;
	*)
		echo "${me}: unknown argument $1 (try --help)" >&2
		exit 2
		;;
	esac
done

case "${which_app}" in
koreader | reader) : ;;
*)
	echo "${me}: --app must be koreader or reader, not ${which_app}" >&2
	exit 2
	;;
esac

case "${cache}" in
on | off) : ;;
*)
	echo "${me}: --cache must be on or off, not ${cache}" >&2
	exit 2
	;;
esac
if [ "${cache}" = off ] && [ "${which_app}" != reader ]; then
	echo "${me}: --cache off is --app reader only: the engine's document cache" >&2
	echo "  belongs to this system's own reader, and KOReader's is its own" >&2
	exit 2
fi

# The settle default is the app's, because the two are not in the same class:
# KOReader's first start is Lua reading its own settings tree and DEVIATIONS
# 350 timed a warm one at 5.9 s, while the reader is a static binary that opens
# a book and draws. Ten seconds is generous for it and a wasted quarter minute
# for every run if it were shared.
if [ -z "${settle}" ]; then
	case "${which_app}" in
	koreader) settle=25 ;;
	reader) settle=10 ;;
	esac
fi

case "${turns}" in '' | *[!0-9]*) echo "${me}: --turns must be a whole number" >&2; exit 2 ;; esac
case "${gap}" in '' | *[!0-9]*) echo "${me}: --gap must be a whole number" >&2; exit 2 ;; esac
case "${settle}" in '' | *[!0-9]*) echo "${me}: --settle must be a whole number" >&2; exit 2 ;; esac
case "${park_settle}" in '' | *[!0-9]*) echo "${me}: --park-settle must be a whole number" >&2; exit 2 ;; esac
[ "${turns}" -ge 2 ] || { echo "${me}: --turns must be at least 2" >&2; exit 2; }

[ -n "${outdir}" ] || outdir="/tmp/page-turn.$(date +%s)"
mkdir -p "${outdir}" || exit 1

say() { printf '%s: %s\n' "${me}" "$*"; }

# --- state this script must put back, whatever happens ----------------------
launcher_pid=""
app_pid=""

cleanup() {
	if [ -n "${app_pid}" ]; then
		kill "${app_pid}" 2>/dev/null
		# Both readers save their position on the way out and both do it
		# on a plain SIGTERM, so give it a moment before insisting: a
		# probe run must not cost the reader their page. (The built-in
		# reader installs its handler without SA_RESTART for exactly
		# this: see libra2-reader/src/app.rs.)
		i=0
		while [ "${i}" -lt 10 ] && kill -0 "${app_pid}" 2>/dev/null; do
			sleep 1
			i=$((i + 1))
		done
		kill -9 "${app_pid}" 2>/dev/null
		app_pid=""
	fi
	if [ -n "${launcher_pid}" ]; then
		# SIGCONT first. The launcher is SIGSTOPped, and a stopped
		# process never runs its SIGTERM handler: without the CONT the
		# TERM would sit pending and the only thing that ever ended it
		# would be the SIGKILL below, with no chance to save anything.
		kill -CONT "${launcher_pid}" 2>/dev/null
		kill "${launcher_pid}" 2>/dev/null
		i=0
		while [ "${i}" -lt 10 ] && kill -0 "${launcher_pid}" 2>/dev/null; do
			sleep 1
			i=$((i + 1))
		done
		kill -9 "${launcher_pid}" 2>/dev/null
		say "launcher ${launcher_pid} killed; waiting for inittab to respawn it"
		old_launcher="${launcher_pid}"
		launcher_pid=""

		# The respawn is what reopens /dev/fb0 and repaints the grid.
		# inittab has "::respawn:/usr/bin/libra2-launcher2"; if that
		# line is ever removed this loop is where it will be noticed,
		# rather than on the owner's desk.
		i=0
		new_launcher=""
		while [ "${i}" -lt 15 ]; do
			new_launcher="$(pidof libra2-launcher2 2>/dev/null | cut -d' ' -f1)"
			if [ -n "${new_launcher}" ] && [ "${new_launcher}" != "${old_launcher}" ]; then
				break
			fi
			new_launcher=""
			sleep 1
			i=$((i + 1))
		done
		if [ -n "${new_launcher}" ]; then
			say "launcher respawned as ${new_launcher}"
		else
			say "THE LAUNCHER DID NOT COME BACK after 15 s."
			say "inittab should carry '::respawn:/usr/bin/libra2-launcher2'; check it."
			say "the panel is left with no owner and the glass will not update"
		fi
	fi

	# The latch, checked rather than assumed. On a kernel without patch 0015
	# the release depends on every opener of /dev/fb0 having closed, so this
	# is the line that says whether the owner gets their screen back.
	latch_last="$(dmesg 2>/dev/null | grep 'mxcfb: .*explicit update control' | tail -1)"
	case "${latch_last}" in
	*released*)
		say "mxcfb latch released, auto-refresh is back"
		;;
	"")
		say "no mxcfb latch was ever taken this boot (nothing to release)"
		;;
	*)
		say "THE MXCFB LATCH IS STILL HELD. The glass will not update."
		say "  last line: ${latch_last}"
		say "  something other than the launcher still has /dev/fb0 open;"
		say "  find it with: for p in /proc/[0-9]*; do ls -l \$p/fd 2>/dev/null | grep fb0 && echo \$p; done"
		;;
	esac
	# The trace is a debug knob; leaving it armed costs a dev_info per
	# update for ever.
	[ -e "${param}" ] && echo 0 >"${param}" 2>/dev/null
	return 0
}
trap 'cleanup; exit 130' INT TERM HUP

# --- step 0: the instrument, the payload and the book must all exist --------
if [ ! -e "${param}" ]; then
	say "no ${param}"
	say "this kernel predates the 0010 update_trace patch - rebuild and reflash the kernel slot"
	exit 1
fi

case "${which_app}" in
koreader)
	app=/apps/koreader
	ko="${app}/koreader"
	loader="${app}/glibc/ld-linux-armhf.so.3"
	[ -f "${ko}/reader.lua" ] || { say "no KOReader payload at ${ko}"; exit 1; }
	[ -x "${loader}" ] || { say "no glibc loader at ${loader}"; exit 1; }
	app_name="KOReader"
	;;
reader)
	app=/apps/reader
	reader_bin="${app}/libra2-reader"
	[ -x "${reader_bin}" ] || {
		say "no reader at ${reader_bin}"
		say "this image was built without out/reader: ./mainline/build-reader.sh, then ./mainline/mkp1.sh"
		exit 1
	}
	[ -d /usr/share/crengine-ng/hyph ] || {
		say "no engine data at /usr/share/crengine-ng: the reader would refuse to start"
		exit 1
	}
	app_name="the built-in reader"
	;;
esac

# layout.conf decides where the card is, exactly as koreader-launch.sh does.
LOG_MOUNTPOINT=/mnt/onboard
LOG_SUBDIR=libra2-linux
if [ -r /etc/libra2-linux/layout.conf ]; then
	# shellcheck source=/dev/null
	. /etc/libra2-linux/layout.conf
fi
books="${LOG_MOUNTPOINT}/books"

if [ -z "${book}" ]; then
	n=0
	for f in "${books}"/*; do
		[ -f "${f}" ] || continue
		case "${f}" in *.sdr) continue ;; esac
		book="${f}"
		n=$((n + 1))
	done
	if [ "${n}" -ne 1 ]; then
		say "${books} holds ${n} books; name the one to use with --book"
		say "a run is only comparable with another run over the SAME book"
		exit 1
	fi
fi
[ -f "${book}" ] || { say "no such book: ${book}"; exit 1; }

keydev="$(libra2-input find pagekeys 2>/dev/null)" || keydev=""
[ -n "${keydev}" ] || { say "no page-key input node found"; exit 1; }

# NOTHING ELSE MAY BE READING. Step 4 starts a KOReader of its own, and the
# launcher's SIGSTOP in step 3 does not touch an app the launcher has already
# started: that app is a separate process with its own /dev/fb0 open and its
# own draws. Two readers on one panel is not a slower measurement, it is a
# different one, and the trace gives no way to tell whose update a line is.
# /proc rather than pgrep, because busybox is built without pgrep here.
running=""
for proc in /proc/[0-9]*; do
	[ -r "${proc}/cmdline" ] || continue
	case "$(tr '\000' ' ' <"${proc}/cmdline" 2>/dev/null)" in
	*reader.lua* | *koreader-launch* | *libra2-reader*)
		running="${running} ${proc##*/}"
		;;
	esac
done
if [ -n "${running}" ]; then
	say "a reader is ALREADY running (pid${running} )"
	say "this probe starts its own reader, and two readers on one panel do not"
	say "measure anything: close the running one from the launcher first"
	exit 1
fi

# --- step 1: the environment, recorded before anything is touched -----------
{
	printf 'app:        %s\n' "${which_app}"
	printf 'label:      %s\n' "${label:-(none)}"
	printf 'cache:      %s\n' "${cache} (the engine document cache, round 38)"
	printf 'when:       %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ' 2>/dev/null)"
	printf 'turns:      %s (half forward, half back)\n' "${turns}"
	printf 'gap:        %s s\n' "${gap}"
	printf 'book:       %s\n' "${book}"
	printf 'keydev:     %s\n' "${keydev}"
	printf 'uname:      %s\n' "$(uname -a)"
	printf 'version:    %s\n' "$(cat /etc/libra2-linux/version 2>/dev/null || echo unknown)"
	printf 'cmdline:    %s\n' "$(cat /proc/cmdline)"
	printf 'governor:   %s\n' "$(cat "${cpufreq}/scaling_governor" 2>/dev/null)"
	printf 'cur_freq:   %s\n' "$(cat "${cpufreq}/scaling_cur_freq" 2>/dev/null)"
} >"${outdir}/env"
grep -H . /sys/module/mxc_epdc_drm/parameters/* >"${outdir}/module-params" 2>/dev/null
grep -H . /sys/devices/system/cpu/cpufreq/*/* >"${outdir}/cpufreq-tunables" 2>/dev/null
cat "${cpufreq}/stats/time_in_state" >"${outdir}/cpufreq-before" 2>/dev/null
grep -E 'epdc|pll3' /sys/kernel/debug/clk/clk_summary >"${outdir}/clocks" 2>/dev/null
{
	grep -H . /sys/class/power_supply/*/current_now 2>/dev/null
	grep -H . /sys/class/power_supply/*/voltage_now 2>/dev/null
	grep -H . /sys/class/power_supply/*/status 2>/dev/null
} >"${outdir}/power-before"

# --- step 2: the event payloads ---------------------------------------------
#
# struct input_event on this 32-bit kernel is 16 bytes: __kernel_ulong_t sec,
# __kernel_ulong_t usec, __u16 type, __u16 code, __s32 value, little endian
# (include/uapi/linux/input.h:28-47 with __KERNEL__ taking the
# __kernel_ulong_t arm, and drivers/input/input-compat.h:62-65 for the size
# the write path expects). The time fields are ignored on the way in: the
# kernel stamps the event itself when it delivers it.
#
# 194 = 0302 octal = KEY_F24, which KOReader's Kobo profile reads as RPgFwd;
# 193 = 0301 = KEY_F23 = RPgBack. Those are the codes the diagnosis run saw
# from the real keys (docs/display-perf/page-turn-run2-20260901).
# Each file is one key event followed by one EV_SYN/SYN_REPORT, 32 bytes.
# The SYN half is written out longhand in every one of them rather than
# pasted in from a variable: a variable inside a printf FORMAT is the
# SC2059 hazard, and here it would be a real one, because a byte value
# arriving through a variable is re-scanned as format.
printf '\000\000\000\000\000\000\000\000\001\000\302\000\001\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' >"${outdir}/fwd-down.bin"
printf '\000\000\000\000\000\000\000\000\001\000\302\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' >"${outdir}/fwd-up.bin"
printf '\000\000\000\000\000\000\000\000\001\000\301\000\001\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' >"${outdir}/back-down.bin"
printf '\000\000\000\000\000\000\000\000\001\000\301\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' >"${outdir}/back-up.bin"
for f in fwd-down fwd-up back-down back-up; do
	sz="$(wc -c <"${outdir}/${f}.bin" | tr -d ' ')"
	[ "${sz}" = "32" ] || {
		say "built ${f}.bin at ${sz} bytes, not 32 - this shell's printf does not do octal escapes"
		exit 1
	}
done

# --- step 3: the launcher stands down ----------------------------------------
launcher_pid="$(pidof libra2-launcher2 2>/dev/null | cut -d' ' -f1)"
if [ -n "${launcher_pid}" ]; then
	if kill -STOP "${launcher_pid}" 2>/dev/null; then
		say "launcher ${launcher_pid} stopped for the run"
	else
		say "could not stop launcher ${launcher_pid} - its redraws will be in the trace"
		launcher_pid=""
	fi
else
	say "no launcher running (nothing to stop)"
fi

# --- step 4: arm the trace, BEFORE anything opens a book ----------------------
#
# Earlier than round 7d armed it, and the earlier arming is what buys the "open
# to first frame" number in step 6. It costs the stage table nothing:
# tools/page-turn-report.py drops every trace line before T0, and T0 is written
# after the settle.
echo 1 >"${param}" || { say "cannot arm ${param}"; cleanup; exit 1; }
say "trace armed"

# --- step 5: the reader, by hand ---------------------------------------------
say "starting ${app_name} on ${book##*/}"
read -r exec_mark _ </proc/uptime
case "${which_app}" in
koreader)
	KO_HOME="${LOG_MOUNTPOINT}/${LOG_SUBDIR}/koreader"
	[ -d "${LOG_MOUNTPOINT}/${LOG_SUBDIR}" ] || KO_HOME=/var/lib/libra2/koreader
	mkdir -p "${KO_HOME}" 2>/dev/null || true
	LIBRA2_PLATFORM=1
	PRODUCT=io
	KOREADER_DIR="${ko}"
	LD_LIBRARY_PATH="${app}/glibc:${ko}/libs"
	STARDICT_DATA_DIR="data/dict"
	EXT_FONT_DIR="${LOG_MOUNTPOINT}/fonts"
	LC_ALL="C.UTF-8"
	export KO_HOME LIBRA2_PLATFORM PRODUCT KOREADER_DIR LD_LIBRARY_PATH \
		STARDICT_DATA_DIR EXT_FONT_DIR LC_ALL
	(
		cd "${ko}" || exit 1
		exec "${loader}" --library-path "${LD_LIBRARY_PATH}" \
			./luajit ./reader.lua -d "${book}"
	) >"${outdir}/reader.log" 2>&1 &
	app_pid=$!
	;;
reader)
	# The app contract's own environment, and nothing else: this binary
	# reads LIBRA2_OPEN, LIBRA2_FB and the two directory variables, and
	# every other thing it needs is a constant in libra2-reader/src/book.rs.
	LIBRA2_OPEN="${book}"
	LIBRA2_FB=/dev/fb0
	LIBRA2_BOOKS_DIR="${books}"
	LIBRA2_STATE_DIR=/var/lib/libra2/reader
	LIBRA2_APP_DIR="${app}"
	mkdir -p "${LIBRA2_STATE_DIR}" 2>/dev/null || true
	export LIBRA2_OPEN LIBRA2_FB LIBRA2_BOOKS_DIR LIBRA2_STATE_DIR LIBRA2_APP_DIR
	# ROUND 38. Set only for the cold leg, and NOT set at all otherwise, so
	# the warm legs are the environment the launcher hands over and not one
	# with an extra variable in it. The reader says which it got, in one
	# line, in reader.log.
	if [ "${cache}" = off ]; then
		LIBRA2_READER_NO_CACHE=1
		export LIBRA2_READER_NO_CACHE
	else
		unset LIBRA2_READER_NO_CACHE
	fi
	(
		cd "${app}" || exit 1
		exec "${reader_bin}"
	) >"${outdir}/reader.log" 2>&1 &
	app_pid=$!
	;;
esac

say "settling for ${settle}s while the book opens"
sleep "${settle}"
if ! kill -0 "${app_pid}" 2>/dev/null; then
	say "${app_name} exited during the settle - see ${outdir}/reader.log"
	app_pid=""
	cleanup
	exit 1
fi

# --- step 6: open to first frame ---------------------------------------------
#
# The gap between the exec mark and the FIRST damage line the driver traced
# after it. Both are CLOCK_MONOTONIC on this device (/proc/uptime is
# ktime_get_boottime, the trace is ktime_get_ns, and nothing suspends during a
# run), which is the same equivalence the press-to-damage column rests on.
#
# It is the number the reader survey cares about most after the turn itself:
# how long a book takes to appear after it is tapped.
dmesg >"${outdir}/dmesg-before"
first_frame="$(awk -v start="${exec_mark}" '
	/epdc-trace: damage/ {
		if (match($0, /t=[0-9]+/)) {
			t = substr($0, RSTART + 2, RLENGTH - 2) + 0
			t = t / 1000000000
			if (t >= start) {
				printf "%.3f\n", t - start
				exit
			}
		}
	}' "${outdir}/dmesg-before")"
if [ -n "${first_frame}" ]; then
	say "open to first frame: ${first_frame} s"
	printf '%s\n' "${first_frame}" >"${outdir}/open-to-first-frame"
else
	say "open to first frame: NO DAMAGE LINE after the exec mark (${exec_mark})"
	say "  either the trace is not armed or nothing was drawn during the settle"
	printf 'none\n' >"${outdir}/open-to-first-frame"
fi

# --- step 6b: HOME TO FIRST FRAME ON A RESUMED BOOK --------------------------
#
# Reader round 9's own number, and the one the round is judged on. It is the
# same measurement as step 6 with a different start mark: not a process being
# started, but a parked one being asked for the panel back.
#
# The park and the resume are the app contract's two signals (docs/apps.md
# section 4a), driven here BY HAND for the reason this whole script starts the
# reader by hand: the launcher is stopped, so there is nobody to tap a row on
# and nobody to hand the panel to. What that costs is one thing, said plainly
# rather than left to be discovered: this measures the READER's half of the
# resume - the wake, the repaint, the drive - and not the launcher's tap, its
# card, or its own hand-over. The bench leg that measures the whole of it is a
# person tapping the continue-reading row, and docs/reader/round-9-residency.md
# says how to read the two together.
#
# The launcher's own file is what the reader reads on the wake, so it is
# written here exactly as the launcher writes it: the same two keys, the same
# book, so the resume takes the same-book path rather than the exec.
if [ "${which_app}" = reader ]; then
	state="${LIBRA2_STATE_DIR:-/var/lib/libra2/reader}"
	panel_file="${state}/panel"
	open_conf="${state}/open"
	rm -f "${panel_file}" 2>/dev/null || true
	{
		printf '# written by page-turn-probe.sh, the way the launcher writes it\n'
		printf 'open=%s\n' "${book}"
		printf 'open-from=%s\n' home
	} >"${open_conf}" 2>/dev/null || say "could not write ${open_conf}"

	say "parking the reader (SIGUSR1) and waiting for it to let the panel go"
	kill -USR1 "${app_pid}" 2>/dev/null || say "could not signal ${app_pid}"
	i=0
	while [ "${i}" -lt 50 ] && [ ! -e "${panel_file}" ]; do
		usleep 100000 2>/dev/null || sleep 1
		i=$((i + 1))
	done
	if [ -e "${panel_file}" ]; then
		say "the reader parked, saying $(cat "${panel_file}" 2>/dev/null)"

		read -r wake_mark _ </proc/uptime
		kill -USR2 "${app_pid}" 2>/dev/null || say "could not signal ${app_pid}"
		say "resumed; settling for ${park_settle}s"
		sleep "${park_settle}"

		dmesg >"${outdir}/dmesg-resume"
		resumed_frame="$(awk -v start="${wake_mark}" '
			/epdc-trace: damage/ {
				if (match($0, /t=[0-9]+/)) {
					t = substr($0, RSTART + 2, RLENGTH - 2) + 0
					t = t / 1000000000
					if (t >= start) {
						printf "%.3f\n", t - start
						exit
					}
				}
			}' "${outdir}/dmesg-resume")"
		if [ -n "${resumed_frame}" ]; then
			say "resume to first frame: ${resumed_frame} s"
			printf '%s\n' "${resumed_frame}" >"${outdir}/resume-to-first-frame"
		else
			say "resume to first frame: NO DAMAGE LINE after the wake mark (${wake_mark})"
			say "  the reader may have exited: see ${outdir}/reader.log"
			printf 'none\n' >"${outdir}/resume-to-first-frame"
		fi
	else
		say "the reader did not park within 5 s: this build has no residency in it,"
		say "  or it was started with no LIBRA2_PANEL_FILE and wrote to ${panel_file}"
		printf 'none\n' >"${outdir}/resume-to-first-frame"
	fi
	if ! kill -0 "${app_pid}" 2>/dev/null; then
		say "${app_name} exited during the park leg - see ${outdir}/reader.log"
		app_pid=""
		cleanup
		exit 1
	fi
else
	printf 'n/a\n' >"${outdir}/resume-to-first-frame"
fi

say "${turns} turns, ${gap}s apart"

# --- step 7: the turns -------------------------------------------------------
#
# `read` and `printf` are shell builtins, so the bracket around each
# injection forks nothing and is tight. Anything that forks here goes in
# the bracket, and the bracket is what the report prints as its width.
: >"${outdir}/marks"
read -r t0 _ </proc/uptime
printf 'T0 %s\n' "${t0}" >>"${outdir}/marks"

half=$((turns / 2))
i=0
while [ "${i}" -lt "${turns}" ]; do
	if [ "${i}" -lt "${half}" ]; then
		dir=fwd
		n="${i}"
	else
		dir=back
		n=$((i - half))
	fi
	read -r before _ </proc/uptime
	cat "${outdir}/${dir}-down.bin" >"${keydev}"
	read -r after _ </proc/uptime
	cat "${outdir}/${dir}-up.bin" >"${keydev}"
	printf '%s %s %s %s\n' "${dir}" "${n}" "${before}" "${after}" >>"${outdir}/marks"
	i=$((i + 1))
	[ "${i}" -lt "${turns}" ] && sleep "${gap}"
done

# One last gap so the final turn's drive lands inside the capture.
sleep "${gap}"

# --- step 8: capture and put everything back ---------------------------------
echo 0 >"${param}" 2>/dev/null
dmesg >"${outdir}/dmesg-after"
grep 'epdc-trace:' "${outdir}/dmesg-after" >"${outdir}/trace.log" 2>/dev/null
cat "${cpufreq}/stats/time_in_state" >"${outdir}/cpufreq-after" 2>/dev/null
{
	grep -H . /sys/class/power_supply/*/current_now 2>/dev/null
	grep -H . /sys/class/power_supply/*/voltage_now 2>/dev/null
	grep -H . /sys/class/power_supply/*/status 2>/dev/null
} >"${outdir}/power-after"
grep 'mxc_update\|key event\|Enqueued\|libra2-reader' "${outdir}/reader.log" \
	>"${outdir}/reader-filtered.log" 2>/dev/null

cleanup

say "trace lines: $(wc -l <"${outdir}/trace.log" 2>/dev/null | tr -d ' ')"
say "open to first frame:   $(cat "${outdir}/open-to-first-frame" 2>/dev/null) s (${which_app}, cold)"
say "resume to first frame: $(cat "${outdir}/resume-to-first-frame" 2>/dev/null) s (${which_app}, resident)"
say "capture: ${outdir}"
say "bring it back and run: python3 tools/page-turn-report.py ${outdir}"

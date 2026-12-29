#!/bin/sh
# run-stage.sh: the device-side supervisor of the reMarkable 2 display proof.
#
# Lives at /home/root/inkhub-dev/proof/run-stage.sh on the tablet and is
# started there by tools/remarkable2-display-proof.sh on the Air as
#   setsid nohup sh run-stage.sh --run ID --plan "pattern:white,ramp cxx:case-1"
#                  --i-am-at-the-panel [...] >/dev/null 2>&1 </dev/null &
# so that nothing about it depends on the Air's ssh session: the session
# can drop, the runner can be killed, and this script still finishes the
# stage, runs the neutral helper, sleeps and restarts xochitl itself. The
# Air side only launches it, polls run/status, tails the log and answers
# the photograph prompts by writing run/ack (ok or stop); run/abort ends
# the session early. Everything it writes is under run/ in this directory.
#
# One invocation is one xochitl stop/start cycle and may run SEVERAL
# candidates in order, each with its own stage list (--plan). Between two
# candidates the session does what the old rule ("reboot between
# candidates") was for: the candidate has exited on its own (a clean exit
# blanks), the neutral helper parks slot 16 and blanks, nobody holds
# /tmp/epd.lock (read from /proc; the flock file libqsgepaper and the C++
# take with flock(LOCK_EX|LOCK_NB) on an fd opened O_CREAT, so an
# existing unlocked file blocks nobody and the lock goes with the process;
# the file itself is left alone), no process of ours is left (no
# SCHED_FIFO leftovers), nothing holds /dev/fb0, and the rails read the
# rest pattern again. Only then does the next candidate start.
#
# The xochitl start limit. xochitl.service has StartLimitBurst=4 in
# StartLimitIntervalSec=600 with Restart=on-failure and WatchdogSec=60;
# systemd refuses the fifth start inside a 600 s window (manual starts
# count, a stop does not reset it), a refused start fails the unit, fires
# remarkable-fail.service and reboots the tablet. Every session ends with
# one start of ours, and every start counts whoever made it, so the
# accounting counts them all: the unit's "Started" lines of this boot in
# the journal (MESSAGE_ID 39f53479d3a045ac8e11786248231fbf, read with
# -o short-monotonic so the comparison is by uptime; the wall clock,
# which NTP moves, never enters it), plus NRestarts when the unit's last
# start is inside the window (a crash restart the journal should also
# carry; counting it twice errs towards refusing), plus one for a start
# of this boot the journal does not show when the uptime is under 600 s.
# A session is refused at two or more starts in the window, ours or not.
# The arithmetic: with at most one start already in the window ours makes
# two, and two crash restarts (a watchdog kill at 60 s is one) still fit;
# a third would be the fifth start and the reboot. With two already
# there ours would make three and one crash restart would use the last
# slot, a second would reboot: too close, so it waits. Our own starts are
# also appended to run/starts (epoch, uptime, boot id, run id) as our
# record; same-boot records are compared by uptime, other boots do not
# count (systemd's limiter starts empty at boot). The earlier rules
# ("xochitl started at least 600 s ago", then "two of ours in the
# window") counted either every start as the fourth or only ours.
#
# Sequence:
#   checks    model 2.0; sha256sum -c SHA256SUMS (the candidates, the
#             neutral helper, this script, rails-state.sh, rails.expected);
#             u-boot bootcount and upgrade_available both 0; xochitl active
#             with Result=success; the start accounting above (journal,
#             NRestarts, uptime, run/starts); only xochitl holds /dev/fb0.
#             A failed check ends here: xochitl untouched.
#   bench     unless --skip-bench, and when the plan has a pattern
#             candidate: remarkable2-pattern --bench-encode, the generator
#             and vsync threads against an in-memory ring paced at the
#             panel tick, on this CPU, xochitl still running, no device
#             node opened. A bench that misses refuses the session.
#   trap      the recovery trap is installed BEFORE the stop.
#   stop      systemctl stop xochitl.service; Result must still be success
#             and the unit inactive (a stop timeout marks it failed).
#   rails     five samples one second apart of sh rails-state.sh, each
#             diffed against rails.expected (order-independent, by name).
#             A sample that instead matches rails.thermal.expected is the
#             kernel's 30 s epd-thermal poll (vcom up for about a second,
#             power_good ON, SDOE and EPD_VCOM off; measured 16 September,
#             it continues with xochitl stopped): it is logged and retaken
#             after 2 s, at most four times. Anything matching neither
#             refuses the run. Then nothing may hold fb0.
#   candidates, in plan order:
#     pattern: --check-only first (no drive), then one process per stage,
#             stdin /dev/null, stdout and stderr appended to the log
#             (never a pipe), watchdog at --stage-timeout (SIGTERM, 15 s,
#             SIGKILL); a non-zero exit ends the session; then status
#             await-ack until run/ack says ok (next) or stop, or
#             --ack-timeout passes.
#     cxx:    qsgepaper-test N (case-N, the 10 px GC16 checkerboard for
#             case-1) with stdin on a FIFO this script holds open; it
#             waits after "Done" for a newline, which the ok, the stop or
#             the ack timeout supplies; exit is watched the same way (the
#             patched program blanks on SIGTERM as well).
#     between candidates: the clean-up described above.
#   recover   always, on every exit path including a signal: SIGTERM then
#             SIGKILL to a live candidate; SIGTERM then SIGKILL to any
#             proof binary still holding fb0; remarkable2-fb-neutral (park
#             on slot 16, FB_BLANK_POWERDOWN); sleep 3; the rails read
#             again and logged; if anything still holds fb0, xochitl is
#             NOT started (status xochitl=blocked-fb0-held, the log says
#             who); otherwise systemctl start xochitl.service, the start
#             recorded in run/starts, and its is-active goes into the
#             status line.
#
# Status file run/status, one line, rewritten atomically:
#   run=ID ts=EPOCH phase=checks|bench|stopping|rails|check|stage|await-ack|
#   between|recovering|done candidate=NAME stage=NAME result=... code=N
#   xochitl=active|...
# Log: run/ID.log (this script and every candidate). Rails samples:
# run/rails.N. Lock: run/lock (flock), one supervisor at a time. Starts:
# run/starts.
#
# Rules kept: no write outside /home/root/inkhub-dev/proof/run; nothing
# masked, disabled or written to /dev/mmcblk*, /var/lib/uboot or the
# u-boot environment; one stop and one start of xochitl per invocation;
# never a start while /dev/fb0 is held.
set -u
proof=$(cd "$(dirname "$0")" && pwd)
run_dir=$proof/run
plan=""
candidate=""
stages=""
stage_timeout=180
ack_timeout=300
allow_misses=0
row_base=4
prefetch=8
threads=2
rt_flag=""
skip_bench=no
armed=no
run_id=""
governor=""
prev_governor=""
# --governor NAME: hold that cpufreq governor for the session and put the
# previous one back on every exit. The one write outside run/ this
# script makes, and only when asked: the operator allowed it for the
# sessions on 16 September 2026, when the ondemand governor at 792 MHz
# made the generator miss its tick (session s3) and performance (1.2 GHz)
# let every stage complete (s4). Volatile: a reboot restores the default.
hold_governor() {
    [ -n "$governor" ] || return 0
    g=/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor
    [ -r "$g" ] || { say "no cpufreq governor file; --governor ignored"; governor=""; return 0; }
    prev_governor=$(cat "$g")
    for c in /sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_governor; do
        echo "$governor" > "$c" 2>/dev/null || true
    done
    say "governor: $governor for the session (was $prev_governor, now $(cat "$g") at $(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq 2>/dev/null) kHz)"
}
restore_governor() {
    [ -n "$prev_governor" ] || return 0
    for c in /sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_governor; do
        echo "$prev_governor" > "$c" 2>/dev/null || true
    done
    say "governor: $prev_governor restored (now $(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null))"
    prev_governor=""
}
while [ $# -gt 0 ]; do
    case "$1" in
    --run) run_id=$2; shift 2 ;;
    --plan) plan=$2; shift 2 ;;
    --candidate) candidate=$2; shift 2 ;;
    --stages) stages=$2; shift 2 ;;
    --stage-timeout) stage_timeout=$2; shift 2 ;;
    --ack-timeout) ack_timeout=$2; shift 2 ;;
    --allow-misses) allow_misses=$2; shift 2 ;;
    --row-base) row_base=$2; shift 2 ;;
    --prefetch) prefetch=$2; shift 2 ;;
    --threads) threads=$2; shift 2 ;;
    --no-rt) rt_flag="--no-rt"; shift ;;
    --governor) governor=$2; shift 2 ;;
    --skip-bench) skip_bench=yes; shift ;;
    --i-am-at-the-panel) armed=yes; shift ;;
    *) echo "run-stage: unexpected argument $1" >&2; exit 2 ;;
    esac
done
# The single-candidate form maps onto a one-entry plan.
if [ -z "$plan" ]; then
    [ -n "$candidate" ] || candidate=pattern
    case "$candidate" in
        cxx) [ -n "$stages" ] || stages=case-1 ;;
        *) ;;
    esac
    plan="$candidate:$(printf '%s' "$stages" | tr ' ' ',')"
fi
[ "$armed" = yes ] || { echo "run-stage: --i-am-at-the-panel is required" >&2; exit 2; }
[ -n "$run_id" ] || { echo "run-stage: --run ID is required" >&2; exit 2; }
case "$run_id" in *[!A-Za-z0-9_.-]*) echo "run-stage: bad run id" >&2; exit 2 ;; esac
# Validate the plan before anything is written: NAME:STAGE[,STAGE...] entries.
has_pattern=no
for entry in $plan; do
    name=${entry%%:*}
    list=${entry#*:}
    [ "$list" != "$entry" ] && [ -n "$list" ] || { echo "run-stage: plan entry '$entry' needs NAME:STAGES" >&2; exit 2; }
    case "$name" in
        pattern) has_pattern=yes
            for st in $(printf '%s' "$list" | tr ',' ' '); do
                case "$st" in white|ramp|marker|du|gl16|all) ;; *) echo "run-stage: unknown pattern stage $st" >&2; exit 2 ;; esac
            done ;;
        cxx)
            for st in $(printf '%s' "$list" | tr ',' ' '); do
                case "$st" in case-[0-9]|case-[0-9][0-9]) ;; *) echo "run-stage: cxx stage must be case-N, got $st" >&2; exit 2 ;; esac
            done ;;
        *) echo "run-stage: unknown candidate $name" >&2; exit 2 ;;
    esac
done

mkdir -p "$run_dir" && chmod 755 "$run_dir" || exit 3
log=$run_dir/$run_id.log
status_file=$run_dir/status
starts_file=$run_dir/starts
exec >>"$log" 2>&1 </dev/null
exec 9>"$run_dir/lock"
if ! flock -n 9; then
    echo "run-stage: another supervisor holds $run_dir/lock; refusing" >&2
    exit 3
fi

now() { cut -d. -f1 /proc/uptime; }
say() { printf '%s run-stage: %s\n' "$(date -u +%H:%M:%S)" "$*"; }
status() {
    { printf 'run=%s ts=%s' "$run_id" "$(date +%s)"; printf ' %s' "$@"; printf '\n'; } > "$status_file.tmp" \
        && mv "$status_file.tmp" "$status_file"
    say "status: $*"
}
fb0_holders() {
    for p in /proc/[0-9]*; do
        ls -l "$p/fd" 2>/dev/null | grep -q '/dev/fb0' && printf '%s %s\n' "${p#/proc/}" "$(cat "$p/comm" 2>/dev/null)"
    done
    return 0
}
file_holders() {  # file_holders PATH: pids holding PATH open
    for p in /proc/[0-9]*; do
        ls -l "$p/fd" 2>/dev/null | grep -q " $1\$" && printf '%s %s\n' "${p#/proc/}" "$(cat "$p/comm" 2>/dev/null)"
    done
    return 0
}
our_processes() {  # proof binaries still alive (busybox: no pgrep; comm is 15 chars)
    for p in /proc/[0-9]*; do
        c=$(cat "$p/comm" 2>/dev/null)
        case "$c" in remarkable2-pat*|qsgepaper-test) printf '%s %s\n' "${p#/proc/}" "$c" ;; esac
    done
    return 0
}
kill_and_wait() {  # kill_and_wait PID WHAT: SIGTERM, up to 15 s, then SIGKILL
    if kill -0 "$1" 2>/dev/null; then
        say "$2 (pid $1): SIGTERM"
        kill -TERM "$1" 2>/dev/null
        i=0
        while [ $i -lt 15 ] && kill -0 "$1" 2>/dev/null; do sleep 1; i=$((i + 1)); done
        if kill -0 "$1" 2>/dev/null; then
            say "$2 (pid $1) still alive after 15 s: SIGKILL"
            kill -KILL "$1" 2>/dev/null
            sleep 1
        fi
    fi
}
# rails_at_rest LABEL: read the rails; a thermal-poll sample is retaken
# (2 s, at most four times). 0 when the rest pattern was read.
rails_at_rest() {
    t=0
    while :; do
        sh "$proof/rails-state.sh" > "$run_dir/rails.$1" 2>&1
        if diff "$proof/rails.expected" "$run_dir/rails.$1" >/dev/null 2>&1; then
            return 0
        elif diff "$proof/rails.thermal.expected" "$run_dir/rails.$1" >/dev/null 2>&1; then
            t=$((t + 1))
            say "rails ($1): the sy7636a thermal poll at this instant; re-reading in 2 s ($t of 4)"
            [ $t -le 4 ] || return 1
            sleep 2
        else
            diff "$proof/rails.expected" "$run_dir/rails.$1" || true
            return 1
        fi
    done
}

say "run $run_id: plan '$plan', stage timeout ${stage_timeout}s, ack timeout ${ack_timeout}s, row base $row_base, miss budget $allow_misses, prefetch $prefetch, threads $threads ${rt_flag:-SCHED_FIFO on}, bench ${skip_bench}=skip"
status phase=checks
result=incomplete
stopped=no
cand_pid=""
recovered=no
xochitl_state=$(systemctl is-active xochitl.service || true)

refuse_early() {  # before the stop: xochitl untouched
    say "REFUSED: $2"
    restore_governor
    status phase=done result="$1" xochitl="$xochitl_state"
    exit 3
}
model=$(tr -d '\000' </proc/device-tree/model)
[ "$model" = "reMarkable 2.0" ] || refuse_early refused-model "model is '$model'"
if ! (cd "$proof" && sha256sum -c SHA256SUMS >"$run_dir/sums.txt" 2>&1); then
    cat "$run_dir/sums.txt"
    refuse_early refused-sums "sha256sum -c SHA256SUMS failed"
fi
needed="remarkable2-fb-neutral run-stage.sh rails-state.sh rails.expected rails.thermal.expected"
[ "$has_pattern" = yes ] && needed="remarkable2-pattern $needed"
case " $plan " in *" cxx:"*) needed="qsgepaper-test $needed" ;; esac
for f in $needed; do
    grep -q "^$f: OK" "$run_dir/sums.txt" || refuse_early refused-sums "$f is not in SHA256SUMS or does not match"
done
bootcount=$(fw_printenv -n bootcount 2>/dev/null || echo unreadable)
upgrade=$(fw_printenv -n upgrade_available 2>/dev/null || echo unreadable)
[ "$bootcount" = 0 ] || refuse_early refused-uboot "u-boot bootcount is $bootcount"
[ "$upgrade" = 0 ] || refuse_early refused-uboot "u-boot upgrade_available is $upgrade"
[ "$xochitl_state" = active ] || refuse_early refused-xochitl "xochitl.service is $xochitl_state"
xres=$(systemctl show -p Result --value xochitl.service)
[ "$xres" = success ] || refuse_early refused-xochitl "xochitl.service Result is $xres"

# The start accounting (see the header): every start of the unit in the
# last 600 s of this boot, whoever made it, by uptime.
up=$(now)
boot_id=$(cat /proc/sys/kernel/random/boot_id 2>/dev/null || echo unknown)
since=$(systemctl show -p ActiveEnterTimestampMonotonic --value xochitl.service)
[ -n "$since" ] || since=0
unit_age=$((up - since / 1000000))
nrestarts=$(systemctl show -p NRestarts --value xochitl.service)
[ -n "$nrestarts" ] || nrestarts=0
journal=0
for t in $(journalctl -b -u xochitl.service -o short-monotonic MESSAGE_ID=39f53479d3a045ac8e11786248231fbf --no-pager 2>/dev/null \
          | sed -n 's/^\[ *\([0-9]*\)\.[0-9]*\] .*Started .*/\1/p'); do
    [ $((up - t)) -lt 600 ] && journal=$((journal + 1))
done
total=$journal
boot_missing=0
if [ "$up" -lt 600 ] && [ "$journal" -eq 0 ]; then boot_missing=1; total=$((total + 1)); fi
restarts_counted=0
if [ "$unit_age" -lt 600 ] && [ "$nrestarts" -gt 0 ]; then restarts_counted=$nrestarts; total=$((total + nrestarts)); fi
ours=0
if [ -f "$starts_file" ]; then
    while read -r e u b id; do
        [ -n "$e" ] || continue
        [ "$b" = "$boot_id" ] || continue
        [ -n "$u" ] && [ $((up - u)) -lt 600 ] && ours=$((ours + 1))
    done < "$starts_file"
fi
say "start accounting: $total start(s) of xochitl.service in the last 600 s (journal $journal, NRestarts counted $restarts_counted, boot start missing from the journal $boot_missing), $ours of ours (run/starts, this boot, by uptime); the unit's last start $unit_age s ago; StartLimitBurst=4 per 600 s"
[ "$total" -lt 2 ] || refuse_early refused-start-limit "$total starts of xochitl.service already fall within the last 600 s (StartLimitBurst=4 per 600 s, Restart=on-failure): ours would make $((total + 1)) and leave too little for a crash restart; wait"
holders=$(fb0_holders)
foreign_fb=$(printf '%s\n' "$holders" | grep -v ' xochitl$' | grep . || true)
[ -z "$foreign_fb" ] || refuse_early refused-fb0 "something besides xochitl holds /dev/fb0: $foreign_fb"
say "checks passed: model 2.0, sums OK, bootcount 0, upgrade_available 0, xochitl active for $unit_age s, fb0 held by: ${holders:-none}"

watch_pid() {  # watch_pid PID TIMEOUT WHAT: SIGTERM at TIMEOUT, SIGKILL 15 s later; abort file ends it too
    started=$(now)
    termed=no
    term_at=0
    timed_out=no
    while kill -0 "$1" 2>/dev/null; do
        if [ "$termed" = no ] && [ -f "$run_dir/abort" ]; then
            say "abort requested; $3: SIGTERM"
            kill -TERM "$1" 2>/dev/null; termed=yes; term_at=$(now); aborted=yes
        elif [ "$termed" = no ] && [ $(( $(now) - started )) -ge "$2" ]; then
            say "$3: ${2}s timeout: SIGTERM"
            kill -TERM "$1" 2>/dev/null; termed=yes; term_at=$(now); timed_out=yes
        elif [ "$termed" = yes ] && [ $(( $(now) - term_at )) -ge 15 ]; then
            say "$3: still alive 15 s after SIGTERM: SIGKILL"
            kill -KILL "$1" 2>/dev/null
        fi
        sleep 1
    done
    wait "$1"
}
aborted=no
# The CPU-only bench of the pacing, xochitl still running, under the
# same watchdog as a stage.
hold_governor
if [ "$has_pattern" = yes ] && [ "$skip_bench" = no ]; then
    status phase=bench
    say "bench: remarkable2-pattern --bench-encode --bench-phases 38 --bench-reps 2 --allow-misses $allow_misses --prefetch $prefetch --threads $threads $rt_flag (no device node; the rails and fb0 are not touched)"
    "$proof/remarkable2-pattern" --bench-encode --bench-phases 38 --bench-reps 2 --allow-misses "$allow_misses" --prefetch "$prefetch" --threads "$threads" $rt_flag &
    cand_pid=$!
    watch_pid "$cand_pid" 90 "bench"; brc=$?; cand_pid=""
    [ "$aborted" = yes ] && refuse_early aborted "abort requested during the bench"
    [ "$timed_out" = yes ] && refuse_early refused-bench "the bench did not finish in 90 s"
    [ "$brc" = 0 ] || refuse_early refused-bench "the bench exited with $brc: the generator does not keep up with the panel tick on this CPU with these options; nothing was driven"
    say "bench passed"
fi

cleanup() {
    rc=$?
    [ "$recovered" = yes ] && return 0
    recovered=yes
    trap - INT TERM HUP
    status phase=recovering result="$result" code="$rc"
    if [ -n "$cand_pid" ]; then kill_and_wait "$cand_pid" "candidate"; cand_pid=""; fi
    fb0_holders | while read -r pid comm; do
        [ -n "$pid" ] || continue
        case "$comm" in
        remarkable2-pat*|qsgepaper-test) kill_and_wait "$pid" "fb0 holder $comm" ;;
        *) say "fb0 is held by a process that is not ours: $pid $comm (left alone)" ;;
        esac
    done
    say "neutral helper: $proof/remarkable2-fb-neutral"
    "$proof/remarkable2-fb-neutral"
    say "neutral helper exit $?"
    sleep 3
    say "rails after recovery:"
    if rails_at_rest after; then
        cat "$run_dir/rails.after"
        sh "$proof/rails-state.sh" --info
        say "rails are back at rest"
    else
        cat "$run_dir/rails.after"
        sh "$proof/rails-state.sh" --info
        say "WARNING: rails are NOT at the recorded rest pattern after recovery"
    fi
    if [ "$stopped" = yes ]; then
        held=$(fb0_holders)
        if [ -n "$held" ]; then
            say "NOT starting xochitl: /dev/fb0 is still held by: $held"
            status phase=done result="$result" code="$rc" xochitl=blocked-fb0-held
        else
            say "starting xochitl.service"
            systemctl start xochitl.service
            printf '%s %s %s %s\n' "$(date +%s)" "$(now)" "$(cat /proc/sys/kernel/random/boot_id 2>/dev/null || echo unknown)" "$run_id" >> "$starts_file"
            sleep 3
            xochitl_state=$(systemctl is-active xochitl.service || true)
            say "xochitl.service is $xochitl_state (start recorded in run/starts)"
            status phase=done result="$result" code="$rc" xochitl="$xochitl_state"
        fi
    else
        status phase=done result="$result" code="$rc" xochitl="$xochitl_state"
    fi
    restore_governor
    rm -f "$run_dir/stdin.fifo" "$run_dir/ack" "$run_dir/abort"
    say "run $run_id finished: result $result"
}
finish() {  # finish RESULT [CODE]: record and leave through cleanup
    result=$1
    exit "${2:-3}"
}
trap cleanup EXIT
trap 'say "signal received"; finish signalled 130' INT TERM HUP

status phase=stopping
stopped=yes
say "stopping xochitl.service"
systemctl stop xochitl.service
xres=$(systemctl show -p Result --value xochitl.service)
xact=$(systemctl show -p ActiveState --value xochitl.service)
say "after the stop: Result=$xres ActiveState=$xact"
if [ "$xres" != success ] || [ "$xact" != inactive ]; then
    finish refused-stop
fi

status phase=rails
i=1
thermal=0
while [ $i -le 5 ]; do
    sh "$proof/rails-state.sh" > "$run_dir/rails.$i" 2>&1
    if diff "$proof/rails.expected" "$run_dir/rails.$i" >/dev/null; then
        [ $i -eq 1 ] && { say "rails sample 1 (as recorded):"; cat "$run_dir/rails.1"; }
        sh "$proof/rails-state.sh" --info | sed "s/^/  sample $i: /"
        sleep 1
        i=$((i + 1))
    elif diff "$proof/rails.thermal.expected" "$run_dir/rails.$i" >/dev/null; then
        thermal=$((thermal + 1))
        say "rails sample $i is the sy7636a thermal poll (vcom up for a second every 30 s); retaking in 2 s ($thermal of 4 allowed)"
        [ $thermal -le 4 ] || { say "the thermal pattern persists; refusing to drive"; finish refused-rails; }
        sleep 2
    else
        diff "$proof/rails.expected" "$run_dir/rails.$i" || true
        say "rails sample $i matches neither rails.expected nor rails.thermal.expected (above: < expected, > read); refusing to drive"
        finish refused-rails
    fi
done
say "rails: five samples match rails.expected ($thermal thermal-poll samples retaken)"
held=$(fb0_holders)
[ -z "$held" ] || { say "something holds /dev/fb0 after the stop: $held"; finish refused-fb0; }

# epd_lock_free WHEN: nobody may hold /tmp/epd.lock (read-only; the file
# is a flock taken on an O_CREAT fd, so it is left in place: an unlocked
# file blocks nobody).
epd_lock_free() {
    lh=$(file_holders /tmp/epd.lock)
    if [ -n "$lh" ]; then
        say "/tmp/epd.lock is held by: $lh ($1)"
        return 1
    fi
    say "/tmp/epd.lock: held by nobody, left in place ($1)"
    return 0
}
epd_lock_free "before the first candidate" || finish lock-held 5

wait_ack() {  # wait_ack STAGE [PID]: ack=ok|stop|timeout|exited
    rm -f "$run_dir/ack"
    status phase=await-ack candidate="$cand_name" stage="$1" deadline=$(( $(date +%s) + ack_timeout ))
    started=$(now)
    ack=timeout
    while [ $(( $(now) - started )) -lt "$ack_timeout" ]; do
        if [ -f "$run_dir/ack" ]; then
            ack=$(tr -d '\n\r ' < "$run_dir/ack"); rm -f "$run_dir/ack"; break
        fi
        [ -f "$run_dir/abort" ] && { ack=stop; break; }
        if [ -n "${2:-}" ] && ! kill -0 "$2" 2>/dev/null; then ack=exited; break; fi
        sleep 1
    done
    case "$ack" in ok|stop|timeout|exited) ;; *) say "unknown ack '$ack', treated as stop"; ack=stop ;; esac
    say "ack: $ack"
}

# between_candidates: the clean exit, the neutral frame, nobody on the
# lock file, no leftovers, no fb0 holder, the rails at rest. A failure
# ends the session through the normal recovery.
between_candidates() {
    status phase=between candidate="$cand_name"
    left=$(our_processes)
    if [ -n "$left" ]; then
        say "proof processes still alive after the candidate exited: $left"
        printf '%s\n' "$left" | while read -r pid comm; do [ -n "$pid" ] && kill_and_wait "$pid" "leftover $comm"; done
    fi
    say "neutral frame between candidates: $proof/remarkable2-fb-neutral"
    "$proof/remarkable2-fb-neutral"
    nrc=$?
    [ "$nrc" = 0 ] || { say "neutral helper exit $nrc"; finish between-neutral-failed 5; }
    epd_lock_free "between candidates" || finish between-lock-held 5
    sleep 3
    held=$(fb0_holders)
    [ -z "$held" ] || { say "something holds /dev/fb0 between candidates: $held"; finish between-fb0-held 5; }
    left=$(our_processes)
    [ -z "$left" ] || { say "proof processes still alive: $left"; finish between-leftovers 5; }
    if rails_at_rest between; then
        say "rails at rest between candidates:"; cat "$run_dir/rails.between"
        sh "$proof/rails-state.sh" --info | sed 's/^/  /'
    else
        cat "$run_dir/rails.between"
        say "rails are NOT at the recorded rest pattern between candidates; ending the session"
        finish between-rails 5
    fi
    say "clean between candidates: exit 0, neutral frame, lock file free, no leftovers, fb0 free, rails at rest"
}

first=yes
for entry in $plan; do
    cand_name=${entry%%:*}
    cand_stages=$(printf '%s' "${entry#*:}" | tr ',' ' ')
    [ "$first" = yes ] || between_candidates
    first=no
    if [ "$cand_name" = pattern ]; then
        binary=remarkable2-pattern
        status phase=check candidate=pattern
        say "candidate pattern: --check-only (no drive)"
        "$proof/$binary" --check-only &
        cand_pid=$!
        watch_pid "$cand_pid" 60 "check-only"; rc=$?; cand_pid=""
        [ "$rc" = 0 ] || { say "--check-only exited with $rc"; finish refused-check "$rc"; }

        for stage in $cand_stages; do
            status phase=stage candidate=pattern stage="$stage"
            say "stage $stage: $binary --stage $stage --i-am-at-the-panel --allow-misses $allow_misses --row-base $row_base --prefetch $prefetch --threads $threads $rt_flag"
            "$proof/$binary" --stage "$stage" --i-am-at-the-panel --allow-misses "$allow_misses" --row-base "$row_base" --prefetch "$prefetch" --threads "$threads" $rt_flag &
            cand_pid=$!
            watch_pid "$cand_pid" "$stage_timeout" "stage $stage"; rc=$?; cand_pid=""
            say "stage $stage exited with $rc (0 ok, 3 refused, 4 missed frame and blanked, 5 runtime error, 130 signal)"
            [ "$aborted" = yes ] && finish aborted 130
            [ "$timed_out" = yes ] && finish stage-timeout 6
            [ "$rc" = 0 ] || finish "stage-failed-$rc" "$rc"
            wait_ack "$stage"
            case "$ack" in
            ok) ;;
            stop) finish stopped 0 ;;
            timeout) finish ack-timeout 0 ;;
            esac
        done
    else
        binary=qsgepaper-test
        for stage in $cand_stages; do
            case_n=${stage#case-}
            status phase=stage candidate=cxx stage="$stage"
            fifo=$run_dir/stdin.fifo
            rm -f "$fifo"; mkfifo "$fifo" || finish fifo-failed
            exec 3<>"$fifo"
            start_line=$(wc -l < "$log")
            say "qsgepaper-test $case_n (case 1 is the 10 px GC16 checkerboard, the reference); it waits for a newline after Done"
            (cd "$proof" && exec ./qsgepaper-test "$case_n" <&3) &
            cand_pid=$!
            started=$(now)
            done_seen=no
            no_done=no
            while kill -0 "$cand_pid" 2>/dev/null; do
                if tail -n +$((start_line + 1)) "$log" | grep -q '^Done$'; then done_seen=yes; break; fi
                [ -f "$run_dir/abort" ] && { aborted=yes; break; }
                if [ $(( $(now) - started )) -ge "$stage_timeout" ]; then say "no Done within ${stage_timeout}s"; no_done=yes; break; fi
                sleep 1
            done
            if [ "$done_seen" = yes ]; then
                wait_ack "$stage" "$cand_pid"
            else
                ack=none
            fi
            printf '\n' >&3   # releases the getchar; a stopped or exited program ignores it
            watch_pid "$cand_pid" 60 "qsgepaper-test exit"; rc=$?; cand_pid=""
            exec 3>&-
            rm -f "$fifo"
            say "qsgepaper-test exited with $rc (0 ok, 3 init refused or failed, temperature included, 130 signal)"
            [ "$aborted" = yes ] && finish aborted 130
            if [ "$timed_out" = yes ] || [ "$no_done" = yes ]; then finish stage-timeout 6; fi
            [ "$done_seen" = yes ] || finish "cxx-failed-$rc" "$rc"
            [ "$rc" = 0 ] || finish "cxx-exit-$rc" "$rc"
            case "$ack" in stop) finish stopped 0 ;; timeout) finish ack-timeout 0 ;; esac
        done
    fi
done

finish ok 0

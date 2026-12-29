#!/usr/bin/env bash
# The reMarkable 2 display proof, bench step 2, in its SAFE shape: the Air
# side. The proof itself runs on the TABLET under a device-side supervisor
# (tools/remarkable2-proof/run-stage.sh, pushed to
# /home/root/inkhub-dev/proof/) that owns the xochitl stop, the rails check,
# the stage, the watchdog, the neutral helper and the xochitl restart, so a
# dropped ssh session or a dead runner changes nothing on the device. This
# script only reads, launches, polls a status file, tails the log and
# answers the photograph prompts.
#
#   tools/remarkable2-display-proof.sh --dry-run [--record-rails]
#   tools/remarkable2-display-proof.sh --i-am-at-the-panel
#        [--plan "pattern:white,ramp,du,gl16,marker cxx:case-1" | --candidate NAME --stages LIST]
#        [--governor performance]   hold that cpufreq governor for the session (operator-approved
#                                   exception, 16 September 2026; the supervisor restores the previous one)
#        [--allow-misses N] [--row-base 3|4] [--prefetch N] [--threads N] [--no-rt]
#        [--skip-bench] [--stage-timeout SECS] [--ack-timeout SECS]
#   tools/remarkable2-display-proof.sh --attach RUN_ID
#   tools/remarkable2-display-proof.sh --abort
#
# --dry-run reads the device: model, fb0 geometry, one .wbf, the sy7636a
#   hwmon, the u-boot counters, xochitl, the staged files and their sums,
#   and the rails through sh rails-state.sh (five samples), which it diffs
#   against tools/remarkable2-proof/rails.expected. A sample matching
#   rails.thermal.expected instead is the kernel's 30 s epd-thermal poll
#   (vcom up for about a second) and is named, not counted as a mismatch.
#   With --record-rails, or when rails.expected does not exist yet, the
#   first rest sample is written there (the recorded expectation the
#   device-side check compares against; push it with
#   tools/remarkable2-proof-push.sh and commit it).
# --i-am-at-the-panel launches the supervisor with setsid and nohup, then
#   polls: every two seconds it fetches run/status and the new log lines.
#   At phase await-ack it asks you to photograph and type ok (next stage)
#   or stop; the answer is written to run/ack on the device. At phase done
#   it prints the result and exits with the supervisor's code. Ctrl-C here
#   does NOT touch the panel: it writes run/abort, which makes the
#   supervisor end the stage (SIGTERM, then SIGKILL), run the neutral
#   helper and restart xochitl, and this script keeps polling until that
#   is done. If ssh fails the poll retries; the device carries on alone
#   (every wait there has a timeout), and --attach RUN_ID resumes polling.
# --abort writes run/abort for whatever supervisor is running.
#
# Candidates, in a --plan of NAME:STAGE,STAGE entries run in order:
#   pattern         remarkable2-pattern, our program on the patched swtcon
#                   crate (stable 1.98.0, the grouped eight-phase generator);
#                   stages white ramp marker du gl16 all
#   cxx             qsgepaper-test from rM2-stuff, case-N (case-1 is the
#                   10 px GC16 checkerboard, the reference); the patched
#                   build prints the temperature it drives with and refuses
#                   on 0 or outside 1 to 50 C; it waits after Done for a
#                   newline, which the supervisor supplies on your ok.
# One session runs the whole plan in one xochitl stop/start cycle; between
# candidates the supervisor requires a clean exit, parks a neutral frame,
# and checks that nobody holds /tmp/epd.lock (a flock, left in place),
# that no proof process or fb0 holder is left and that the rails are at
# rest (the reboot the earlier rule asked for is not needed).
# Before it stops xochitl it runs the pattern's --bench-encode (CPU only)
# and refuses a session whose generator cannot keep the panel tick.
#
# Rules kept: no write to /dev/mmcblk*, /var/lib/uboot, the u-boot
# environment, /tmp or the rootfs; no service masked or disabled; one
# stop/start of xochitl per run, counted against StartLimitBurst=4 in
# 600 s with Restart=on-failure (a start-limit hit fires
# remarkable-fail.service, which reboots): every start of the unit in
# the last 600 s of this boot counts, ours or not (the journal's Started
# lines by uptime, NRestarts, a boot start the journal may miss), and a
# session is refused at two or more, so that ours makes at most two and
# two crash restarts still fit under the limit; never a password. The
# framebuffer is not the glass on this device: the photograph is the
# verification, per the verify-by-looking rule.
# shellcheck disable=SC2016,SC2029  # remote scripts in single quotes, on purpose
set -euo pipefail
cd "$(dirname "$0")/.."
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
host="${REMARKABLE_HOST:-root@10.11.99.1}"
proof=/home/root/inkhub-dev/proof
expected=tools/remarkable2-proof/rails.expected
thermal_expected=tools/remarkable2-proof/rails.thermal.expected
candidate=""
stages=""
plan=""
allow_misses=0
row_base=4
prefetch=8
threads=2
rt_flag=""
bench_flag=""
governor_flag=""
stage_timeout=180
ack_timeout=300
armed=no
dry=no
record=no
attach=""
abort=no
while [ $# -gt 0 ]; do
    case "$1" in
    --i-am-at-the-panel) armed=yes; shift ;;
    --dry-run) dry=yes; shift ;;
    --record-rails) record=yes; shift ;;
    --attach) attach="$2"; shift 2 ;;
    --abort) abort=yes; shift ;;
    --plan) plan="$2"; shift 2 ;;
    --candidate) candidate="$2"; shift 2 ;;
    --stages) stages="$2"; shift 2 ;;
    --allow-misses) allow_misses="$2"; shift 2 ;;
    --row-base) row_base="$2"; shift 2 ;;
    --prefetch) prefetch="$2"; shift 2 ;;
    --threads) threads="$2"; shift 2 ;;
    --no-rt) rt_flag="--no-rt"; shift ;;
    --governor) governor_flag="--governor $2"; shift 2 ;;
    --skip-bench) bench_flag="--skip-bench"; shift ;;
    --stage-timeout) stage_timeout="$2"; shift 2 ;;
    --ack-timeout) ack_timeout="$2"; shift 2 ;;
    -h|--help) sed -n '2,62p' "$0"; exit 0 ;;
    *) echo "rm2-proof: unexpected argument: $1" >&2; exit 2 ;;
    esac
done
# The plan: --plan as given, or the single-candidate form, or the default.
if [ -z "$plan" ]; then
    [ -n "$candidate" ] || candidate=pattern
    case "$candidate" in
    pattern) [ -n "$stages" ] || stages="white ramp du gl16 marker" ;;
    cxx) [ -n "$stages" ] || stages="case-1" ;;
    *) echo "rm2-proof: unknown candidate $candidate" >&2; exit 2 ;;
    esac
    plan="$candidate:$(printf '%s' "$stages" | tr ' ' ',')"
fi
needed_bins=""
for entry in $plan; do
    name=${entry%%:*}; list=${entry#*:}
    [ "$list" != "$entry" ] && [ -n "$list" ] || { echo "rm2-proof: plan entry '$entry' needs NAME:STAGES" >&2; exit 2; }
    case "$name" in
    pattern) needed_bins="$needed_bins remarkable2-pattern" ;;
    cxx) needed_bins="$needed_bins qsgepaper-test" ;;
    *) echo "rm2-proof: unknown candidate $name in the plan" >&2; exit 2 ;;
    esac
done
if [ "$armed" = no ] && [ "$dry" = no ] && [ -z "$attach" ] && [ "$abort" = no ]; then
    echo "rm2-proof: --i-am-at-the-panel is required to drive the panel (or --dry-run to read only, --attach RUN_ID, --abort)" >&2
    exit 2
fi

opts=(-i "$key" -o BatchMode=yes -o StrictHostKeyChecking=accept-new
      -o ConnectTimeout=10 -o ServerAliveInterval=10 -o ServerAliveCountMax=3)
say() { printf 'rm2-proof: %s\n' "$*"; }
dev() { ssh "${opts[@]}" "$host" "$@"; }

if [ "$abort" = yes ]; then
    say "writing $proof/run/abort"
    dev "cd $proof/run && : > abort.tmp && mv abort.tmp abort && cat status"
    exit 0
fi

poll() {  # poll RUN_ID: follow run/status and the log until phase=done
    local id=$1 next=1 fails=0 status phase stage result code xochitl answer line
    trap 'say "Ctrl-C: asking the supervisor to abort (the device recovers by itself)"; dev "cd $proof/run && : > abort.tmp && mv abort.tmp abort" || true' INT
    while :; do
        if ! out=$(dev "cat $proof/run/status 2>/dev/null; echo '=='; tail -n +$next $proof/run/$id.log 2>/dev/null"); then
            fails=$((fails + 1))
            say "ssh failed ($fails); the device carries on alone; retrying in 5 s (Ctrl-C leaves it to finish, --attach $id resumes)"
            sleep 5
            continue
        fi
        fails=0
        status=${out%%$'\n'==*}
        log=${out#*$'\n'==}
        log=${log#$'\n'}
        if [ -n "$log" ]; then
            while IFS= read -r line; do printf '  | %s\n' "$line"; next=$((next + 1)); done <<<"$log"
        fi
        phase=""; stage=""; result=""; code=""; xochitl=""; cand=""
        for kv in $status; do
            case "$kv" in
            phase=*) phase=${kv#phase=} ;;
            candidate=*) cand=${kv#candidate=} ;;
            stage=*) stage=${kv#stage=} ;;
            result=*) result=${kv#result=} ;;
            code=*) code=${kv#code=} ;;
            xochitl=*) xochitl=${kv#xochitl=} ;;
            esac
        done
        case "$status" in run=$id*) ;; *) say "status line is not for run $id: '$status'"; sleep 2; continue ;; esac
        case "$phase" in
        await-ack)
            while :; do
                printf 'rm2-proof: %s stage %s is on the glass: photograph the panel, then type ok (next) or stop: ' "$cand" "$stage" >&2
                read -r answer </dev/tty || answer=stop
                case "$answer" in ok|stop) break ;; esac
            done
            dev "cd $proof/run && printf '%s' '$answer' > ack.tmp && mv ack.tmp ack"
            say "sent $answer"
            sleep 2
            ;;
        done)
            say "run $id done: result $result, code ${code:-?}, xochitl $xochitl"
            trap - INT
            if [ "$xochitl" != active ]; then
                say "xochitl is NOT active on the device: read the log above; a reboot restores it if nothing else does"
                return 7
            fi
            case "$result" in
            ok|stopped) return 0 ;;
            *) say "the proof did not complete ($result); write what the log says into docs/ports/remarkable-2.md"; return "${code:-1}" ;;
            esac
            ;;
        *) sleep 2 ;;
        esac
    done
}

if [ -n "$attach" ]; then
    say "attaching to run $attach"
    if poll "$attach"; then exit 0; else exit $?; fi
fi

cat <<PLAN
rm2-proof: the plan
  device      $host (key $key)
  plan        $plan
  row base    $row_base   miss budget $allow_misses   prefetch $prefetch   threads $threads   ${rt_flag:-SCHED_FIFO on}   ${bench_flag:-bench first}
  timeouts    stage ${stage_timeout}s   ack ${ack_timeout}s
  1. read-only checks here (model, fb0, wbf, hwmon, u-boot counters, xochitl, the start
     accounting, staged files, rails)
  2. on the device, under setsid/nohup: $proof/run-stage.sh runs the CPU-only bench,
     stops xochitl, reads the rails five times against rails.expected, then each
     candidate of the plan in order (the pattern's --check-only, then one process per
     stage with a watchdog; ok/stop between stages from here; a neutral frame, the lock
     file's holders, leftovers, fb0 and the rails checked between candidates)
  3. on the device, whatever happens: neutral helper, sleep, xochitl restarted and the
     start recorded in run/starts
PLAN
[ "$dry" = yes ] && say "DRY RUN: the device is only read"

say "step 1: read-only checks"
model=$(dev 'tr -d "\000" </proc/device-tree/model')
[ "$model" = "reMarkable 2.0" ] || { say "expected reMarkable 2.0 at $host, found: $model"; exit 3; }
report=$(dev 'set -e
printf "fb0 %s %s %s %s\n" "$(cat /sys/class/graphics/fb0/name)" "$(cat /sys/class/graphics/fb0/virtual_size)" "$(cat /sys/class/graphics/fb0/bits_per_pixel)" "$(cat /sys/class/graphics/fb0/stride)"
printf "wbf %s\n" "$(ls /var/lib/uboot/*.wbf 2>/dev/null | wc -l | tr -d " ")"
printf "hwmon %s\n" "$(cat /sys/class/hwmon/*/name 2>/dev/null | grep -c sy7636a_temperature)"
printf "bootcount %s\n" "$(fw_printenv -n bootcount 2>/dev/null || echo unreadable)"
printf "upgrade_available %s\n" "$(fw_printenv -n upgrade_available 2>/dev/null || echo unreadable)"
printf "xochitl %s\n" "$(systemctl is-active xochitl.service || true)"
printf "xochitl_result %s\n" "$(systemctl show -p Result --value xochitl.service)"
printf "xochitl_since %s\n" "$(systemctl show -p ActiveEnterTimestampMonotonic --value xochitl.service)"
printf "uptime_s %s\n" "$(cut -d. -f1 /proc/uptime)"
printf "nrestarts %s\n" "$(systemctl show -p NRestarts --value xochitl.service)"
printf "boot_id %s\n" "$(cat /proc/sys/kernel/random/boot_id 2>/dev/null || echo unknown)"
printf "journal_starts %s\n" "$(journalctl -b -u xochitl.service -o short-monotonic MESSAGE_ID=39f53479d3a045ac8e11786248231fbf --no-pager 2>/dev/null | sed -n "s/^\[ *\([0-9]*\)\.[0-9]*\] .*Started .*/\1/p" | tr "\n" " ")"
printf "os %s\n" "$(grep IMG_VERSION /etc/os-release | cut -d= -f2)"
printf "supervisor %s\n" "$(cat /home/root/inkhub-dev/proof/run/status 2>/dev/null || echo none)"
printf "epoch %s\n" "$(date +%s)"
printf "starts %s\n" "$(cat /home/root/inkhub-dev/proof/run/starts 2>/dev/null | tr "\n" ";")"
')
echo "$report" | sed 's/^/  /'
get() { echo "$report" | awk -v k="$1" '$1 == k { $1 = ""; sub(/^ /, ""); print }'; }
[ "$(get fb0)" = "mxs-lcdif 260,23936 32 1040" ] || { say "fb0 is not the proved geometry"; exit 3; }
[ "$(get wbf)" = 1 ] || { say "expected exactly one .wbf under /var/lib/uboot"; exit 3; }
[ "$(get hwmon)" = 1 ] || { say "no sy7636a_temperature hwmon"; exit 3; }
[ "$(get bootcount)" = 0 ] || { say "u-boot bootcount is not 0"; exit 3; }
[ "$(get upgrade_available)" = 0 ] || { say "u-boot upgrade_available is not 0"; exit 3; }
[ "$(get xochitl)" = active ] || { say "xochitl.service is not active"; exit 3; }
[ "$(get xochitl_result)" = success ] || { say "xochitl.service Result is not success"; exit 3; }
# The start accounting, as the supervisor does it (see run-stage.sh):
# every start of the unit in the last 600 s of this boot, whoever made
# it, by uptime (the journal's Started lines, NRestarts when the last
# start is in the window, a boot start the journal does not show when
# the uptime is under 600 s); refuse at two or more. run/starts is our
# own record, compared for this boot by uptime.
since=$(get xochitl_since); up=$(get uptime_s); boot_id=$(get boot_id); nrestarts=$(get nrestarts)
unit_age=$(( up - since / 1000000 ))
journal=0
for t in $(get journal_starts); do
    [ $((up - t)) -lt 600 ] && journal=$((journal + 1))
done
total=$journal; boot_missing=0; restarts_counted=0
if [ "$up" -lt 600 ] && [ "$journal" -eq 0 ]; then boot_missing=1; total=$((total + 1)); fi
if [ "$unit_age" -lt 600 ] && [ "${nrestarts:-0}" -gt 0 ]; then restarts_counted=$nrestarts; total=$((total + nrestarts)); fi
ours=0
while read -r e u b id; do
    [ -n "$e" ] || continue
    [ "$b" = "$boot_id" ] || continue
    [ -n "$u" ] && [ $((up - u)) -lt 600 ] && ours=$((ours + 1))
done <<<"$(get starts | tr ';' '\n')"
say "start accounting: $total start(s) of xochitl.service in the last 600 s (journal $journal, NRestarts counted $restarts_counted, boot start missing from the journal $boot_missing), $ours of ours (run/starts, this boot, by uptime); the unit's last start $unit_age s ago; StartLimitBurst=4 per 600 s, Restart=on-failure"
if [ "$total" -ge 2 ]; then
    say "$total starts of xochitl.service already fall within the last 600 s (StartLimitBurst=4 per 600 s): ours would make $((total + 1)) and leave too little for a crash restart; wait"
    exit 3
fi
case "$(get supervisor)" in
    none|*phase=done*) ;;
    *) say "a supervisor run is still in progress on the device: $(get supervisor); use --attach"; exit 3 ;;
esac

say "step 1: staged files and sums on the device"
sums=$(dev "cd $proof 2>/dev/null && sha256sum -c SHA256SUMS 2>&1" || true)
echo "$sums" | sed 's/^/  /'
for f in $needed_bins remarkable2-fb-neutral run-stage.sh rails-state.sh rails.expected rails.thermal.expected; do
    echo "$sums" | grep -q "^$f: OK" || { say "$f is not on the device with the recorded sha256; run tools/remarkable2-proof-push.sh"; exit 3; }
done
for f in rails.expected rails.thermal.expected; do
    [ -f "tools/remarkable2-proof/$f" ] || continue
    dev "cat $proof/$f" | diff "tools/remarkable2-proof/$f" - >/dev/null || { say "$proof/$f on the device differs from tools/remarkable2-proof/$f; push it"; exit 3; }
done

say "step 1: the rails through $proof/rails-state.sh, five samples (xochitl running, read only)"
rails=$(dev "for i in 1 2 3 4 5; do sh $proof/rails-state.sh; echo --; sh $proof/rails-state.sh --info; echo ==; sleep 1; done")
echo "$rails" | sed 's/^/  /'
n=0; bad=0; thermal=0; rest=0; first_rest=""
sample=""
while IFS= read -r line; do
    case "$line" in
    --) n=$((n + 1))
        # A temporary file rather than process substitution, so the runner
        # behaves the same under sh and bash (16 September: run as sh, the
        # <( ) form was a syntax error).
        sample_file=$(mktemp); printf '%s\n' "$sample" >"$sample_file"
        if [ -f "$expected" ] && diff "$sample_file" "$expected" >/dev/null; then
            rest=$((rest + 1)); [ -n "$first_rest" ] || first_rest=$sample
        elif [ -f "$thermal_expected" ] && diff "$sample_file" "$thermal_expected" >/dev/null; then
            thermal=$((thermal + 1)); say "sample $n is the sy7636a thermal poll (vcom up for a second every 30 s); not a mismatch"
        elif [ ! -f "$expected" ]; then
            rest=$((rest + 1)); [ -n "$first_rest" ] || first_rest=$sample
        else
            bad=$((bad + 1)); say "sample $n matches neither $expected nor $thermal_expected:"; diff "$sample_file" "$expected" | sed 's/^/    /' || true
        fi
        rm -f "$sample_file"; sample="" ;;
    ==) ;;
    temp0=*|lcdif=*|fb0_holders=*) ;;
    *) sample=${sample:+$sample$'\n'}$line ;;
    esac
done <<<"$rails"
if [ "$dry" = yes ] && { [ "$record" = yes ] || [ ! -f "$expected" ]; }; then
    [ -n "$first_rest" ] || { say "no rest sample to record (every sample was a thermal poll or a mismatch)"; exit 3; }
    printf '%s\n' "$first_rest" > "$expected"
    say "recorded $expected from the first rest sample; push it (tools/remarkable2-proof-push.sh) and commit it"
fi
[ -f "$expected" ] || { say "no $expected; run --dry-run first (it records the file)"; exit 3; }
if [ "$bad" = 0 ]; then say "rails: $rest of $n samples match $expected, $thermal thermal-poll samples named (compared by name, order-independent)"; else say "rails: $bad of $n samples match neither file"; fi

if [ "$dry" = yes ]; then
    say "dry run: would launch on the device: setsid nohup sh $proof/run-stage.sh --run <id> --plan \"$plan\" --stage-timeout $stage_timeout --ack-timeout $ack_timeout --allow-misses $allow_misses --row-base $row_base --prefetch $prefetch --threads $threads $rt_flag $governor_flag $bench_flag --i-am-at-the-panel"
    say "dry run complete; nothing was changed"
    [ "$bad" = 0 ] || exit 3
    exit 0
fi
[ "$bad" = 0 ] || { say "the rails do not read as recorded; refusing to launch"; exit 3; }

id=$(date -u +%Y%m%dT%H%M%SZ)-$(printf '%s' "$plan" | tr -c 'A-Za-z0-9' '-' | cut -c1-40)
say "step 2: launching the supervisor on the device, run $id"
dev "cd $proof && mkdir -p run && chmod 755 run && rm -f run/ack run/abort && setsid nohup sh ./run-stage.sh --run $id --plan '$plan' --stage-timeout $stage_timeout --ack-timeout $ack_timeout --allow-misses $allow_misses --row-base $row_base --prefetch $prefetch --threads $threads $rt_flag $governor_flag $bench_flag --i-am-at-the-panel >/dev/null 2>&1 </dev/null & sleep 1; cat run/status"
say "step 3: following $proof/run/$id.log (Ctrl-C asks the device to abort and recover; --attach $id resumes)"
if poll "$id"; then rc=0; else rc=$?; fi
[ "$rc" = 0 ] && say "done; write the photographs and the timing lines into docs/ports/remarkable-2.md"
exit "$rc"

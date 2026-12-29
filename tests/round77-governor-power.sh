#!/usr/bin/env bash
set -eu
source "$(dirname "$0")/lib.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/power/bat" "$work/power/ac" "$work/policy"
printf 'Battery\n' > "$work/power/bat/type"
printf 'Mains\n' > "$work/power/ac/type"
printf '0\n' > "$work/power/ac/online"
printf '%s\n' -100000 > "$work/power/bat/current_now"
printf '4165000\n' > "$work/power/bat/voltage_now"
printf '98\n' > "$work/power/bat/capacity"
printf '250\n' > "$work/power/bat/temp"
printf 'ondemand\n' > "$work/policy/scaling_governor"
printf 'performance schedutil ondemand\n' > "$work/policy/scaling_available_governors"
printf '996000\n' > "$work/policy/scaling_cur_freq"
export POWER_ROOT="$work/power" POLICY_ROOT="$work/policy" SAMPLES=1 SETTLE=0 INTERVAL=1
sh "$REPO/tools/governor-power-probe.sh" > "$work/result.csv"
assert_eq 'five comparison legs plus CSV header' 6 "$(wc -l < "$work/result.csv" | tr -d ' ')"
assert_eq 'original governor restored after success' ondemand "$(cat "$work/policy/scaling_governor")"
assert_eq 'alternates performance/schedutil/performance/schedutil/performance' 'performance schedutil performance schedutil performance' "$(awk -F, 'NR>1 {printf "%s%s", sep,$2; sep=" "}' "$work/result.csv")"
printf '1\n' > "$work/power/ac/online"
if sh "$REPO/tools/governor-power-probe.sh" > "$work/rejected.csv" 2> "$work/error"; then fail 'charging measurement must be refused'; else pass 'charging measurement refused'; fi
assert_eq 'refusal writes no samples' 0 "$(wc -c < "$work/rejected.csv" | tr -d ' ')"
assert_eq 'refusal preserves governor' ondemand "$(cat "$work/policy/scaling_governor")"
printf '0\n' > "$work/power/ac/online"
SAMPLES=60 sh "$REPO/tools/governor-power-probe.sh" > "$work/interrupted.csv" 2> "$work/interrupted.err" &
probe=$!
sleep 1
printf '1\n' > "$work/power/ac/online"
if wait "$probe"; then fail 'cable reconnect must abort'; else pass 'cable reconnect aborts an active measurement'; fi
assert_eq 'governor restored after reconnect abort' ondemand "$(cat "$work/policy/scaling_governor")"
printf '0\n' > "$work/power/ac/online"
printf '%s\n' '-100oops' > "$work/power/bat/current_now"
if sh "$REPO/tools/governor-power-probe.sh" > "$work/invalid.csv" 2> "$work/invalid.err"; then fail 'malformed current must abort'; else pass 'malformed current aborts measurement'; fi
assert_eq 'governor restored after malformed reading' ondemand "$(cat "$work/policy/scaling_governor")"
finish

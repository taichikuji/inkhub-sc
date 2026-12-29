#!/bin/sh
# Bench-only, awake A/B comparisons. Run detached, with USB initially attached.
# --plan reads the prerequisites but changes nothing. --arm waits for unplug.
# Preserves preference files, lights and radio policy. No gauge/PMIC writes.
set -eu
case "${1:-}" in --plan|--arm) mode=$1 ;; *) echo 'usage: kobo-radio-power-audit.sh --plan|--arm' >&2; exit 2 ;; esac
test "$(tr -d '\000' </proc/device-tree/model)" = 'Kobo Libra 2'
base=/mnt/onboard/libra2-linux
bat=/sys/class/power_supply/bd71828_bat
ac=/sys/class/power_supply/bd71828_ac/online
cool=/sys/class/backlight/0-0036/brightness
warm=/sys/class/backlight/1-0036/brightness
wifi=/usr/sbin/libra2-wifi
bt=/usr/sbin/libra2-bt
speaker=${AUDIT_SPEAKER:-}
audio=${AUDIT_AUDIO:-}
decoder=/apps-user/listen/audio/ffmpeg
if [ -n "$speaker" ]; then
    printf '%s\n' "$speaker" | grep -Eq '^([0-9A-F]{2}:){5}[0-9A-F]{2}$'
    test -r "$audio" && test -x "$decoder"
fi
read -r old_cool < "$cool"
read -r old_warm < "$warm"
read -r old_wifi < "$base/wifi/switch"
read -r old_bt < "$base/bluetooth/switch"
# This sitting starts associated with Bluetooth off, without active audio.
test "$old_wifi" = on
test "$old_bt" = off
grep -Eq '^idle_minutes[[:space:]]*=[[:space:]]*never$' "$base/power.conf"
grep -Eq '^power_off_minutes[[:space:]]*=[[:space:]]*never$' "$base/power.conf"
read -r governor < /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor
test "$governor" = schedutil
test ! -d /sys/class/bluetooth/hci0
read -r link < /sys/class/net/wlan0/operstate
test "$link" = up
[ -z "$speaker" ] || printf '%s\n' 'FIRST: speaker playback with Wi-Fi off, then on (35% volume), then connected/silent.'
printf '%s\n' 'Then Wi-Fi only; both on; Bluetooth only; both off; Wi-Fi only again; light A/B/A.'
test "$mode" != --plan || exit 0
read -r online < "$ac"
test "$online" = 1
lock=/run/kobo-radio-power-audit
mkdir "$lock" || { echo 'An audit lock already exists; inspect it before retrying' >&2; exit 1; }
printf '%s\n' "$$" > "$lock/pid"
work=$(mktemp -d "$base/log/power-audit-20260921.XXXXXX")
cp "$base/wifi/switch" "$work/wifi-switch"
cp "$base/bluetooth/switch" "$work/bt-switch"
cat /proc/sys/kernel/random/boot_id > "$work/boot-id"
printf '%s\n' "$old_cool $old_warm" > "$work/lights"
printf '%s\n' "$work" > "$lock/evidence"
changed=0
policy_pid=
launcher_pid=
guard=
result=aborted
decoder_pid=
output_pid=
old_volume=
phase=waiting-for-unplug
checkpoint=initialising
fail() { printf 'ABORT: phase=%s check=%s\n' "$phase" "$*" >> "$lock/events"; exit 1; }
# Helpers have their own waits; bound the parent as well. A kernel hang still
# requires physical recovery. USB preflight is required before arming this.
bounded() {
    read -r started _unused < /proc/uptime
    read -r before_cc < "$bat/charge_counter"
    "$@" >> "$lock/events" 2>&1 &
    child=$!
    ( sleep 75; kill -TERM "$child" 2>/dev/null || exit 0; sleep 3; kill -KILL "$child" 2>/dev/null || true ) &
    timer=$!
    rc=0
    wait "$child" || rc=$?
    kill "$timer" 2>/dev/null || true
    wait "$timer" 2>/dev/null || true
    read -r ended _unused < /proc/uptime
    read -r after_cc < "$bat/charge_counter"
    printf '%s,%s,%s,%s,%s,%s\n' "$*" "$started" "$ended" "$before_cc" "$after_cc" "$rc" >> "$lock/transitions.csv"
    return "$rc"
}
stop_audio() {
    for pid in "$decoder_pid" "$output_pid"; do
        [ -z "$pid" ] || kill -TERM "$pid" 2>/dev/null || true
    done
    for pid in "$decoder_pid" "$output_pid"; do
        [ -z "$pid" ] || wait "$pid" 2>/dev/null || true
    done
    decoder_pid=
    output_pid=
}
cleanup() {
    exit_code=$?
    trap - EXIT INT TERM HUP
    set +e
    [ "$result" = complete ] || printf 'Stopped: phase=%s checkpoint=%s exit=%s\n' "$phase" "$checkpoint" "$exit_code" >> "$lock/events"
    [ -z "$guard" ] || kill "$guard" 2>/dev/null
    restored=1
    stop_audio
    if [ "$changed" = 1 ]; then
        if [ -n "$old_volume" ]; then
            bounded "$bt" volume "$speaker" "$old_volume" || restored=0
        fi
        bounded "$wifi" on || restored=0
        bounded "$bt" power off || restored=0
        cp "$work/wifi-switch" "$base/wifi/switch" || restored=0
        cp "$work/bt-switch" "$base/bluetooth/switch" || restored=0
        printf '%s\n' "$old_cool" > "$cool" || restored=0
        printf '%s\n' "$old_warm" > "$warm" || restored=0
    fi
    if [ -n "$policy_pid" ] && [ -r "/proc/$policy_pid/comm" ]; then
        read -r name < "/proc/$policy_pid/comm"
        [ "$name" != libra2-radiod ] || kill -CONT "$policy_pid"
    fi
    if [ -n "$launcher_pid" ] && [ -r "/proc/$launcher_pid/comm" ]; then
        read -r name < "/proc/$launcher_pid/comm"
        [ "$name" != libra2-launcher ] || kill -CONT "$launcher_pid"
        # Linux comm truncates the launcher executable name to 15 bytes.
        [ "$name" != libra2-launcher2 ] || kill -CONT "$launcher_pid"
    fi
    [ "$restored" = 1 ] || result=restore-failed
    printf '%s\n' "$result" > "$lock/status"
    cp "$lock/status" "$work/status"
    [ ! -f "$lock/samples.csv" ] || cp "$lock/samples.csv" "$work/samples.csv"
    [ ! -f "$lock/events" ] || cp "$lock/events" "$work/events"
    [ ! -f "$lock/transitions.csv" ] || cp "$lock/transitions.csv" "$work/transitions.csv"
    sync
    # Keep the small completed lock as a result locator, not a running marker.
    rm -f "$lock/pid"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP
printf 'waiting-for-unplug\n' > "$lock/status"
n=0
while :; do
    read -r online < "$ac"
    [ "$online" != 0 ] || break
    [ "$n" -lt 240 ] || exit 1
    sleep 5
    n=$((n + 1))
done
changed=1
# Isolate hardware/radio costs without the launcher's automatic-light writes.
# This is a controlled idle benchmark, not normal whole-UI idle consumption.
checkpoint=pause-launcher
launcher_pid=$(pidof libra2-launcher2)
case "$launcher_pid" in ''|*[!0-9]*) fail 'expected one launcher process' ;; esac
kill -STOP "$launcher_pid"
if [ -r /run/libra2-radiod.pid ]; then
    read -r policy_pid < /run/libra2-radiod.pid
    case "$policy_pid" in ''|*[!0-9]*) exit 1 ;; esac
    read -r name < "/proc/$policy_pid/comm"
    test "$name" = libra2-radiod
    kill -STOP "$policy_pid"
fi
( sleep 1500; kill -TERM "$$" ) &
guard=$!
printf 'command,start_uptime_s,end_uptime_s,start_counter_uAh,end_counter_uAh,exit_status\n' > "$lock/transitions.csv"
printf 'phase,uptime_s,current_uA,voltage_uV,counter_uAh,cool,warm,frequency_kHz\n' > "$lock/samples.csv"
phase_wifi=on
phase_bt=off
set_lights() { printf '%s\n' "$1" > "$cool"; printf '%s\n' "$2" > "$warm"; }
radios() {
    phase_wifi=$1
    phase_bt=$2
    bounded "$wifi" "$1"
    bounded "$bt" power "$2"
    if [ "$1" = on ]; then
        # Completion of the start script only proves supplicant started.
        count=0
        while ! "$wifi" status | grep -q 'state[[:space:]]*COMPLETED'; do
            [ "$count" -lt 30 ] || return 1
            sleep 2
            count=$((count + 1))
        done
        iw dev wlan0 get power_save | grep -q 'on'
    fi
    if [ "$2" = on ]; then
        "$bt" status | grep -q 'powered[[:space:]]*yes'
        if [ -n "$speaker" ] && bluetoothctl info "$speaker" | grep -q 'Connected: yes'; then
            bounded "$bt" disconnect "$speaker"
        fi
        # Do not label connected/audio consumption as Bluetooth idle.
        test -z "$("$bt" paired | awk '$NF == "connected" {print}')"
    fi
}
window() {
    phase=$1
    samples=$2
    expected_c=$3
    expected_w=$4
    checkpoint=settling
    printf '%s\n' "$phase" > "$lock/status"
    sleep 20
    case "$phase" in speaker_*)
        bluetoothctl info "$speaker" | grep -q 'Connected: yes'
        bluealsa-cli info "$pcm" > "$work/$phase-sink"
        case "$phase" in *playing*) grep -q 'Running: true' "$work/$phase-sink" ;; esac
        ;;
    esac
    n=0
    while [ "$n" -lt "$samples" ]; do
        checkpoint=usb
        read -r online < "$ac"
        [ "$online" = 0 ] || fail 'USB reconnected'
        checkpoint=governor
        read -r selected < /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor
        test "$selected" = "$governor"
        if [ "$phase_wifi" = on ]; then
            read -r link < /sys/class/net/wlan0/operstate
            test "$link" = up
        else
            test ! -d /sys/module/rtw88_8723ds
        fi
        if [ "$phase_bt" = on ]; then test -d /sys/class/bluetooth/hci0
        else test ! -d /sys/class/bluetooth/hci0; fi
        if [ -n "$decoder_pid" ]; then
            kill -0 "$decoder_pid"
            kill -0 "$output_pid"
        fi
        read -r c < "$cool"
        read -r w < "$warm"
        [ "$c" = "$expected_c" ] && [ "$w" = "$expected_w" ] || fail "lights changed: $c/$w expected $expected_c/$expected_w"
        checkpoint=sample
        read -r uptime rest < /proc/uptime
        read -r current < "$bat/current_now"
        read -r voltage < "$bat/voltage_now"
        read -r counter < "$bat/charge_counter"
        read -r freq < /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq
        printf '%s,%s,%s,%s,%s,%s,%s,%s\n' "$phase" "$uptime" "$current" "$voltage" "$counter" "$c" "$w" "$freq" >> "$lock/samples.csv"
        n=$((n + 1))
        sleep 5
    done
    cp "$lock/samples.csv" "$work/samples.csv"
}
start_audio() {
    fifo="$lock/audio.fifo"
    [ -p "$fifo" ] || mkfifo "$fifo"
    # Same ffmpeg -> s16le -> BlueALSA path as Listen. No file/book progress
    # is changed. Sink backpressure clocks the decoder, not a synthetic load.
    bluealsa-cli open "$pcm" < "$fifo" >> "$lock/events" 2>&1 &
    output_pid=$!
    "$decoder" -nostdin -v error -i "$audio" -t 125 -map 0:a:0 -vn \
        -ac "$channels" -ar "$rate" -f s16le -c:a pcm_s16le pipe:1 \
        > "$fifo" 2>> "$lock/events" &
    decoder_pid=$!
}
set_lights 0 0
if [ -n "$speaker" ]; then
    phase=speaker_connect
    checkpoint=radios
    radios off on
    checkpoint=connect
    bounded "$bt" connect "$speaker"
    "$bt" volume "$speaker" > "$lock/volume-before"
    old_volume=$(awk '$1 == "volume" {print $2}' "$lock/volume-before")
    case "$old_volume" in ''|*[!0-9]*) exit 1 ;; esac
    pcm=$(awk '$1 == "pcm" {print $2}' "$lock/volume-before")
    bluealsa-cli info "$pcm" > "$work/audio-sink"
    grep -q 'Format:.*S16_LE' "$work/audio-sink"
    rate=$(awk '$1 == "Sampling:" || $1 == "Rate:" {print $2}' "$work/audio-sink")
    channels=$(awk '$1 == "Channels:" {print $2}' "$work/audio-sink")
    case "$rate" in ''|*[!0-9]*) exit 1 ;; esac
    case "$channels" in 1|2) ;; *) exit 1 ;; esac
    bounded "$bt" volume "$speaker" 35
    start_audio
    window speaker_playing_wifi_off 18 0 0
    stop_audio
    bounded "$wifi" on
    phase_wifi=on
    count=0
    while ! "$wifi" status | grep -q 'state[[:space:]]*COMPLETED'; do
        [ "$count" -lt 30 ] || exit 1
        sleep 2
        count=$((count + 1))
    done
    iw dev wlan0 get power_save | grep -q 'on'
    start_audio
    window speaker_playing_wifi_on 18 0 0
    stop_audio
    window speaker_connected_silent 12 0 0
    bounded "$bt" volume "$speaker" "$old_volume"
    old_volume=
fi
phase=idle_radios
checkpoint=radios
radios on off
window wifi_only_before 18 0 0
radios on on
window both_on 18 0 0
radios off on
window bluetooth_only 18 0 0
radios off off
window both_off 18 0 0
radios on off
window wifi_only_after 18 0 0
set_lights "$old_cool" "$old_warm"
window lights_before 12 "$old_cool" "$old_warm"
set_lights 0 0
window lights_off 12 0 0
set_lights "$old_cool" "$old_warm"
window lights_restored 12 "$old_cool" "$old_warm"
result=complete

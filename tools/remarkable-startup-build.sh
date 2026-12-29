#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
# NO APOSTROPHES ANYWHERE BELOW, INCLUDING IN THE COMMENTS. Everything from
# here to the closing quote is ONE single-quoted argument: an apostrophe ends
# that string, the newline after it ends the in_container command, and every
# line below it then runs on the BUILD HOST instead of in the container. That
# is not a hypothetical. Between 3def755d (16 September 2026) and this round
# one comment carried one, so from that line on the whole script ran on the
# host and stopped at the powerd version read with
# `sed: /repo/br2-external/...: No such file or directory`.
in_container --root -- bash -ec '
mkdir -p /repo/out/remarkable1 /repo/out/remarkable2
arm-linux-gnueabihf-gcc -Wall -Wextra -Werror -O2 -static -s /repo/tools/remarkable-boot-key.c -o /repo/out/remarkable1/remarkable-boot-key
arm-linux-gnueabihf-gcc -Wall -Wextra -Werror -O2 -static -s /repo/tools/remarkable-display-init.c -o /repo/out/remarkable1/remarkable-display-init
arm-linux-gnueabihf-gcc -Wall -Wextra -Werror -O2 -static -s /repo/tools/remarkable-power-request.c -o /repo/out/remarkable1/remarkable-power-request
set +e
qemu-arm-static /repo/out/remarkable1/remarkable-boot-key
code=$?
set -e
test "$code" = 2
set +e
qemu-arm-static /repo/out/remarkable1/remarkable-display-init
code=$?
set -e
test "$code" = 1
set +e
qemu-arm-static /repo/out/remarkable1/remarkable-power-request sleep
code=$?
set -e
test "$code" = 2
# LIBRA2-POWERD FOR BOTH TABLETS, and it is built here rather than by
# scripts/in-container/build-powerd-bench.sh because that script is the
# KOBO: it wants a Buildroot output on the machine and links against
# static musl, which is that image and not this one. The source is plain
# C with no library beyond libc, so the port builds it with
# the same cross compiler and the same flags as the three helpers above,
# static for the same reason they are: nothing of ours may depend on a
# loader or a libc version in stock reMarkable OS.
#
# THE VERSION IS THE PACKAGE VERSION, read out of the .mk rather than typed
# here, with a suffix that says which build this is. "libra2-powerd -V"
# on a tablet then tells a port binary from an image one, which is the
# whole reason that .mk keeps a version at all.
# Use the package Makefile so both ports include the same sources and
# required flags. Build in a temporary directory to avoid stale objects.
powerd_src=/repo/br2-external/package/libra2-powerd/src
powerd_version="$(sed -n "s/^LIBRA2_POWERD_VERSION = //p" /repo/br2-external/package/libra2-powerd/libra2-powerd.mk)+remarkable"
test -n "$powerd_version"
powerd_work=$(mktemp -d)
cp "$powerd_src"/*.c "$powerd_src"/*.h "$powerd_src/Makefile" "$powerd_work/"
make -C "$powerd_work" CC=arm-linux-gnueabihf-gcc CFLAGS="-O2 -Werror" \
    LDFLAGS="-static -s" VERSION="$powerd_version"
install -m755 "$powerd_work/libra2-powerd" /repo/out/remarkable1/libra2-powerd
rm -rf "$powerd_work"
said="$(qemu-arm-static /repo/out/remarkable1/libra2-powerd -V)"
test "$said" = "libra2-powerd $powerd_version"
# And it refuses to run with nothing to watch, which is the one gate that
# proves the binary is whole rather than merely linked.
set +e
qemu-arm-static /repo/out/remarkable1/libra2-powerd -i /nonexistent/event0 -l /dev/null -c /nonexistent >/dev/null 2>&1
code=$?
set -e
test "$code" != 0
# THE reMarkable 2 BOOT PROBE: the finger on the glass at power-on, which is
# that board answer to the reMarkable 1 page key. It is what select.sh runs
# above the startup preference on every boot with a payload installed, and
# what execs the chooser when a finger is there.
arm-linux-gnueabihf-gcc -Wall -Wextra -Werror -O2 -static -s /repo/tools/remarkable-boot-touch.c -o /repo/out/remarkable2/remarkable-boot-touch
set +e
qemu-arm-static /repo/out/remarkable2/remarkable-boot-touch
code=$?
set -e
# The same check remarkable-boot-key gets and for the same reason: the helper
# opens the absolute path /proc/device-tree/model, this is not that board, and
# a fixture model file is unreachable without an environment override the
# helper deliberately has not got. What it decides is proved natively below.
test "$code" = 2
# AND THE DECISIONS, COMPILED A SECOND TIME WITH THE CONTAINER GCC. The slot
# table and the handover to the chooser both live in
# tools/remarkable-boot-touch.h, so this binary links the same code the helper
# does and runs it on the host, where a stub chooser can be started and its
# argv and its descriptors looked at.
probe_test=$(mktemp -d)
gcc -Wall -Wextra -Werror -O2 -I /repo/tools /repo/tools/remarkable-boot-touch-test.c -o "$probe_test/boot-touch-test"
"$probe_test/boot-touch-test"
rm -rf "$probe_test"
# The reMarkable 2 neutral-frame helper: what puts that panel back when
# no session is alive to do it (the recovery unit, --select stock).
arm-linux-gnueabihf-gcc -Wall -Wextra -Werror -O2 -static -s /repo/tools/remarkable2-fb-neutral.c -o /repo/out/remarkable2/remarkable2-fb-neutral
neutral=/repo/out/remarkable2/remarkable2-fb-neutral
fake=$(mktemp -d)
mkdir -p "$fake/sys/class/graphics/fb0" "$fake/sys/devices/system/cpu/cpufreq/policy0" "$fake/dev"
printf "mxs-lcdif\n" > "$fake/sys/class/graphics/fb0/name"
printf "260,23936\n" > "$fake/sys/class/graphics/fb0/virtual_size"
printf "32\n" > "$fake/sys/class/graphics/fb0/bits_per_pixel"
printf "1040\n" > "$fake/sys/class/graphics/fb0/stride"
printf "performance\n" > "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor"
: > "$fake/dev/fb0"
expect() { local want=$1 what=$2; shift 2; local got=0; "$@" >/tmp/neutral.log 2>&1 || got=$?; \
    if [ "$got" != "$want" ]; then echo "neutral check failed: $what: exit $got, wanted $want" >&2; cat /tmp/neutral.log >&2; exit 1; fi; \
    printf "   ok  exit %s  %s\n" "$got" "$what"; }
expect 2 "bad argument is a usage error" qemu-arm-static $neutral --bogus
expect 3 "no sysfs is refused" qemu-arm-static $neutral --root /nonexistent
expect 0 "--dry-run on the proved geometry" qemu-arm-static $neutral --root "$fake" --dry-run
expect 0 "--dry-run does not write the governor" qemu-arm-static $neutral --root "$fake" --dry-run --governor ondemand
grep -q "would go to ondemand" /tmp/neutral.log
test "$(cat "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor")" = performance
expect 5 "a regular file as fb0 fails at FBIOGET_VSCREENINFO" qemu-arm-static $neutral --root "$fake" --governor ondemand
# And the clock went back even though the panel half could not: a board
# left at performance by a dead session is the case this is for.
test "$(cat "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor")" = ondemand
# WHAT THE SESSION WROTE DOWN WINS OVER THE COMMAND LINE. A session
# records the governor it replaced on tmpfs before it takes the clock,
# because by the time this helper runs there is no session left to ask.
mkdir -p "$fake/run/inkhub-startup"
printf "performance\n" > "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor"
printf "schedutil\n" > "$fake/run/inkhub-startup/governor-previous"
expect 5 "the recorded governor is preferred to the fallback" qemu-arm-static $neutral --root "$fake" --governor ondemand
test "$(cat "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor")" = schedutil
test ! -e "$fake/run/inkhub-startup/governor-previous"
# And junk in that file is ignored rather than written into sysfs.
printf "performance\n" > "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor"
printf "not a governor/name\n" > "$fake/run/inkhub-startup/governor-previous"
expect 5 "junk in the record is ignored" qemu-arm-static $neutral --root "$fake" --governor ondemand
test "$(cat "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor")" = ondemand
rm -f "$fake/run/inkhub-startup/governor-previous"
# THE COLD-BOOT fb0, WHICH IS THE BOOT THIS HELPER IS FOR. An InkHub boot
# has no xochitl, so until a session configures the ring fb0 carries the
# mxsfb probe default. The driver name is the gate; the three values are a
# report, the pan to slot 16 is what they gate, and the rails and the
# clock come back either way.
printf "1872,1404\n" > "$fake/sys/class/graphics/fb0/virtual_size"
printf "16\n" > "$fake/sys/class/graphics/fb0/bits_per_pixel"
printf "3744\n" > "$fake/sys/class/graphics/fb0/stride"
expect 0 "an unconfigured mxs-lcdif is reported, not refused" qemu-arm-static $neutral --root "$fake" --dry-run
grep -q "not the proved geometry" /tmp/neutral.log
grep -q "slot 16 is left alone and not panned" /tmp/neutral.log
printf "performance\n" > "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor"
expect 5 "an unconfigured mxs-lcdif still gives the clock back" qemu-arm-static $neutral --root "$fake" --governor ondemand
test "$(cat "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor")" = ondemand
printf "260,23936\n" > "$fake/sys/class/graphics/fb0/virtual_size"
printf "32\n" > "$fake/sys/class/graphics/fb0/bits_per_pixel"
printf "1040\n" > "$fake/sys/class/graphics/fb0/stride"
printf "mxc_epdc_fb\n" > "$fake/sys/class/graphics/fb0/name"
printf "performance\n" > "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor"
expect 3 "wrong fb name is refused" qemu-arm-static $neutral --root "$fake" --dry-run
expect 3 "wrong fb name still gives the clock back" qemu-arm-static $neutral --root "$fake" --governor ondemand
test "$(cat "$fake/sys/devices/system/cpu/cpufreq/policy0/scaling_governor")" = ondemand
rm -rf "$fake"
'

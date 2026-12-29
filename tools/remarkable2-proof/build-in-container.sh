#!/usr/bin/env bash
# Builds the reMarkable 2 display-proof candidates. Runs INSIDE the
# libra2-linux build container (tools/remarkable2-proof-build.sh starts it on
# the Max) with these mounts:
#   /rm2         ~/build/rm2-src on the Max: rM2-stuff/ (timower, GPL-3.0),
#                crate/swtcon-0.1.0/ (yobert, MIT label, treated as GPL-3.0),
#                plus the scratch trees this script makes under proof-build/
#   /proof-src   tools/remarkable2-proof from the repo (read-only)
#   /out         where the binaries, licences and sums go
#
# Products:
#   qsgepaper-test              rM2-stuff tools/swtcon-test on libs/swtcon,
#                               C++20, NEON intrinsics kernel, static, with
#                               qsgepaper-test-proof.patch applied (the
#                               temperature print and refusal after the
#                               prime, stop-signal handlers that blank)
#   remarkable2-pattern         our pattern program on the patched crate,
#                               the pinned stable 1.98.0, static glibc, no
#                               NEON (the grouped generator is scalar u64
#                               code; the crate's NEON strip encoder is
#                               only the test oracle now, and the nightly
#                               build of 16 September is gone with it)
#   remarkable2-fb-neutral      the static C neutral-frame helper
#   run-stage.sh, rails-state.sh, rails.expected, rails.thermal.expected
#                               the device-side supervisor, the rails list
#                               and its recorded expectations, copied from
#                               the repo so that SHA256SUMS covers them
#   licences/                   the sources' licence files and our patches
#   SHA256SUMS, FILE.txt, MANIFEST.txt
#
# The crate and the pattern build on the container's pinned 1.98.0 with a
# CARGO_HOME under /rm2; nothing here touches the workspace.
set -euo pipefail
export PATH=/usr/local/cargo/bin:$PATH
target=armv7-unknown-linux-gnueabihf
work=/rm2/proof-build
src=/proof-src
out=/out
say() { printf '==> %s\n' "$*" >&2; }

test -d /rm2/rM2-stuff/libs/swtcon || { echo "missing /rm2/rM2-stuff" >&2; exit 1; }
test -f /rm2/crate/swtcon-0.1.0/Cargo.toml || { echo "missing /rm2/crate/swtcon-0.1.0" >&2; exit 1; }
mkdir -p "$work" "$out/licences"
rm -f "$out"/qsgepaper-test "$out"/remarkable2-pattern "$out"/remarkable2-pattern-scalar "$out"/remarkable2-fb-neutral "$out"/SHA256SUMS

say "patched crate"
rm -rf "$work/swtcon" "$work/pattern"
cp -a /rm2/crate/swtcon-0.1.0 "$work/swtcon"
rm -f "$work/swtcon/.cargo/config.toml"   # the crate's own cross config names an AUR toolchain
(cd "$work/swtcon" && patch -p1 --forward --no-backup-if-mismatch < "$src/swtcon-0.1.0-proof.patch")
cp -a "$src/pattern" "$work/pattern"

export CARGO_HOME=/rm2/cargo-home
mkdir -p "$CARGO_HOME"
export CARGO_INCREMENTAL=0

say "crate tests on the host (stable 1.98.0)"
(cd "$work/swtcon" && CARGO_TARGET_DIR="$work/target-host" cargo test --release 2>&1 | grep -E '^(test |running|test result|error|thread .* panicked|failures)' )
(cd "$work/swtcon" && CARGO_TARGET_DIR="$work/target-host" cargo test --release 2>&1 | grep -E '^test result' | grep -q -v ' 0 failed' && { echo "crate tests failed" >&2; exit 1; } || true)

say "pattern binary, stable 1.98.0, static glibc"
(cd "$work/pattern" && CARGO_TARGET_DIR="$work/target-stable" \
    cargo build --release --target "$target" --bin remarkable2-pattern 2>&1 | grep -v '^ *Compiling' )
cp "$work/target-stable/$target/release/remarkable2-pattern" "$out/remarkable2-pattern"

say "neutral-frame helper"
arm-linux-gnueabihf-gcc -Wall -Wextra -Werror -O2 -static -s "$src/remarkable2-fb-neutral.c" -o "$out/remarkable2-fb-neutral"

say "qsgepaper-test (rM2-stuff libs/swtcon + tools/swtcon-test/main.cpp, with qsgepaper-test-proof.patch)"
# A copy of just the two directories the target needs, patched in place;
# the checkout under /rm2 stays pristine.
rm -rf "$work/rm2-proof"
mkdir -p "$work/rm2-proof/libs" "$work/rm2-proof/tools"
cp -a /rm2/rM2-stuff/libs/swtcon "$work/rm2-proof/libs/swtcon"
cp -a /rm2/rM2-stuff/tools/swtcon-test "$work/rm2-proof/tools/swtcon-test"
(cd "$work/rm2-proof" && patch -p1 --forward --no-backup-if-mismatch < "$src/qsgepaper-test-proof.patch")
mkdir -p "$work/cxx"
cp "$src/qsgepaper-test-CMakeLists.txt" "$work/cxx/CMakeLists.txt"
rm -rf "$work/cxx-build"
cmake -S "$work/cxx" -B "$work/cxx-build" -DRM2_STUFF="$work/rm2-proof" \
    -DCMAKE_TOOLCHAIN_FILE="$src/qsgepaper-test-toolchain.cmake" -DCMAKE_BUILD_TYPE=Release >/dev/null
cmake --build "$work/cxx-build" -j2 2>&1 | grep -E 'error|warning: Using|Linking|Built target' || true
cp "$work/cxx-build/qsgepaper-test" "$out/qsgepaper-test"
arm-linux-gnueabihf-strip "$out/qsgepaper-test"

say "file"
file "$out"/qsgepaper-test "$out"/remarkable2-pattern "$out"/remarkable2-fb-neutral | tee "$out/FILE.txt"
for b in qsgepaper-test remarkable2-pattern remarkable2-fb-neutral; do
    file "$out/$b" | grep -q 'ELF 32-bit LSB.*ARM' || { echo "$b is not ARM" >&2; exit 1; }
    file "$out/$b" | grep -q 'statically linked' || { echo "$b is not static" >&2; exit 1; }
done

say "qemu: argument parsing and refusals against a fake sysfs"
fake=$work/fake
rm -rf "$fake"; mkdir -p "$fake"
mk_tree() {
    local root=$1 fbname=$2 rails=$3
    mkdir -p "$root/sys/class/graphics/fb0" "$root/sys/bus/i2c/devices/3-0062" \
        "$root/sys/class/hwmon/hwmon0" "$root/sys/class/hwmon/hwmon1" "$root/proc/device-tree" \
        "$root/var/lib/uboot" "$root/dev"
    printf '%s\n' "$fbname" > "$root/sys/class/graphics/fb0/name"
    printf '260,23936\n' > "$root/sys/class/graphics/fb0/virtual_size"
    printf '32\n' > "$root/sys/class/graphics/fb0/bits_per_pixel"
    printf '1040\n' > "$root/sys/class/graphics/fb0/stride"
    local i=0
    for spec in SDOE:disabled EPD_VCOM:disabled vcom:disabled GDOE:enabled buck1:enabled; do
        local name=${spec%%:*} state=${spec##*:}
        if [ "$rails" = on ] && [ "$name" != buck1 ]; then state=enabled; fi
        if [ "$rails" = thermal ] && [ "$name" = vcom ]; then state=enabled; fi
        mkdir -p "$root/sys/class/regulator/regulator.$i"
        printf '%s\n' "$name" > "$root/sys/class/regulator/regulator.$i/name"
        printf '%s\n' "$state" > "$root/sys/class/regulator/regulator.$i/state"
        i=$((i + 1))
    done
    if [ "$rails" = on ] || [ "$rails" = thermal ]; then printf 'ON\n' > "$root/sys/bus/i2c/devices/3-0062/power_good"
    else printf 'OFF\n' > "$root/sys/bus/i2c/devices/3-0062/power_good"; fi
    printf 'no fault event\n' > "$root/sys/bus/i2c/devices/3-0062/state"
    printf -- '-1270\n' > "$root/sys/bus/i2c/devices/3-0062/vcom"
    printf 'max77818_charger\n' > "$root/sys/class/hwmon/hwmon0/name"
    printf 'sy7636a_temperature\n' > "$root/sys/class/hwmon/hwmon1/name"
    printf '0\n' > "$root/sys/class/hwmon/hwmon1/temp0"
    printf 'reMarkable 2.0\0' > "$root/proc/device-tree/model"
    # a 64-byte wbf header whose size field says 64: parses, drives nothing
    python3 - "$root/var/lib/uboot/fake.wbf" <<'PY'
import struct, sys
b = bytearray(64); b[4:8] = struct.pack('<I', 64); b[0x25] = 7; b[0x26] = 7
open(sys.argv[1], 'wb').write(b)
PY
    : > "$root/dev/fb0"   # a regular file: every fb ioctl fails with ENOTTY
}
mk_tree "$fake/good" mxs-lcdif off
mk_tree "$fake/badfb" mxc_epdc_fb off
mk_tree "$fake/railson" mxs-lcdif on
mk_tree "$fake/thermal" mxs-lcdif thermal

expect() {  # expect CODE DESCRIPTION -- CMD...
    local want=$1 what=$2; shift 3
    local got=0
    "$@" >"$work/qemu.log" 2>&1 || got=$?
    if [ "$got" != "$want" ]; then
        echo "qemu check failed: $what: exit $got, wanted $want" >&2
        cat "$work/qemu.log" >&2
        exit 1
    fi
    printf '   ok  exit %s  %s\n' "$got" "$what"
}
Q=qemu-arm-static
for bin in remarkable2-pattern; do
    P="$out/$bin"
    expect 2 "$bin: no arguments is a usage error" -- $Q "$P"
    expect 0 "$bin: --list" -- $Q "$P" --list
    expect 0 "$bin: --check-only on the recorded rest pattern" -- $Q "$P" --root "$fake/good" --check-only
    grep -q 'checks passed' "$work/qemu.log"
    expect 3 "$bin: --stage white without --i-am-at-the-panel is refused" -- $Q "$P" --root "$fake/good" --stage white
    grep -q 'not armed' "$work/qemu.log"
    expect 3 "$bin: wrong fb name is refused" -- $Q "$P" --root "$fake/badfb" --check-only
    grep -q 'REFUSED' "$work/qemu.log"
    expect 3 "$bin: rails on before the open is refused" -- $Q "$P" --root "$fake/railson" --check-only
    expect 3 "$bin: a persisting thermal-poll pattern is re-read four times, then refused" -- $Q "$P" --root "$fake/thermal" --check-only
    test "$(grep -c 'thermal poll' "$work/qemu.log")" -eq 4
    expect 3 "$bin: two wbf files is refused" -- bash -c "cp $fake/good/var/lib/uboot/fake.wbf $fake/good/var/lib/uboot/second.wbf; $Q $P --root $fake/good --check-only; s=\$?; rm $fake/good/var/lib/uboot/second.wbf; exit \$s"
    expect 2 "$bin: --row-base 5 is a usage error" -- $Q "$P" --row-base 5 --stage white
    expect 2 "$bin: --threads 0 is a usage error" -- $Q "$P" --threads 0 --stage white
    expect 2 "$bin: --prefetch 16 is a usage error" -- $Q "$P" --prefetch 16 --stage white
    expect 5 "$bin: armed against a regular file as fb0 fails at the first ioctl, before any drive" -- $Q "$P" --root "$fake/good" --stage white --i-am-at-the-panel --no-rt
    grep -q 'open failed' "$work/qemu.log"
    # The CPU-only bench runs under qemu too (a synthetic table, an
    # in-memory ring); the emulator's sleeps overshoot by up to half a
    # tick and are counted as neutral frames, so the check gives it a
    # budget and accepts exit 0 and 4 alike: the rep must complete, the
    # lines must be there, and nothing may be opened.
    got=0; $Q "$P" --bench-encode --bench-phases 8 --bench-reps 1 --no-rt --threads 2 --allow-misses 1000 >"$work/qemu.log" 2>&1 || got=$?
    case "$got" in 0|4) printf '   ok  exit %s  %s\n' "$got" "$bin: --bench-encode runs against the in-memory ring" ;;
        *) echo "qemu check failed: --bench-encode exit $got" >&2; cat "$work/qemu.log" >&2; exit 1 ;; esac
    grep -q '^timing: .* first data pan at .* longest pan [0-9]* us, shortest data pan [0-9]* us, stale data pans [0-9]*, neutral frames .* misses ' "$work/qemu.log"
    grep -q '^generator: 1 passes' "$work/qemu.log"
    grep -q '(8 data)' "$work/qemu.log"
    grep -q 'bench rep 0: build_msg_buffer .* ms; completed' "$work/qemu.log"
    # The ring models the frame-done status: the structural pan after the
    # unblank is the one stale pan by design, and every data slot scanned.
    grep -q 'bench rep 0: the ring scanned 8 data slots and saw 1 stale pan(s)' "$work/qemu.log"
done
P="$out/remarkable2-fb-neutral"
expect 2 "neutral: bad argument is a usage error" -- $Q "$P" --bogus
expect 3 "neutral: no sysfs is refused" -- $Q "$P" --root /nonexistent
expect 3 "neutral: wrong fb name is refused" -- $Q "$P" --root "$fake/badfb" --dry-run
expect 0 "neutral: --dry-run on the proved geometry" -- $Q "$P" --root "$fake/good" --dry-run
expect 5 "neutral: a regular file as fb0 fails at FBIOGET_VSCREENINFO" -- $Q "$P" --root "$fake/good"
P="$out/qsgepaper-test"
expect 3 "qsgepaper-test 1: no waveform in this container, init returns before touching anything (the patched program exits 3 on any init refusal)" -- $Q "$P" 1
grep -q 'unable to find any waveform' "$work/qemu.log"
grep -q 'swtcon_init refused or failed; nothing driven' "$work/qemu.log"
# the guard and the handlers are in the binary (they run only on a panel)
for s in 'read with the rails up after the prime' 'is 0 or outside' 'proof: temperature' 'stopped by a signal; panel blanked'; do
    grep -a -q -- "$s" "$P" || { echo "qsgepaper-test lacks the proof string: $s" >&2; exit 1; }
done
printf '   ok  qsgepaper-test carries the temperature guard and the stop handlers\n'

say "the device-side scripts: syntax, and rails-state.sh against the fake trees"
sh -n "$src/run-stage.sh"
sh -n "$src/rails-state.sh"
# The supervisor writes nothing outside its run directory: no rm or
# redirection under /tmp (the second revision removed /tmp/epd.lock).
if grep -E 'rm -f /tmp|> */tmp' "$src/run-stage.sh"; then echo "run-stage.sh writes under /tmp" >&2; exit 1; fi
printf '   ok  run-stage.sh writes nothing under /tmp\n'
expect 0 "rails-state.sh on the recorded rest pattern" -- sh "$src/rails-state.sh" --root "$fake/good"
diff "$src/rails.expected" "$work/qemu.log" || { echo "rails-state.sh on the fake rest tree does not match rails.expected" >&2; exit 1; }
printf '   ok  rails-state.sh output matches rails.expected on the fake rest tree\n'
expect 0 "rails-state.sh with the rails on (must differ)" -- sh "$src/rails-state.sh" --root "$fake/railson"
if diff "$src/rails.expected" "$work/qemu.log" >/dev/null; then echo "rails-state.sh did not see the rails on" >&2; exit 1; fi
printf '   ok  rails-state.sh sees the rails on\n'
expect 0 "rails-state.sh on the thermal-poll pattern" -- sh "$src/rails-state.sh" --root "$fake/thermal"
diff "$src/rails.thermal.expected" "$work/qemu.log" || { echo "rails-state.sh on the fake thermal tree does not match rails.thermal.expected" >&2; exit 1; }
printf '   ok  rails-state.sh output matches rails.thermal.expected on the fake thermal tree\n'
expect 0 "rails-state.sh --info" -- sh "$src/rails-state.sh" --root "$fake/good" --info
grep -q '^temp0=0' "$work/qemu.log"
expect 3 "rails-state.sh with no regulator tree is an error" -- sh "$src/rails-state.sh" --root /nonexistent
expect 2 "run-stage.sh without --i-am-at-the-panel is a usage error" -- sh "$src/run-stage.sh" --run x --stages white
expect 2 "run-stage.sh with a bad candidate is a usage error" -- sh "$src/run-stage.sh" --run x --stages white --candidate nope --i-am-at-the-panel
expect 2 "run-stage.sh with a bad plan entry is a usage error" -- sh "$src/run-stage.sh" --run x --plan "pattern:white nope:x" --i-am-at-the-panel
expect 2 "run-stage.sh with a bad pattern stage is a usage error" -- sh "$src/run-stage.sh" --run x --plan "pattern:white,blue" --i-am-at-the-panel
expect 2 "run-stage.sh with a bad cxx stage is a usage error" -- sh "$src/run-stage.sh" --run x --plan "cxx:checker" --i-am-at-the-panel

say "licences, the device-side scripts and the manifest"
cp /rm2/rM2-stuff/LICENSE "$out/licences/rM2-stuff-LICENSE.GPL-3.0"
cp /rm2/crate/swtcon-0.1.0/LICENSE-MIT "$out/licences/swtcon-0.1.0-LICENSE-MIT"
cp "$src/swtcon-0.1.0-proof.patch" "$out/licences/swtcon-0.1.0-proof.patch"
cp "$src/qsgepaper-test-proof.patch" "$out/licences/qsgepaper-test-proof.patch"
cp "$src/run-stage.sh" "$src/rails-state.sh" "$src/rails.expected" "$src/rails.thermal.expected" "$out/"
{
    echo "built $(date -u +%Y-%m-%dT%H:%M:%SZ) in libra2-linux-build"
    echo "rM2-stuff: $(git -C /rm2/rM2-stuff rev-parse HEAD 2>/dev/null || echo unknown) (GPL-3.0)"
    echo "swtcon crate: 0.1.0 from static.crates.io, MIT label, treated as GPL-3.0 (derivative of rM2-stuff libs/swtcon), plus swtcon-0.1.0-proof.patch"
    echo "rust stable: $(rustc --version)"
    echo "gcc: $(arm-linux-gnueabihf-gcc --version | head -1)"
    echo "cmake: $(cmake --version | head -1)"
    echo "target: $target, -C target-feature=+crt-static (remarkable2-pattern: stable, no NEON)"
    echo "qsgepaper-test: -std=c++20 -O3 -mcpu=cortex-a7 -mfpu=neon SWTCON_KERNEL_MODE=3 (NEON intrinsics), -static, qsgepaper-test-proof.patch applied"
    echo "proof patch: third revision (frame-done status acknowledged before every message, stale returns charged, raw temperature window 1 to 50 C, SCHED_FIFO 98 vsync and 49 generator)"
} > "$out/MANIFEST.txt"
(cd "$out" && sha256sum qsgepaper-test remarkable2-pattern remarkable2-fb-neutral run-stage.sh rails-state.sh rails.expected rails.thermal.expected licences/* > SHA256SUMS)
cat "$out/MANIFEST.txt" "$out/SHA256SUMS"
say "done"

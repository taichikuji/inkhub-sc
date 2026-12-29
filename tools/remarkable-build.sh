#!/usr/bin/env bash
# Run in the isolated reMarkable checkout on Max, using its existing OrbStack.
set -euo pipefail
cd "$(dirname "$0")/.."
bash tools/remarkable-engine.sh
bash tools/remarkable-app-assets.sh
bash tools/remarkable-weather-assets.sh
# The Cloud folder's rclone, from its pinned upstream release. The Kobo
# mounts it as an optional card image; a port stages the binary in the
# payload, so the fetch is a step here.
bash tools/remarkable-cloud-assets.sh
# And fastfetch, from its own pinned upstream release. The Kobo builds it as a
# Buildroot package because that image has no dynamic loader; this board is
# glibc, so the official linux-armv7l release is what ships. mainline/fastfetch.lock.
bash tools/remarkable-fastfetch-assets.sh
# The reading faces, crengine's data, the dictionary and dufs. It runs
# after the engine because the crengine data it copies comes out of the
# prefix the engine script installs.
bash tools/remarkable-payload-assets.sh
bash tools/remarkable-vendor-bridge-build.sh
source lib/common.sh
source lib/docker.sh
# Bound this build only; do not reconfigure unrelated OrbStack workloads.
docker() {
    if [[ "$1" == run ]]; then
        shift
        command docker run --memory=21g --memory-swap=21g "$@"
    else
        command docker "$@"
    fi
}
mkdir -p mainline/src/libra2-launcher2/target
target_dir="$(cd mainline/src/libra2-launcher2/target && pwd -P)"
in_container --root --mount libra2-cargo:/cargo --mount "$target_dir:/remarkable-target" -- bash -ec '
    cd /repo/mainline/src/libra2-launcher2
    export CARGO_HOME=/cargo PATH=/usr/local/cargo/bin:$PATH
    export CARGO_INCREMENTAL=0 CRENGINE_PREFIX=/remarkable-target/engine-shim/prefix-target
    export CARGO_TARGET_DIR=/remarkable-target
    # THE SESSION CARRIES THE reMarkable 2 DISPLAY BACKEND. One binary
    # serves both tablets, and on the 2 the panel has no kernel behind
    # it: the feature links the vendored software TCON, which is
    # GPL-3.0-or-later, so this binary is GPL-3.0-or-later in effect and
    # docs/platform-sdk.md says so. Nothing else here takes the feature.
    cargo build --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf --features remarkable2 \
        -p libra2-launcher --example remarkable-session
    # AND THE BOOT CHOOSER, the second target that takes the feature. It is
    # what remarkable-boot-touch execs when a finger is on the glass at
    # power-on, and it drives this panel through the same vendored crate, so
    # it is GPL-3.0-or-later in effect exactly as the session is. It opens the
    # crate directly rather than through a Framebuffer: a selector may not
    # bind the display owner socket and leave it behind in /run.
    cargo build --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf --features remarkable2 \
        -p libra2-launcher --example remarkable-boot-chooser
    # THE BOOT CAPTURE OF THE TOUCH NODE, round 6. A bin of the platform
    # adapter rather than a crate of its own, because it is sixteen bytes of
    # evdev record and a clock and both of those live there already. The
    # session starts it before it opens anything itself, which is the whole
    # point of it: see inkhub-platform-linux/src/bin/remarkable-touch-capture.rs.
    cargo build --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf \
        -p inkhub-platform-linux --bin remarkable-touch-capture
    # Without the feature and explicit binary target Cargo successfully builds
    # only the library, leaving any older reader executable in place.
    cargo build --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf \
        -p libra2-reader --features reader --bin libra2-reader
    # The twelve apps, LocalSend, and the Calibre wireless daemon the
    # Calibre wrapper names as CALIBRE_DAEMON. The daemon had no builder
    # here until the payload carried the Calibre chain: a wrapper without
    # its daemon is half a pair, and half a pair reads as a build failure.
    #
    # LOCALSEND IS THE THIRTEENTH ENTRY IN MY APPS AND WAS THE ONE THIS
    # SCRIPT NEVER BUILT. It is in the catalogue
    # (libra2-launcher/examples/remarkable/applications.rs), it ran on the
    # reMarkable 1 from 14 September (docs/ports/remarkable-1.md), and
    # tools/remarkable-test.sh has always compiled it for this target, so
    # the toolchain was never the reason: the line was simply missing, and
    # the catalogue gates on the binary being a file, so the row vanished
    # on this board instead of failing. Same profile, same target and the
    # same --bins rule as the apps beside it; its probe binary is behind
    # `harness` and is skipped by --bins like every other one.
    cargo build --offline --locked --profile fast -j1 \
        --target armv7-unknown-linux-gnueabihf --bins \
        -p libra2-calculator -p libra2-blocks -p libra2-2048 -p libra2-sudoku \
        -p libra2-minesweeper -p libra2-solitaire -p libra2-pomodoro -p libra2-stats -p libra2-files -p libra2-notes \
        -p libra2-chess -p libra2-fiveletters -p libra2-localsend -p libra2-calibred
'
# Keep the clock's sanity gate without writing a release file into stock /etc.
mkdir -p out
date +%s > out/remarkable-build-epoch

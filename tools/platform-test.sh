#!/usr/bin/env bash
# Check platform contracts and their current consumers in the existing OrbStack toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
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
    export CARGO_INCREMENTAL=0 CRENGINE_PREFIX=/build/reader/prefix-target
    export CARGO_TARGET_DIR=/remarkable-target
    # The vendored software TCON, on the HOST triple rather than the
    # device one. Its runtime tests pace two real threads against an
    # in-memory ring at the panel tick, and under the emulator those
    # sleeps overshoot: a timing test that measures qemu measures
    # nothing. The crate is cross-compiled for the device by the
    # adapter line below, and what runs on the glass is the proof
    # tooling, which builds the tarball plus its own patch
    # (tools/remarkable2-proof-build.sh). NO APOSTROPHES IN HERE: this
    # whole block is one single-quoted string in the outer shell.
    cargo test --offline --locked --profile fast -j1 -p swtcon
    # THE SEALS, ON THE HOST TRIPLE AND FOR THE SAME REASON. What the
    # seal assertions exercise is the kernel under the TEST PROCESS, and
    # under qemu-user that is the fcntl passthrough of the emulator,
    # F_ADD_SEALS included, which nothing here has measured. The host
    # triple is at least a real kernel. If it also refuses, the test says
    # so and skips rather than failing: the real proof of the seals is
    # the boot-order refusal on the tablet, which is a bench step.
    cargo test --offline --locked --profile fast -j1 -p libra2-ui --lib seals
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p inkhub-platform
    # The Linux adapters twice: as the Kobo and reMarkable 1 binaries
    # build them, and with the reMarkable 2 software TCON, which is
    # behind a feature because it is GPL-3.0-or-later and only the
    # session binary links it.
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p inkhub-platform-linux
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p inkhub-platform-linux --features remarkable2
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-ui --lib
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-ui --features remarkable2 --lib
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-reader --lib
    # AND THE PURE TEST TARGET OF THE READER, which no gate in this loop
    # compiled: --lib does not build tests/, and cargo check --workspace does
    # not either. That target is the one holding the settings rows against the
    # geom.rs table, so a row list that stopped agreeing with the geometry
    # would have reached the tablet and been caught by mainline/build-reader.sh
    # afterwards, or on the glass. NO APOSTROPHES, as the header says.
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-reader --test reader-pure
    cargo check --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf --workspace
    cargo check --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-reader --features reader --bin libra2-reader
    # The session, with the reMarkable 2 display backend it is built
    # with on both tablets, and once without it so the feature stays
    # optional rather than load-bearing.
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --features remarkable2 --example remarkable-session
    cargo build --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --features remarkable2 --example remarkable-session
    cargo check --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --example remarkable-session
    # AND ITS TESTS BOTH WAYS. The tests of the session used to run one
    # way only, with the feature on. The poll-bound tests of the display
    # owner round build a display::Server over display::TestPanel from
    # ANOTHER CRATE, which is the check that that fake really is a pub
    # type beside the trait rather than shut inside a #[cfg(test)]
    # module, and a check that passes one way and not the other is not a
    # check.
    cargo test --offline --locked --profile fast -j1 --target armv7-unknown-linux-gnueabihf -p libra2-launcher --example remarkable-session
    # THE LICENCE GATE, AND IT NAMES AN APP BESIDE THE READER. The twelve
    # apps link libra2-ui on exactly the terms the reader does and now
    # reach display.rs the same way, so a gate that named the reader
    # alone would leave twelve binaries behind a claim nothing checked. A
    # bare ! would pass on any error at all, so this says which answer
    # came back.
    # AND IT RESOLVES THE FEATURES THE INSTALLED BINARY IS BUILT WITH.
    # tools/remarkable-build.sh:42 ships the reader as
    # `-p libra2-reader --features reader`, and a bare cargo tree
    # resolves default features instead: the gate was sound only for as
    # long as no feature on the reader forwarded anything to libra2-ui.
    for gated in "libra2-reader:--features reader" "libra2-files:"; do
        crate=${gated%%:*}
        features=${gated#*:}
        found=$(cargo tree --offline --locked -p $crate $features -i swtcon 2>&1 || true)
        case "$found" in
        *"did not match any packages"*)
            echo "licence gate: $crate links no swtcon, as docs/platform-sdk.md claims" ;;
        *)
            echo "licence gate: $crate REACHES swtcon, which is GPL-3.0-or-later:" >&2
            echo "$found" >&2
            exit 1 ;;
        esac
    done
'
date +%s > out/platform-build-epoch

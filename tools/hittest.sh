#!/usr/bin/env bash
# Build and run the hit-test harness once, in the Max checkout.
#
# WHY THIS IS NOT IN platform-test.sh OR remarkable-test.sh. libra2-hittest
# compiles every Slint root in the workspace into one process and its rustc is
# 18.5 to 19 GB resident (mainline/src/libra2-launcher2/libra2-hittest/
# Cargo.toml, and commit 1dd6e2cc, where two of them at once killed a build).
# The `harness` feature exists precisely to keep that out of the ordinary
# gates, and docs/round-66-idle-done-once.md records the same exclusion. So it
# is a step of its own, run deliberately, one job, with a memory limit of its
# own: 20 GB of the Max's 24 GB VM, which is the whole VM's spare room and the
# reason nothing else may be building while it runs.
#
# WHAT IT PROVES THAT NOTHING ELSE DOES. The hit tests are the only executable
# check over ui/reader.slint's own touch areas. The Rust tests beside them
# check the rectangles a scene is published with; only this walks Slint's hit
# testing and answers what a finger at a point actually reaches. The
# dictionary's paging controls under the selection menu (round 4) are the
# worked example: revert the four dismiss bands to one full-surface area and
# every other gate still passes.
#
# WHERE IT STANDS, 17 September 2026, AND THE NUMBER IS MEASURED AND NOT
# REMEMBERED. 1385 checks: 1292 pass, 93 fail. The 93 are a backlog and not a
# regression, and they were counted at four commits on this branch rather than
# asserted once: 93eb48b0 (where this file was written), 4d34dcc9 (the round 5
# baseline), the round 5 fix pass, and round 6. All four are 1292 / 93 and the
# failing lines are IDENTICAL LINE FOR LINE, so no round on this branch has
# added or cleared one.
#
# ROUND 6 MOVED TWENTY-NINE OF THE PASSING CHECKS AND ADDED NONE. The Reading
# settings block is written from settings::PAGE_1 and settings::PAGE_2, so
# dealing the four bands out differently (DEVIATIONS 546) renamed its rows
# rather than changing their number: page one now answers header, footer,
# progress, refresh, rotate, adobe-pages and dark, page two answers pinch,
# edge-brightness and turn-by beside the four drawings, the two button cells
# moved to page two with their band and the Refresh menu moved to page one
# with its row. The count did not move and neither did the failure set.
#
# An earlier version of this paragraph said 85 fail over 1377 checks. That was
# wrong when it was written: the harness at that same commit fails 93 of 1385.
# Nothing added eight checks; the sentence was.
#
# What fails, by count of lines: sync 15, share 15, app tiles 12, the Device
# page 9, usb 8, Bluetooth 8, Home layout 6, Wi-Fi 4, settings rows 4, rotated
# boxes 2, the power page 2, the frontlight rows 3, the grey fill in portrait
# and landscape 1 each, the catalogue ellipsis 1, the twice-drawn book 2. They
# are stale in the way a harness goes stale when nothing runs it - this file
# is the first thing that does. Clearing them is a job of its own; until it is
# done, EXPECT A NON-ZERO EXIT and read the block you came for.
#
# THE STATUS BAR ROUND (DEVIATIONS 542) IS WHAT THAT NUMBER IS FOR. Swapping
# Wi-Fi and bluetooth broke exactly two checks, both in the battery-percentage
# cluster, which carries its own shifted copy of the slot centres; nothing
# else in the harness noticed and nothing on the glass would have. They were
# found here and fixed here, and the pass count did not move: 1290 pass and 95
# fail before the fix, 1292 and 93 after, with the failure sets otherwise
# identical line for line.
#
# Until this round, the harness could not even reach them: the round 55 search
# block indexed /probe/earthsea.epub, a path nothing creates, with a made-up
# size and mtime, and `search::Page::sweep` stats every entry and steps over
# one whose source is not there. The band came back empty and the run panicked
# at check 104 of 1377. It writes its own book now.
#
#   tools/remote-build.sh -- bash tools/hittest.sh
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
memory="${HITTEST_MEMORY:-20g}"
docker() {
    if [[ "$1" == run ]]; then
        shift
        command docker run --memory="$memory" --memory-swap="$memory" "$@"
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
    # ONE JOB, and the host triple: the harness runs here, it never ships.
    cargo run --offline --locked --profile fast -j1 \
        -p libra2-hittest --features harness --bin hittest
'

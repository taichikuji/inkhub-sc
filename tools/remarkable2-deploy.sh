#!/usr/bin/env bash
# Install InkHub on a reMarkable 2, with stock selected.
#
#   tools/remarkable2-deploy.sh [--dry-run] [--host root@10.11.99.1] [--key PATH]
#                               [--payload DIR] [--force]
#   tools/remarkable2-deploy.sh --stage
#   tools/remarkable2-deploy.sh --manifest
#   tools/remarkable2-deploy.sh --select inkhub|stock [--reboot]
#   tools/remarkable2-deploy.sh --rollback EPOCH
#   tools/remarkable2-deploy.sh --uninstall
#
# THE PAYLOAD IS THE reMarkable 1'S TREE, less the pieces that cannot run
# on this board. `--manifest` prints it, file by file; the long comment
# above payload_manifest() below says what is left out and why. What is
# left out is the two reMarkable 1 C helpers, the package supervisor,
# which belongs to the packaging round, and Listen, which is a Kobo app
# and needs a Bluetooth stack this board has none of.
#
# THE POWER SET SHIPS FROM ROUND 7. powerd has its max77818 fixture now
# (tests/powerd/test_core.c, test_remarkable2_power), so bin/libra2-powerd,
# bin/remarkable-power-request and the four startup files are staged and
# sent like everything else. The INSTALL still does not turn them on:
# inkhub-power.service is BindsTo=inkhub.service and an install leaves
# stock selected, so the unit could not start. The operator runs
# startup/install-power.sh once, over the cable, on a tablet that has
# booted InkHub. The preflight says so.
#
# WHAT IT WRITES ON THE TABLET, and nothing else:
#
#   - /home/root/inkhub-dev: bin/, startup/, app-assets/, app-manifests/,
#     package-keys/, fonts/, engine-data/, dictionary/, share/, the four
#     layout files (opds.conf, calibre.conf, share.conf, sync.conf),
#     os-name, build-epoch, the directories the tablet owns and this
#     never writes into (preferences/, books/, data/, cache/, run/,
#     notes/, sleep/, user-fonts/, user-dictionaries/, packages/, apps/),
#     rollback-<epoch>/ and, when an install replaces an earlier one,
#     rollback-units/<epoch>/;
#   - /etc/systemd/system: the directory xochitl.service.d, the drop-in
#     xochitl.service.d/90-inkhub.conf, the three unit files
#     (inkhub-select.service, inkhub.service,
#     inkhub-stock-recovery.service) and the enable symlink
#     multi-user.target.wants/inkhub.service;
#   - /run/inkhub-startup: the run mark the selector writes, and the
#     governor value a session records for the neutral helper (tmpfs,
#     gone at every boot);
#   - the one cpufreq policy file, when a session or the neutral helper
#     takes or puts back the clock.
#
# It never writes to /dev/mmcblk*, /var/lib/uboot, the u-boot environment
# or a rootfs partition, it never touches the notebooks under
# /home/root/.local/share/remarkable, and it never types a password: ssh
# is by key, BatchMode. It does mount /home once, at boot, from
# inkhub-select.service: on this tablet xochitl is what mounts it, and an
# InkHub boot has no xochitl (see inkhub-select.service.rm2's header).
#
# INSTALL NEVER SELECTS INKHUB. The install leaves stock selected and
# running; `--select inkhub` is a separate step, for an operator at the
# panel, because the first InkHub boot on this board is the first time
# anything of ours drives that panel.
#
# THE WAYS BACK, in the order to try them: `--select stock` (this script,
# over the cable), the boot counter (three InkHub starts that never reach
# a session select stock by themselves, tools/remarkable-startup/select.sh),
# `--uninstall`, and a factory reset from stock settings, which wipes
# /home and cannot be reached from InkHub.
#
# NONE OF THE WAYS BACK NEEDS A PAYLOAD, AND NONE OF THEM RUNS THE
# INSTALL'S GATES. --select, --rollback and --uninstall run the read-only
# preflight, which refuses on the model and otherwise reports what it
# reads and warns where it differs: a tablet whose panel was never
# configured, whose /home has filled below half a gigabyte or whose
# firmware has moved under an OTA still has to be able to come home.
# --force belongs to the install alone: it overrides the refusal to
# overwrite a tablet carrying a newer build than the payload, and the
# refusal to install on firmware other than the one the port was proved
# on.
#
# --dry-run prints every step and writes nothing, on either side.
# shellcheck disable=SC2029  # remote commands are built here, on purpose
set -euo pipefail
cd "$(dirname "$0")/.."

host="${REMARKABLE_HOST:-root@10.11.99.1}"
key="${LIBRA2_KEY:-$HOME/.ssh/libra2_ed25519}"
payload="${INKHUB_PAYLOAD:-out/remarkable2-payload}"
max="${MAX_HOST:-max}"
build_checkout="${INKHUB_BUILD_CHECKOUT:-$HOME/build/inkhub-remarkable}"
action=install
select_to=""
rollback=""
reboot=no
dry=no
force=no
# WHERE THE TABLET KEEPS ALL THIS. Absolute on the device, and named
# here only so that the --select stock body below can be run for real
# against a fake tree by tools/remarkable-startup-test.py instead of
# being read as text. Nothing on the tablet sets these.
dest="${INKHUB_DEST:-/home/root/inkhub-dev}"
state_dir="${INKHUB_STARTUP_STATE:-/run/inkhub-startup}"
governor_policy="${INKHUB_GOVERNOR_POLICY:-/sys/devices/system/cpu/cpufreq/policy0/scaling_governor}"
# What the board boots with, and what a session or the helper puts back.
board_governor="${INKHUB_BOARD_GOVERNOR:-ondemand}"
# THE FIRMWARE THE PORT WAS PROVED ON, read on the unit on 16 September
# 2026 and recorded in docs/platform-sdk.md. An OTA replaces the whole
# rootfs slot and can move the mxsfb geometry, the waveform file name or
# the way /home is mounted, and none of that announces itself: the fb0
# string can still match while the kernel underneath it has changed. So
# the preflight says the difference out loud and refuses without --force.
proved_img_version="${INKHUB_PROVED_IMG_VERSION:-3.28.0.172}"
proved_os_release="${INKHUB_PROVED_OS_RELEASE:-Codex Linux 5.8.203 (scarthgap)}"
proved_etc_version="${INKHUB_PROVED_ETC_VERSION:-20260827113527}"
proved_kernel="${INKHUB_PROVED_KERNEL:-5.4.70-v1.6.3-rm11x}"
# The partition inkhub-select.service mounts on /home when xochitl is not
# there to do it. Checked read-only, because that unit names it.
proved_home_device="${INKHUB_PROVED_HOME_DEVICE:-/dev/mmcblk2p4}"

while [ $# -gt 0 ]; do
    case "$1" in
    --dry-run) dry=yes; shift ;;
    --host) host="$2"; shift 2 ;;
    --key) key="$2"; shift 2 ;;
    --payload) payload="$2"; shift 2 ;;
    --force) force=yes; shift ;;
    --stage) action=stage; shift ;;
    --manifest) action=manifest; shift ;;
    --select) action=select; select_to="$2"; shift 2 ;;
    --reboot) reboot=yes; shift ;;
    --rollback) action=rollback; rollback="$2"; shift 2 ;;
    --uninstall) action=uninstall; shift ;;
    -h|--help) sed -n '2,78p' "$0"; exit 0 ;;
    *) echo "deploy: unexpected argument: $1" >&2; exit 2 ;;
    esac
done
case "$action" in
select) case "$select_to" in inkhub|stock) ;; *) echo "deploy: --select takes inkhub or stock" >&2; exit 2 ;; esac ;;
rollback) case "$rollback" in ''|*[!0-9]*) echo "deploy: --rollback takes an epoch" >&2; exit 2 ;; esac ;;
esac

say() { printf 'deploy: %s\n' "$*"; }
step() { if [ "$dry" = yes ]; then printf 'deploy: would %s\n' "$*"; else printf 'deploy: %s\n' "$*"; fi; }
ssh_cmd="${INKHUB_SSH:-ssh}"
dev() {
    "$ssh_cmd" -i "$key" -o BatchMode=yes -o StrictHostKeyChecking=accept-new \
        -o ConnectTimeout=10 -o ServerAliveInterval=10 -o ServerAliveCountMax=3 "$host" "$@"
}
# Anything that changes the tablet goes through here, so --dry-run cannot
# write by accident: in a dry run the command is printed and not run.
write_dev() {
    if [ "$dry" = yes ]; then printf 'deploy: would run on the tablet: %s\n' "$*"; return 0; fi
    dev "$@"
}

# --- the payload ------------------------------------------------------
#
# THE WHOLE reMarkable 1 TREE, LESS WHAT CANNOT RUN ON THIS BOARD.
# Round 1 staged eleven files, so a reMarkable 2 carried a session, a
# reader with no fonts, no engine data and no dictionary, and none of the
# helpers Home and Settings call. Everything the reMarkable 1 tree holds
# is assembled here, item by item, from the source named beside it, and
# what is left out is left out by name and with a reason.
#
# LEFT OUT, and why:
#
#   bin/remarkable-boot-key, bin/remarkable-display-init  reMarkable 1
#     only. The first reads a LEFT page key this board does not have
#     (PageButtons::None; the only key is the SNVS power key) and the
#     second takes the panel from stock, which is meaningless where the
#     session drives the panel itself. install.sh requires them under its
#     'reMarkable 1.0' arm alone.
#   bin/libra2-listen  Listen is a Kobo app and always was. It is not in
#     the reMarkable My Apps catalogue (applications.rs), the session
#     exports none of its roots, and it plays sound through BlueALSA and
#     bluetoothctl over org.bluez with a bundled ffmpeg beside it
#     (libra2-listen/src/audio.rs, media.rs). This board has no Bluetooth
#     (the profile's `bluetooth: false`, read on the unit), no speaker and
#     no jack, and stock's rootfs carries neither bluez nor bluealsa nor
#     ffmpeg. It needs hardware the tablet does not have, so it is not a
#     gap to close.
#   weather.conf  there is no committed tools/remarkable-weather.conf,
#     and bin/libra2-weather sources its layout only `if [ -r ]` while
#     the wrapper supplies every value it needs through the environment.
#   device-name  written on the tablet, by the tablet.
#
# THE READER AND THE THIRTEEN APPS RUN ON THIS BOARD. They are not inert
# files any more: the session opens the software TCON once at boot, keeps
# it, and shares the panel image with the foreground child over a unix
# socket, so a child holds a claim and a mapping and never /dev/fb0
# (docs/platform-sdk.md, "The display owner"). bin/libra2-reader, the
# thirteen app binaries, app-assets/, app-manifests/ and the reader's
# fonts/, engine-data/ and dictionary/ are therefore REQUIRED by the dry
# run rather than merely reported: a payload missing one of them is an
# install that cannot open a book, and the dry run says so and exits
# non-zero. package-keys/ and share/ belong to the package path and stay
# reported only.
#
# THE THIRTEENTH IS LocalSend, and it is here because nothing ever built
# it for this target: it reaches the panel through
# libra2_ui::appsleep::Surface, which is libra2-ui's display client on
# this board exactly as it is for the twelve, and it needs no hardware
# beyond wlan0. tools/remarkable-build.sh now builds it beside them.
#
# AND bin/rclone IS THE CLOUD FOLDER, which on the Kobo is an optional
# card image mounted at /apps-user and on a port is one more staged
# binary. The launcher's Settings entry is drawn from that file being
# there, exactly as LocalSend's row is drawn from its binary, so a
# payload without it loses the page in silence: it is in the manifest so
# that the absence is a refusal instead. Its checksum is pinned in
# mainline/rclone.lock and weighed here at stage, because the archive it
# came out of is long gone by then.
#
# AND bin/fastfetch IS THE TERMINAL'S OWN ANSWER TO "what is this". On the
# Kobo it is a Buildroot package built static against musl, because that image
# has no dynamic loader at all; this board is glibc 2.39 with
# /lib/ld-linux-armhf.so.3, so what ships is the official linux-armv7l release
# of the same 2.68.1, pinned in mainline/fastfetch.lock and weighed at stage
# and again at install exactly as rclone is. Its config and its logo ride with
# it under share/fastfetch/, and share/fastfetch/build.txt is the one line
# about this build that the tablet cannot be asked for: /etc/os-release here is
# reMarkable's own.
#
# AND licences/ IS THE OTHER HALF OF THAT ONE FILE. The Kobo's card
# image carries rclone's COPYING and its README beside the binary; the
# payload carries them as licences/LICENCE-rclone and
# licences/README-rclone.txt, from the same fetch. They are in the
# manifest for the binary's own reason: shipping somebody else's MIT
# work with its licence left behind is not something a build should be
# able to do quietly.
#
# THE ROLLBACK STILL KEEPS bin/ AND startup/ AND NOTHING ELSE. Those two
# are the code; fonts/, engine-data/, dictionary/, share/, app-assets/
# and package-keys/ are build outputs that every payload replaces whole,
# and copying 27 MB of dictionary aside on every install would buy
# nothing a restage does not.

# THE MANIFEST, IN ONE PLACE. stage() checks itself against it before it
# claims to have staged anything, require_payload() checks it before an
# install sends anything, and `--manifest` prints it so that the test
# fixture in tools/remarkable-startup-test.py builds its payload from
# this list instead of from a second copy of it that drifts. A name
# ending in / is a directory that has to be there and has to have
# something in it.
payload_manifest() {
    cat <<'FILES'
bin/remarkable-session
bin/remarkable-vendor-bridge
bin/remarkable-touch-capture
bin/libra2-reader
bin/remarkable2-fb-neutral
bin/remarkable-boot-touch
bin/remarkable-boot-chooser
bin/minisign
bin/curl
bin/dufs
bin/rclone
bin/fastfetch
bin/libra2-powerd
bin/remarkable-power-request
bin/remarkable-weather
bin/remarkable-weather-curl
bin/libra2-weather
bin/remarkable-resolve
bin/remarkable-opds
bin/libra2-opds
bin/remarkable-sync
bin/libra2-sync
bin/remarkable-share
bin/libra2-share-wifi
bin/remarkable-usb-share
bin/remarkable-calibre
bin/libra2-calibre
bin/libra2-calibred
bin/libra2-2048
bin/libra2-blocks
bin/libra2-calculator
bin/libra2-chess
bin/libra2-files
bin/libra2-fiveletters
bin/libra2-localsend
bin/libra2-minesweeper
bin/libra2-notes
bin/libra2-pomodoro
bin/libra2-solitaire
bin/libra2-stats
bin/libra2-sudoku
startup/select.sh
startup/session.sh
startup/stock-updates.sh
startup/install-power.sh
startup/power-policy.sh
startup/power-off.sh
startup/inkhub-power.service
startup/xochitl.conf
startup/install.sh
startup/uninstall.sh
startup/stock-recovery.sh
startup/xochitl-starts.sh
startup/fb-holders.sh
startup/inkhub-select.service
startup/inkhub-select.service.rm2
startup/inkhub.service.rm2
startup/inkhub-stock-recovery.service.rm2
startup/package-worker
startup/package-apply.sh
startup/package-finish.sh
app-assets/libra2-chess/gnuchess
app-assets/libra2-chess/share/gnuchess/gnuchess.ini
app-assets/libra2-fiveletters/words.txt
app-manifests/reader/app.conf
app-manifests/reader/libra2-reader
licences/LICENCE-rclone
licences/README-rclone.txt
licences/LICENCE-fastfetch
share/fastfetch/config.jsonc
share/fastfetch/logo.txt
share/fastfetch/build.txt
share/inkhub-shell.rc
package-keys/primary.pub
package-keys/reserve.pub
fonts/
fonts/fallback/
fonts/Gelasio/
fonts/Literata/
fonts/SourceSerif4/
fonts/CrimsonPro/
fonts/ZillaSlab/
fonts/Cabin/
engine-data/
engine-data/hyph/
dictionary/
share/
opds.conf
calibre.conf
share.conf
sync.conf
os-name
splash.pgm
chooser.pgm
build-epoch
FILES
}

# The directories install_payload sends whole. Everything the manifest
# names lives under one of these or at the payload root.
payload_trees='bin startup app-assets app-manifests licences package-keys fonts engine-data dictionary share'
payload_root_files='opds.conf calibre.conf share.conf sync.conf os-name splash.pgm chooser.pgm build-epoch'

stage() {
    local bin="$payload/bin" startup="$payload/startup"
    step "assemble $payload from the build host ($max) and this checkout"
    [ "$dry" = yes ] && return 0
    mkdir -p "$bin" "$startup" "$payload/app-manifests/reader" "$payload/package-keys"
    local target="$build_checkout/mainline/src/libra2-launcher2/target/armv7-unknown-linux-gnueabihf/fast"
    # THE CROSS-BUILT BINARIES, off the build host's target directory.
    # The session is an example target and lives under examples/; the
    # rest are ordinary bins. One scp for the session, one for the rest,
    # because scp opens a connection per invocation and not per file.
    scp -q "$max:$target/examples/remarkable-session" "$bin/remarkable-session"
    # AND THE BOOT CHOOSER, which is an example target of the same crate and
    # lands under examples/ beside the session. It is what the boot probe
    # execs when a finger is on the glass at power-on, and install.sh does
    # NOT require it: a missing chooser is not a refusal but the old answer,
    # so the only tree that should ever meet a refusal over it is one this
    # build host assembled wrong, which is require_payload above.
    scp -q "$max:$target/examples/remarkable-boot-chooser" "$bin/remarkable-boot-chooser"
    local built=(libra2-reader libra2-calibred remarkable-touch-capture
                 libra2-2048 libra2-blocks libra2-calculator libra2-chess libra2-files
                 libra2-fiveletters libra2-localsend libra2-minesweeper libra2-notes
                 libra2-pomodoro libra2-solitaire libra2-stats libra2-sudoku)
    local sources=() name
    for name in "${built[@]}"; do sources+=("$max:$target/$name"); done
    scp -q "${sources[@]}" "$bin/"
    # The C helper this board needs and the reMarkable 1 must never get,
    # from tools/remarkable-startup-build.sh.
    cp out/remarkable2/remarkable2-fb-neutral "$bin/remarkable2-fb-neutral"
    # THE BOOT PROBE, from the same script. A payload without it is a tablet
    # that can never select InkHub again except over the cable, because a
    # missing probe is a reason to choose stock on EVERY boot now that the
    # probe runs above the startup preference: hence its name in the manifest
    # above, in install.sh and here.
    cp out/remarkable2/remarkable-boot-touch "$bin/remarkable-boot-touch"
    cp out/remarkable2/remarkable-vendor-bridge "$bin/remarkable-vendor-bridge"
    # THE POWER SET'S TWO BINARIES, from the same script. libra2-powerd is
    # the shared daemon, cross-built static for this board rather than taken
    # from the Kobo's Buildroot output, and remarkable-power-request is how
    # it asks the session for a sleep or a power off: the panel is the
    # session's here and a daemon that ran systemctl suspend itself would
    # leave the software TCON running across the suspend.
    cp out/remarkable1/libra2-powerd "$bin/libra2-powerd"
    cp out/remarkable1/remarkable-power-request "$bin/remarkable-power-request"
    # The signature verifier and the package worker, from
    # tools/remarkable-package-build.sh. The worker is deliberately under
    # startup/ rather than bin/ so that a runtime package cannot replace
    # its own recovery tool.
    cp out/remarkable1/minisign "$bin/minisign"
    cp out/remarkable1/package-worker "$startup/package-worker"
    cp br2-external/configs/inkhub-keys/primary.pub br2-external/configs/inkhub-keys/reserve.pub \
       "$payload/package-keys/"
    # The weather chain the session calls from the Weather setup screen:
    # its helper, the curl wrapper, the Kobo's weather script (the only
    # thing that fetches) and the static ARM curl the assets script copies
    # out of the build environment (tools/remarkable-weather-assets.sh).
    [ -x out/remarkable-weather-assets/curl ] || bash tools/remarkable-weather-assets.sh
    cp tools/remarkable-weather.sh "$bin/remarkable-weather"
    cp tools/remarkable-weather-curl.sh "$bin/remarkable-weather-curl"
    cp br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-weather "$bin/libra2-weather"
    cp out/remarkable-weather-assets/curl "$bin/curl"
    # The Cloud folder's rclone, from tools/remarkable-cloud-assets.sh,
    # and weighed against the pin before it goes anywhere near a tablet.
    # AND ITS LICENCE AND README TRAVEL WITH IT. rclone is somebody
    # else's MIT-licensed release and the payload has to say so ON THE
    # DEVICE, which is what the Kobo's card image does (COPYING and
    # README-rclone.txt inside it, scripts/in-container/build-cloud.sh).
    # All three are asked for together, so a cached out/ from before this
    # round is refetched rather than staged half.
    if [ ! -x out/remarkable-cloud-assets/rclone ] ||
       [ ! -f out/remarkable-cloud-assets/LICENCE-rclone ] ||
       [ ! -f out/remarkable-cloud-assets/README-rclone.txt ]; then
        bash tools/remarkable-cloud-assets.sh
    fi
    cp out/remarkable-cloud-assets/rclone "$bin/rclone"
    verify_rclone "$bin/rclone"
    mkdir -p "$payload/licences"
    cp out/remarkable-cloud-assets/LICENCE-rclone "$payload/licences/LICENCE-rclone"
    cp out/remarkable-cloud-assets/README-rclone.txt "$payload/licences/README-rclone.txt"
    # fastfetch, from tools/remarkable-fastfetch-assets.sh, weighed against its
    # own pin before it goes anywhere near a tablet, with its licence and the
    # two files it reads. All four are asked for together, so a cached out/
    # from before this round is refetched rather than staged half.
    if [ ! -x out/remarkable-fastfetch-assets/fastfetch ] ||
       [ ! -f out/remarkable-fastfetch-assets/LICENCE-fastfetch ] ||
       [ ! -f out/remarkable-fastfetch-assets/logo.txt ] ||
       [ ! -f out/remarkable-fastfetch-assets/config.jsonc ]; then
        bash tools/remarkable-fastfetch-assets.sh
    fi
    cp out/remarkable-fastfetch-assets/fastfetch "$bin/fastfetch"
    verify_fastfetch "$bin/fastfetch"
    cp out/remarkable-fastfetch-assets/LICENCE-fastfetch "$payload/licences/LICENCE-fastfetch"
    # The rest of the shell helpers: the port's wrapper beside the shared
    # script it execs, in pairs, because half a pair is a silent absence.
    cp tools/remarkable-resolve.sh "$bin/remarkable-resolve"
    cp tools/remarkable-opds.sh "$bin/remarkable-opds"
    cp mainline/rootfs/usr/sbin/libra2-opds "$bin/libra2-opds"
    cp tools/remarkable-sync.sh "$bin/remarkable-sync"
    cp mainline/rootfs/usr/sbin/libra2-sync "$bin/libra2-sync"
    cp tools/remarkable-share.sh "$bin/remarkable-share"
    cp mainline/rootfs/usr/sbin/libra2-share-wifi "$bin/libra2-share-wifi"
    cp tools/remarkable-usb-share.sh "$bin/remarkable-usb-share"
    cp tools/remarkable-calibre.sh "$bin/remarkable-calibre"
    cp mainline/rootfs/usr/sbin/libra2-calibre "$bin/libra2-calibre"
    cp out/remarkable-payload-assets/dufs "$bin/dufs"
    chmod 755 "$bin"/*
    cp tools/remarkable-startup/select.sh tools/remarkable-startup/session.sh \
       tools/remarkable-startup/package-apply.sh tools/remarkable-startup/package-finish.sh \
       tools/remarkable-startup/stock-updates.sh \
       tools/remarkable-startup/xochitl.conf tools/remarkable-startup/install.sh \
       tools/remarkable-startup/uninstall.sh tools/remarkable-startup/stock-recovery.sh \
       tools/remarkable-startup/xochitl-starts.sh tools/remarkable-startup/fb-holders.sh \
       tools/remarkable-startup/inkhub-select.service \
       tools/remarkable-startup/inkhub-select.service.rm2 \
       tools/remarkable-startup/inkhub.service.rm2 \
       tools/remarkable-startup/inkhub-stock-recovery.service.rm2 \
       tools/remarkable-startup/install-power.sh \
       tools/remarkable-startup/power-policy.sh \
       tools/remarkable-startup/power-off.sh \
       tools/remarkable-startup/inkhub-power.service "$startup/"
    chmod 644 "$startup"/*
    chmod 755 "$startup/package-worker"
    # powerd execs this one directly as its poweroff command, so it is a
    # program and not a file something reads.
    chmod 755 "$startup/power-off.sh"
    # The game assets, from tools/remarkable-app-assets.sh. Chess and Five
    # letters disappear from My Apps without them, which reads as a build
    # failure rather than an absence, so the pairs go together.
    rm -rf "$payload/app-assets"
    cp -a out/remarkable-app-assets "$payload/app-assets"
    chmod 755 "$payload/app-assets/libra2-chess/gnuchess"
    # The reading faces, crengine's data and the dictionary, from
    # tools/remarkable-payload-assets.sh, and the browser assets dufs
    # serves, from the same rootfs tree the Kobo image installs them from.
    local tree
    for tree in fonts engine-data dictionary; do
        rm -rf "$payload/$tree"
        cp -a "out/remarkable-payload-assets/$tree" "$payload/$tree"
    done
    rm -rf "$payload/share"
    cp -a mainline/rootfs/usr/share/inkhub/share "$payload/share"
    # AND fastfetch's TWO FILES, after that copy because it replaces the
    # directory whole. The config's logo path is the one field a JSON string
    # cannot expand for itself, so the install root is written into it here;
    # its five commands read $INKHUB_REMARKABLE_ROOT and follow an override.
    mkdir -p "$payload/share/fastfetch"
    sed "s|@INKHUB_ROOT@|$dest|g" out/remarkable-fastfetch-assets/config.jsonc \
        > "$payload/share/fastfetch/config.jsonc"
    cp out/remarkable-fastfetch-assets/logo.txt "$payload/share/fastfetch/logo.txt"
    # THE ONE LINE ABOUT THIS BUILD THAT THE TABLET CANNOT BE ASKED FOR. Its
    # /etc/os-release is reMarkable's own - "Codex Linux 5.8.203" - and saying
    # that in InkHub's own terminal would be the one false line on the page. So
    # the product name is the repository's own os-name and VERSION, and the
    # build is git's count and short commit, exactly as the Kobo's p1 builder
    # computes them for /etc/libra2-linux-release.
    local ff_build ff_commit
    ff_build=$(git -C . rev-list --count HEAD 2>/dev/null || echo 0)
    ff_commit=$(git -C . rev-parse --short HEAD 2>/dev/null || echo unknown)
    [ -z "$(git -C . status --porcelain --untracked-files=no 2>/dev/null)" ] ||
        ff_commit="$ff_commit-dirty"
    printf 'INKHUB_OS="%s %s"\nINKHUB_BUILD="%s (%s)"\n' \
        "$(cat br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name)" \
        "$(cat VERSION)" "$ff_build" "$ff_commit" \
        > "$payload/share/fastfetch/build.txt"
    # THE SHELL'S OWN RC, read through ENV after the tablet's /etc/profile has
    # replaced PATH: it puts the tree's bin back in front. See the file.
    cp tools/remarkable-shell/inkhub.rc "$payload/share/inkhub-shell.rc"
    chmod 644 "$payload/share/inkhub-shell.rc"
    # The manifest Files hands to the reader so a book can be opened
    # through it. On the reMarkable 1 only tools/remarkable-preview.sh
    # writes these, and that script is a transient session beside a live
    # stock UI, which is the one thing this board must never do.
    printf 'name=Reader\nexec=libra2-reader\nopens=epub\nsystem=yes\n' \
        > "$payload/app-manifests/reader/app.conf"
    ln -sfn ../../bin/libra2-reader "$payload/app-manifests/reader/libra2-reader"
    # The four layout files the helpers read, and the product name the
    # OPDS helper publishes.
    cp tools/remarkable-opds.conf "$payload/opds.conf"
    cp tools/remarkable-calibre.conf "$payload/calibre.conf"
    cp tools/remarkable-share.conf "$payload/share.conf"
    cp tools/remarkable-sync.conf "$payload/sync.conf"
    cp br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name "$payload/os-name"
    # THE SPLASH, from tools/remarkable-payload-assets.sh, composed for this
    # panel at 1404x1872. The session puts it on the glass as its very first
    # drive: this board has no controller until the session's own software
    # TCON is up, so until now the glass held whatever the last owner left on
    # it for the eleven seconds before Home arrived.
    cp out/remarkable-payload-assets/splash.pgm "$payload/splash.pgm"
    # AND THE CHOOSER FRAME, from the same script and the same generator: the
    # two tiles a held finger is answered with. bin/remarkable-boot-chooser
    # is handed this path in argv by the probe and refuses to drive the panel
    # at all without it, so the absence is meant to be met here.
    cp out/remarkable-payload-assets/chooser.pgm "$payload/chooser.pgm"
    find "$payload/fonts" "$payload/engine-data" "$payload/dictionary" "$payload/share" \
         "$payload/package-keys" -type d -exec chmod 755 {} +
    find "$payload/fonts" "$payload/engine-data" "$payload/dictionary" "$payload/share" \
         "$payload/package-keys" -type f -exec chmod 644 {} +
    chmod 644 "$payload"/*.conf "$payload/os-name" "$payload/splash.pgm" \
        "$payload/chooser.pgm" \
        "$payload/app-manifests/reader/app.conf" "$payload/licences/"*
    date +%s > "$payload/build-epoch"
    chmod 644 "$payload/build-epoch"
    # And the stage checks itself: a copy this function forgot is a file
    # the install would discover on the tablet instead.
    python3 tools/remarkable-koreader-assets.py armv7 --stage-into "$payload"
    require_payload
    say "staged: $(find "$payload" -type f | wc -l | tr -d ' ') files, $(du -sh "$payload" | cut -f1 | tr -d ' ') under $payload"
}

# THE ONE STAGED FILE THAT IS SOMEBODY ELSE'S RELEASE AND NOT A BUILD
# PRODUCT. Everything else under bin/ was compiled from this tree or
# copied out of the build environment; rclone is an upstream binary
# fetched over the network, so its checksum is pinned in
# mainline/rclone.lock and checked here. sha256sum is GNU and shasum is
# the laptops', and this runs on both.
verify_rclone() {
    local file="$1" want got
    want=$(sed -n 's/^RCLONE_BINARY_SHA256=//p' mainline/rclone.lock)
    [ -n "$want" ] || { say "mainline/rclone.lock has no RCLONE_BINARY_SHA256"; exit 2; }
    if command -v sha256sum > /dev/null 2>&1; then
        got=$(sha256sum "$file" | cut -d' ' -f1)
    else
        got=$(shasum -a 256 "$file" | cut -d' ' -f1)
    fi
    [ "$got" = "$want" ] || {
        say "$file is sha256 $got, and mainline/rclone.lock pins $want"
        say "run tools/remarkable-cloud-assets.sh on the build host again"
        exit 2
    }
    say "  rclone verified against mainline/rclone.lock ($want)"
}

# AND THE SECOND FILE THAT IS SOMEBODY ELSE'S RELEASE. rclone's reason, word
# for word, for the other upstream binary in this payload: it was fetched over
# the network rather than built from this tree, so its checksum is pinned in
# mainline/fastfetch.lock and checked here.
verify_fastfetch() {
    local file="$1" want got
    want=$(sed -n 's/^FASTFETCH_BINARY_SHA256=//p' mainline/fastfetch.lock)
    [ -n "$want" ] || { say "mainline/fastfetch.lock has no FASTFETCH_BINARY_SHA256"; exit 2; }
    if command -v sha256sum > /dev/null 2>&1; then
        got=$(sha256sum "$file" | cut -d' ' -f1)
    else
        got=$(shasum -a 256 "$file" | cut -d' ' -f1)
    fi
    [ "$got" = "$want" ] || {
        say "$file is sha256 $got, and mainline/fastfetch.lock pins $want"
        say "run tools/remarkable-fastfetch-assets.sh on the build host again"
        exit 2
    }
    say "  fastfetch verified against mainline/fastfetch.lock ($want)"
}

require_payload() {
    local missing="" f
    while read -r f; do
        [ -n "$f" ] || continue
        case "$f" in
        */) if [ ! -d "$payload/${f%/}" ] || [ -z "$(ls -A "$payload/${f%/}" 2>/dev/null)" ]; then
                missing="$missing $f"
            fi ;;
        *) [ -e "$payload/$f" ] || missing="$missing $f" ;;
        esac
    done <<FILES
$(payload_manifest)
FILES
    [ -z "$missing" ] && return 0
    for f in $missing; do say "missing $payload/$f"; done
    say "run $0 --stage first"
    exit 2
}

# --- the preflight, all read-only ------------------------------------
#
# WHAT IT REFUSES ON IS THE MODEL, AND NOTHING ELSE. Everything else this
# reads is printed as a report and, where it differs from what the port
# was proved on, warned about. The refusals live in install_gate() below,
# which the install arm alone runs.
#
# The reason is the state a way back is for. `--select stock` exists for
# a tablet whose session died before it configured the panel: fb0 then
# carries the mxsfb probe default, nothing in the record says what that
# is, and a /home that InkHub filled with books is under the install's
# 512 MB. Every one of those refusals is a fact about installing, and
# every one of them used to stop the tool that puts the tablet back
# before it wrote the six bytes that decide the next boot. The model is
# different: writing a reMarkable 2 tree onto a reMarkable 1 is a fault
# on any action, and both tablets answer at this address.
pf_img=""; pf_os_release=""; pf_etc_version=""; pf_kernel=""
pf_fb=""; pf_wbf=""; pf_hwmon=""; pf_free_kb=0; pf_missing_tools=""
pf_uboot_flags=""; pf_selected=""

preflight() {
    say "preflight on $host (read-only)"
    local model
    model=$(dev 'tr -d "\000" </proc/device-tree/model')
    say "  model: $model"
    [ "$model" = "reMarkable 2.0" ] || {
        say "REFUSED: this port installs on reMarkable 2.0 only, and both tablets answer at 10.11.99.1"
        exit 2
    }
    # THE FIRMWARE, compared rather than printed. An OTA is silent from
    # here, and everything below this line was measured on one build.
    pf_img=$(dev 'sed -n "s/^IMG_VERSION=\"\\(.*\\)\"$/\\1/p" /etc/os-release' | tr -d '\r')
    pf_os_release=$(dev 'sed -n "s/^PRETTY_NAME=\"\\(.*\\)\"$/\\1/p" /etc/os-release' | tr -d '\r')
    pf_etc_version=$(dev 'cat /etc/version 2>/dev/null || true' | tr -d '\r')
    pf_kernel=$(dev 'uname -r' | tr -d '\r')
    say "  firmware: IMG_VERSION ${pf_img:-unknown}, ${pf_os_release:-unknown}, /etc/version ${pf_etc_version:-unknown}, kernel ${pf_kernel:-unknown}"
    say "  proved on: IMG_VERSION $proved_img_version, $proved_os_release, /etc/version $proved_etc_version, kernel $proved_kernel"
    if [ -n "$(firmware_moved)" ]; then
        say "  WARNING: the firmware is not the one this port was proved on:$(firmware_moved)"
    fi
    local home_device
    home_device=$(dev "awk '\$2 == \"/home\" {print \$1}' /proc/mounts | head -n 1" | tr -d '\r')
    say "  /home is mounted from: ${home_device:-nothing}"
    if [ -n "$home_device" ] && [ "$home_device" != "$proved_home_device" ]; then
        say "  WARNING: inkhub-select.service mounts $proved_home_device on /home when xochitl is"
        say "  not there to do it; this tablet has ${home_device} there instead"
    fi
    # THE TWO FLAGS THAT ARM /usr/sbin/factory-reset. With
    # factory-reset-requested present the next boot runs
    # `mkfs.ext4 -F /dev/mmcblk2p4` and powers the tablet off; with
    # enable-disk-encryption present it makes that partition a LUKS
    # container, after which the selector's own `mount -t ext4
    # /dev/mmcblk2p4 /home` is wrong for good. Neither was there on
    # 16 September 2026.
    pf_uboot_flags=$(dev 'for f in /var/lib/uboot/factory-reset-requested /var/lib/uboot/enable-disk-encryption; do
        if [ -e "$f" ]; then printf " %s" "$f"; fi; done' | tr -d '\r')
    say "  /var/lib/uboot requests:${pf_uboot_flags:- none}"
    pf_selected=$(dev "cat $dest/preferences/startup 2>/dev/null || true" | tr -d '\r')
    say "  startup preference on the tablet: ${pf_selected:-none}"
    pf_fb=$(dev 'cat /sys/class/graphics/fb0/name /sys/class/graphics/fb0/virtual_size /sys/class/graphics/fb0/bits_per_pixel /sys/class/graphics/fb0/stride 2>/dev/null || true' | tr '\n' ' ')
    say "  fb0: $pf_fb"
    [ "$pf_fb" = "mxs-lcdif 260,23936 32 1040 " ] || \
        say "  WARNING: fb0 is not the geometry the display was proved on (mxs-lcdif 260,23936 32 1040); a tablet whose session never configured the ring reads the mxsfb probe default here"
    pf_wbf=$(dev 'ls /var/lib/uboot/*.wbf 2>/dev/null | wc -l' | tr -d ' \r')
    say "  waveform files under /var/lib/uboot: $pf_wbf"
    pf_hwmon=$(dev 'for d in /sys/class/hwmon/hwmon*; do n=$(cat "$d/name" 2>/dev/null); [ "$n" = sy7636a_temperature ] && echo "$d"; done' || true)
    say "  sy7636a hwmon: ${pf_hwmon:-none}"
    pf_free_kb=$(dev "df -k /home | awk 'NR==2 {print \$4}'" | tr -d '\r')
    case "$pf_free_kb" in ''|*[!0-9]*) pf_free_kb=0 ;; esac
    say "  free on /home: $((pf_free_kb / 1024)) MB"
    pf_missing_tools=""
    for tool in systemctl nmcli resolvectl; do
        dev "command -v $tool >/dev/null" || pf_missing_tools="$pf_missing_tools $tool"
    done
    if [ -n "$pf_missing_tools" ]; then
        say "  WARNING: not on this tablet:$pf_missing_tools"
    else
        say "  systemd, NetworkManager and resolvectl are there"
    fi
    # POWER MANAGEMENT IS STAGED AND NOT STARTED, and the difference is
    # worth a line because it is the one thing in the payload an install
    # cannot finish. inkhub-power.service is BindsTo=inkhub.service, and an
    # install leaves stock selected and running, so there is no session for
    # the unit to bind to until the tablet has booted InkHub.
    local powerd_unit powerd_conf
    powerd_unit=$(dev "test -e /etc/systemd/system/inkhub-power.service && echo yes || echo no" | tr -d '\r')
    powerd_conf=$(dev "test -f $dest/preferences/power.conf && echo yes || echo no" | tr -d '\r')
    say "  power management: inkhub-power.service installed: $powerd_unit, preferences/power.conf: $powerd_conf"
    if [ "$powerd_unit" != yes ]; then
        say "  to turn it on, once this tablet has booted InkHub:"
        say "    ssh $host sh $dest/startup/install-power.sh"
        say "  both timers start at Never; Settings, Energy saving and privacy sets them"
    fi
}

# Which of the four firmware fields moved, named rather than counted.
firmware_moved() {
    local moved=""
    [ "$pf_img" = "$proved_img_version" ] || moved="$moved IMG_VERSION"
    [ "$pf_os_release" = "$proved_os_release" ] || moved="$moved PRETTY_NAME"
    [ "$pf_etc_version" = "$proved_etc_version" ] || moved="$moved /etc/version"
    [ "$pf_kernel" = "$proved_kernel" ] || moved="$moved kernel"
    printf '%s' "$moved"
}

# THE GATES THAT BELONG TO THE INSTALL AND TO NOTHING ELSE.
#
# Every refusal here is a precondition of writing a tree onto the tablet.
# None of them is a precondition of writing six bytes into
# preferences/startup, of copying a directory back out of a rollback, or
# of removing three unit files, which are ways back one, three and four.
# A way back reads the same facts in the preflight above and warns.
#
# The build epoch is the clearest case: with no staged payload the
# comparison reads 0 for the payload, so every installed tablet is
# "newer" and a fresh clone, a second laptop or a cleaned out/ directory
# could not put a stuck tablet back on stock.
install_gate() {
    # The tablet's own choice, read before anything is moved. install.sh
    # refuses this too, and by the time it runs backup() has already
    # moved bin/ and startup/ aside and the payload has replaced them:
    # new binaries, old unit files and InkHub still selected for the next
    # boot is the worst of the three states.
    if [ "$pf_selected" = inkhub ]; then
        say "REFUSED: InkHub is selected in $dest/preferences/startup."
        say "Put the tablet back on stock first:"
        say "  $0 --select stock"
        say "then install again. Replacing the tree under a selected InkHub leaves new binaries"
        say "with the unit files that were already here, and the next boot uses both."
        exit 2
    fi
    if [ -n "$pf_uboot_flags" ]; then
        say "REFUSED: /var/lib/uboot carries:$pf_uboot_flags"
        say "factory-reset.service runs on the next boot: factory-reset-requested formats"
        say "/dev/mmcblk2p4, and enable-disk-encryption turns it into a LUKS container, after"
        say "which the selector's own mount of it is wrong for good. Let that boot happen first."
        exit 2
    fi
    local moved
    moved=$(firmware_moved)
    if [ -n "$moved" ] && [ "$force" != yes ]; then
        say "REFUSED: this is not the firmware the reMarkable 2 port was proved on."
        say "What moved:$moved. An OTA replaces the rootfs slot: the panel geometry, the"
        say "waveform file and the way /home is mounted are all facts about that build."
        say "Prove the port again on this one, and pass --force when you have."
        exit 2
    fi
    [ "$pf_fb" = "mxs-lcdif 260,23936 32 1040 " ] || {
        say "REFUSED: fb0 is not the geometry the display was proved on (mxs-lcdif 260,23936 32 1040)"
        exit 2
    }
    [ "$pf_wbf" = 1 ] || { say "REFUSED: expected exactly one .wbf, found $pf_wbf"; exit 2; }
    [ -n "$pf_hwmon" ] || { say "REFUSED: no hwmon named sy7636a_temperature (by name, never by index)"; exit 2; }
    [ "$pf_free_kb" -ge 524288 ] || { say "REFUSED: less than 512 MB free on /home"; exit 2; }
    [ -z "$pf_missing_tools" ] || { say "REFUSED: not on this tablet:$pf_missing_tools"; exit 2; }
    local installed staged
    installed=$(dev "cat $dest/build-epoch 2>/dev/null || echo 0")
    staged=$(cat "$payload/build-epoch" 2>/dev/null || echo 0)
    say "  build epoch: tablet $installed, payload $staged"
    if [ "$installed" -gt "$staged" ] && [ "$force" != yes ]; then
        say "REFUSED: the tablet carries a newer build than this payload; pass --force to overwrite it"
        exit 2
    fi
}

# --- the steps --------------------------------------------------------

backup() {
    local epoch="$1"
    step "back up the unit files and the previous tree into $dest/rollback-$epoch"
    write_dev "set -eu
        mkdir -p $dest/rollback-$epoch
        cd /etc/systemd/system
        tar -cf $dest/rollback-$epoch/etc.tar --ignore-failed-read \
            inkhub-select.service inkhub.service inkhub-stock-recovery.service \
            xochitl.service.d/90-inkhub.conf 2>/dev/null || true
        for d in bin startup; do
            [ -d $dest/\$d ] && mv $dest/\$d $dest/rollback-$epoch/\$d || true
        done"
}

install_payload() {
    step "send the payload to $dest"
    if [ "$dry" = yes ]; then
        say "would send: $(cd "$payload" && find . -type f | wc -l | tr -d ' ') files in $payload_trees and $payload_root_files"
        say "would make, and never overwrite: preferences books data cache run notes sleep user-fonts user-dictionaries packages apps"
    else
        # The directories the tablet owns rather than the payload: the
        # user's books, records, preferences and notes. Made if they are
        # not there, and never written by the tar below, which carries
        # only what stage() assembled.
        write_dev "mkdir -p $dest/preferences $dest/books $dest/data $dest/cache $dest/run \
            $dest/notes $dest/sleep $dest/user-fonts $dest/user-dictionaries \
            $dest/packages $dest/apps"
        # Modes travel in the archive, which is where stage() set them:
        # bin/* and startup/package-worker executable, every definition
        # and every data file 644. The chmod after it is belt and braces
        # for the one failure that is silent on the tablet, an executable
        # bit that did not survive.
        COPYFILE_DISABLE=1 tar -C "$payload" --no-xattrs -cf - $payload_trees $payload_root_files \
            | dev "cd $dest && tar -xf - \
                && find $payload_trees -name '._*' -exec rm -f {} ';' \
                && chown -R root:root $payload_trees $payload_root_files \
                && chmod 755 $payload_trees bin/* startup/package-worker startup/power-off.sh app-assets/libra2-chess/gnuchess"
    fi
    step "run startup/install.sh on the tablet (stock stays selected)"
    write_dev "sh $dest/startup/install.sh"
}

# NO systemd-analyze ON THIS TABLET. `command -v systemd-analyze` answers
# nothing on the reMarkable 2 (systemd 255, Codex Linux 3.28.0.172) and a
# find over the rootfs finds no such file, so the old verify step exited
# 127 on every real install: the operator saw a failed install that was in
# fact fully installed, and the dry run below, the one gate between the
# install and --select inkhub, never ran at all.
#
# What replaces it is what the tablet can actually answer. The unit files
# are parsed off device, before they are ever sent
# (tools/remarkable-startup-test.py, UnitFiles and UnitGraph), and here
# systemd itself is asked whether it loaded the three it now has:
# daemon-reload, then LoadState and LoadError for each.
verify() {
    step "verify the units and take a dry run of the session"
    if [ "$dry" = yes ]; then
        say "would run: daemon-reload and systemctl show -p LoadState -p LoadError on the three units,"
        say "then INKHUB_DISPLAY_DRY_RUN=1 through session.sh with --pipe, and read its report"
        return 0
    fi
    dev "systemctl daemon-reload" || {
        say "systemctl daemon-reload failed; the units are on the tablet and systemd has not taken them"
        exit 1
    }
    # One line per unit, `name loadstate loaderror`, and the answer is
    # field two alone: a LoadError whose text happens to carry the word
    # loaded, or not, is not what decides this.
    local loaded bad
    loaded=$(dev "for u in inkhub-select.service inkhub.service inkhub-stock-recovery.service; do \
        printf '%s %s %s\\n' \"\$u\" \"\$(systemctl show -p LoadState --value \"\$u\")\" \
            \"\$(systemctl show -p LoadError --value \"\$u\")\"; done")
    printf '%s\n' "$loaded" | sed 's/^/deploy:   /'
    bad=$(printf '%s\n' "$loaded" | awk '$2 != "loaded" {print $1}')
    if [ -n "$bad" ]; then
        say "these units did not load: $bad"
        say "read the lines above before selecting InkHub"
        exit 1
    fi
    # THE DRY RUN, WITH ITS REPORT IN FRONT OF THE OPERATOR. --pipe
    # connects the transient unit's stdout to this ssh channel; without
    # it the report went to the journal on a device whose journal cannot
    # keep one. The session exits non-zero when the report says
    # INCOMPLETE, so the status below is worth testing.
    step "run the session's dry run (input and storage only; fb0, the rails and the governor untouched)"
    local report status=0
    report=$(dev "systemd-run -q --pipe --wait --collect --setenv=INKHUB_DISPLAY_DRY_RUN=1 \
        /bin/sh $dest/startup/session.sh" 2>&1) || status=$?
    printf '%s\n' "$report" | sed 's/^/deploy:   /'
    if [ "$status" != 0 ]; then
        say "the dry run did not finish cleanly (exit $status); it opened input and storage and never touched the panel"
        say "fix what the report names above before --select inkhub: an InkHub boot spends the boot counter finding it"
        exit 1
    fi
    say "installed, stock selected"
}

select_startup() {
    local want="$1"
    if [ "$want" = inkhub ]; then
        step "write preferences/startup=inkhub and clear both guards"
        write_dev "set -eu
            printf 'inkhub\n' > $dest/preferences/startup
            rm -f $dest/preferences/boot-count $dest/preferences/boot-window \
                  $dest/preferences/session-up $dest/preferences/next-boot"
        say "InkHub is selected for the NEXT boot. Nothing has changed on the glass."
        if [ "$reboot" = yes ]; then
            step "reboot the tablet"
            write_dev "systemctl reboot" || true
        else
            say "reboot when you are at the panel: $0 --select inkhub --reboot, or reboot it yourself"
        fi
        return 0
    fi
    step "write preferences/startup=stock, put the panel and the clock back, and start xochitl"
    # THE ORDER, AND WHY EACH STEP IS WHERE IT IS.
    #
    # The preference and the run mark go first, so that whatever happens
    # below, the next boot is stock. Then /proc is walked for holders of
    # /dev/fb0, and the walk is what the rest of this reads, because the
    # bench starts sessions by hand over ssh, where systemctl has nothing
    # to stop and the panel is held all the same.
    #
    # THE HOLDER IS CLASSIFIED, NOT JUST COUNTED. On a tablet that is
    # already on stock the holder of fb0 is xochitl, which is the answer
    # this command wanted: there is nothing to put back, and refusing
    # there (as this did until now) took --uninstall down with it, since
    # --uninstall runs all of this first. Our own session means stop the
    # unit and walk again. Anything still holding after that is a refusal
    # that names it, because the neutral helper mmaps slot 16, rewrites
    # it and pans, and against a live TCON that is two writers on one
    # LCDIF ring. stock-recovery.sh asks the same question from the other
    # direction: it runs on a failure, so any holder at all is a refusal
    # there.
    #
    # The helper's own exit never stops this. It refuses on an fb0 that
    # is not an mxs-lcdif and it can fail on an ioctl, and neither is a
    # reason to leave the tablet with nothing on the glass: the second
    # walk decides whether xochitl may start.
    write_dev "set -eu
        record=$state_dir/governor-previous
        policy=$governor_policy
        printf 'stock\n' > $dest/preferences/startup
        rm -f $dest/preferences/boot-count $dest/preferences/boot-window \
              $dest/preferences/session-up $dest/preferences/next-boot $state_dir/inkhub
        sync
        echo 'deploy: stock is written; the next boot chooses it whatever happens below'
        governor_back() {
            [ -r \$record ] || return 0
            want=\$(cat \$record)
            case \"\$want\" in
            ''|*[!a-zA-Z0-9_-]*)
                echo \"deploy: \$record holds '\$want', which is not a governor name; the clock is left alone\" ;;
            *)
                if printf '%s' \"\$want\" > \$policy; then
                    rm -f \$record
                    echo \"deploy: the clock is back on \$want\"
                else
                    echo \"deploy: could not write \$want to \$policy; the clock is where the session left it\"
                fi ;;
            esac
        }
        if [ ! -r $dest/startup/fb-holders.sh ]; then
            echo 'deploy: REFUSED before the neutral helper: $dest/startup/fb-holders.sh is not there.'
            echo 'deploy: the walk did not run, which is not the same answer as nothing holding /dev/fb0.'
            echo 'deploy: stock is selected for the next boot; reboot the tablet, or stage a payload and install it.'
            exit 1
        fi
        holders() { sh $dest/startup/fb-holders.sh || true; }
        held=\$(holders)
        if [ -n \"\$held\" ] && [ -z \"\$(printf '%s\n' \"\$held\" | grep -v ' xochitl\$' || true)\" ]; then
            echo 'deploy: stock is already on the glass; xochitl holds /dev/fb0:'
            printf '%s\n' \"\$held\" | sed 's/^/deploy:   /'
            governor_back
            echo 'deploy: the preference is written and there is nothing to put back'
            exit 0
        fi
        if systemctl is-active --quiet inkhub.service 2>/dev/null ||
           printf '%s\n' \"\$held\" | grep -q ' remarkable-session\$'; then
            echo 'deploy: stopping inkhub.service so nothing of ours holds /dev/fb0'
            systemctl stop inkhub.service || echo 'deploy: inkhub.service would not stop; the holder walk below decides'
            held=\$(holders)
        fi
        if [ -n \"\$held\" ]; then
            echo 'deploy: REFUSED before the neutral helper: /dev/fb0 is still held by:'
            printf '%s\n' \"\$held\" | sed 's/^/deploy:   /'
            echo 'deploy: stock is selected for the next boot; stop that holder, or reboot, and run this again'
            exit 1
        fi
        if [ -x $dest/bin/remarkable2-fb-neutral ]; then
            $dest/bin/remarkable2-fb-neutral --governor $board_governor ||
                echo \"deploy: the neutral helper failed (exit \$?); the panel may still be held\"
        else
            echo 'deploy: no $dest/bin/remarkable2-fb-neutral: the panel is left as the session left it'
            governor_back
        fi
        held=\$(holders)
        if [ -n \"\$held\" ]; then
            echo 'deploy: NOT starting xochitl: /dev/fb0 is still held by:'
            printf '%s\n' \"\$held\" | sed 's/^/deploy:   /'
            exit 1
        fi
        if ! sh $dest/startup/xochitl-starts.sh; then
            echo 'deploy: NOT starting xochitl: the start limit says wait, and its OnFailure reboots this tablet.'
            echo 'deploy: stock is selected and the panel is neutral; reboot the tablet, or run this again once the window clears.'
            exit 1
        fi
        systemctl start xochitl.service
        systemctl is-active xochitl.service"
}

rollback_to() {
    local epoch="$1"
    step "restore bin/ and startup/ from $dest/rollback-$epoch"
    # THE BACKUP IS CHECKED BEFORE THE LIVE TREE IS REMOVED. The very
    # first install makes a rollback directory holding etc.tar and nothing
    # else (there was no bin/ or startup/ to move), and rolling back to
    # that epoch used to remove the installed bin/ and startup/, fail at
    # the copy under set -eu, and leave three unit files pointing at
    # scripts that are gone.
    write_dev "set -eu
        if [ ! -d $dest/rollback-$epoch/bin ] || [ ! -d $dest/rollback-$epoch/startup ]; then
            echo 'deploy: REFUSED: $dest/rollback-$epoch does not carry both bin/ and startup/.'
            echo 'deploy: nothing has been removed. The first install of all has no tree to go back to:'
            echo 'deploy: use --uninstall, or install a payload over the top.'
            exit 1
        fi
        rm -rf $dest/bin $dest/startup
        cp -a $dest/rollback-$epoch/bin $dest/bin
        cp -a $dest/rollback-$epoch/startup $dest/startup
        sync"
    say "restored. The unit files are unchanged; run --uninstall if you want those back too."
}

uninstall() {
    # A WAY BACK HAS TO PUT THE PANEL BACK FIRST. uninstall.sh removes the
    # units and the drop-in; it stops nothing. Run against a live session
    # it used to leave that session holding /dev/fb0, driving the panel
    # and holding both cores at performance, with its OnFailure target
    # deleted underneath it. So: refuse while inkhub.service is active,
    # and otherwise do the whole of --select stock first.
    if [ "$dry" = yes ]; then
        say "would refuse if inkhub.service is active, then put the panel and the clock back, then remove the definitions"
    else
        if dev "systemctl is-active --quiet inkhub.service" 2>/dev/null; then
            say "REFUSED: inkhub.service is running. Put the tablet back on stock first:"
            say "  $0 --select stock"
            say "then run --uninstall. Removing the units under a live session leaves it holding the panel."
            exit 2
        fi
    fi
    step "put the panel, the clock and xochitl back before anything is removed"
    select_startup stock
    step "run startup/uninstall.sh on the tablet"
    write_dev "sh $dest/startup/uninstall.sh"
    say "The units, the drop-in and the startup preference are gone and xochitl.service is enabled again."
    say "$dest is left where it is. To remove it: ssh $host 'rm -rf $dest'"
}

case "$action" in
manifest) payload_manifest ;;
stage) stage ;;
install)
    require_payload
    # AND THE ONE FILE THAT IS NOT OURS IS WEIGHED AGAIN HERE. stage()
    # checked it when it copied it; an install runs against a payload
    # directory that may have been staged days ago or edited since, and
    # this is the last point before bytes leave for the tablet. A dry run
    # says the step and does not take it: its payload may be a fixture,
    # and a read-only preflight is not the place to refuse on one.
    step "weigh the staged rclone and fastfetch against their own locks"
    [ "$dry" = yes ] || verify_rclone "$payload/bin/rclone"
    [ "$dry" = yes ] || verify_fastfetch "$payload/bin/fastfetch"
    preflight
    install_gate
    epoch=$(date +%s)
    backup "$epoch"
    install_payload
    verify
    say "next, with the operator at the panel: $0 --select inkhub --reboot"
    ;;
select)
    preflight
    select_startup "$select_to"
    ;;
rollback)
    preflight
    rollback_to "$rollback"
    ;;
uninstall)
    preflight
    uninstall
    ;;
esac

#!/bin/sh
# Install small service definitions, keeping programs and data on /home.
# Start with stock selected. This neither reboots nor changes display ownership.
#
# BOTH TABLETS. What differs between them is named here rather than
# guessed at: the reMarkable 1 takes its panel from stock with
# remarkable-display-init as inkhub.service's ExecStartPre and chooses
# InkHub with a page key; the reMarkable 2 drives its panel inside the
# session, so its unit has no ExecStartPre, its recovery has work to do
# (stock-recovery.sh), its selector mounts /home itself (the ordering
# cycle in inkhub-select.service.rm2's header) and its way back without a
# shell is the boot counter in select.sh.
#
# A SECOND INSTALL OVER A FIRST IS ALLOWED, and only while stock is
# selected: the units and the drop-in are copied aside and replaced, and
# the startup preference is rewritten to stock. While InkHub is selected
# it is refused, because replacing the units under a running session is
# how a tablet ends up with new binaries and old definitions. Every
# refusal below says what it refused and what to do about it.
set -eu
say() { printf 'install: %s\n' "$*" >&2; }
refuse() { say "REFUSED: $*"; exit 1; }
# The three paths this touches, overridable so the refusals and the
# replacement can be exercised against a fake tree off the tablet.
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
system=${INKHUB_SYSTEM_DIR:-/etc/systemd/system}
model_file=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
model="$(tr -d '\000' <"$model_file")"
case "$model" in
'reMarkable 1.0'|'reMarkable 2.0') ;;
*) refuse "this is $model, not a reMarkable this port has been proved on" ;;
esac
source="$root/startup"
units='inkhub-select.service inkhub.service inkhub-stock-recovery.service'
drop_in="$system/xochitl.service.d/90-inkhub.conf"
epoch="$(date +%s)"
kept="$root/rollback-units/$epoch"

# What is already here, and whether it may be replaced.
selected=''
if [ -f "$root/preferences/startup" ]; then selected="$(cat "$root/preferences/startup")"; fi
existing=no
for unit in $units; do
    if [ -e "$system/$unit" ] || [ -L "$system/$unit" ]; then existing=yes; fi
done
if [ -e "$drop_in" ] || [ -L "$drop_in" ]; then existing=yes; fi
if [ "$existing" = yes ] || [ -n "$selected" ]; then
    case "$selected" in
    inkhub)
        refuse "InkHub is selected in $root/preferences/startup. Put the tablet back on stock \
first (tools/remarkable2-deploy.sh --select stock), then install again." ;;
    ''|stock)
        say "an install is already here and stock is selected; the units and the drop-in are \
copied into $kept and replaced" ;;
    *)
        refuse "$root/preferences/startup reads '$selected', which is neither inkhub nor stock; \
this tree was not written by this installer" ;;
    esac
fi

# The payload, file by file, each refusal naming what is missing.
for file in "$root/bin/remarkable-session" "$root/bin/libra2-reader"; do
    [ -x "$file" ] || refuse "$file is not there or not executable; run the deploy's --stage and install again"
done
for file in "$source/select.sh" "$source/session.sh" "$source/xochitl.conf" "$source/inkhub-select.service"; do
    [ -s "$file" ] || refuse "$file is empty or missing from the staged startup/ directory"
done
# The unit file and the helpers each board needs, and only those.
if [ "$model" = 'reMarkable 1.0' ]; then
    for file in "$root/bin/remarkable-boot-key" "$root/bin/remarkable-display-init"; do
        [ -x "$file" ] || refuse "$file is not there or not executable; the reMarkable 1 takes its panel from stock with it"
    done
    for file in "$source/inkhub.service" "$source/inkhub-stock-recovery.service"; do
        [ -s "$file" ] || refuse "$file is empty or missing; it is the reMarkable 1 unit"
    done
    select_source=inkhub-select.service
    unit_source=inkhub.service
    recovery_source=inkhub-stock-recovery.service
else
    # TWO BINARIES THIS BOARD CANNOT INSTALL WITHOUT, in the shape the
    # reMarkable 1 branch above uses. The neutral helper is what puts this
    # panel back when no session is alive. The boot probe is what reads the
    # glass at power-on, and since round 2 it runs ABOVE the startup
    # preference on every boot: a tree without it chooses stock every time
    # and can never select InkHub again except over the cable, which is the
    # one state the ways back exist to prevent.
    for file in "$root/bin/remarkable2-fb-neutral" "$root/bin/remarkable-boot-touch" "$root/bin/remarkable-vendor-bridge"; do
        [ -x "$file" ] || \
            refuse "$file is not there or not executable; this board puts its panel back and reads its own glass at boot with these"
    done
    for file in "$source/inkhub.service.rm2" "$source/inkhub-stock-recovery.service.rm2" \
                "$source/inkhub-select.service.rm2" "$source/stock-recovery.sh" \
                "$source/xochitl-starts.sh" "$source/fb-holders.sh"; do
        [ -s "$file" ] || refuse "$file is empty or missing; it is a reMarkable 2 file"
    done
    select_source=inkhub-select.service.rm2
    unit_source=inkhub.service.rm2
    recovery_source=inkhub-stock-recovery.service.rm2
fi

# Only configuration lives on root: symlinks into /home cannot reliably be
# loaded before home.mount during boot. Executables remain on /home.
mkdir -p "$system/xochitl.service.d"
if [ "$existing" = yes ]; then
    mkdir -p "$kept"
    for unit in $units; do
        if [ -e "$system/$unit" ]; then cp "$system/$unit" "$kept/$unit"; fi
    done
    if [ -e "$drop_in" ]; then cp "$drop_in" "$kept/90-inkhub.conf"; fi
    say "the definitions that were here are in $kept"
fi
mkdir -p "$root/preferences"
printf 'stock\n' > "$root/preferences/startup"
rm -f "$root/preferences/boot-count" "$root/preferences/boot-window" \
      "$root/preferences/session-up"
cp "$source/$select_source" "$system/inkhub-select.service"
cp "$source/$unit_source" "$system/inkhub.service"
cp "$source/$recovery_source" "$system/inkhub-stock-recovery.service"
for unit in $units; do
    chmod 644 "$system/$unit"
done
cp "$source/xochitl.conf" "$drop_in"
chmod 644 "$drop_in"
systemctl daemon-reload
systemctl enable inkhub.service
sync
printf 'Installed for %s with stock selected. No reboot requested.\n' "$model"

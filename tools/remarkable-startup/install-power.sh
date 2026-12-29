#!/bin/sh
# Add shared power management to an existing private InkHub installation.
#
# BOTH TABLETS. The reMarkable 1 has had this since its own round; the
# reMarkable 2 gains it with round 7, once powerd carried a fixture for
# this board's max77818 pair (tests/powerd/test_core.c,
# test_remarkable2_power). The daemon finds its supplies by type on
# either tablet, the unit is the same file and the session is the same
# binary, so the only line below that is a decision about a board rather
# than a fact about the software is suspend_on_power, and each board's
# reason for it is written where it is written.
#
# IT IS NOT RUN BY install.sh, and it never has been. inkhub-power.service
# is BindsTo=inkhub.service, so it can only be started while an InkHub
# session is up, and an install leaves stock selected and running. Run it
# once, over the cable, on a tablet that has booted InkHub:
#
#   ssh root@10.11.99.1 sh /home/root/inkhub-dev/startup/install-power.sh
#
# EVERY REFUSAL SAYS WHAT IT REFUSED AND WHAT TO DO ABOUT IT, which is
# install.sh's rule and was not this file's until round 7's fix pass: it
# had eight bare `test`s and printed nothing on any of them, and the one
# guarding the unit was an AND-OR list under `set -e`, which does not end
# a script at all. A second run walked straight through it and replaced a
# running tablet's unit in silence.
set -eu
say() { printf 'install-power: %s\n' "$*" >&2; }
refuse() { say "REFUSED: $*"; exit 1; }
# The three paths this touches, overridable so the refusals and the
# written power.conf can be exercised against a fake tree off the tablet
# (tools/remarkable-startup-test.py, PowerInstaller). install.sh and
# uninstall.sh have taken the same three since their own round.
root=${INKHUB_REMARKABLE_ROOT:-/home/root/inkhub-dev}
system=${INKHUB_SYSTEM_DIR:-/etc/systemd/system}
model_file=${INKHUB_MODEL_FILE:-/proc/device-tree/model}
unit="$system/inkhub-power.service"
model="$(tr -d '\000' <"$model_file")"
case "$model" in
'reMarkable 1.0'|'reMarkable 2.0') ;;
*) refuse "this is $model, not a reMarkable this port has been proved on" ;;
esac
for file in "$root/bin/libra2-powerd" "$root/bin/remarkable-power-request" \
            "$root/startup/power-off.sh"; do
    [ -x "$file" ] || refuse "$file is not there or not executable; run the deploy's --stage and try again"
done
for file in "$root/startup/power-policy.sh" "$root/startup/inkhub-power.service"; do
    [ -s "$file" ] || refuse "$file is empty or missing from the staged startup/ directory"
done
# THE UNIT IS NOT REPLACED UNDER A RUNNING TABLET. A second run is the
# operator's obvious next move after any failure here, and what it would
# replace is a definition systemd has already loaded and bound to the
# session. uninstall.sh is the way out and it compares this file byte for
# byte against the staged copy, so a hand-edited one is named there.
if [ -e "$unit" ] || [ -L "$unit" ]; then
    refuse "$unit is already here. Power management is installed; \
'systemctl status inkhub-power.service' says how it is getting on, and \
startup/uninstall.sh is the way back."
fi
# AND THE SESSION HAS TO BE UP BEFORE ANYTHING IS WRITTEN, because
# inkhub-power.service is BindsTo=inkhub.service and would refuse to
# start. This is the state a fresh deploy leaves a tablet in - stock
# selected and running - so it is the refusal an operator meets by
# running this one step early, and nothing above it has changed the
# tablet.
systemctl is-active --quiet inkhub.service ||
    refuse "inkhub.service is not running. This unit is BindsTo=inkhub.service, \
so it can only be installed on a tablet that has booted InkHub: \
tools/remarkable2-deploy.sh --select inkhub --reboot, then run this again."
# THE SETTINGS FILE, WRITTEN HERE WHEN THERE IS NONE, AND NEVER TOUCHED
# WHEN THERE IS. power-policy.sh refuses without it and the Energy saving
# page rewrites one line of it per choice, so a tablet that has never had
# one has to be given one by the step that turns the daemon on.
#
# BOTH TIMERS START AT never. Turning a tablet's sleep and power off on
# behind the operator's back is not this script's to do: the two rows on
# Energy saving and privacy are where they are chosen. Until one of them
# is, the third line below decides nothing at all.
#
# suspend_on_power: YES ON BOTH BOARDS (23 September 2026, ruled then: on
# the cable InkHub does what stock does). Stock, timed by hand on both
# tablets on the cable, puts its sleep screen up at "Sleep after" and keeps
# the kernel up there, retrying the suspend every minute until the cable
# comes out ("deferring sleep since USB is connected"). The session does
# exactly that on the cable: a sleep taken with the cable in does not reach
# the kernel, it quiesces the panel and waits, because the one time ours
# deep-slept on the cable the rM2's charger driver woke it 8.5 s later
# (docs/ports/remarkable-2.md, DEVIATIONS 544). The rM1 has no charger
# supply, so the session reads its USB controller for the cable, as
# libra2-powerd does. Power off still waits for the cable to come out, and
# on stock's rM1 a power off that fell due on the cable happens the moment
# the cable is pulled, which powerd's cableout rule already does. The
# Energy saving page's sentence follows this line on each tablet
# (examples/remarkable/timers.rs).
if [ ! -f "$root/preferences/power.conf" ]; then
    mkdir -p "$root/preferences"
    cat >"$root/preferences/power.conf.new" <<CONF
# InkHub power settings for this tablet, written by install-power.sh.
# Settings, Energy saving and privacy rewrites one line of this per choice.
idle_minutes = never
power_off_minutes = never
# Whether Sleep after runs on the cable, as stock's does. See install-power.sh.
suspend_on_power = yes
CONF
    mv "$root/preferences/power.conf.new" "$root/preferences/power.conf"
    say "wrote $root/preferences/power.conf with both timers at never"
else
    say "$root/preferences/power.conf is already here and is left as it is"
fi
[ -f "$root/preferences/power.conf" ] ||
    refuse "$root/preferences/power.conf is still not there after writing it"
cp "$root/startup/inkhub-power.service" "$unit"
chmod 644 "$unit"
systemctl daemon-reload
# This prints a "Created symlink" line of its own, which is systemd's and
# is the only output an ordinary run has besides the two above.
systemctl enable --now inkhub-power.service
systemctl is-active --quiet inkhub-power.service ||
    refuse "inkhub-power.service did not come up. \
'journalctl -u inkhub-power.service -n 40' says why; startup/uninstall.sh is the way back."
sync
say "power management is installed and running; both timers are at Never until \
Settings, Energy saving and privacy sets them"

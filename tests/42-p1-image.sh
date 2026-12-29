#!/usr/bin/env bash
#
# The round 5a' p1 rootfs build path. The a' standalone route's third
# payload is out/p1-mainline.ext4 (docs/standalone-boot.md section 5), and
# per the 5a' spec the tests assert the BUILD PATH - the scripts, the
# overlay, the pins - not the artefact: the image is built on the Mac and
# never committed. Artefact checks run only where the image exists.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"

heading "the build path exists and says what it must"

mkp1="${REPO}/mainline/mkp1.sh"
builder="${REPO}/scripts/in-container/build-p1-image.sh"
assert_file "mainline/mkp1.sh exists" "${mkp1}"
assert_file "build-p1-image.sh exists" "${builder}"
if [ -x "${mkp1}" ]; then
	pass "mkp1.sh is executable"
else
	fail "mkp1.sh is not executable"
fi
if [ -x "${builder}" ]; then
	pass "build-p1-image.sh is executable"
else
	fail "build-p1-image.sh is not executable"
fi

b="$(cat "${builder}" 2>/dev/null || true)"

# The section 16 firmware manifest is the authority for what the rootfs must
# carry (docs/standalone-boot.md section 3.2); each item is pinned, not
# copied on trust.
assert_contains "rtw88 firmware comes via the pinned lock" "${b}" \
	"mainline/phase2/firmware.lock"
assert_contains "the regulatory db is sha256-pinned" "${b}" \
	"REGDB_SHA256=2fb33ca0074db573e05ef7dd50bb45b63c0ff98b7e852e1105ebad536fae8e6b"
# Round 11a: epdc.fw is not staged, not pinned, and not in the image. It is
# E Ink's per-panel waveform, this project may not hand it out (DEVIATIONS 316
# and 321), and the device reads its own off the raw slot at sector 14336 at
# boot. The pin that used to be here would now be a pin on an input this build
# must refuse, so its absence is asserted instead.
assert_not_contains "the waveform md5 pin is gone with the waveform" "${b}" \
	"EPDC_FW_MD5="
assert_contains "and the build refuses a staging tree that still holds one" \
	"${b}" "is in the staging tree"
assert_contains "the helper that replaces it is required in the overlay" "${b}" \
	"mainline/rootfs is missing usr/sbin/libra2-waveform"
assert_contains "and so are the constants it decodes the slot with" "${b}" \
	"mainline/rootfs is missing etc/libra2-linux/waveform.conf"
# shellcheck disable=SC2016  # the needle IS literal script text
assert_contains "the stock-kernel graft is cleared before the mainline one lands" \
	"${b}" 'rm -rf "${staging}/lib/modules" "${staging}/drivers"'
assert_contains "depmod runs, or busybox modprobe finds nothing at boot" \
	"${b}" "depmod -a -b"
assert_contains "the display stack is checked into the module tree" "${b}" \
	"mxc_epdc_drm.ko"
# And the frontlight driver with it. S20 modprobes aw99703 by name at boot;
# a module tree without it turns that into a logged miss and a dark panel on
# every boot, which is precisely the round 6c fault - correct device tree,
# driver never loaded - and the build is where it can still be caught.
assert_contains "and so is the frontlight driver" "${b}" \
	"aw99703.ko"
# shellcheck disable=SC2016  # the needle IS literal script text
assert_contains "the image reuses the round-1 ext4 recipe" "${b}" \
	'-O "${ROOTFS_EXT4_FEATURES}"'
assert_contains "nothing here flashes" "${b}" "NOT FLASHED"

heading "the mainline overlay: display up at boot, and the device sleeps"

disp="${REPO}/mainline/rootfs/etc/init.d/S20libra2-display"
power="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S45libra2-power"
assert_file "S20libra2-display exists" "${disp}"
assert_file "the real S45libra2-power exists in the rootfs overlay" "${power}"
# Round 14f. The overlay must not carry an S45 of its own any more: the only
# reason to lay one over the rootfs copy is to stop it, which is the stub
# item 172 put there and item 376 took away.
assert_refuses "the mainline overlay no longer shadows S45libra2-power" \
	test -e "${REPO}/mainline/rootfs/etc/init.d/S45libra2-power"

d="$(cat "${disp}" 2>/dev/null || true)"
# The field-proven load line (sections 17 and 22-25 of
# docs/kernel-boot-experiments.md): fp9931 before the EPDC, external
# working buffer.
assert_contains "fp9931 loads first" "${d}" "modprobe fp9931"
assert_contains "the EPDC loads with the proven parameters" "${d}" \
	"set -- wb_mode=external"
# DEVIATIONS 331: the rail hold is the product's number, set here and not
# in the patch, so a rebase of 0025 cannot lose it.
assert_contains "and the rails are held for 300 ms after an update" "${d}" \
	"pwrdown_delay_ms=300"
assert_contains "and it is the external working buffer that loads" "${d}" \
	"modprobe mxc_epdc_drm"
# DEVIATIONS 403: the two PXP gates are the product's policy too, set here
# so the patches keep shipping them off and a rebase cannot lose the ruling.
# shellcheck disable=SC2016  # the needles ARE literal source text
assert_contains "the conversion runs on the PXP by default" "${d}" 'pxp_convert=${PXP_CONVERT}'
# shellcheck disable=SC2016  # the needles ARE literal source text
assert_contains "and so does the working-buffer build" "${d}" 'pxp_wfe=${PXP_WFE}'
# shellcheck disable=SC2016  # the needles ARE literal source text
assert_contains "both default to on" "${d}" 'PXP_CONVERT="${PXP_CONVERT:-1}"'
# shellcheck disable=SC2016  # the needles ARE literal source text
assert_contains "both default to on, the second" "${d}" 'PXP_WFE="${PXP_WFE:-1}"'
assert_contains "and display.conf can turn either off for an A/B leg" "${d}" 'PXP_CONVERT/PXP_WFE must be 0 or 1'
# Round 6a-2 un-pinned the waveform mode. The pin's stated reason was
# that AUTOWV is unproven here (section 19), but external mode resolves
# AUTO in software and never reaches the AUTOWV classifier, so the pin
# had been guarding nothing since round 4, while still overriding the
# content-derived DU/GC16 choice that is the only way ioctl-less clients
# (the launcher, fbink) get a shorter waveform. Default must be unpinned.
assert_contains "the waveform mode is unpinned by default" "${d}" \
	'FORCE_WV_MODE=""'
# Still an A/B handle, and still only the two section-proven modes.
assert_contains "a display.conf override can still pin it" "${d}" \
	"display.conf"
assert_contains "only DU and GC16 may be pinned" "${d}" "1 | 2)"

# And the image builder's OWN guards on S20 must still match the S20 that
# ships. build-p1-image.sh re-asserts this script's shape at assembly time
# and dies if it drifts, which is right, but it means editing S20 without
# editing the builder turns into a FAILED MAC BUILD, twenty minutes and a
# cross-machine round trip away from the person who made the change. That
# is exactly what happened when round 6a-2 un-pinned the waveform: three
# places encoded the old pin, two were updated, and the third was found by
# the build dying. This closes that loop on the bench.
#
# The patterns are EXTRACTED from the builder rather than restated, so a
# guard added there is checked here without anyone remembering to.
builder="${REPO}/scripts/in-container/build-p1-image.sh"
if [ ! -f "${builder}" ]; then
	fail "scripts/in-container/build-p1-image.sh is missing"
else
	guard_count=0
	guard_bad=0
	while IFS= read -r line; do
		# grep -q 'PATTERN' "${staging}/.../S20libra2-display" ||
		flag="${line%%\'*}"		# "grep -q " or "grep -qF "
		rest="${line#*\'}"
		pat="${rest%%\'*}"
		[ -n "${pat}" ] || continue
		guard_count=$((guard_count + 1))
		case "${flag}" in
		*-qF*) match=grep_fixed ;;
		*) match=grep_bre ;;
		esac
		if [ "${match}" = grep_fixed ]; then
			grep -qF -- "${pat}" "${disp}" || {
				fail "build-p1-image.sh guards S20 for the fixed string '${pat}', which S20libra2-display no longer contains"
				guard_bad=$((guard_bad + 1))
			}
		else
			grep -q -- "${pat}" "${disp}" || {
				fail "build-p1-image.sh guards S20 for the pattern '${pat}', which S20libra2-display no longer matches"
				guard_bad=$((guard_bad + 1))
			}
		fi
	done < <(grep "grep -qF\? '" "${builder}" | grep 'S20libra2-display')

	if [ "${guard_count}" -eq 0 ]; then
		fail "no S20 guards found in build-p1-image.sh: the extraction broke, and drift would now go unnoticed"
	elif [ "${guard_bad}" -eq 0 ]; then
		pass "all ${guard_count} of build-p1-image.sh's S20 guards match the shipped S20libra2-display"
	fi
fi
assert_contains "and the frontlight driver loads too, or the panel is dark" \
	"${d}" "modprobe aw99703"
# Three modules, one order, asserted as a sequence rather than as three
# independent presence checks: the header's whole argument is about ORDER,
# and three greps that each pass would not notice them being rearranged.
#
# fp9931 before the EPDC is section 17 (the EPDC probe hard-fails without the
# fp9931's thermal zone). aw99703 last is the round 6c-2 choice: it depends on
# neither of them - modules.dep gives aw99703.ko an empty dependency list, and
# I2C, the i.MX controller, the backlight class and the fixed regulator are all
# BUILTIN, which is why the bench found 0-0036 and 1-0036 already waiting with
# only four modules loaded - so last is what keeps a proven sequence unchanged
# rather than what the dependencies force.
frag_order="$(grep -n "modprobe fp9931\|modprobe mxc_epdc_drm\|modprobe aw99703" "${disp}" |
	head -3 | sed -n 's/^[0-9]*:.*modprobe \([a-z0-9_]*\).*/\1/p' | tr '\n' ' ')"
assert_eq "and in that order" "fp9931 mxc_epdc_drm aw99703 " "${frag_order}"
# The S99 banner this wait was written for was retired in round 6c. The wait
# survives it, because what needs /dev/fb0 now is the launcher.
assert_contains "it waits for /dev/fb0 (bounded) so the launcher can render" "${d}" \
	"/dev/fb0"
assert_not_contains "no unbounded wait: every loop is counted" "${d}" \
	"while true"

p="$(cat "${power}" 2>/dev/null || true)"
assert_not_contains "S45 is not a stub any more" "${p}" "NEUTERED"
assert_contains "it starts the daemon" "${p}" "DAEMON=/usr/sbin/libra2-powerd"
# The fix round 14f had to make before this script could ship. layout.conf's
# POWER_INPUT_DEVICES is event0/event3/event4, MEASURED ON STOCK 4.1.15. Under
# mainline event0 is gpio-keys, event1 is the power key and event2 is the
# touchscreen (docs/display-perf/round7k-pt-flown-b199/koreader.log:51-60), and
# a different mainline boot put gpio-keys on event3 and the power key on
# event8. The stock list would have watched two HID interfaces of the touch
# controller, seen neither the power key nor a tap, and slept the device in
# front of a reader. Every other consumer in this system finds its nodes by
# capability (DEVIATIONS 175); this was the last one reading numbers.
# shellcheck disable=SC2016  # the needle IS literal script text
assert_contains "it finds its input nodes by capability, not by number" "${p}" \
	'"${FINDER}" find "${what}"'
assert_contains "and looks for all three kinds" "${p}" \
	"for what in touch pagekeys powerkey"
assert_contains "and refuses to start a daemon that would watch nothing" "${p}" \
	"has NOT been started"
# The build stages this exact file rather than trusting out/rootfs.tar, for the
# reason the release string is rewritten from VERSION: Buildroot bakes the tar
# separately and much more slowly than the tree changes, so a tar made before
# the capability scan was written would still carry the version that reads
# stock node numbers, and nothing downstream would say so.
assert_contains "the p1 build re-stages the real S45 from the repo" "${b}" \
	"rootfs-overlay/etc/init.d/S45libra2-power"
assert_contains "and refuses a stub that arrives by any other route" "${b}" \
	"is the neutered stub again"
assert_contains "and checks the paths that script hands the daemon" "${b}" \
	"usr/sbin/libra2-powerd usr/sbin/pm sbin/poweroff"

# S00libra2-logs is NOT overridden: on a no-cable boot the FAT partition is
# the only forensics channel there is (DEVIATIONS item 172).
if [ -e "${REPO}/mainline/rootfs/etc/init.d/S00libra2-logs" ]; then
	fail "mainline/rootfs overrides S00libra2-logs: the standalone boot needs the FAT evidence path live"
else
	pass "S00libra2-logs stays the round-1 original (FAT logging live)"
fi

heading "round 6c-2: the frontlight is loaded at boot, and lit when it arrives"

# THE BUG THIS LOCKS DOWN. e0b5dbc made the device tree correct - all five
# AW99703 properties, both channels binding, clean FLAGS, a panel the owner
# watched light - and the frontlight was still dead on every single boot,
# because no script anywhere loaded the driver. /sys/class/backlight was
# empty, /proc/modules held four modules and none of them was aw99703, and
# the .ko sat unloaded in /lib/modules. A fix that is real on the bench and
# absent at boot is the worst kind: it looks done.
#
# So these assertions are about the LOAD and the LEVEL, not about the device
# tree, which tests/57-mainline-dts.sh already owns.

# 1. It is loaded at all. Asserted above in the load-line block alongside the
#    other two modules, in order, because order is the argument this file
#    makes about all three.

# 2. It is loaded unconditionally.
#
#    start_display returns early in two places: when /dev/fb0 already exists
#    and when the EPDC refuses to load. Neither of those says anything about
#    whether the frontlight is loaded, so the frontlight load may not sit
#    behind either. Reading the call sequence out of start()'s own body is
#    what proves that: a call nested inside an if would be indented deeper
#    than one tab and would not match, so this checks structure and not just
#    presence.
start_body="$(sed -n '/^start() {$/,/^}$/p' "${disp}")"
call_order="$(printf '%s\n' "${start_body}" |
	awk '/^\tstart_(display|frontlight)$/ { sub(/^\t/, ""); printf "%s ", $0 }')"
assert_eq "start() runs the display then the frontlight, both at the top level" \
	"start_display start_frontlight " "${call_order}"

# 3. Failure is honest, and never fatal.
#
#    House rule for every init script here: a device that boots without a
#    frontlight is far better than one that does not boot. So each failure
#    path in the frontlight function says what happened through say() and
#    returns success. Extract the function and hold it to that.
fl_body="$(sed -n '/^start_frontlight() {$/,/^}$/p' "${disp}")"
if [ -z "${fl_body}" ]; then
	fail "S20libra2-display has no start_frontlight function to check"
else
	assert_not_contains "nothing in the frontlight path exits the boot" \
		"${fl_body}" "exit "
	bad_returns="$(printf '%s\n' "${fl_body}" | grep -cE '^[[:space:]]*return [1-9]' || true)"
	assert_eq "every return out of it is a success return" "0" "${bad_returns}"
	# Each of the five ways it can fail names itself. Checked one at a
	# time rather than by counting say() calls, because the point is that
	# the reader with a wrong-looking panel and a serial log can tell
	# WHICH. The fifth arrived with round 6c-3: the warm channel is now
	# written too, so it is a channel that can refuse.
	assert_contains "a missing modprobe is logged" "${fl_body}" \
		'say "no modprobe - booting with the frontlight dark"'
	assert_contains "a module that will not load is logged" "${fl_body}" \
		"aw99703 would not load"
	assert_contains "a module that loads but binds nothing is logged" "${fl_body}" \
		"did not register after"
	assert_contains "a brightness write that fails is logged" "${fl_body}" \
		"could not write"
	assert_contains "and a warm write that fails says what the reader will see" \
		"${fl_body}" "the warm channel keeps whatever the driver left there"
	# And the bounded wait, the same house rule as FB_WAIT_SECONDS. The
	# i2c clients exist before this script runs, so both channels are
	# normally registered by the time the load returns; the bound is for
	# the deferred-probe case.
	assert_contains "the wait for the channel is bounded and counted" \
		"${fl_body}" 'FRONTLIGHT_WAIT_SECONDS'
fi

# 4. The level it comes up at.
#
#    The launcher does not impose a default: adopt_frontlight in main.rs
#    reads the live channel state back as the INVERSE of the warm/cool mix,
#    so whatever the hardware holds becomes the sliders and app.slint's
#    declared defaults are never consulted. Loading the module and writing no
#    level therefore hands the reader the driver's power-on state, which is
#    why the level is asserted here and not treated as cosmetic.
assert_contains "a boot brightness is written, or the power-on level is what the reader gets" \
	"${d}" "FRONTLIGHT_BOOT_DEFAULT=200"
# 200 raw is the one level anyone has watched this panel hold: the OVP sweep
# in DEVIATIONS 223 and the FL1 node's own "FLAGS clean on both" verification
# were both taken there. Raw and not a percentage, because rescaling a
# measured number onto a maximum nobody has re-measured makes it a different
# number - so the clamp to max_brightness is what keeps it in range.
assert_contains "and it is clamped to the channel's own max_brightness" "${d}" \
	"max_brightness"
assert_contains "loudly, rather than silently" "${d}" "clamping to"
# The boot level goes on the cool channel. Warmth is a colour choice and 0.0
# is the only one this project can defend: FL2 is the cool half by eye with
# the owner in the room (DEVIATIONS 223), and the launcher reads warmth back
# as warm/(warm+cool), so warm at 0 returns exactly 0.0 warm. A 50/50 mix
# would look considered and be invented.
assert_contains "written to the cool channel" "${d}" "FRONTLIGHT_COOL=1-0036"
# The channel names are a hardware fact shared between a shell script and a
# Rust binary, with nothing but this test between them. sysfs.rs is the
# authority; S20 must agree with it, or the boot level lands on the warm
# channel and the panel comes up the wrong colour with nothing to say so.
sysfs_rs="${REPO}/mainline/src/libra2-launcher2/libra2-ui/src/sysfs.rs"
if [ ! -f "${sysfs_rs}" ]; then
	fail "the launcher's sysfs.rs is missing, so the channel names cannot be cross-checked"
else
	for pair in WARM COOL; do
		rs_name="$(sed -n "s/^pub const FRONTLIGHT_${pair}: &str = \"\\(.*\\)\";\$/\\1/p" "${sysfs_rs}" | head -1)"
		sh_name="$(sed -n "s/^FRONTLIGHT_${pair}=\\(.*\\)\$/\\1/p" "${disp}" | head -1)"
		if [ -z "${rs_name}" ]; then
			fail "sysfs.rs no longer declares FRONTLIGHT_${pair}"
		else
			assert_eq "S20 and sysfs.rs agree on the ${pair} channel" \
				"${rs_name}" "${sh_name}"
		fi
	done
fi
# The warm channel is driven to 0 on purpose, and that is only coherent if
# the launcher's own warmth default is 0.0 too - otherwise the slider and the
# hardware disagree the moment the launcher draws.
app_slint="${REPO}/mainline/src/libra2-launcher2/libra2-ui/ui/app.slint"
if [ ! -f "${app_slint}" ]; then
	fail "app.slint is missing, so the warmth default cannot be cross-checked"
else
	assert_contains "app.slint's warmth default is 0.0, which warm-at-0 matches" \
		"$(cat "${app_slint}")" "property <float> warmth: 0.0"
fi

# 5. BOTH channels are written, and the warm one goes first. Round 6c-3.
#
#    THE BUG. Round 6c-2 wrote the cool channel only, on the stated ground
#    that "the driver registers both channels at brightness 0". The device
#    says otherwise. A fresh 0.6.1-round6c boot read 0-0036 (warm) at 2047 of
#    2047 and 1-0036 (cool) at 200, so the panel came up at full warm plus a
#    little cool - far brighter and far more orange than intended - and it
#    put the launcher out of range: sysfs.rs reads the pair back as
#    total = (warm + cool) / max and warmth = warm / (warm + cool), which is
#    2247 of 2047 at 91% warmth. The sliders opened pinned near the top and
#    almost fully warm, and the reader's first drag made the light jump.
#
#    THE RULE. A channel this script does not write is a channel whose value
#    it does not know. Power-on state belongs to the driver. So both channels
#    are written every boot, warm to 0 and cool to the level, and a 0 that is
#    written is a fact where a 0 that is assumed is a guess.
#
#    Asserted as a SEQUENCE of writes named by channel rather than as two
#    presence checks, for the same reason the modprobe order above is: two
#    greps that each pass would not notice the pair being swapped, and
#    swapping them is the actual hazard. A regression to cool-only produces
#    "COOL " here and a swap produces "COOL WARM ", and neither is the
#    expected string.
#
#    Named by channel and not by variable: the two shell variables holding
#    the sysfs directories are mapped back to WARM and COOL through their own
#    assignments, so renaming one stays a refactor while writing the wrong
#    one stays a failure.
bl_vars="$(printf '%s\n' "${fl_body}" |
	sed -En 's#^[[:space:]]*([A-Za-z_][A-Za-z0-9_]*)="/sys/class/backlight/[$][{]FRONTLIGHT_(WARM|COOL)[}]"$#\1 \2#p')"
write_order="$(printf '%s\n' "${fl_body}" |
	sed -En 's#.*>[[:space:]]*"[$][{]([A-Za-z_][A-Za-z0-9_]*)[}]/brightness".*#\1#p' |
	while IFS= read -r v; do
		printf '%s\n' "${bl_vars}" | awk -v v="${v}" '$1 == v { print $2 }'
	done | tr '\n' ' ')"
# WHY WARM FIRST. sysfs.rs writes the channel that is going DOWN first, so
# that raising one before lowering the other never leaves old-plus-new on the
# shared reg_bl rail for the length of a write. Coming from an unknown warm
# value the same reasoning picks warm: its target is 0, the floor, so it is
# the one channel that provably cannot be rising, while cool's 200 may sit
# either side of whatever cool holds. Cool-then-warm is exactly the
# measurement above, cool driven to 200 while warm still sits at 2047.
assert_eq "both channels are written, warm first" "WARM COOL " "${write_order}"
# And warm is written to 0, not to a level. Read the token the write actually
# sends rather than trusting the say() line next to it, because a say() line
# is a claim and the redirect is the fact.
warm_var="$(printf '%s\n' "${bl_vars}" | awk '$2 == "WARM" { print $1 }' | head -1)"
if [ -z "${warm_var}" ]; then
	fail "start_frontlight never resolves the warm channel's sysfs directory, so it cannot be writing it"
else
	warm_value="$(printf '%s\n' "${fl_body}" |
		sed -En "s#.*[[:space:]]([^[:space:]]+)[[:space:]]*>[[:space:]]*\"[\$][{]${warm_var}[}]/brightness\".*#\1#p" |
		head -1)"
	assert_eq "and the value it sends to warm is 0" "0" "${warm_value}"
fi
# The header may not leave round 6c-2's claim standing. It quotes it on
# purpose - naming what was wrong is what stops it being reinstated - but
# only alongside the correction.
assert_contains "S20 still quotes the old both-channels-at-0 claim" \
	"${d}" "registers both channels at brightness 0"
assert_contains "and says plainly that this hardware disproves it" \
	"${d}" "That claim is false on"
# And it carries the rule and the measurement that produced it, so the next
# reader has the evidence and not just the instruction.
assert_contains "it states the rule about unwritten channels" "${d}" \
	"A CHANNEL THIS SCRIPT DOES NOT WRITE IS"
assert_contains "and records what the dev unit actually read" "${d}" \
	"brightness 2047, max 2047"
# An override handle, on the file that already carries one, and validated the
# same way FORCE_WV_MODE is: a bad value logs and falls back rather than
# reaching the hardware.
assert_contains "the level is overridable from display.conf" "${d}" \
	"FRONTLIGHT_BOOT_LEVEL"
assert_contains "and a non-numeric override falls back rather than reaching sysfs" \
	"${d}" "is not a whole number"
# The channel names must NOT be overridable: they are hardware facts, so they
# are assigned after display.conf is sourced rather than before it.
conf_line="$(grep -n '\. /etc/libra2-linux/display.conf' "${disp}" | head -1 | cut -d: -f1)"
cool_line="$(grep -n '^FRONTLIGHT_COOL=' "${disp}" | head -1 | cut -d: -f1)"
if [ -n "${conf_line}" ] && [ -n "${cool_line}" ] && [ "${cool_line}" -gt "${conf_line}" ]; then
	pass "the channel names are set after display.conf, so no override can move them"
else
	fail "FRONTLIGHT_COOL is set before display.conf is sourced - an override could point the boot level at the warm channel"
fi

heading "round 5c-1: the version can no longer go stale"

# Section 30's acceptance photo read "0.4.0-round2c" - the release file
# rode in from a rootfs.tar built rounds earlier. The fix: VERSION stays
# the single source of truth and the p1 build re-reads it every run.
version_file="${REPO}/VERSION"
assert_file "the repo VERSION file exists" "${version_file}"
version="$(tr -d '\n' <"${version_file}" 2>/dev/null || true)"
if [ -n "${version}" ]; then
	pass "VERSION is non-empty (${version})"
else
	fail "VERSION is empty"
fi
assert_ne "VERSION is no longer the round-2c string section 30 flagged" \
	"0.4.0-round2c" "${version}"

# Round 7g: the image carries a build number that only goes up, and the
# commit it was built from. The floor is the count on the day this landed.
if [ "${version}" = "0.6.1-round6c" ]; then
	fail "VERSION was not bumped for round 7 (still ${version})"
else
	pass "VERSION moved past round 6c (${version})"
fi
p1_img_7g="${OUT}/p1-mainline.ext4"
if [ -f "${p1_img_7g}" ] && command -v debugfs >/dev/null 2>&1; then
	rel="$(debugfs -R "cat /etc/libra2-linux-release" "${p1_img_7g}" 2>/dev/null)"
	bn="$(printf '%s\n' "${rel}" | sed -n 's/^LIBRA2_LINUX_BUILD_NUMBER="\([0-9]*\)"$/\1/p')"
	cm="$(printf '%s\n' "${rel}" | sed -n 's/^LIBRA2_LINUX_COMMIT="\(.*\)"$/\1/p')"
	if [ -n "${bn}" ] && [ "${bn}" -ge 152 ] 2>/dev/null; then
		pass "the image carries a build number at or above the round-7g floor (${bn})"
	else
		fail "the image has no usable LIBRA2_LINUX_BUILD_NUMBER (got '${bn}')"
	fi
	case "${cm}" in
	[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]*) pass "the image names the commit it was built from (${cm})" ;;
	*) fail "the image does not name its commit (got '${cm}')" ;;
	esac
fi
heading "round 7i: the OTHER identity file, and the fastfetch pair"

# /usr/lib/os-release is what everything but this project's own launcher reads,
# and out/rootfs.tar carries Buildroot's version of it: NAME=Buildroot,
# ID=buildroot. fastfetch arrived in round 7i and reads exactly that file, so
# the p1 build rewrites it beside the release file, from the same VERSION and
# the same build number, with the product name taken from the tree's one
# os-name file.
p1_src="$(cat "${builder}" 2>/dev/null || true)"
assert_contains "the p1 builder writes os-release" "${p1_src}" \
	"scripts/in-container/write-os-release.sh"
# shellcheck disable=SC2016  # the needle IS literal script text
assert_contains "with the build number it was handed" "${p1_src}" \
	'"${version}" "${P1_BUILD_NUMBER}"'
assert_contains "and refuses to continue if the rewrite did not take" "${p1_src}" \
	"does not carry build \${P1_BUILD_NUMBER} after the rewrite"
assert_contains "the LIBRA2_LINUX_ fields are still written too" "${p1_src}" \
	"LIBRA2_LINUX_BUILD_NUMBER="
assert_contains "the fastfetch config is staged from the tree" "${p1_src}" \
	"etc/fastfetch/config.jsonc"
assert_contains "and the logo regenerated from the mark" "${p1_src}" \
	"tools/gen-fastfetch-logo.py"
assert_contains "and the build stops if the rootfs has no fastfetch in it" "${p1_src}" \
	"the rootfs has no /usr/bin/fastfetch"

# shellcheck disable=SC2016  # the needles ARE literal script text
assert_contains "the builder re-reads VERSION on every p1 build" "${b}" \
	'version="$(tr -d '"'"'\n'"'"' <"${repo}/VERSION")"'
assert_contains "and rewrites the release file with it" "${b}" \
	"LIBRA2_LINUX_VERSION=\\\"\${version}\\\""

heading "the launcher is system, boot ends in it, and v1 is gone"

appsync="${REPO}/mainline/rootfs/usr/bin/libra2-appsync"
powerkey="${REPO}/mainline/rootfs/etc/init.d/S46libra2-powerkey"
helper_src="${REPO}/mainline/src/libra2-input/libra2-input.c"
assert_file "libra2-appsync exists in the overlay" "${appsync}"
assert_file "S46libra2-powerkey exists (the power key finally does something)" "${powerkey}"
assert_file "the input helper source is in-tree" "${helper_src}"
for f in "${appsync}" "${powerkey}"; do
	if [ -x "${f}" ]; then
		pass "executable: ${f#"${REPO}"/}"
	else
		fail "not executable: ${f#"${REPO}"/}"
	fi
done

# The v1 shell launcher is DELETED from the tree, not merely dropped from the
# image. Round 6b stopped shipping it and round 7f removed it, because it drew
# through fbink from end to end and was the second of the three callers that
# round went after. Asserted so that a copy cannot quietly reappear as a
# "fallback" - a fallback that renders sideways is not one.
assert_refuses "the retired v1 shell launcher is gone from the overlay" \
	test -e "${REPO}/mainline/rootfs/usr/bin/libra2-launcher"

assert_contains "the builder appends the inittab respawn entry" "${b}" \
	"::respawn:/usr/sbin/libra2-session"
# And the entry it replaced is deleted rather than left beside it: two respawn
# entries would be two launchers fighting over one panel, and the direct one
# is the entry whose output has nowhere to go.
assert_contains "and takes the direct launcher entry out first" "${b}" \
	"|::respawn:/usr/bin/libra2-launcher2"
assert_contains "and refuses an image that still respawns the launcher directly" \
	"${b}" "inittab still respawns the launcher directly"
assert_contains "the builder cross-compiles the input helper" "${b}" \
	"libra2-input.c"
assert_contains "the power key watcher runs a clean poweroff" \
	"$(cat "${powerkey}" 2>/dev/null || true)" "poweroff"

# ---------------------------------------------------------------------------
heading "round 22: the launcher's log lives on the card"
# ---------------------------------------------------------------------------
#
# init gives a respawn entry the console for both its streams, and this device
# has no console, so everything the launcher said went nowhere. The wrapper is
# what the dev unit ran by hand on every bench session, shipped.
#
# These assertions drive the REAL script against a scratch directory standing
# in for the device, the way tests/49-koreader-state.sh drives the KOReader
# wrapper: a stub launcher writes one line to each stream and exits, so the
# whole path runs without a panel and without a card.

session="${REPO}/mainline/rootfs/usr/sbin/libra2-session"
assert_file "the session wrapper is in the overlay" "${session}"
if [ -x "${session}" ]; then
	pass "executable: mainline/rootfs/usr/sbin/libra2-session"
else
	fail "not executable: ${session}"
fi

# run_session ROOT MOUNTED -> prints what the wrapper wrote to ITS OWN stdout
#
# ROOT/onboard is p3 and ROOT/bin/launcher is the launcher. MOUNTED says
# whether the synthetic /proc/mounts claims p3 is up.
run_session() {
	sroot="$1"
	smounted="$2"
	mkdir -p "${sroot}/onboard" "${sroot}/bin"
	cat >"${sroot}/bin/launcher" <<-'STUB'
		#!/bin/sh
		echo "libra2-launcher2: a line on stdout"
		echo "libra2-launcher2: a line on stderr" >&2
		exit 0
	STUB
	chmod 0755 "${sroot}/bin/launcher"
	cat >"${sroot}/layout.conf" <<-EOF
		LOG_MOUNTPOINT=${sroot}/onboard
		LOG_SUBDIR=libra2-linux
	EOF
	if [ "${smounted}" = "mounted" ]; then
		printf '/dev/mmcblk0p3 %s vfat rw 0 0\n' "${sroot}/onboard" \
			>"${sroot}/mounts"
	else
		printf 'proc /proc proc rw 0 0\n' >"${sroot}/mounts"
	fi
	LIBRA2_LAYOUT="${sroot}/layout.conf" \
		LIBRA2_SESSION_PROC_MOUNTS="${sroot}/mounts" \
		LIBRA2_LAUNCHER="${sroot}/bin/launcher" \
		sh "${session}" 2>&1
}

SROOT1="$(mktemp -d)"
console1="$(run_session "${SROOT1}" mounted)"
slog="${SROOT1}/onboard/libra2-linux/log/launcher.log"
if [ -f "${slog}" ]; then
	pass "with the card mounted the launcher's log is beside the other logs"
else
	fail "no ${slog}: the launcher still talks to a console that is not there"
fi
logged="$(cat "${slog}" 2>/dev/null || true)"
assert_contains "and stdout is in it" "${logged}" "a line on stdout"
assert_contains "and stderr is in it, in the same file" "${logged}" "a line on stderr"
assert_contains "with a line saying which launcher started and when" \
	"${logged}" "launcher started at"
assert_contains "and the console says where the log went" "${console1}" "launcher.log"
# The whole point of the redirect: what the launcher said is NOT on the
# stream init handed the wrapper.
assert_not_contains "and the launcher's own output is not on the console" \
	"${console1}" "a line on stdout"

SROOT2="$(mktemp -d)"
console2="$(run_session "${SROOT2}" unmounted)"
assert_contains "with no card the launcher is started anyway" \
	"${console2}" "a line on stdout"
assert_contains "and says why its output is going nowhere else" \
	"${console2}" "is not mounted"
if [ -e "${SROOT2}/onboard/libra2-linux/log/launcher.log" ]; then
	fail "it wrote a log onto an unmounted mount point, which is p1 pretending to be the card"
else
	pass "and nothing was written to the unmounted mount point"
fi

# A megabyte is the bound, and a file that reaches it is MOVED rather than
# truncated: the lines that explain a crash are still there after the respawn.
SROOT3="$(mktemp -d)"
mkdir -p "${SROOT3}/onboard/libra2-linux/log"
big="${SROOT3}/onboard/libra2-linux/log/launcher.log"
yes "libra2-launcher2: an ordinary line" | head -c 1048576 >"${big}"
printf '\nthe last thing the old launcher said\n' >>"${big}"
run_session "${SROOT3}" mounted >/dev/null
if [ -f "${big}.1" ]; then
	pass "a launcher.log at the bound is set aside as launcher.log.1"
else
	fail "launcher.log grew past a megabyte and nothing was set aside"
fi
assert_contains "with what it had in it kept" \
	"$(cat "${big}.1" 2>/dev/null || true)" "the last thing the old launcher said"
assert_contains "and the fresh log is the new session's" \
	"$(cat "${big}" 2>/dev/null || true)" "a line on stdout"
rm -rf "${SROOT1}" "${SROOT2}" "${SROOT3}"

heading "the app contract, held against every system app there is"

# This used to be "the app contract's first citizen" and it checked exactly
# one app, the txt reader, by name. The txt reader is gone, so the section is
# written the way it should always have been: the contract is asserted over
# whatever mainline/apps holds, so a second app cannot arrive untested and the
# last one cannot leave the checks behind with it.
#
# Today that loop runs three times, and that is the point of the count
# assertion underneath it: three apps are the shipping configuration, and the
# number is stated here rather than implied.
apps_src="${REPO}/mainline/apps"
if [ -d "${apps_src}" ]; then
	pass "the system apps live in mainline/apps"
else
	fail "no such directory: ${apps_src}"
fi
sys_apps=0
for app in "${apps_src}"/*/; do
	[ -d "${app}" ] || continue
	app="${app%/}"
	base="$(basename "${app}")"
	sys_apps=$((sys_apps + 1))
	conf="${app}/app.conf"
	assert_file "${base} ships an app.conf" "${conf}"
	app_name="$(sed -n 's/^name=//p' "${conf}" 2>/dev/null | head -1)"
	app_exec="$(sed -n 's/^exec=//p' "${conf}" 2>/dev/null | head -1)"
	if [ -n "${app_name}" ]; then
		pass "${base}: app.conf names the app (${app_name})"
	else
		fail "${base}: app.conf has no name="
	fi
	if [ -n "${app_exec}" ] && [ -f "${app}/${app_exec}" ]; then
		pass "${base}: app.conf's exec exists (${app_exec})"
	else
		fail "${base}: app.conf exec is missing or does not exist: '${app_exec}'"
	fi
	if [ -x "${app}/${app_exec}" ]; then
		pass "${base}: and it is executable"
	else
		fail "${base}: exec ${app_exec} is not executable"
	fi
	r="$(cat "${app}/${app_exec}" 2>/dev/null || true)"
	# THE BOOKS DIRECTORY IS ASKED OF THE APPS THAT OPEN BOOKS, and which
	# those are is app.conf's own answer rather than a list here: an app
	# with an opens= line is handed a file by My Library and has to look
	# for it where the contract puts books. Files, round 26, has no opens=
	# line on purpose (a file manager that opened books would be a second
	# reader), and it is about the card rather than about one folder on it,
	# so LIBRA2_BOOKS_DIR would be a variable it had no use for.
	if grep -q '^opens=' "${conf}" 2>/dev/null; then
		assert_contains "${base}: honours the contract's books dir" \
			"${r}" "LIBRA2_BOOKS_DIR"
	else
		pass "${base}: claims no format, so it is handed no book and needs no books dir"
	fi
	if printf '%s\n' "${r}" | grep -Eq 'LIBRA2_(STATE|DATA)_DIR'; then
		pass "${base}: uses a persistent app directory"
	else
		assert_contains "${base}: inherits state from the launcher" \
			"$(cat "${REPO}/mainline/src/libra2-launcher2/libra2-launcher/src/lib.rs")" \
			'.env("LIBRA2_STATE_DIR", &self.state)'
	fi
done
# Keep the complete shipped app set explicit so additions and removals are reviewed.
assert_eq "seventeen apps ship from mainline/apps" "17" "${sys_apps}"
for expected in koreader reader files calculator chess sudoku 2048 notes blocks fiveletters stats cloud listen localsend minesweeper pomodoro solitaire; do
	if [ -d "${apps_src}/${expected}" ]; then
		pass "and one of them is ${expected}"
	else
		fail "mainline/apps/${expected} is not there"
	fi
done

# The txt reader is REMOVED, not hidden. Asserting its absence is the only
# thing that keeps it removed: a tile can be taken off a screen by one line in
# one file, and the app directory would sit in the tree being bundled by the
# generic loop above for as long as nobody looked.
if [ -e "${apps_src}/txt-reader" ]; then
	fail "mainline/apps/txt-reader is back - the text reader was removed, and the app loop above would bundle it again"
else
	pass "the text reader is gone from mainline/apps"
fi
assert_contains "the builder bundles mainline/apps into /apps" "${b}" \
	"mainline/apps"
assert_contains "and refuses an app that breaks the contract" "${b}" \
	"has no app.conf"
# An image with no apps in it at all is a home screen with nothing on it, and
# the builder must stop there rather than produce one. Every one of the three
# is present-or-skipped on its own terms, so that is a state the build can
# reach: no payload cache, no reader binary and no files binary.
assert_contains "and refuses to build an image with no apps in it" "${b}" \
	"no apps bundled from"

heading "the launcher's own screens, and the state behind them"

l2="${REPO}/mainline/src/libra2-launcher2"
theme="$(cat "${l2}/libra2-ui/ui/theme.slint" 2>/dev/null || true)"
chrome="$(cat "${l2}/libra2-ui/ui/chrome.slint" 2>/dev/null || true)"
screens="$(cat "${l2}/libra2-ui/ui/screens.slint" 2>/dev/null || true)"
appui="$(cat "${l2}/libra2-ui/ui/app.slint" 2>/dev/null || true)"
libraryui="$(cat "${l2}/libra2-ui/ui/library.slint" 2>/dev/null || true)"
prefs_rs="$(cat "${l2}/libra2-ui/src/prefs.rs" 2>/dev/null || true)"
files_rs="$(cat "${l2}/libra2-ui/src/files.rs" 2>/dev/null || true)"
apps_rs="$(cat "${l2}/libra2-ui/src/apps.rs" 2>/dev/null || true)"
input_rs="$(cat "${l2}/inkhub-platform-linux/src/input.rs" 2>/dev/null || true)"
main_rs="$(cat "${l2}/libra2-launcher/src/lib.rs" 2>/dev/null || true)"
preview_rs="$(cat "${l2}/libra2-preview/src/main.rs" 2>/dev/null || true)"

# FOUR destinations in the bar, and every one of them a page. My Library was a
# launch for one round; an OS that cannot manage the files on its own card is
# missing something no amount of KOReader makes up for.
assert_contains "the navigation bar is four items again" "${theme}" \
	"nav-items: 4"
for item in "Home" "My Library" "My Apps" "Settings"; do
	assert_contains "the bar carries ${item}" "${chrome}" "label: \"${item}\""
done
assert_contains "and My Library lights like any other destination" "${chrome}" \
	'active: root.active == "library"'
if grep -q "open-library" "${l2}/libra2-ui/ui/app.slint"; then
	fail "the launch-only My Library callback is back - it is a page now, not a launch"
else
	pass "the launch-only My Library callback is gone"
fi

# Home is stock's Home, My Apps is the grid.
#
# ROUND 21. Home stopped being a 2x2 of bordered cells - a reader app, a
# terminal app, the weather and a widget - and became the arrangement measured
# off ~/Downloads/kobostockui/reader2/png/screen_012.png: a row of the books
# the system reader has open, the My Books stack, and two cards under a
# hairline. The ruling is in docs/round-21-home.md section 1.
assert_contains "My Apps owns the app grid" "${screens}" \
	"export component AppsScreen"
assert_contains "and Home is stock's Home" "${screens}" \
	"export component HomeScreen"
assert_contains "with a row of the books the reader is in the middle of" \
	"${screens}" "for book[i] in root.recents"
assert_contains "the My Books stack over its own count" "${screens}" \
	'text: "My Books";'
assert_contains "and two cards under the hairline, in stock's form" "${screens}" \
	"component HomeCard inherits Rectangle"
# THE FOUR CELLS ARE GONE, and asserting their absence is the only thing that
# keeps them gone: a component can be left behind in a file for months.
if grep -q "component DashCell" "${l2}/libra2-ui/ui/screens.slint"; then
	fail "the home dashboard cell is back - Home is stock's Home now, not a 2x2 grid"
else
	pass "the dashboard cell is gone from ui/screens.slint"
fi
# The weather cell, and what proves it is there.
#
# It used to be proved by the literal `title: "Weather"` in HomeScreen. Round
# 8b took that literal out and it is not coming back: the cell has four states
# now - no place chosen, a place and no reading, a reading with an age, a
# reading taken just now - and every word in all four is composed in
# src/weather.rs, so that no .slint decides which state the device is in. The
# literal would still be found in this file today, because both weather PAGES
# carry it in their PageHead, which is exactly the kind of accident an
# assertion should not pass on. So the card is proved by its binding and the
# words are proved where the words now live.
assert_contains "one of which is the weather" "${appui}" \
	"card-left-headline: root.card-left-headline"
assert_contains "and the card takes it finished, from Rust" "${screens}" \
	"in property <string> card-left-headline;"
weather_rs="$(cat "${l2}/libra2-ui/src/weather.rs" 2>/dev/null || true)"
assert_contains "and the card with no place chosen offers a real next step" \
	"${weather_rs}" '"Set your location"'
assert_contains "and a place with nothing fetched says so in words" \
	"${weather_rs}" '"No network"'
assert_contains "and the weather card names itself in caps" "${weather_rs}" \
	'CARD_SUB: &str = "WEATHER"'
recents_rs="$(cat "${l2}/libra2-ui/src/recents.rs" 2>/dev/null || true)"
assert_contains "the other card is the reading stats" "${recents_rs}" \
	'STATS_SUB: &str = "READING STATS"'
assert_contains "and a device that has read nothing says so in words" \
	"${recents_rs}" '"Nothing read yet"'
assert_contains "a device that has read nothing still has the row's slot" \
	"${recents_rs}" '"Books you open appear here."'
# The rule the whole UI is built on: nothing is dimmed to say it is
# unavailable. The slash belongs to the two radios and to nothing else, and it
# is defined once, privately, in icons.slint so it cannot spread.
assert_contains "the slash is defined once and kept private" \
	"$(cat "${l2}/libra2-ui/ui/icons.slint" 2>/dev/null || true)" \
	"component RadioSlash inherits Glyph"
# THE WHOLE OF HOME and not one component of it, which is a wider net than the
# one this used to cast over DashCell: every plate, headline and touch area on
# that screen is at full weight, and what differs between a card with a
# reading and one without is the words in it.
dimmed="$(sed -n '/export component HomeScreen/,/^}/p' "${l2}/libra2-ui/ui/screens.slint" |
	grep -cE "grey-soft|opacity")"
if [ "${dimmed}" != "0" ]; then
	fail "something on Home is being dimmed - an empty state says so in words, it is not greyed"
else
	pass "nothing on Home is dimmed to say it is empty"
fi

# AND ONLY ONE OF THEM IS A TILE (round 21). The reader is the system reader:
# registered in full, claiming its six formats from My Library, and NOT shown
# in My Apps. The key is in its manifest and the launcher's map is what
# honours it.
assert_contains "the reader's manifest says it is the system reader" \
	"$(cat "${REPO}/mainline/apps/reader/app.conf" 2>/dev/null || true)" "system=yes"
if grep -q "^system=" "${REPO}/mainline/apps/koreader/app.conf" 2>/dev/null; then
	fail "KOReader claims system= - the ruling of 4 September puts it in My Apps with the Terminal"
else
	pass "and KOReader does not, so it is a tile"
fi
assert_contains "the launcher reads the key" "${apps_rs}" '"system" =>'
assert_contains "and My Apps is the apps that are not system apps" "${apps_rs}" \
	"pub fn visible(apps: &[InstalledApp]) -> Vec<usize>"
assert_contains "as indices into the one list, so a tap still finds its app" \
	"${main_rs}" "shown.iter().filter_map(|i| apps.get(*i))"
assert_contains "and search does not offer one either" \
	"$(cat "${l2}/libra2-launcher/src/search.rs" 2>/dev/null || true)" \
	"apps.iter().filter(|a| !a.system)"

# THE HOME SCREEN'S CHOICES LIVE ON THE CARD. This is the lesson 2d85995
# already paid for with KOReader's library: p1 is wiped by every flash.
assert_contains "the two cards are a preference on the card" "${prefs_rs}" \
	'"card-left" =>'
assert_contains "and each is one of two real widgets" "${prefs_rs}" \
	"pub enum Card {"
assert_contains "home preferences live under the FAT mount point" "${prefs_rs}" \
	'onboard.join(MACHINERY).join(SUBDIR)'
assert_contains "and the mount is checked before it is trusted" "${prefs_rs}" \
	"is_mounted(&table"
assert_contains "with p3 absent nothing is written at all" "${prefs_rs}" \
	"Store { dir: None, mount: None"
assert_contains "the launcher opens the store against /proc/mounts" "${main_rs}" \
	"prefs::Store::open"

# MY LIBRARY. Paged rather than scrolled, which is settled evidence: KOReader
# disabled its own inertial scroll on every e-ink device and Plato never had
# any. The row count is fixed so a page can never show a partial row.
assert_contains "the file list has a fixed row count" "${theme}" "lib-rows:"
assert_contains "and a row height to match it" "${theme}" "lib-row-h:"
# Round 23 gave the library its own .slint, so it is asked of that file.
assert_contains "the library screen exists" "${libraryui}" \
	"export component LibraryScreen"
assert_contains "nothing in it reads a file's contents" "${files_rs}" \
	"metadata only"
assert_contains "identity is size and mtime, never a hash" "${files_rs}" \
	"pub struct FileId"
assert_contains "and a delete is refused on a stale identity" "${files_rs}" \
	"DeleteError::Changed"
assert_contains "navigation cannot walk off the card" "${files_rs}" \
	"pub fn is_within"

# A DESTRUCTIVE ACTION NEEDS A CONFIRMATION AND A DEAD SCREEN. 800 ms is
# KOReader's number: 400 for the pixels and 400 for the person.
assert_contains "the delete confirmation exists" "${screens}" \
	"export component ConfirmDelete"
assert_contains "touch is inhibited after it appears" "${input_rs}" \
	"INHIBIT_MS: u64 = 800"
assert_contains "and the launcher arms that window when it raises the dialog" \
	"${main_rs}" "inhibit.borrow_mut().arm("
assert_contains "the dialog is raised by Rust, not by the .slint alone" \
	"${appui}" "callback manage-ask-delete(int)"

# THE PREVIEW HARNESS MAY NOT INVENT AN APP. It drew four tiles for months, two
# of which existed nowhere at all.
assert_contains "the preview reads the real app tree" "${preview_rs}" \
	"apps::scan_apps"
# And it reads it through the LAUNCHER'S scanner, not a copy: one parse, so the
# harness cannot disagree with the device about an app's icon or its blurb.
assert_contains "the app model is shared, not duplicated" "${apps_rs}" \
	"pub fn scan_apps"
assert_contains "and the manifest's opens= key lives there too" "${apps_rs}" \
	'"opens" =>' 
# Comments stripped first: the header explains the fault by naming the two
# apps that never existed, and a check that could not tell an explanation from
# a string literal would be unusable.
if sed 's|//.*||' "${l2}/libra2-launcher/src/lib.rs" |
	grep -qE '"(Text Reader|Files|Terminal)"'; then
	fail "the preview harness is naming apps again: it may only draw what mainline/apps holds"
else
	pass "the preview harness names no app it did not find"
fi

# THE BATTERY. The pack on this device reports no percentage of any kind, so
# the gauge is derived from voltage against our own device tree's OCV curve.
assert_contains "the OCV curve is read from the running device tree" \
	"$(cat "${l2}/libra2-ui/src/sysfs.rs" 2>/dev/null || true)" \
	"/proc/device-tree/battery/ocv-capacity-table-0"
assert_contains "and the curve the launcher reads is the one the DTS ships" \
	"$(cat "${REPO}/mainline/dts/imx6sll-kobo-libra2.dts" 2>/dev/null || true)" \
	"ocv-capacity-table-0"
assert_contains "the battery glyph is drawn whatever the level" "${chrome}" \
	"BatteryGauge { size: root.box; percent: root.battery; status: root.battery-status; }"
if grep -q "if root.battery >= 0: BarSlot" "${l2}/libra2-ui/ui/chrome.slint"; then
	fail "the battery slot is conditional again - the device reports no percentage, so it would always be empty"
else
	pass "the battery slot is unconditional"
fi

# THE BAR GEOMETRY IS MEASURED, NOT GUESSED. Both bars were set from a
# photograph of stock Nickel on this same panel.
assert_contains "the status bar's height carries its measurement" "${theme}" \
	"IMG_2517"
assert_contains "and the navigation bar carries its own" "${theme}" \
	"label to the panel edge"

# THE SCREENSHOT CHORD, round 20. Both page buttons held for a second, on
# every screen the launcher draws. It is the one input on this device that
# nothing else uses: a page turns on ONE button and the power key is
# libra2-powerd's, so a gesture made of both cannot be mistaken for either.
png_rs="$(cat "${l2}/libra2-ui/src/png.rs" 2>/dev/null || true)"
assert_contains "one second of both page buttons is the chord" "${input_rs}" \
	"CHORD_HOLD_MS: u128 = 1_000"
assert_contains "and the two have to have landed together to be one" \
	"${input_rs}" "CHORD_JOIN_MS: u128 = 400"
assert_contains "which is answered while they are still down" "${input_rs}" \
	"self.chord_at(std::time::Instant::now(), &mut out);"
assert_contains "so the wait is cut to whatever is left of the hold" \
	"${input_rs}" "match self.chord_left(std::time::Instant::now())"
assert_contains "the launcher takes the picture, because it holds the frame" \
	"${main_rs}" "input::Event::Screenshot => {"
assert_contains "of the surface the panel is carrying" "${main_rs}" \
	"png::from_frame(frame.iter().map(|p| p.0), false)"
assert_contains "named after the page it was taken on" "${main_rs}" \
	"png::save(&px, lw, lh, &ui.get_screen())"
assert_contains "and the acknowledgement is a full update of that same frame" \
	"${main_rs}" "refresh::for_reason(refresh::Reason::ScreenChange)"
assert_contains "with a line in the band where a band exists" "${main_rs}" \
	'format!("Screenshot saved as {name}")'
# THE PATH AND THE NAME SHAPE, in the module both apps share. The mount check
# and the p1 rule are asserted in tests/89c-reader.sh, beside the reader that
# pulls the same file.
assert_contains "the shots live on the card" "${png_rs}" \
	'DIR_NAME: &str = "screenshots"'
assert_contains "under its own mount point and not on p1" "${png_rs}" \
	"Path::new(crate::sysfs::BOOKS_MOUNT).join(DIR_NAME)"
assert_contains "and are named for the UTC moment and what was on the glass" \
	"${png_rs}" 'format!("{}-{}.png", stamp(secs), tag(what))'

heading "round 5c-2: KOReader, present-or-skipped but never half-shipped"

koapp="${REPO}/mainline/apps/koreader"
kofetch="${REPO}/scripts/fetch-koreader.sh"
kowrap="${koapp}/koreader-launch.sh"
assert_file "the koreader app ships an app.conf" "${koapp}/app.conf"
assert_file "and a payload.conf (the blob stays out of git)" "${koapp}/payload.conf"
assert_file "and the wrapper" "${kowrap}"
assert_file "the fetch/assembly script exists" "${kofetch}"
if [ -x "${kowrap}" ] && [ -x "${kofetch}" ]; then
	pass "wrapper and fetch script are executable"
else
	fail "wrapper or fetch script not executable"
fi
if busybox sh -n "${kowrap}" >/dev/null 2>&1; then
	pass "the wrapper parses under busybox ash (it runs on the device)"
else
	fail "the wrapper does not parse under busybox ash"
fi

# Round 6c-2 stopped the happy-path draw; round 7f stopped the rest.
#
# fbink writes in the framebuffer's NATIVE landscape orientation, so a banner
# on the way into an app flashed a landscape screen between the portrait
# launcher and the app's own portrait first frame. The boot splash and the
# wifi status line went for this reason in ed0ce3a, and the "Loading KOReader"
# banner went with 6c-2.
#
# The fault banners were kept then, on the argument that by the time one fires
# something has already gone wrong. That argument lost in the field: the one
# the owner met was "KOReader exited / code 88" on its side across a grey
# field, after asking the device to power off, and it explained nothing. Every
# one of them is a line in the log now, so the assertion is a flat ban on the
# word and on the call.
kowrap_body="$(cat "${kowrap}" 2>/dev/null || true)"
assert_not_contains "the wrapper has no banner function left" \
	"${kowrap_body}" "banner()"
case "${kowrap_body}" in
*'banner "'*)
	fail "the wrapper draws a banner again: $(grep -oE 'banner "[^"]*"' <<<"${kowrap_body}" | head -1)" ;;
*)
	pass "and draws no banner on any path, happy or not" ;;
esac

kf="$(cat "${kofetch}" 2>/dev/null || true)"
kw="$(cat "${kowrap}" 2>/dev/null || true)"
kp="$(cat "${koapp}/payload.conf" 2>/dev/null || true)"

# The pins are the round's mandatory deliverable: release version, zip
# sha256 and size, and the three glibc debs, all named in the script.
assert_contains "the release version is pinned" "${kf}" \
	"KOREADER_VERSION=v2026.07.1"
assert_contains "the zip sha256 is pinned" "${kf}" \
	"KOREADER_SHA256=0f36a62ce73b12516f969e4ad7862cc06920afb03c7bd4db29a0d990bdd84b2f"
assert_contains "the zip size is pinned" "${kf}" "KOREADER_SIZE=42370936"
assert_contains "the glibc deb set is sha256-pinned" "${kf}" \
	"libc6_2.36-9+deb12u14_armhf.deb"
assert_contains "a bad download is removed, not trusted" "${kf}" \
	"bad download removed"
assert_contains "the fetch script applies the app's patches" "${kf}" \
	"patches"
# The patch set (round 5c-2 wiring + round 5c-2b touch/nag fixups).
assert_file "patch 0001 (platform probe) is in the set" \
	"${koapp}/patches/0001-frontend-device-probe-libra2.patch"
assert_file "patch 0002 (kobo wiring) is in the set" \
	"${koapp}/patches/0002-kobo-device-libra2-wiring.patch"
# Patch 0003 was DELETED by the 5c-2 final correction: stock KoboIo's touch
# flags were right all along for the +90 render (DEVIATIONS: the mirror hid
# in symmetry). Its ABSENCE is now the assertion, and 0005 carries the story.
if [ -e "${koapp}/patches/0003-kobo-touch-follow-bb-rotation.patch" ]; then
	fail "patch 0003 has returned - it was deleted by the 5c-2 final correction"
else
	pass "patch 0003 stays deleted (stock touch flags are the final truth)"
fi
assert_file "patch 0005 (buttons-right rotation) is in the set" \
	"${koapp}/patches/0005-ffi-bb-rotation-buttons-right.patch"
assert_file "patch 0004 (startup-script check) is in the set" \
	"${koapp}/patches/0004-kobo-startup-script-check-libra2.patch"
# 0003's pre-registered discriminator must ride with the patch: the field
# session reads the variant table from the patch header itself.
assert_contains "patch 0005 carries the touch saga's final word" \
	"$(cat "${koapp}/patches/0005-ffi-bb-rotation-buttons-right.patch" 2>/dev/null || true)" \
	"field-verified on"
# Round 17a: the prune is gone. autosuspend.koplugin is the idle timer inside
# a book, and koreader-launch.sh feeds it from power.conf (DEVIATIONS 377).
# Asserted as the absence of the rm, not of the name: the script still explains
# at length why it used to delete it.
assert_not_contains "and no longer deletes the autosuspend plugin" \
	"${kf}" "rm -rf \"\${tree}.tmp/koreader/plugins/autosuspend.koplugin\""
assert_contains "but it still says why it used to (round 17a un-pruned it)" \
	"${kf}" "autosuspend.koplugin"
assert_contains "and it refuses a release that has no autosuspend to ship" \
	"${kf}" "the idle timers inside a book have nothing to configure"
assert_contains "and sweeps the .orig backups patch leaves at an offset" \
	"${kf}" "-name '*.orig' -delete"
assert_contains "and refuses a tree with a rejected hunk in it" \
	"${kf}" "hunks were rejected"

# Round 6c-2: the frontlight. 0002 hunk 1 used to set hasFrontlight = no
# because the mainline kernel had no driver for this panel's light; it has
# one now (DEVIATIONS 223), so the patch set carries two more files.
assert_file "patch 0006 (SysfsLight per-device ceiling) is in the set" \
	"${koapp}/patches/0006-sysfs-light-max-value-per-device.patch"
assert_file "patch 0007 (no Nickel config on this platform) is in the set" \
	"${koapp}/patches/0007-kobo-powerd-no-nickel-conf.patch"
p0002="$(cat "${koapp}/patches/0002-kobo-device-libra2-wiring.patch" 2>/dev/null || true)"
assert_contains "0002 cites DEVIATIONS 223 for the frontlight being real" \
	"${p0002}" "DEVIATIONS 223"
assert_contains "and says the warm/cool mapping is an eyeball observation" \
	"${p0002}" "colourimeter"
assert_contains "and keeps the BSTCTR2 caveat with the rest of it" \
	"$(cat "${REPO}/DEVIATIONS.md" 2>/dev/null || true)" "Still open: BSTCTR2"

# payload.conf must agree with the fetch script's pin, or the builder's
# stamp check would reject every cache the fetch script makes.
pin_stamp="$(sed -n 's/^PAYLOAD_STAMP=//p' "${koapp}/payload.conf" | head -1)"
assert_eq "payload.conf stamp matches the fetch script pin" \
	"v2026.07.1" "${pin_stamp}"
assert_contains "payload.conf points into the out/dl cache" "${kp}" \
	"PAYLOAD_DIR=dl/koreader/app-tree"

# WHAT OPENS A .txt NOW. The txt reader is gone, and the knowledge that used to
# be implicit in "there is only one app that could want this" is a manifest key
# that ships with the app doing the work.
kconf="$(cat "${koapp}/app.conf" 2>/dev/null || true)"
assert_contains "KOReader's manifest declares what it opens" "${kconf}" "opens="
# Since 2026-09-03 the six reflowable formats belong to the built-in reader
# (mainline/apps/reader), so the question is whether SOME system app claims
# each of the common extensions, not whether KOReader does.
for ext in epub pdf cbz txt mobi; do
	# shellcheck disable=SC2020  # both sets are one char wide; the repeat is deliberate
	claimed="$(cat "${REPO}"/mainline/apps/*/app.conf | sed -n 's/^opens=//p' | tr ' ,' '\n\n' |
		grep -cx "${ext}")"
	if [ "${claimed}" != "0" ]; then
		pass "a system app claims .${ext}"
	else
		fail "nothing claims .${ext}, so a tap on one in My Library does nothing"
	fi
done
kopens="$(sed -n 's/^opens=//p' "${koapp}/app.conf")"
for ext in epub fb2 mobi txt html htm; do
	assert_not_contains "KOReader no longer claims .${ext}, which the reader takes" " ${kopens} " " ${ext} "
done
assert_contains "and it carries the tile line the launcher must not invent" \
	"${kconf}" "blurb="
# The other half: the wrapper has to do something with the file it is handed.
assert_contains "the wrapper takes the contract's open-this file" "${kw}" \
	"LIBRA2_OPEN"
# shellcheck disable=SC2016  # the needles ARE literal source text
assert_contains "and checks it is still there before using it" "${kw}" '[ -f "${LIBRA2_OPEN}" ]'
# shellcheck disable=SC2016
assert_contains "the launcher only sets it when a file was asked for" "${main_rs}" 'cmd.env("LIBRA2_OPEN", f);' 

# The wrapper honours the contract and the loader mechanics.
# shellcheck disable=SC2016  # the needle IS literal script text
assert_contains "the wrapper routes settings into the state dir (KO_HOME)" \
	"${kw}" 'KO_HOME="${state}"'
assert_contains "and exports the Libra 2 codename for the kobo backend" \
	"${kw}" "PRODUCT=io"
assert_contains "and gates the probe patch" "${kw}" "LIBRA2_PLATFORM=1"
assert_contains "and invokes the shipped loader explicitly" "${kw}" \
	"ld-linux-armhf.so.3"
assert_contains "and loops on KOReader's restart code" "${kw}" "-eq 85"
assert_contains "and reads books from the contract's books dir" "${kw}" \
	"LIBRA2_BOOKS_DIR"
# The wrapper does not draw at all any more, so the item-182 flag semantics
# have nothing to govern here. What is asserted instead is the routing that
# replaced the banner: the plain applets by absolute path, never the forced
# ones, because -f skips init and with it rcK, the shutdown splash and the
# clean stop of everything (round 7f; tests/49 has the rest).
assert_contains "88 asks init to power off" "${kw}" "/sbin/poweroff"
assert_contains "and 87 asks init to reboot" "${kw}" "/sbin/reboot"
# shellcheck disable=SC2001  # a regex sed handles it and bash expansion does not
kw_code="$(sed 's/#.*//' <<<"${kw}")"
assert_not_contains "and neither of them is the forced applet" "${kw_code}" \
	"poweroff -f"

# The builder side: merge-or-skip, the loader symlink, and the budget.
assert_contains "the builder knows payload apps" "${b}" "payload.conf"
assert_contains "and skips loudly when the cache is absent" "${b}" \
	"app SKIPPED"
assert_contains "and rejects a stale cache by stamp" "${b}" \
	"re-run scripts/fetch-koreader.sh"
assert_contains "and plants the interp symlink for KOReader's children" \
	"${b}" "ln -sf /apps-user/koreader/glibc/ld-linux-armhf.so.3"
assert_not_contains "and it does not point at p1 any more, because the app is not there" \
	"${b}" "ln -sf /apps/koreader/glibc/ld-linux-armhf.so.3"
assert_contains "and asserts the content budget before mke2fs" "${b}" \
	"P1_CONTENT_BUDGET_KIB"

# Where the payload cache exists (this bench after fetch, the Mac after
# fetch), hold the assembled tree to the port memo's facts.
heading "round 17a: the sleep face the p1 build writes beside the device asset"

# ONE canvas, two exports. tools/gen-splash.py composes and renders once and
# writes both files, so the mark libra2-splash draws at boot and the mark
# KOReader puts on a sleeping book cannot come out different (DEVIATIONS 377).
assert_contains "the p1 build asks for the PNG as well as the PGM" "${b}" \
	"--asset-png \"\${staging}/usr/share/libra2-linux/splash.png\""
assert_contains "and refuses one that is not a PNG" "${b}" \
	"does not start with the PNG signature"
assert_contains "or is not the panel's own portrait size" "${b}" \
	"not the panel's portrait 1264x1680"

GENSPLASH="${REPO}/tools/gen-splash.py"
gsp="$(cat "${GENSPLASH}" 2>/dev/null || true)"
assert_contains "the generator takes --asset-png" "${gsp}" '"--asset-png",'
# The two exports must share one compose+render, or the argument above is a
# hope rather than a property.
assert_contains "and both exports come off one canvas" "${gsp}" \
	"if args.asset or args.asset_png:"

heading "round 17c: the two captioned faces, and the halt that draws one"

# The powered-off face and the sleep face ARE the splash with one word under
# the name, so the p1 build installs three files off one generator. What is
# asserted here is the INSTALL: three assets from the build script, the two
# words written out in it in English, and the halt draw naming the off one.
# The geometry is tests/36's.
assert_contains "the p1 build generates the powered-off face" "${b}" \
	"--asset \"\${staging}/usr/share/libra2-linux/splash-off.pgm\""
assert_contains "and the sleep face the launcher will draw" "${b}" \
	"--asset \"\${staging}/usr/share/libra2-linux/splash-sleep.pgm\""
# THE TWO WORDS ARE HERE, IN ENGLISH, AND THEY ARE NOT THE PRODUCT NAME. The
# name lives in usr/share/libra2-linux/os-name and nowhere else, and
# tests/36-splash.sh is what holds that line; these are what the device is
# doing, which is a different kind of word and belongs in the build.
assert_contains "with Powered off passed by the build script itself" "${b}" \
	"--caption \"Powered off\""
assert_contains "and Sleeping likewise" "${b}" "--caption \"Sleeping\""
assert_contains "and all three are put to the C reader before the image is built" \
	"${b}" "for splash_face in splash.pgm splash-off.pgm splash-sleep.pgm; do"
assert_contains "the generator takes a caption at all" "${gsp}" '"--caption",'
assert_contains "and re-centres the whole group with it" "${gsp}" \
	"def group_layout(captioned):"

init21="$(cat "${REPO}/mainline/rootfs/etc/init.d/S21libra2-splash" 2>/dev/null || true)"
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "and rcK draws the powered-off face, explicitly" "${init21}" \
	'draw "shutdown" --explicit --asset "${SPLASH_OFF}"'
assert_contains "from the path the build installs it at" "${init21}" \
	"SPLASH_OFF=/usr/share/libra2-linux/splash-off.pgm"
# Round 17c B3: and the last book read comes before it, from the state directory
# the app contract gives our reader. That file is composed by the launcher and
# is not on the image at all, which is why nothing below looks for it inside
# out/p1-mainline.ext4.
# shellcheck disable=SC2016  # literal script text to find, not an expansion
assert_contains "and the last book's face comes before it" "${init21}" \
	'draw "shutdown" --explicit --asset "${FACE_OFF}"'
assert_contains "from the state directory the launcher writes it in" "${init21}" \
	"FACE_OFF=/var/lib/libra2/reader/face-off.pgm"

kotree="${OUT}/dl/koreader/app-tree"
if [ -d "${kotree}" ]; then
	assert_file "cache: the stamp rides with the tree" "${kotree}/.libra2-payload"
	assert_contains "cache: stamp matches the pin" \
		"$(cat "${kotree}/.libra2-payload" 2>/dev/null || true)" \
		"LIBRA2_KOREADER_VERSION=v2026.07.1"
	assert_file "cache: luajit is there" "${kotree}/koreader/luajit"
	assert_file "cache: reader.lua is there" "${kotree}/koreader/reader.lua"
	for so in ld-linux-armhf.so.3 libc.so.6 libm.so.6 libdl.so.2 \
		libpthread.so.0 librt.so.1 libutil.so.1 libcrypt.so.1 libgcc_s.so.1; do
		assert_file "cache: glibc closure file ${so}" "${kotree}/glibc/${so}"
	done
	if grep -q "LIBRA2_PLATFORM" "${kotree}/koreader/frontend/device.lua" 2>/dev/null; then
		pass "cache: patch 0001 (probe) is applied"
	else
		fail "cache: patch 0001 marker missing from frontend/device.lua"
	fi
	if grep -q "bd71828_bat" "${kotree}/koreader/frontend/device/kobo/device.lua" 2>/dev/null; then
		pass "cache: patch 0002 (wiring) is applied"
	else
		fail "cache: patch 0002 marker missing from kobo/device.lua"
	fi
	# 5c-2 FINAL CORRECTION: stock KoboIo's opt-out (touch_mirrored_x=false)
	# is CORRECT for the +90 render and must be PRESENT and untouched; the
	# 0005 patch carries the rotation. (0003 toured every wrong pairing and
	# was deleted; the mirror hid in symmetric targets.)
	if grep -q "rotate(90)" \
		"${kotree}/koreader/ffi/framebuffer.lua" 2>/dev/null; then
		pass "cache: patch 0005 (buttons-right rotation) is applied"
	else
		fail "cache: patch 0005 rotate(90) missing from ffi/framebuffer.lua"
	fi
	# The KoboIo block has grown past 4 KB and round 8c measured sed taking
	# SIGPIPE about one run in five, so the block is captured first and grep
	# reads a variable: no pipe from sed, no race.
	koboio_block="$(sed -n '/^local KoboIo = Kobo:extend{/,/^}/p' \
		"${kotree}/koreader/frontend/device/kobo/device.lua" 2>/dev/null)"
	if grep -q "^ *touch_mirrored_x = false" <<<"${koboio_block}"; then
		pass "cache: KoboIo keeps its stock opt-out (the field-proven pairing)"
	else
		fail "cache: KoboIo lost touch_mirrored_x=false - the 5c-2 final pairing broken"
	fi
	# Patch 0004: the startup-script staleness check is env-gated so the
	# updater nag (reader.lua:227) never fires under our wrapper.
	if grep -q 'os.getenv("LIBRA2_PLATFORM")' \
		"${kotree}/koreader/frontend/device/kobo/device.lua" 2>/dev/null; then
		pass "cache: patch 0004 (startup-script check) is applied"
	else
		fail "cache: patch 0004 marker missing from kobo/device.lua"
	fi
	# Round 17a turned this assertion round. It pinned "autosuspend.koplugin
	# is pruned" from round 5c-2 until now, on patch 0010's reason: suspend
	# was unvalidated and an idle timer must not be the first thing to try it
	# in the field. The device suspends and wakes (DEVIATIONS 376) and a book
	# now sleeps itself (DEVIATIONS 377), so the plugin IS the mechanism and
	# its absence would be the fault.
	if [ -d "${kotree}/koreader/plugins/autosuspend.koplugin" ]; then
		pass "cache: autosuspend.koplugin ships (round 17a un-pruned it)"
	else
		fail "cache: autosuspend.koplugin is missing - nothing sleeps a book on an idle timer"
	fi
	# And it is ON: patch 0017 seeds a list of names into plugins_disabled and
	# this one must not be on it, or the un-prune buys nothing.
	assert_not_contains "cache: and it is not on patch 0017's disabled list" \
		"$(cat "${koapp}/patches/0017-seed-plugins-disabled.patch" 2>/dev/null || true)" \
		'"autosuspend",'

	# Round 17a: patch 0018, the four things that give a book its own sleep.
	kobodev18="$(cat "${kotree}/koreader/frontend/device/kobo/device.lua" 2>/dev/null || true)"
	koboio18="$(sed -n '/^local KoboIo = Kobo:extend{/,/^}/p' \
		"${kotree}/koreader/frontend/device/kobo/device.lua" 2>/dev/null)"
	assert_contains "cache: patch 0018 puts canSuspend back, on KoboIo" \
		"${koboio18}" "canSuspend = yes,"
	assert_not_contains "cache: and 0010's no is gone from that table" \
		"${koboio18}" "canSuspend = no,"
	assert_contains "cache: the cover is declared on this board" \
		"${koboio18}" "hasSwLidSleepCover = true,"
	# The power key is back in the scan mask, because while KOReader is in
	# front the daemon has stood down and the app owns the key.
	assert_contains "cache: INPUT_POWER_BUTTON is back in the scan mask" \
		"${kobodev18}" "C.INPUT_POWER_BUTTON, C.INPUT_PAGINATION_BUTTONS"
	# And the cover flag stays out of THE MASK: FBInk only classifies EV_KEY
	# KEY_H/KEY_F1 as INPUT_SLEEP_COVER, so it could only ever match a node
	# this board does not have. Read off the mask line alone - upstream names
	# the same constant further down, in the code that handles what the scan
	# found, and a whole-file grep would fail on that.
	mask_line="$(grep 'local match_mask = bit.bor' \
		"${kotree}/koreader/frontend/device/kobo/device.lua" 2>/dev/null || true)"
	assert_not_contains "cache: and INPUT_SLEEP_COVER stays out of the mask" \
		"${mask_line}" "C.INPUT_SLEEP_COVER"
	# state-extended is Kobo's own kernel knob and this kernel has none.
	# Upstream ABORTS the suspend when the write fails, which here meant
	# Kobo:suspend() bailed out every single time.
	assert_contains "cache: state-extended goes through flagSleepMode" \
		"${kobodev18}" "local function flagSleepMode(value)"
	assert_not_contains "cache: and no raw write to it survives" \
		"${kobodev18}" 'ffiUtil.writeToSysfs("1", "/sys/power/state-extended")'
	assert_not_contains "cache: in either direction" \
		"${kobodev18}" 'ffiUtil.writeToSysfs("0", "/sys/power/state-extended")'
	# The suspend itself is still upstream's plain "mem", which is what pm
	# writes and what this kernel takes.
	assert_contains "cache: and the suspend is still a plain mem" \
		"${kobodev18}" 'ffiUtil.writeToSysfs("mem", "/sys/power/state")'
	# The cover mangling: EV_SW code 0 becomes the EV_KEY code Kobo's own
	# event_map already reads as SleepCover.
	assert_contains "cache: the cover hook is registered behind the flag" \
		"${kobodev18}" "if self.hasSwLidSleepCover then"
	assert_contains "cache: and it rewrites EV_SW into an EV_KEY" \
		"${kobodev18}" "if ev.type == C.EV_SW and ev.code == 0 then"

	# Round 25: the three seeds live in a file of ours now, not inside a
	# plugin. Patch 0016 creates it and calls it from reader.lua, 0017 and
	# 0019 add to it, and 0011 and 0013 went with the plugin they configured.
	seedlua="$(cat "${kotree}/koreader/frontend/libra2seed.lua" 2>/dev/null || true)"
	assert_file "cache: the seed module is in the assembled tree" \
		"${kotree}/koreader/frontend/libra2seed.lua"
	assert_contains "cache: and reader.lua calls it" \
		"$(cat "${kotree}/koreader/reader.lua" 2>/dev/null || true)" \
		'require("libra2seed").apply()'
	# EARLY, AND THAT IS THE POINT OF THE MOVE. plugins_disabled is one of
	# the three keys and PluginLoader reads it before it loads a plugin, so a
	# seed written from inside a plugin's own init - which is where it lived
	# until round 25 - could not take effect until the NEXT start. The seed
	# call has to come before the first widget of KOReader's own is required,
	# which is what these two line numbers say.
	seed_at="$(grep -n 'require("libra2seed").apply()' "${kotree}/koreader/reader.lua" 2>/dev/null | head -1 | cut -d: -f1)"
	apps_at="$(grep -n 'require("apps/' "${kotree}/koreader/reader.lua" 2>/dev/null | head -1 | cut -d: -f1)"
	if [ -n "${seed_at}" ] && [ -n "${apps_at}" ] && [ "${seed_at}" -lt "${apps_at}" ]; then
		pass "cache: the seed runs before anything of KOReader's own is built, so the first start is the quick one"
	else
		fail "cache: the seed is at line ${seed_at:-none} of reader.lua and the first app require is at ${apps_at:-none}; plugins_disabled has to be written first"
	fi
	assert_contains "cache: patch 0016 seeds the quiet menus" \
		"${seedlua}" 'local FLASH_KEY = "avoid_flashing_ui"'
	assert_contains "cache: behind a marker, because off is an absent key" \
		"${seedlua}" 'local FLASH_SEEDED = "libra2_avoid_flashing_ui_seeded"'
	assert_contains "cache: patch 0017 seeds the plugin list" \
		"${seedlua}" 'local PLUGINS_KEY = "plugins_disabled"'
	assert_contains "cache: patch 0019 seeds the sleep screen type" \
		"${seedlua}" 'G_reader_settings:saveSetting("screensaver_type", "document_cover")'
	assert_contains "cache: at the splash the p1 build writes" \
		"${seedlua}" 'local SPLASH_IMAGE = "/usr/share/libra2-linux/splash.png"'
	assert_contains "cache: with no word printed over the mark" \
		"${seedlua}" 'G_reader_settings:makeFalse("screensaver_show_message")'
	assert_contains "cache: behind a marker of ours, so a reader's choice wins" \
		"${seedlua}" 'local SCREENSAVER_SEEDED = "libra2_screensaver_seeded"'
	# And the plugin itself is gone, root and branch.
	if [ -e "${kotree}/koreader/plugins/simpleui.koplugin" ]; then
		fail "cache: simpleui.koplugin is still in the assembled tree - round 25 took it out"
	else
		pass "cache: no simpleui.koplugin in the assembled tree (round 25)"
	fi
	if [ -e "${kotree}/koreader-seed/home/settings/simpleui" ]; then
		fail "cache: the first-start seed still carries SimpleUI's own settings"
	else
		pass "cache: and the first-start seed carries none of its settings"
	fi

	# The frontlight, as it lands in the tree that gets bundled. Read out of
	# the KoboIo block alone: the file carries a table per Kobo model and a
	# whole-file grep would pass on some other device's paths.
	ko_block="$(sed -n '/^local KoboIo = Kobo:extend{/,/^}/p' \
		"${kotree}/koreader/frontend/device/kobo/device.lua" 2>/dev/null)"
	assert_contains "cache: KoboIo has the frontlight enabled" \
		"${ko_block}" "hasFrontlight = yes"
	assert_not_contains "cache: and nothing left saying it has none" \
		"${ko_block}" "hasFrontlight = no"
	assert_contains "cache: natural light stays on (SysfsLight is the only path)" \
		"${ko_block}" "hasNaturalLight = yes"
	# The two nodes this hardware actually has, and no other writer of them
	# disagrees: sysfs.rs addresses them by name and S20 writes the boot
	# level to the cool one. If any of the three drifts, this fails.
	assert_contains "cache: cool channel is the white path" \
		"${ko_block}" 'frontlight_white = "/sys/class/backlight/1-0036"'
	assert_contains "cache: warm channel is the red path" \
		"${ko_block}" 'frontlight_red = "/sys/class/backlight/0-0036"'
	assert_not_contains "cache: the absent mxc_msp430 path is gone" \
		"${ko_block}" 'frontlight_white = "/sys/class/backlight/mxc_msp430.0'
	assert_not_contains "cache: and no mixer is invented" \
		"${ko_block}" "frontlight_mixer"
	assert_not_contains "cache: no green channel (there is no third emitter)" \
		"${ko_block}" "frontlight_green"
	sysfs_rs="$(cat "${REPO}/mainline/src/libra2-launcher2/libra2-ui/src/sysfs.rs" 2>/dev/null || true)"
	assert_contains "the launcher calls 0-0036 warm, as KOReader now does" \
		"${sysfs_rs}" 'FRONTLIGHT_WARM: &str = "0-0036"'
	assert_contains "the launcher calls 1-0036 cool, as KOReader now does" \
		"${sysfs_rs}" 'FRONTLIGHT_COOL: &str = "1-0036"'
	assert_contains "and S20 writes the boot level to that same cool node" \
		"$(cat "${REPO}/mainline/rootfs/etc/init.d/S20libra2-display" 2>/dev/null || true)" \
		"FRONTLIGHT_COOL=1-0036"
	# The warmth scale. The table is indexed by a colour position the
	# 0..100 warmth interpolates across, so the native scale has to be
	# 0..100; the mixer's 0..10 would give the slider ten positions.
	assert_contains "cache: warmth is native 0..100 for the table lookup" \
		"${ko_block}" "nl_max = 100"
	assert_not_contains "cache: the mixer's inversion key is gone with the mixer" \
		"${ko_block}" "nl_inverted ="

	# The ceiling. sysfs_light.lua clamps every channel at 255 upstream,
	# which is an eighth of this part's range. The table never asks for
	# more than 1942, so this is no longer what keeps a write in range -
	# but deleting it would put upstream's 255 back.
	sl="$(cat "${kotree}/koreader/frontend/device/sysfs_light.lua" 2>/dev/null || true)"
	assert_contains "cache: patch 0006 (per-device ceiling) is applied" \
		"${sl}" "max_value = 255,"
	assert_not_contains "cache: no hardcoded 255 clamp survives" \
		"${sl}" ", 255)"
	assert_contains "cache: KoboIo claims this part's whole 2047-code range" \
		"${ko_block}" "max_value = 2047"

	# --- the mapping: Kobo's table, not a curve through it ------------------
	#
	# Round 7b. Both writers of these two sysfs files used to be linear in
	# percent and both were wrong: 20% was 1.4x too bright and 100% was 30%
	# too dim beside a stock unit (DEVIATIONS 230). KOReader now reads the
	# same lookup table the launcher compiles in, generated into the tree by
	# patch 0009 from the same image by the same tool.
	assert_contains "cache: KoboIo names the lookup table" \
		"${ko_block}" 'frontlight_table = require("device/kobo/frontlight_table_e70k14")'
	assert_contains "cache: patch 0008 added the table arrangement" \
		"${sl}" "function SysfsLight:_table_codes(brightness, warmth)"
	assert_contains "cache: and it is reached before the mixer branch" \
		"${sl}" "if self.frontlight_table then"
	# The fitted curve is GONE, not left beside the table. Two mappings in
	# one settings block is how the dead one gets read by mistake.
	for fl_dead in white_gain red_gain white_offset red_offset exponent; do
		assert_not_contains "cache: no ${fl_dead} left beside the table" \
			"${ko_block}" "${fl_dead} ="
	done

	fl_lua="${kotree}/koreader/frontend/device/kobo/frontlight_table_e70k14.lua"
	if [ -f "${fl_lua}" ]; then
		pass "cache: the generated table module is in the tree"
		assert_contains "cache: it says which image it came from" \
			"$(head -20 "${fl_lua}")" "E70K14E00_2fl_tab_220110_1"
		# Recompute what the shipped numbers will actually write, from the
		# shipped numbers, rather than restating them: the table module and
		# the interpolation patch 0008 added, read out of the assembled
		# tree. awk rather than lua, because the release's luajit is armhf
		# and this test runs on the build host.
		#
		# One line matches, awk reads to EOF and nothing exits early, so
		# this has none of the SIGPIPE hazard of DEVIATIONS 208/210.
		fl_codes() { # fl_codes BRIGHTNESS WARMTH -> "warm cool sum"
			awk -v b="$1" -v w="$2" '
				/^        -- colour/ { c++; row = 0; next }
				/^ *[0-9]+,/ && c > 0 {
					n = split($0, f, /[ ,]+/)
					for (i = 1; i <= n; i++)
						if (f[i] ~ /^[0-9]+$/) { row++; v[chan, c, row] = f[i] }
					next
				}
				/^    warm = \{/ { chan = "warm"; c = 0; next }
				/^    cool = \{/ { chan = "cool"; c = 0; next }
				END {
					p = int(b + 0.5)
					if (p <= 0) { print "0 0 0"; exit }
					if (p > 100) p = 100
					colour = (100 - w) / 100 * 10
					lo = int(colour)
					if (lo > 9) lo = 9
					fr = colour - lo
					warm = int(v["warm", lo + 1, p] + (v["warm", lo + 2, p] - v["warm", lo + 1, p]) * fr + 0.5)
					cool = int(v["cool", lo + 1, p] + (v["cool", lo + 2, p] - v["cool", lo + 1, p]) * fr + 0.5)
					printf "%d %d %d\n", warm, cool, warm + cool
				}' "${fl_lua}"
		}
		# The six points DEVIATIONS 230 measured a stock unit at, colour 5.
		assert_eq "mapping: 5% at 50% warm is stock's 21 + 20" \
			"21 20 41" "$(fl_codes 5 50)"
		assert_eq "mapping: 20% is stock's 156 + 140, not the old 408" \
			"156 140 296" "$(fl_codes 20 50)"
		assert_eq "mapping: 50% is stock's 538 + 478" \
			"538 478 1016" "$(fl_codes 50 50)"
		assert_eq "mapping: 100% reaches stock's 2961, not one channel's 2047" \
			"1572 1389 2961" "$(fl_codes 100 50)"
		# The extremes are one string each, and NOT full scale on it.
		assert_eq "mapping: full brightness, coolest, is the cool string alone" \
			"0 1853 1853" "$(fl_codes 100 0)"
		assert_eq "mapping: full brightness, warmest, is the warm one" \
			"1721 0 1721" "$(fl_codes 100 100)"
		assert_eq "mapping: brightness 0 writes 0 to both, at any warmth" \
			"0 0 0" "$(fl_codes 0 50)"
		# Nothing may be written off the end of a channel's range: the
		# backlight class refuses anything above max_brightness with
		# -EINVAL and KOReader would only print about it.
		fl_over=0
		for fl_w in 0 25 50 75 100; do
			for fl_b in 1 20 50 100; do
				for fl_c in $(fl_codes "${fl_b}" "${fl_w}" | cut -d' ' -f1,2); do
					[ "${fl_c}" -gt 2047 ] && fl_over=1
				done
			done
		done
		assert_eq "mapping: no code exceeds the channels' max_brightness" \
			"0" "${fl_over}"
	else
		fail "cache: patch 0009 did not put the table module in the tree"
	fi

	# Patch 0007: turning the frontlight on makes the Nickel config paths
	# live, and the getter CREATES the file when it is missing rather than
	# returning nil (nickel_conf.lua:60-71, :155). There is no such file and
	# no directory to make it in, so both paths are gated off here.
	kopowerd="$(cat "${kotree}/koreader/frontend/device/kobo/powerd.lua" 2>/dev/null || true)"
	assert_contains "cache: patch 0007 spares the start path Nickel's config" \
		"${kopowerd}" "kobo_light_on_start = -1"
	assert_contains "cache: and the save path too" \
		"${kopowerd}" 'and not os.getenv("LIBRA2_PLATFORM") then'

	# A rejected hunk leaves a .rej behind, and patch's non-zero exit would
	# have killed the assembly first; this is the belt to that braces. The
	# .orig backups patch writes whenever a hunk lands at an offset are
	# swept by the same script, so they cannot ride to the device either.
	# No pipe: `find | grep -q` would report 141 through pipefail on the
	# very run that FOUND something, and pass silently (DEVIATIONS 208/210).
	ko_litter="$(find "${kotree}/koreader" -name '*.rej' -o -name '*.orig' 2>/dev/null)"
	if [ -n "${ko_litter}" ]; then
		fail "cache: the tree carries patch litter: $(printf '%s' "${ko_litter}" | tr '\n' ' ')"
	else
		pass "cache: no .rej or .orig in the tree (every patch applied cleanly)"
	fi
	# The budget arithmetic the builder will re-assert: payload + the
	# current image content must fit the 230 MiB cap with room.
	ko_kib="$(du -sk "${kotree}" | cut -f1)"
	if [ "${ko_kib}" -gt 0 ] && [ "$((ko_kib + 40960))" -le 235520 ]; then
		pass "cache: payload (${ko_kib} KiB) + base rootfs fits the 230 MiB content budget"
	else
		fail "cache: payload is ${ko_kib} KiB - the budget no longer closes"
	fi
else
	skip "no KOReader payload cache on this machine (scripts/fetch-koreader.sh makes one; the build skips the app without it)"
fi

heading "reader round 6: the dictionary payload, present or skipped"

# WordNet is a 16 MB download and a p1 build must never need the network, so
# the dictionary follows the KOReader payload's rule rather than the
# launcher's: converted and installed when the database is in the build
# volume, skipped with the one action named when it is not, and never half
# written. What is asserted here is the BUILD PATH. The converter itself and
# the format it writes are tests/89d-dictionary.sh's.
assert_contains "the build converts WordNet with the round's own tool" "${b}" \
	"python3 \"\${repo}/tools/wordnet-to-stardict.py\""
assert_contains "reading the database mainline/reader/fetch.sh unpacked" "${b}" \
	"wn_src=/build/reader/src/wordnet"
assert_contains "and installs it at /usr/share/dict/wordnet" "${b}" \
	"dict_dir=\"\${staging}/usr/share/dict/wordnet\""
# The gate is the database, not the reader binary: it is the source being
# fetched that decides, which is the rule the brief set.
assert_contains "the gate is the database being there" "${b}" \
	"if [ -f \"\${wn_src}/index.noun\" ] && [ -f \"\${wn_src}/data.noun\" ]; then"
assert_contains "absent, it skips and says so" "${b}" "dictionary SKIPPED"
assert_contains "naming the one action that fixes it" "${b}" \
	"./mainline/reader/fetch.sh (network)"
assert_contains "the image still builds without it" "${b}" \
	"The image builds without it; to include it, run"
# Four files or none. A .ifo that promises an .idx that is not there is worse
# than no dictionary, because the reader would find it and trust it.
assert_contains "all four files must be non-empty or the build dies" "${b}" \
	"for wn_file in wordnet.ifo wordnet.idx wordnet.dict LICENSE; do"
assert_contains "and the .ifo is checked against the .idx it describes" "${b}" \
	"idxfilesize=\${wn_idx_said} and the .idx is \${wn_idx_is} bytes"
assert_contains "and Princeton's licence is installed beside the data" "${b}" \
	"/usr/share/dict/wordnet/LICENSE, as its terms require"

# WordNet's licence grants permission on the condition that its notice, its
# statements and its disclaimer appear on all copies. NOTICE is where this
# repository keeps that promise for everything it redistributes, so the text
# is asserted here rather than trusted to a reviewer.
notice="$(cat "${REPO}/NOTICE" 2>/dev/null || true)"
assert_contains "NOTICE lists the dictionary among the components" "${notice}" \
	"WordNet 3.1 (the dictionary database)"
assert_contains "and its copyright line, verbatim" "${notice}" \
	"WordNet 3.1 Copyright 2011 by Princeton University.  All rights reserved."
assert_contains "and the disclaimer it turns on" "${notice}" \
	"THIS SOFTWARE AND DATABASE IS PROVIDED \"AS IS\" AND PRINCETON"
assert_contains "all of it, down to the last clause" "${notice}" \
	"Princeton University and LICENSEE agrees to preserve same."
assert_contains "and says the full text ships beside the data too" "${notice}" \
	"/usr/share/dict/wordnet/LICENSE"

heading "reader round 10: the six reading faces, present or skipped"

# Stock's six faces cannot be redistributed, so six open ones are pinned in the
# reader's own lock and installed at image build. What is asserted here is the
# PIN and the BUILD PATH: which families, four faces and a licence each, from
# an immutable URL with a SHA-256 over the bytes that ship.
rlock="${REPO}/mainline/reader/sources.lock"
assert_file "the reader's lock exists" "${rlock}"
if [ -f "${rlock}" ]; then
	rl="$(cat "${rlock}")"
	assert_contains "it says why a file and not an archive" "${rl}" \
		"WHY A FILE AND NOT AN ARCHIVE"
	assert_contains "and that nothing is subsetted" "${rl}" \
		"these are the upstream files whole"
	assert_contains "and that the licence rides with the family" "${rl}" \
		"THE LICENCE RIDES WITH THE FAMILY"

	font_lines="$(awk '$1 == "font" { print }' "${rlock}")"
	font_count="$(printf '%s\n' "${font_lines}" | grep -c . || true)"
	assert_eq "it pins all reading and fallback font records" "50" "${font_count}"

	# Six families, four faces and one licence each. A family that lost its
	# italic would still fetch, still build and still boot, and the only
	# symptom would be a synthesised oblique on somebody's page.
	for family in Gelasio Literata Cabin ZillaSlab SourceSerif4 CrimsonPro; do
		fam_lines="$(awk -v f="${family}" '$1 == "font" && $2 == f { print }' "${rlock}")"
		faces="$(printf '%s\n' "${fam_lines}" | grep -c -E '\.(ttf|otf)$' || true)"
		licences="$(printf '%s\n' "${fam_lines}" | grep -c -E '(OFL\.txt|LICENSE\.md)$' || true)"
		assert_eq "${family} pins four faces" "4" "${faces}"
		assert_eq "and one licence beside them" "1" "${licences}"
	done

	# Every pin is a SHA-256 over one file at an immutable commit. A branch
	# name in one of these URLs would be a pin that moves.
	bad_digest=0
	bad_url=0
	while read -r _k _n _v digest url; do
		[ -n "${digest}" ] || continue
		case "${digest}" in
		[0-9a-f]*) [ "${#digest}" -eq 64 ] || bad_digest=$((bad_digest + 1)) ;;
		*) bad_digest=$((bad_digest + 1)) ;;
		esac
		case "${url}" in
		https://raw.githubusercontent.com/*/[0-9a-f]*) ;;
		*) bad_url=$((bad_url + 1)) ;;
		esac
	done <<<"${font_lines}"
	assert_eq "every font pin is a 64 character sha256" "0" "${bad_digest}"
	assert_eq "and every URL names a commit, not a branch" "0" "${bad_url}"

	# The four faces are the four crengine asks for, spelled the way each
	# project spells them (Adobe writes It and BoldIt).
	for face in Gelasio-Regular.ttf Gelasio-Italic.ttf Gelasio-Bold.ttf \
		Gelasio-BoldItalic.ttf Literata-Regular.ttf Cabin-Regular.ttf \
		ZillaSlab-BoldItalic.ttf SourceSerif4-BoldIt.ttf \
		CrimsonPro-Italic.ttf; do
		assert_contains "the lock installs ${face}" "${font_lines}" "/${face}"
	done
	assert_not_contains "and no variable font, whose bold would be synthesised" \
		"${font_lines}" "[wght]"
fi

rfetch="${REPO}/mainline/reader/fetch.sh"
if [ -f "${rfetch}" ]; then
	rf="$(cat "${rfetch}")"
	# shellcheck disable=SC2016  # the needle IS literal script text
	assert_contains "fetch.sh knows the third record kind" "${rf}" \
		'if [ "${kind}" = "font" ]; then'
	# shellcheck disable=SC2016
	assert_contains "and puts the files where the build reads them" "${rf}" \
		'fonts="${root}/fonts"'
	assert_contains "and refuses a family that is not four faces" "${rf}" \
		"and a family is four (regular, italic, bold, bold italic)"
	assert_contains "and one that has no licence beside them" "${rf}" \
		"installed beside its faces"
fi

# shellcheck disable=SC2016  # the needle IS literal script text
assert_contains "the build reads the same lock it was fetched from" "${b}" \
	'reader_lock="${repo}/mainline/reader/sources.lock"'
# shellcheck disable=SC2016
assert_contains "and installs under /usr/share/fonts/reader" "${b}" \
	'fonts_dst="${staging}/usr/share/fonts/reader"'
# shellcheck disable=SC2016
assert_contains "one directory per family" "${b}" \
	'mkdir -p "${fonts_dst}/${f_name}"'
# shellcheck disable=SC2016
assert_contains "the gate is the families being in the volume" "${b}" \
	'if [ -d "${fonts_src}" ]; then'
assert_contains "absent, it skips and says so" "${b}" "reading faces SKIPPED"
assert_contains "naming the fallback and the one action" "${b}" \
	"the reader falls back on Noto"
assert_contains "a pinned face that did not arrive is fatal" "${b}" \
	"is missing or empty. Re-run ./mainline/reader/fetch.sh (network),"
assert_contains "and the build says why that matters" "${b}" \
	"a reader that silently sets its italics in something else"
# The shim does not walk subdirectories, and one directory per family is what
# the round asked for. Whoever wires the Aa panel has to know.
assert_contains "and the block records what per-family directories cost" "${b}" \
	"cre_set_font_dir does not recurse"

# The OFL's condition is that its notice travel with the fonts. NOTICE is where
# this repository keeps that promise for everything it redistributes.
assert_contains "NOTICE lists the six reading faces" "${notice}" \
	"The six reading faces, the fonts a book can be set in, are all under the"
for family in "Gelasio 1.008" "Literata 3.103" "Cabin 3.001" \
	"Zilla Slab 1.1" "Source Serif 4.005" "Crimson Pro 1.004"; do
	assert_contains "and names ${family}" "${notice}" "${family}"
done
assert_contains "with the Gelasio copyright line verbatim" "${notice}" \
	"Copyright 2022 The Gelasio Project Authors"
assert_contains "and Mozilla's" "${notice}" "Copyright 2017, The Mozilla Foundation"
assert_contains "and Adobe's reserved font name" "${notice}" \
	"with Reserved"
assert_contains "and says the licence ships beside each family" "${notice}" \
	"/usr/share/fonts/reader/<Family>/OFL.txt"
assert_contains "and that nothing was modified, which the RFN turns on" \
	"${notice}" "subsetted and reweighted in no way at all"
assert_contains "and that stock's own six are not here" "${notice}" \
	"none of those may be redistributed and none is in this repository"

heading "the artefact, where it exists"

img="${OUT}/p1-mainline.ext4"
if [ ! -f "${img}" ]; then
	skip "out/p1-mainline.ext4 is not on this machine (built by ./mainline/mkp1.sh on the Mac; the build path above is the bench's contract)"
	finish
	exit
fi

assert_file "its sha256 rides with it" "${img}.sha256"
assert_file "its manifest rides with it" "${OUT}/p1-manifest.txt"

bytes="$(stat -c%s "${img}")"
assert_eq "size is ROOTFS_SIZE_MIB MiB (fits p1, layout.conf)" \
	"$((ROOTFS_SIZE_MIB * 1024 * 1024))" "${bytes}"
recorded="$(cut -d' ' -f1 <"${img}.sha256")"
actual="$(sha256sum "${img}" | cut -d' ' -f1)"
assert_eq "recorded checksum matches the image" "${recorded}" "${actual}"
assert_eq "ext superblock magic at 0x438" "53ef" "$(hex_at "${img}" 1080 2)"

if command -v debugfs >/dev/null 2>&1; then
	# debugfs is NOT trusted via its exit status: e2fsprogs 1.47's debugfs
	# exits 0 even when the command prints "File not found" (verified on
	# this bench, round 5c-1), so a missing file would "pass". The check
	# demands the positive signal instead: a real stat prints "Inode:".
	# Captured rather than piped into `grep -q`: under pipefail that
	# pipeline can report 141 with debugfs still writing, and a 141 here
	# reads as "not in the image" (tests/lib.sh, DEVIATIONS 208/210).
	img_has() {
		case "$(debugfs -R "stat $1" "${img}" 2>/dev/null)" in
		*"Inode:"*) return 0 ;;
		*) return 1 ;;
		esac
	}
	for path in /etc/init.d/S20libra2-display /etc/init.d/S45libra2-power \
		/etc/init.d/S00libra2-logs \
		/etc/init.d/S50dropbear /usr/bin/fbink \
		/lib/firmware/rtw88/rtw8723d_fw.bin /lib/firmware/regulatory.db \
		/usr/sbin/libra2-waveform /etc/libra2-linux/waveform.conf; do
		if img_has "${path}"; then
			pass "image contains ${path}"
		else
			fail "image does not contain ${path}"
		fi
	done

	# And the one file that must NOT be in it. Round 11a: E Ink's waveform is
	# read off the device's own slot at boot, so an image carrying one is
	# both a licensing block on every release (DEVIATIONS 316) and another
	# panel batch's drive table on this reader's glass. The two assertions
	# above and this one are a pair: the helper is present, the blob is not.
	if img_has /lib/firmware/imx/epdc/epdc.fw; then
		fail "the image carries /lib/firmware/imx/epdc/epdc.fw - it cannot be released (DEVIATIONS 316) and the device reads its own (321); rebuild with ./mainline/mkp1.sh on the Mac"
	else
		pass "the image carries no epdc.fw: libra2-waveform reads this panel's own at boot"
	fi

	# Round 5c-1 payload. An image without these is the item-99 stale
	# artefact: every failure below names the same one action.
	for path in /usr/bin/libra2-launcher2 /usr/bin/libra2-appsync \
		/usr/sbin/libra2-appmount \
		/usr/bin/libra2-input /etc/init.d/S46libra2-powerkey \
		/apps-user /var/lib/libra2; do
		if img_has "${path}"; then
			pass "image contains ${path}"
		else
			fail "image does not contain ${path} - a pre-5c image; rebuild with ./mainline/mkp1.sh on the Mac"
		fi
	done
	# Round 6b retired v1: build-p1-image.sh rm's it and refuses to build if
	# its inittab entry survives. Assert the absence too, or the retirement is
	# only as durable as one line in one script.
	if img_has /usr/bin/libra2-launcher; then
		fail "image still contains the retired v1 /usr/bin/libra2-launcher"
	else
		pass "the retired v1 launcher is absent"
	fi

	# Round 6c retired the boot splash, and this is the assertion that
	# matters: the file is deleted from the tree, but the p1 image is built
	# from out/rootfs.tar, which Buildroot bakes separately and much more
	# slowly. A tar made before the deletion still carries the script, so
	# only the IMAGE can say whether the landscape splash is really gone.
	# Round 17a: the sleep face a book shows. Patch 0019 seeds KOReader's
	# screensaver at this exact path, and KOReader's own fallback when a
	# screensaver image is missing is silent - it lands on random_image with
	# no folder and draws its own koreader.png - so the absence of this file
	# is the kind of fault only the image can catch.
	if img_has /usr/share/libra2-linux/splash.png; then
		pass "image contains the sleep-screen PNG a book is seeded to"
	else
		fail "image has no /usr/share/libra2-linux/splash.png - a sleeping book would show KOReader's own mark; rebuild with ./mainline/mkp1.sh on the Mac"
	fi
	if img_has /usr/share/libra2-linux/splash.pgm; then
		pass "and the device asset libra2-splash draws at boot and on every halt"
	else
		fail "image has no /usr/share/libra2-linux/splash.pgm"
	fi

	# Round 17c: the same picture with a word under the name, twice. Gated on
	# the manifest rather than demanded outright, for the reason tests/45
	# gives about its own new files: an image built before this round carries
	# neither, and that is a build nobody has run yet rather than a fault.
	# Once a build HAS recorded them, an absence here is a real one.
	if grep -qF "./usr/share/libra2-linux/splash-off.pgm" \
		"${OUT}/p1-manifest.txt" 2>/dev/null; then
		for face in splash-off.pgm splash-sleep.pgm; do
			if img_has "/usr/share/libra2-linux/${face}"; then
				pass "and the ${face} face"
			else
				fail "the manifest records ${face} but the image has no /usr/share/libra2-linux/${face}"
			fi
		done
	else
		skip "this out/p1-mainline.ext4 predates round 17c: it has no captioned faces, so a halt would draw the boot face; rebuild with ./mainline/mkp1.sh on the Mac"
	fi

	if img_has /etc/init.d/S99libra2-splash; then
		fail "image still contains /etc/init.d/S99libra2-splash - it would draw the landscape splash on every boot; rebuild with ./mainline/mkp1.sh on the Mac"
	else
		pass "the retired boot splash is absent from the image"
	fi

	# And nothing else in rc.d draws either. fbink writes in the
	# framebuffer's native landscape orientation while the launcher renders
	# portrait, so a boot-time draw is a sideways flash before the UI
	# arrives. S46libra2-powerkey is the one script allowed to call fbink:
	# its draw is the long-press "powering off" screen, which a person asked
	# for and is looking at. See tests/35-fbink-flags.sh for the policy.
	drawers=""
	while read -r initscript; do
		[ -n "${initscript}" ] || continue
		[ "${initscript}" = "S46libra2-powerkey" ] && continue
		# Capture, then match a herestring. Ending this pipeline in
		# `grep -q` was the silent direction: a 141 leaves the script off
		# the drawers list and the assertion below then announces that
		# nothing draws at boot (tests/lib.sh, DEVIATIONS 208/210). sed
		# is safe where grep -q is not, because it always reads to EOF
		# and so cannot leave debugfs writing into a closed pipe.
		stripped="$(debugfs -R "cat /etc/init.d/${initscript}" "${img}" 2>/dev/null |
			sed 's/#.*//')"
		if grep -qE '(^|[^[:alnum:]_])fbink[[:space:]]+-' <<<"${stripped}"; then
			drawers="${drawers} ${initscript}"
		fi
	done < <(debugfs -R "ls -p /etc/init.d" "${img}" 2>/dev/null |
		awk -F/ '$6 ~ /^S/ { print $6 }')
	if [ -z "${drawers}" ]; then
		pass "no init script in the image draws to the panel at boot"
	else
		fail "init scripts in the image draw at boot:${drawers}"
	fi

	# The text reader is retired, and the same rule applies to it as to the
	# v1 launcher above: the source tree can be clean while the image on
	# disk still carries the app, because the image is built separately and
	# much more slowly than the tree changes. Only the IMAGE can say the
	# reader is really gone.
	if img_has /apps/txt-reader/app.conf; then
		fail "image still contains /apps/txt-reader - the text reader was removed from the tree but this image predates that; rebuild with ./mainline/mkp1.sh on the Mac"
	else
		pass "the retired text reader is absent from the image"
	fi
	img_version="$(debugfs -R "cat /etc/libra2-linux-release" "${img}" 2>/dev/null |
		sed -n 's/^LIBRA2_LINUX_VERSION="\(.*\)"$/\1/p' | head -1)"
	assert_eq "the image's version string is the repo's VERSION (section 30's stale-string fix)" \
		"${version}" "${img_version}"
	# Audited alongside the KoboIo check above (DEVIATIONS 208/210) and
	# left as a pipeline for the same two reasons: debugfs emits the whole
	# 1,372-byte inittab in one write and exits, measured 300/300 clean;
	# and a 141 here would fail loudly rather than pass silently.
	inittab_text="$(debugfs -R "cat /etc/inittab" "${img}" 2>/dev/null)"
	if grep -qx '::respawn:/usr/sbin/libra2-session' <<<"${inittab_text}"; then
		pass "boot ends in the session wrapper (inittab respawn entry)"
	else
		fail "inittab does not respawn /usr/sbin/libra2-session - rebuild with ./mainline/mkp1.sh on the Mac"
	fi
	# The entry it replaced, in the image and not only in the tree. Round 22
	# is the round that gave the launcher's output somewhere to go, and an
	# image that still respawns the binary directly is an image whose log
	# goes to a console this device does not have. Only the IMAGE can say so,
	# for the retired text reader's reason above.
	if grep -qx '::respawn:/usr/bin/libra2-launcher2' <<<"${inittab_text}"; then
		fail "the image still respawns the launcher directly, so its log has nowhere to go - rebuild with ./mainline/mkp1.sh on the Mac"
	else
		pass "and nothing respawns the launcher binary directly any more"
	fi
	if img_has /usr/sbin/libra2-session; then
		pass "the image carries /usr/sbin/libra2-session"
	else
		fail "the image has no /usr/sbin/libra2-session, so inittab respawns nothing - rebuild with ./mainline/mkp1.sh on the Mac"
	fi

	# Round 6c moved the USB SSH address off the retired boot splash and
	# onto the launcher's About screen, which makes the launcher the ONLY
	# place it appears on the device. Read out of the image's own binary,
	# not out/: an image built against an older launcher would drop the
	# address entirely and nothing else here would notice.
	l2="$(mktemp -d)/libra2-launcher2"
	debugfs -R "dump /usr/bin/libra2-launcher2 ${l2}" "${img}" >/dev/null 2>&1
	if [ -s "${l2}" ]; then
		l2_strings="$(strings "${l2}" 2>/dev/null || true)"
		assert_contains "the image's launcher carries the About network band" \
			"${l2_strings}" "NETWORK"
		# Round 9e (DEVIATIONS 332) made this a labelled row in stock's
		# Device information style, so the fixed text is the label and the
		# value is the login itself, checked two lines down.
		assert_contains "and has the SSH row" "${l2_strings}" "SSH"
		# The honest states, which are the point of reading the interface
		# rather than printing what layout.conf wished for. These are the
		# literal halves of the format strings, which is how they appear
		# in a Rust binary: the interface name is substituted at run time,
		# so only the fixed text is here to find.
		assert_contains "and can say the interface has no address" \
			"${l2_strings}" " has no address"
		assert_contains "and offers a login only when there is one" \
			"${l2_strings}" "root@"
	else
		fail "could not dump /usr/bin/libra2-launcher2 out of the image"
	fi
	rm -rf "$(dirname "${l2}")"
	# One kernel release with a modules.dep: the thing S20's modprobe needs.
	moddir="$(debugfs -R "ls -p /lib/modules" "${img}" 2>/dev/null |
		awk -F/ '$6 != "" && $6 != "." && $6 != ".." { print $6 }' | head -1)"
	if [ -n "${moddir}" ] &&
		img_has "/lib/modules/${moddir}/modules.dep"; then
		pass "image carries /lib/modules/${moddir} with modules.dep"
	else
		fail "image has no depmod-processed module tree under /lib/modules"
	fi
	# And the frontlight driver S20 asks for by name is actually in there.
	# The tree can say CONFIG_BACKLIGHT_AW99703=m all it likes; only the
	# image says whether modprobe will find anything at boot.
	if [ -n "${moddir}" ] &&
		img_has "/lib/modules/${moddir}/kernel/drivers/video/backlight/aw99703.ko"; then
		pass "image carries aw99703.ko for S20 to load"
	else
		fail "image has no aw99703.ko - the frontlight would be dark on every boot; rebuild with ./mainline/mkp1.sh on the Mac"
	fi

	# The round 6c-2 fix, read out of the IMAGE rather than the tree, for
	# exactly the reason the retired splash is checked this way: p1 is
	# built from out/rootfs.tar plus the mainline overlay, and an image
	# assembled from stale inputs would carry an S20 that still loads only
	# two modules. A frontlight fix that is in the tree and not in the
	# image is worse than none, because it reports as done.
	img_s20="$(debugfs -R "cat /etc/init.d/S20libra2-display" "${img}" 2>/dev/null || true)"
	if [ -z "${img_s20}" ]; then
		fail "could not read /etc/init.d/S20libra2-display out of the image"
	else
		assert_contains "the image's S20 loads the frontlight driver" \
			"${img_s20}" "modprobe aw99703"
		assert_contains "and gives it a level rather than leaving the power-on one" \
			"${img_s20}" "FRONTLIGHT_BOOT_DEFAULT=200"
		assert_contains "on the cool channel" "${img_s20}" "FRONTLIGHT_COOL=1-0036"
		# Round 6c-3, read out of the image for the same reason: an S20 that
		# writes cool only ships a panel at whatever warm powered on at,
		# which on the dev unit was full scale.
		# shellcheck disable=SC2016  # the needles ARE literal S20 text
		assert_contains "and writes the warm channel too" \
			"${img_s20}" 'bl_warm="/sys/class/backlight/${FRONTLIGHT_WARM}"'
		# shellcheck disable=SC2016  # ditto
		assert_contains "sending it a literal 0, before cool goes up" \
			"${img_s20}" '0 > "${bl_warm}/brightness"'
		assert_contains "and it still loads the display stack in order" \
			"${img_s20}" "modprobe fp9931"
	fi

	# Round 14f: S45libra2-power in the IMAGE, which is the only place that
	# can answer this. The tree can be clean while the image on disk still
	# carries the stub, because out/rootfs.tar is baked by Buildroot
	# separately and the p1 build lays the overlay over it - which is the
	# same argument the retired splash and the retired text reader above
	# are checked by. A neutered S45 here is a device that never sleeps and
	# no failing assertion anywhere else.
	img_s45="$(debugfs -R "cat /etc/init.d/S45libra2-power" "${img}" 2>/dev/null || true)"
	if [ -z "${img_s45}" ]; then
		fail "the image has no /etc/init.d/S45libra2-power: nothing would start libra2-powerd and this device would never sleep on its own"
	else
		assert_not_contains "the image's S45 is not the neutered stub" \
			"${img_s45}" "NEUTERED"
		assert_contains "it starts libra2-powerd" \
			"${img_s45}" "DAEMON=/usr/sbin/libra2-powerd"
		# shellcheck disable=SC2016  # the needle IS literal script text
		assert_contains "in the background, with its pidfile" \
			"${img_s45}" '"${DAEMON}" -B -p "${PIDFILE}"'
		assert_contains "and finds its input nodes by capability" \
			"${img_s45}" "for what in touch pagekeys powerkey"
		# The exact file the repo carries, not merely one that looks
		# like it. This is what makes the re-stage real rather than a
		# hope about how old out/rootfs.tar is.
		if [ "${img_s45}" = "$(cat "${power}")" ]; then
			pass "and it is byte for byte the repo's S45libra2-power"
		else
			fail "the image's S45libra2-power is not the repo's: rebuild with ./mainline/mkp1.sh"
		fi
	fi
	# The four things that script hands the daemon, in the image rather
	# than in the staging tree.
	for path in /usr/sbin/libra2-powerd /usr/sbin/pm /sbin/poweroff \
		/usr/bin/libra2-input; do
		if img_has "${path}"; then
			pass "the image carries ${path}, which S45libra2-power needs"
		else
			fail "the image has no ${path}: S45libra2-power would start a power manager that cannot do the job"
		fi
	done

	# Round 5c-2: KOReader is present-or-skipped, never half-shipped. The
	# manifest records which build this was; the image must agree with it.
	if grep -q "^# KOReader: BUNDLED" "${OUT}/p1-manifest.txt" 2>/dev/null; then
		for path in /apps/koreader/app.conf /apps/koreader/koreader-launch.sh \
			/apps/koreader/koreader/luajit /apps/koreader/koreader/reader.lua \
			/apps/koreader/glibc/ld-linux-armhf.so.3 \
			/apps/koreader/glibc/libc.so.6 /lib/ld-linux-armhf.so.3; do
			if img_has "${path}"; then
				pass "image contains ${path}"
			else
				fail "manifest says KOReader is bundled but the image lacks ${path}"
			fi
		done
	else
		if img_has "/apps/koreader/app.conf"; then
			fail "image carries /apps/koreader but the manifest does not say BUNDLED - mismatched artefacts"
		else
			skip "this image was built without the KOReader payload (manifest agrees; fetch + rebuild to include it)"
		fi
	fi
	# Round 7i: what the image calls itself, and the pair fastfetch reads.
	osrel="$(debugfs -R "cat /usr/lib/os-release" "${img}" 2>/dev/null)"
	p1_name="$(tr -d '\r\n' <"${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name" 2>/dev/null || true)"
	if [ -n "${p1_name}" ]; then
		assert_contains "the image says what it is called" "${osrel}" "NAME=\"${p1_name}\""
		assert_contains "and PRETTY_NAME carries the version and the build number" \
			"${osrel}" "PRETTY_NAME=\"${p1_name} ${version} (build "
	fi
	assert_contains "ID is machine readable" "${osrel}" "ID=$(printf '%s' "${p1_name}" | tr '[:upper:]' '[:lower:]')"
	assert_contains "and it points at the project" "${osrel}" "HOME_URL=\"https://einkhub.com\""
	assert_not_contains "the image no longer introduces itself as Buildroot" \
		"${osrel}" "NAME=Buildroot"

	# The build number in os-release and the one in the launcher's release
	# file are written by the same run and must not be able to disagree.
	rel_p1="$(debugfs -R "cat /etc/libra2-linux-release" "${img}" 2>/dev/null)"
	bn_rel="$(printf '%s\n' "${rel_p1}" | sed -n 's/^LIBRA2_LINUX_BUILD_NUMBER="\([0-9]*\)"$/\1/p')"
	bn_os="$(printf '%s\n' "${osrel}" | sed -n 's/^BUILD_ID="\([0-9]*\)"$/\1/p')"
	if [ -n "${bn_rel}" ] && [ "${bn_rel}" = "${bn_os}" ]; then
		pass "both identity files agree on the build number (${bn_os})"
	else
		fail "the release file says '${bn_rel}' and os-release says '${bn_os}'"
	fi

	for path in /usr/bin/fastfetch /etc/fastfetch/config.jsonc /etc/fastfetch/logo.txt; do
		if img_has "${path}"; then
			pass "image contains ${path}"
		else
			fail "image does not contain ${path} - rebuild the rootfs, then ./mainline/mkp1.sh"
		fi
	done

	logo_img="$(debugfs -R "cat /etc/fastfetch/logo.txt" "${img}" 2>/dev/null)"
	logo_rows="$(printf '%s\n' "${logo_img}" | grep -c . || true)"
	assert_eq "the logo in the image is 16 rows" "16" "${logo_rows}"

	# Reader round 6. Present or skipped, so an image built before the
	# WordNet fetch says so rather than failing; what must never happen is
	# some of the four files. The licence is one of the four because it is a
	# condition of shipping the other three.
	if img_has /usr/share/dict/wordnet/wordnet.ifo; then
		for path in /usr/share/dict/wordnet/wordnet.idx \
			/usr/share/dict/wordnet/wordnet.dict \
			/usr/share/dict/wordnet/LICENSE; do
			if img_has "${path}"; then
				pass "image contains ${path}"
			else
				fail "the image has the dictionary's .ifo but not ${path}, which is a half written dictionary"
			fi
		done
		wn_ifo="$(debugfs -R "cat /usr/share/dict/wordnet/wordnet.ifo" "${img}" 2>/dev/null)"
		assert_contains "the shipped .ifo is a StarDict one" "${wn_ifo}" \
			"StarDict's dict ifo file"
		assert_contains "at the version the converter writes" "${wn_ifo}" \
			"version=2.4.2"
		assert_contains "with one plain text meaning per word" "${wn_ifo}" \
			"sametypesequence=m"
		assert_contains "and it is WordNet 3.1" "${wn_ifo}" "bookname=WordNet 3.1"
		wn_lic="$(debugfs -R "cat /usr/share/dict/wordnet/LICENSE" "${img}" 2>/dev/null)"
		assert_contains "and Princeton's licence rides with it" "${wn_lic}" \
			"WordNet 3.1 Copyright 2011 by Princeton University."
		assert_contains "disclaimer and all" "${wn_lic}" \
			"THIS SOFTWARE AND DATABASE IS PROVIDED"
	else
		skip "this image carries no dictionary (built before ./mainline/reader/fetch.sh brought WordNet in; rebuild with ./mainline/mkp1.sh)"
	fi

	# Reader round 10. Present or skipped, as the dictionary is. What must
	# never happen is a family with a face missing: the reader would find
	# three of the four and set the fourth in something else.
	if img_has /usr/share/fonts/reader/Gelasio/Gelasio-Regular.ttf; then
		for path in \
			/usr/share/fonts/reader/Gelasio/Gelasio-Italic.ttf \
			/usr/share/fonts/reader/Gelasio/Gelasio-Bold.ttf \
			/usr/share/fonts/reader/Gelasio/Gelasio-BoldItalic.ttf \
			/usr/share/fonts/reader/Gelasio/OFL.txt \
			/usr/share/fonts/reader/Literata/Literata-Regular.ttf \
			/usr/share/fonts/reader/Literata/OFL.txt \
			/usr/share/fonts/reader/Cabin/Cabin-Regular.ttf \
			/usr/share/fonts/reader/Cabin/OFL.txt \
			/usr/share/fonts/reader/ZillaSlab/ZillaSlab-Regular.ttf \
			/usr/share/fonts/reader/ZillaSlab/OFL.txt \
			/usr/share/fonts/reader/SourceSerif4/SourceSerif4-Regular.ttf \
			/usr/share/fonts/reader/SourceSerif4/LICENSE.md \
			/usr/share/fonts/reader/CrimsonPro/CrimsonPro-Regular.ttf \
			/usr/share/fonts/reader/CrimsonPro/OFL.txt; do
			if img_has "${path}"; then
				pass "image contains ${path}"
			else
				fail "the image has one reading face but not ${path}, which is a family with a hole in it"
			fi
		done
		gel_lic="$(debugfs -R "cat /usr/share/fonts/reader/Gelasio/OFL.txt" "${img}" 2>/dev/null)"
		assert_contains "and the OFL rides with the family" "${gel_lic}" \
			"SIL Open Font License, Version 1.1"
	else
		skip "this image carries no reading faces (built before ./mainline/reader/fetch.sh brought them in; rebuild with ./mainline/mkp1.sh)"
	fi

	# ROUND 25: /apps/koreader IS NOT IN THIS IMAGE, and this is the
	# assertion that says so rather than a comment claiming it. The app is
	# 90 MiB of a 238 MiB partition and it moved to an ext4 image on the
	# card (docs/apps.md section 2). What must still be here is the reader,
	# which is a system app and stays on p1.
	if img_has /apps/koreader; then
		fail "the image still carries /apps/koreader - round 25 put KOReader in out/koreader.img for the card, and 90 MiB of p1 is the whole reason"
	else
		pass "the image does not carry /apps/koreader: the app is on the card"
	fi
	if img_has /apps/reader; then
		pass "and /apps/reader is still on p1, where a system app belongs"
	else
		skip "this image carries no /apps/reader (built without out/reader/libra2-reader)"
	fi

	# ROUND 26: FILES IS ON P1 TOO, and it is the same shape as the reader -
	# a manifest and a wrapper in git, and a static binary built outside the
	# p1 build. Present or skipped, never half shipped: what must never
	# happen is a tile whose exec cannot run, so the binary is asked for by
	# name rather than inferred from the app directory being there.
	if img_has /apps/files; then
		for path in /apps/files/app.conf /apps/files/libra2-files-launch.sh \
			/apps/files/libra2-files; do
			if img_has "${path}"; then
				pass "image contains ${path}"
			else
				fail "the image has /apps/files and no ${path}, so the tile is there and nothing runs"
			fi
		done
		# THE SIZE, out of the image itself. A truncated or a stale binary
		# passes every presence check there is, and the one number that can
		# say which binary this is is the length of the one the build put
		# in. Compared with out/files/libra2-files when that is on this
		# machine, because they are the same file by the build's own rule
		# (build-p1-image.sh copies it in), and held to being a real binary
		# rather than an empty inode when it is not.
		files_bytes="$(debugfs -R "stat /apps/files/libra2-files" "${img}" 2>/dev/null |
			sed -n 's/.*Size: \([0-9][0-9]*\).*/\1/p' | head -1)"
		if [ -n "${files_bytes}" ] && [ "${files_bytes}" -gt 0 ]; then
			pass "the Files binary in the image is ${files_bytes} bytes"
		else
			fail "the Files binary in the image has no size the image will admit to"
		fi
		if [ -f "${OUT}/files/libra2-files" ]; then
			assert_eq "and it is the binary ./mainline/build-files.sh made" \
				"$(stat -c%s "${OUT}/files/libra2-files")" "${files_bytes}"
		else
			skip "out/files/libra2-files is not on this machine to compare the image's copy with"
		fi
	else
		skip "this image carries no /apps/files (built without out/files/libra2-files)"
	fi
	# The interp symlink is written whether or not this build had a payload
	# cache, and it points into the mount rather than into p1.
	interp="$(debugfs -R "stat /lib/ld-linux-armhf.so.3" "${img}" 2>/dev/null || true)"
	assert_contains "the interp symlink points at the card image's own loader" \
		"${interp}" "/apps-user/koreader/glibc/ld-linux-armhf.so.3"
else
	skip "no debugfs here to inspect the image contents"
fi

heading "round 25: the app image built beside p1, not inside it"

# WHAT THIS SECTION IS FOR. KOReader is 90 MiB and p1 is a fixed 256. The p1
# build assembles the app exactly as it always did and then packs it into an
# ext4 image of its own, out/koreader.img, which libra2-update and the
# finisher put on the card and libra2-appmount loop-mounts read-only at
# /apps-user/koreader (docs/apps.md section 2, docs/round-25-koreader-card.md).
#
# READ WITH debugfs AND NOT WITH mount, for the reason every other read of an
# image in this file gives: a loop mount needs a privileged container and this
# suite does not have one. tests/93-appmount.sh does mount it, for real, on a
# scratch loop device, because that test is about the mounting.
card_img="${OUT}/koreader.img"
if [ ! -f "${card_img}" ]; then
	skip "out/koreader.img is not on this machine (built beside p1 by ./mainline/mkp1.sh when the payload cache is there)"
elif ! command -v debugfs >/dev/null 2>&1; then
	skip "no debugfs here to inspect out/koreader.img"
else
	assert_eq "it is an ext filesystem (superblock magic at 0x438)" \
		"53ef" "$(hex_at "${card_img}" 1080 2)"
	# No journal, because it is written once by the build and mounted
	# read-only for ever after. debugfs -R features prints the set.
	card_features="$(debugfs -R features "${card_img}" 2>/dev/null || true)"
	assert_not_contains "and it carries no journal" "${card_features}" "has_journal"

	card_has() {
		case "$(debugfs -R "stat $1" "${card_img}" 2>/dev/null)" in
		*"Inode:"*) return 0 ;;
		*) return 1 ;;
		esac
	}
	# The contract's own minimum, plus the two things the wrapper cannot
	# start without: the payload's luajit and the glibc loader it is run
	# through. An image missing any of these is a tile that does nothing.
	for path in /app.conf /koreader-launch.sh /payload.conf /app-version \
		/koreader/reader.lua /koreader/luajit \
		/koreader/frontend/libra2seed.lua \
		/koreader/COPYING \
		/glibc/ld-linux-armhf.so.3 /glibc/libc.so.6 \
		/koreader-seed/home/settings.reader.lua; do
		if card_has "${path}"; then
			pass "the app image contains ${path}"
		else
			fail "the app image does not contain ${path}"
		fi
	done
	# And the plugin round 25 took out is not in it.
	if card_has /koreader/plugins/simpleui.koplugin; then
		fail "the app image still carries simpleui.koplugin"
	else
		pass "the app image carries no simpleui.koplugin"
	fi
	if card_has /koreader/plugins/autosuspend.koplugin; then
		pass "and it does carry autosuspend.koplugin, which sleeps a book"
	else
		fail "the app image has no autosuspend.koplugin - nothing sleeps a book on an idle timer"
	fi
	# The manifest the launcher reads, out of the image itself rather than
	# out of the source tree, so a build that shipped a different one would
	# be caught here.
	card_conf="$(debugfs -R "cat /app.conf" "${card_img}" 2>/dev/null || true)"
	assert_contains "its manifest names the app" "${card_conf}" "name=KOReader"
	assert_contains "and the exec the launcher runs" "${card_conf}" \
		"exec=koreader-launch.sh"
	# The image's own name decides the mount point, so the name and the
	# manifest have to agree with what payload.conf asked for.
	assert_contains "payload.conf names the image the build made" \
		"$(cat "${koapp}/payload.conf" 2>/dev/null || true)" \
		"PAYLOAD_IMAGE=koreader.img"

	# ROUND 25b: THE IMAGE SAYS WHAT IT IS.
	#
	# An app on a card has to be able to answer that, because nothing else
	# can: the file is an ext4 filesystem the updater does not mount, the card
	# carries no record of where an image came from, and a release's manifest
	# can only say what it OFFERS. So the version is at the image's root,
	# libra2-appmount has it mounted read-only at every launcher start, and
	# `libra2-update apps` reads it there and compares it with the manifest's.
	#
	# APP_VERSION is composed ONCE, by the build, and this is the one place it
	# is written: two readers comparing strings composed in two places is how
	# a device comes to think it is out of date for ever.
	card_version="$(debugfs -R "cat /app-version" "${card_img}" 2>/dev/null || true)"
	assert_contains "the image carries its own name" "${card_version}" "APP_NAME=koreader"
	assert_contains "the upstream pin it was built from" "${card_version}" \
		"APP_UPSTREAM=$(sed -n 's/^PAYLOAD_STAMP=//p' "${koapp}/payload.conf" | head -1)"
	assert_contains "this build's own number, taken from the p1 manifest beside it" \
		"${card_version}" \
		"APP_STAMP=$(sed -n 's/^# Build number: //p' "${OUT}/p1-manifest.txt" 2>/dev/null | head -1)"
	assert_contains "and the one composed string every reader of it compares" \
		"${card_version}" "APP_VERSION="
	# And the licence a reader is shown on the Add apps page before they
	# download 90 MB of somebody else's software. The NAME is in the manifest
	# and in this file; the TEXT is /koreader/COPYING above, inside the image,
	# where the licence itself says it should be.
	assert_contains "its manifest names the licence the Add apps page draws" \
		"${card_conf}" "licence=AGPL-3.0"
	assert_contains "and the version file carries it too" "${card_version}" \
		"APP_LICENCE=AGPL-3.0"

	# Sized to the tree rather than to a number somebody typed: the image is
	# smaller than p1 and bigger than its own contents, and both halves are
	# worth asserting because a fixed size here would either waste a card or
	# refuse to build the day the payload grows.
	# THE LINE tools/release.sh READS, and it is here because a release cannot
	# open an ext4 image on the machine that stages it. Everything the release
	# manifest needs about this image is written by the build that made it,
	# tab separated: the stem, the image, its size, the title, the version, the
	# licence and the blurb.
	card_line="$(grep -F "$(printf '# Card app\tkoreader\t')" "${OUT}/p1-manifest.txt" 2>/dev/null || true)"
	if [ -n "${card_line}" ]; then
		pass "the p1 manifest carries the line the release pipeline reads"
	else
		fail "the p1 manifest has no '# Card app' line, so tools/release.sh could not describe the image"
	fi
	assert_contains "and it names the image" "${card_line}" "koreader.img"
	assert_contains "and its size, which is what proves it is this build's" \
		"${card_line}" "$(stat -c%s "${card_img}")"
	assert_contains "and the licence the Add apps page draws" "${card_line}" "AGPL-3.0"

	card_bytes="$(stat -c%s "${card_img}")"
	if [ "${card_bytes}" -lt "$((ROOTFS_SIZE_MIB * 1024 * 1024))" ]; then
		pass "the app image is smaller than p1 would have been (${card_bytes} bytes)"
	else
		fail "the app image is ${card_bytes} bytes, which is no better than carrying it on p1"
	fi
fi

finish

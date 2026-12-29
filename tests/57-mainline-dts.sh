#!/usr/bin/env bash
#
# mainline/dts/imx6sll-kobo-libra2.dts describes hardware nobody upstream has
# a device for, so the only defence against a wrong number is knowing where
# every number came from. This file enforces that discipline mechanically, and
# then checks the handful of values that would be catastrophic to get wrong.
#
# The provenance rule: every node in the top two levels of the tree must be
# preceded by a comment carrying "PROVENANCE:" and exactly one of
# copied-from-sibling, derived-from-measurement or UNVERIFIED.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

dts="${REPO}/mainline/dts/imx6sll-kobo-libra2.dts"

heading "the device tree exists and is where the build looks for it"

assert_file "mainline/dts/imx6sll-kobo-libra2.dts" "${dts}"
[ -f "${dts}" ] || {
	finish
	exit
}

heading "every node in the top two levels declares its provenance"

# Structural containers whose contents the parent's marker already covers.
# Anything else at depth 1 or 2 has to say where it came from.
lint="$(awk '
	function reset() { cbuf = "" }
	BEGIN { depth = 0; in_comment = 0; reset(); bad = 0 }

	# Inside a block comment: keep collecting, and nothing else applies.
	in_comment {
		cbuf = cbuf " " $0
		if ($0 ~ /\*\//) in_comment = 0
		next
	}

	# A comment opening.
	/^[ \t]*\/\*/ {
		cbuf = cbuf " " $0
		if ($0 !~ /\*\//) in_comment = 1
		next
	}
	/^[ \t]*\/\// { cbuf = cbuf " " $0; next }

	# A blank line breaks the association between a comment and a node.
	/^[ \t]*$/ { reset(); next }

	# A node closing.
	/^[ \t]*\};[ \t]*$/ { depth--; reset(); next }

	# A node opening: ends in "{", and is not a property assignment.
	/\{[ \t]*$/ && !/= *</ {
		line = $0
		sub(/^[\t ]+/, "", line)
		name = line
		sub(/[ \t]*\{[ \t]*$/, "", name)
		sub(/^[a-zA-Z0-9_]+:[ \t]*/, "", name)

		required = (depth <= 1 && name != "/")
		if (name == "timing" || name == "regulators" || name == "trips")
			required = 0

		if (required) {
			if (cbuf !~ /PROVENANCE:[ \t]*(copied-from-sibling|derived-from-measurement|UNVERIFIED)/) {
				printf "%d: %s has no PROVENANCE marker\n", NR, name
				bad++
			}
		}
		depth++
		reset()
		next
	}

	{ reset() }
	END { exit (bad > 0) }
' "${dts}")"

if [ -z "${lint}" ]; then
	pass "every node group carries a PROVENANCE marker"
else
	fail "nodes without a PROVENANCE marker:"
	printf '%s\n' "${lint}" | sed 's/^/          /'
fi

# The file's own header explains the three markers by example, so counting
# markers over the whole file would count the legend as if it annotated
# something. Everything from /dts-v1/; onwards is the tree itself.
tree_only="$(awk '/^\/dts-v1\/;/ { on = 1 } on' "${dts}")"

# The three markers are a closed set. A typo in one is a node that looks
# annotated and is not, which is worse than one that is obviously bare.
strays="$(printf '%s\n' "${tree_only}" | grep -n 'PROVENANCE:' |
	grep -v 'PROVENANCE:[[:space:]]*\(copied-from-sibling\|derived-from-measurement\|UNVERIFIED\)' || true)"
if [ -z "${strays}" ]; then
	pass "no PROVENANCE marker uses a tag outside the three"
else
	fail "PROVENANCE markers with an unknown tag:"
	printf '%s\n' "${strays}" | sed 's/^/          /'
fi

for tag in copied-from-sibling derived-from-measurement UNVERIFIED; do
	n="$(printf '%s\n' "${tree_only}" | grep -c "PROVENANCE:[[:space:]]*${tag}" || true)"
	if [ "${n}" -gt 0 ]; then
		pass "${n} node group(s) marked ${tag}"
	else
		fail "no node group is marked ${tag}; the discipline has stopped meaning anything"
	fi
done

# Every copied node has to name the file it was copied from, or the marker is
# an assertion with nothing behind it.
bare="$(printf '%s\n' "${tree_only}" |
	grep -n 'PROVENANCE:[[:space:]]*copied-from-sibling[[:space:]]*$' || true)"
if [ -z "${bare}" ]; then
	pass "every copied-from-sibling marker names its sibling"
else
	fail "copied-from-sibling with no file named:"
	printf '%s\n' "${bare}" | sed 's/^/          /'
fi

heading "nothing is left half-written"

for word in TODO FIXME XXX; do
	if grep -q "${word}" "${dts}"; then
		fail "the device tree still contains a ${word}"
	else
		pass "no ${word}"
	fi
done

heading "the board identity"

body="$(cat "${dts}")"
assert_contains "model is the Libra 2" "${body}" 'model = "Kobo Libra 2"'
assert_contains "compatible names the board and the SoC" "${body}" \
	'compatible = "kobo,libra2", "fsl,imx6sll"'

heading "chips this device does not have are absent"

# Kobo's published E70K14 device trees describe a different hardware revision
# from the one in front of us: docs/mainline.md section 2. If one of these
# ever appears here, somebody has copied from the wrong source.
for chip in ricoh rc5t619 lm3630a cyttsp tt21000 tps6518x sy7636 focaltech; do
	if grep -qi "compatible.*${chip}" "${dts}"; then
		fail "a ${chip} node is present; this device does not have one"
	else
		pass "no ${chip} node"
	fi
done

heading "the chips it does have"

assert_contains "ROHM BD71828 main PMIC" "${body}" 'compatible = "rohm,bd71828"'
assert_contains "FitiPower JD9930 EPD PMIC, with the fp9931 fallback the driver matches" \
	"${body}" 'compatible = "fitipower,jd9930", "fitipower,fp9931"'
assert_contains "the touch controller, typed HID-over-I2C since round 5b" \
	"${body}" 'compatible = "hid-over-i2c"'
assert_contains "Awinic AW99703 backlight" "${body}" 'compatible = "awinic,aw99703"'

heading "round 5b: the touch node is typed i2c-hid, its field-proven wiring untouched"

# Section 16 of docs/kernel-boot-experiments.md: finger-correlated
# "elants_i2c 1-0010: unknown packet 3f 00 01 07" lines proved the wiring
# (INT, I2C link, address, reset polarity, pinmux) and disproved the elants
# protocol: the controller speaks Elan's HID-over-I2C dialect (vendor
# HID_I2C_FINGER_HEADER 0x3F, elants_i2c.c:123,:2450). Round 5b changes the
# node's TYPE, not its wiring; these assertions pin both halves of that
# sentence. The compatible choice (generic hid-over-i2c, not
# i2c-hid-of-elan) is argued in DEVIATIONS item 153.
touch_block="$(awk '/touchscreen@10 \{/,/\};/' "${dts}")"
assert_contains "the elants typing is retired" "${touch_block}" \
	'compatible = "hid-over-i2c"'
assert_not_contains "no node carries the ekth3500 compatible any more" \
	"${body}" 'compatible = "elan,ekth3500"'
assert_contains "the HID descriptor sits at the Elan-standard 0x0001" \
	"${touch_block}" 'hid-descr-addr = <0x0001>'
assert_contains "the field-proven 5 ms reset-assert pulse is kept" \
	"${touch_block}" 'post-power-on-delay-ms = <5>'
# Round 5b' (section 26 of docs/kernel-boot-experiments.md): the descriptor
# fetch and identity worked, the report engine never started: the generic
# transport talked to the controller inside its post-reset firmware boot
# window. 300 ms is Elan's own number (every Elan entry in
# i2c-hid-of-elan.c, :157,:165) and the vendor's own boot-completion wait
# (vendor elants_i2c.c:1408-1409); the property reaches the driver through
# the 0009 patch. Losing this line brings section 26 back: five input
# devices and eternal silence. DEVIATIONS items 157-160.
assert_contains "the round 5b' post-reset firmware-boot delay" \
	"${touch_block}" 'post-reset-deassert-delay-ms = <300>'
# Round 14o part C: the 300 ms above was being paid on every wake as well as
# at probe. i2c_hid_core_suspend powers a controller down whenever it is not a
# wakeup source, which asserts TP_RST, and the power_up on the way back
# releases reset and sleeps that property before a byte of I2C, so the touch
# firmware was rebooted and waited for on every press of the power key: 399,063
# us of a 410 ms "PM: resume devices took" on the working reader. This property
# asks the core for the path it already takes for a wakeup source, HID SLEEP in
# and HID PWR_ON out, and it reaches the driver through the 0038 patch.
assert_contains "the round 14o keep-power-across-a-suspend property" \
	"${touch_block}" 'keep-power-in-suspend;'
# And NOT the property that would have bought the same skip with a wake source
# attached to it: wakeup-source arms the INT line, so a finger on the glass or
# a bag pressing it would take the device out of deep sleep.
assert_not_contains "and not wakeup-source, which would wake the device on a touch" \
	"${touch_block}" 'wakeup-source'
assert_contains "the I2C address that fired packets" "${touch_block}" \
	'reg = <0x10>'
assert_contains "TP_INT stays gpio4 24" "${touch_block}" \
	'interrupt-parent = <&gpio4>'
assert_contains "at the proven low polarity, level-typed for i2c-hid" \
	"${touch_block}" 'interrupts = <24 IRQ_TYPE_LEVEL_LOW>'
assert_not_contains "and no longer edge-typed" "${touch_block}" \
	'IRQ_TYPE_EDGE_FALLING'
assert_contains "TP_RST stays gpio4 18 active low" "${touch_block}" \
	'reset-gpios = <&gpio4 18 GPIO_ACTIVE_LOW>'
assert_contains "the touch pinctrl group still rides the node" \
	"${touch_block}" 'pinctrl-0 = <&pinctrl_touch_gpio>'
touch_pins="$(awk '/pinctrl_touch_gpio: touch-gpiogrp \{/,/\};/' "${dts}")"
assert_contains "the TP_INT pad keeps its measured setting" "${touch_pins}" \
	'MX6SLL_PAD_GPIO4_IO24__GPIO4_IO24	0x17059'
assert_contains "the TP_RST pad keeps its measured setting" "${touch_pins}" \
	'MX6SLL_PAD_GPIO4_IO18__GPIO4_IO18	0x10059'

heading "the values that would be expensive to get wrong"

# root=/dev/mmcblk0p1 depends on the internal card being mmc0. If this ever
# says usdhc1, as the Libra H2O's device tree does, the rootfs moves.
assert_contains "mmc0 is usdhc2, the internal card" "${body}" "mmc0 = &usdhc2"
assert_contains "mmc1 is usdhc3, the WiFi SDIO card" "${body}" "mmc1 = &usdhc3"
# All three, so nothing is left pointing at a controller that already has an
# alias: imx6sll.dtsi numbers them the other way round.
assert_contains "mmc2 is usdhc1, so no controller has two aliases" "${body}" \
	"mmc2 = &usdhc1"

# And prove it on the built device tree rather than only in the source, if the
# build has been run.
if [ -f "${OUT}/mainline/imx6sll-kobo-libra2.dtb" ] && command -v dtc >/dev/null 2>&1; then
	# Decode ONCE into a variable, and grep the variable rather than a
	# pipeline. This file runs under `set -o pipefail`, and a `grep -q`
	# at the end of a pipe exits the instant it matches: dtc is then
	# killed writing to the closed pipe, the pipeline reports 141
	# (128+SIGPIPE), and pipefail turns a passing assertion into a
	# failing one. That is not hypothetical: the post-reset assertion
	# below used to be exactly that shape and flaked in 6 of 25 runs on
	# this bench, each time printing "out/mainline predates round 5b',
	# rebuild" at a tree that was perfectly current. A test that tells
	# you to redo a cross-machine kernel build one time in four is worse
	# than no test. Nothing downstream may reintroduce a `grep -q` here.
	built_dts="$(dtc -I dtb -O dts "${OUT}/mainline/imx6sll-kobo-libra2.dtb" 2>/dev/null)"

	built="$(printf '%s\n' "${built_dts}" |
		sed -n '/aliases {/,/};/p' | grep -c '= "/soc/bus@2100000/mmc@2198000"')"
	assert_eq "the built tree gives usdhc3 exactly one mmc alias" "1" "${built}"

	# Round 5b', artefact side, under the item-99 stale-artefact contract:
	# the 300 ms fix rides the DTB, not the zImage (the built driver has
	# parsed post-reset-deassert-delay-ms all along; only the comment and
	# binding forbade it, which is what the 0009 patch changes). A DTB
	# built before round 5b' boots kernel #15 over again: section 26
	# verbatim. This failure names the one action and clears on the next
	# ./mainline/build.sh.
	case "${built_dts}" in
	*post-reset-deassert-delay-ms*)
		pass "the built DTB carries the round 5b' post-reset delay"
		;;
	*)
		fail "the built DTB lacks post-reset-deassert-delay-ms: out/mainline predates round 5b', rebuild with ./mainline/build.sh"
		;;
	esac

	# Round 14o part C, artefact side, under the same contract: the
	# keep-power property rides the DTB, and a DTB built before this round
	# spends 399 ms of every wake rebooting the touch firmware. Read out of
	# the touch node rather than the whole tree, so that the property
	# landing on some other node would not pass. Decoded once above; no
	# pipeline, per DEVIATIONS 208.
	built_touch="$(printf '%s\n' "${built_dts}" |
		sed -n '/touchscreen@10 {/,/};/p')"
	case "${built_touch}" in
	*keep-power-in-suspend*)
		pass "the built DTB's touch node keeps its power across a suspend"
		;;
	*)
		fail "the built DTB's touch node lacks keep-power-in-suspend: out/mainline predates round 14o, rebuild with ./mainline/build.sh"
		;;
	esac

	# Round 7d, artefact side, under the item-99 stale-artefact contract.
	# 0x7270e00 is 120,000,000, and it has to appear as an
	# assigned-clock-rate rather than only as the timing block's
	# clock-frequency, which has read 120 MHz since round 3 while the
	# hardware ran at 101.6. Decoded once into built_dts above; no
	# pipeline here, per DEVIATIONS 208.
	built_epdc="$(printf '%s\n' "${built_dts}" |
		sed -n '/epdc@20f4000 {/,/^\t\t\t};/p')"
	assert_contains "the built DTB assigns the EPDC clock rate" \
		"${built_epdc}" "assigned-clock-rates = <0x00 0x7270e00>"
	assert_contains "the built DTB assigns the EPDC clock parent" \
		"${built_epdc}" "assigned-clock-parents"

	# The PMIC's power-off duty, checked on the artefact because that is
	# what the board boots. Without this property rohm-bd71828.c never
	# assigns pm_power_off (drivers/mfd/rohm-bd71828.c:1043-1050) and every
	# power-off halts instead. It has been in the source and in the flown
	# DTB all along and nothing guarded it; now something does.
	case "${built_dts}" in
	*system-power-controller*)
		pass "the built DTB makes the bd71828 the system power controller"
		;;
	*)
		fail "the built DTB has no system-power-controller: rohm-bd71828.c will leave pm_power_off NULL and poweroff will halt"
		;;
	esac
fi

# The panel timings are panel_modes[16] out of the vendor driver, selected by
# the measured hwconfig.bDisplayResolution=16 and confirmed by the mode name
# the running kernel prints. Each of these is transcribed by hand from
# mxc_epdc_v2_fb.c, which is exactly the kind of thing a typo hides in.
assert_contains "EPDC clock is ed070kh3_mode.pixclock" "${body}" "clock-frequency = <120000000>"
assert_contains "EPDC hactive" "${body}" "hactive = <1680>"
assert_contains "EPDC vactive" "${body}" "vactive = <1264>"
assert_contains "EPDC hback-porch is left_margin" "${body}" "hback-porch = <24>"
assert_contains "EPDC hfront-porch is right_margin" "${body}" "hfront-porch = <200>"
assert_contains "EPDC hsync-len" "${body}" "hsync-len = <36>"
assert_contains "EPDC vback-porch is upper_margin" "${body}" "vback-porch = <4>"
assert_contains "EPDC vfront-porch is lower_margin" "${body}" "vfront-porch = <14>"
assert_contains "EPDC vsync-len" "${body}" "vsync-len = <1>"
assert_contains "EPDC gdclk-hp-offs is GDCLK_HP" "${body}" "gdclk-hp-offs = <912>"
assert_contains "EPDC gdsp-offs is GDSP_OFF" "${body}" "gdsp-offs = <611>"
assert_contains "EPDC gdclk-offs" "${body}" "gdclk-offs = <59>"
assert_contains "EPDC num-ce is 1, not the 6 inch panel's 3" "${body}" "num-ce = <1>"

# Round 4c (docs/plans/round-4c-line-drive.md): the panel's 16-bit source
# bus, measured twice over: hwcfg.bin byte 51 (bDisplayBusWidth = 1, "16
# bits", vendor ntx_hwconfig.h:60 / mxc_epdc_v2_fb.c:2364-2380) and the
# 8.0-fb-px 50%-duty stripe lattice the 8-bit default leaves on every
# render (DEVIATIONS 142). Losing this line brings the stripes back.
assert_contains "EPDC sddo-width is the hwcfg's 16-bit display bus" \
	"${body}" "sddo-width = <16>"

# Round 7d deliverable 2: the pixel clock. Both lines matter and the second
# one is the one that is easy to lose. epdc_pix is a gate with no
# CLK_SET_RATE_PARENT, so nothing downstream can set the divider: assigning
# only the parent leaves epdc_podf on the boot loader's 5 and gives 480/5 =
# 96 MHz, slower than the 101.6 MHz this replaces. The rate belongs on
# epdc_podf, where the divider is, and 480/4 is exactly 120 MHz -- exact
# being what keeps the driver's 1% check out of its own dead-end reparent
# path (epdc_hw.c:547-580, and the "Unable to get an accurate EPDC pix clk"
# line it prints).
assert_contains "the EPDC pixel clock is reparented, as the vendor probe does" \
	"${body}" "assigned-clock-parents = <&clks IMX6SLL_CLK_PLL3_USB_OTG>"
assert_contains "and the divider it feeds is named too, not only the mux" \
	"${body}" "<&clks IMX6SLL_CLK_EPDC_PODF>"
assert_contains "and the rate asked for is 120 MHz" \
	"${body}" "assigned-clock-rates = <0>, <120000000>"

# VCOM is per PANEL, so this node carries a range and not a value (round 8a,
# DEVIATIONS 277). The old assertion here pinned 1235241 uV, which was the
# vendor driver's own starting placeholder rather than either of our panels'
# calibrations: our two units read -1420000 and -1310000 uV out of their own
# hwconfig records. The range is the vendor's own check window
# (mxc_epdc_v2_fb.c:2796), as the positive magnitude the mainline regulator
# uses, and the unit's value is programmed at boot by the EPDC driver's
# vcom_uv parameter.
vcom_block="$(awk '/vcom_reg: vcom \{/,/\};/' "${dts}")"
assert_contains "the vcom node's floor is the vendor's own -500000 uV check" \
	"${vcom_block}" "regulator-min-microvolt = <500000>"
assert_contains "and its ceiling is the vendor's own -3050000 uV check" \
	"${vcom_block}" "regulator-max-microvolt = <3050000>"
assert_not_contains "no per-unit VCOM is pinned in the tree any more" \
	"${body}" "<1235241>"

# Both units' calibrations have to be INSIDE that range, or the tree cannot
# express what either panel wants. Magnitudes, because that is how the
# regulator states them.
for unit_uv in 1420000 1310000; do
	if [ "${unit_uv}" -ge 500000 ] && [ "${unit_uv}" -le 3050000 ]; then
		pass "the range admits a panel calibrated at -${unit_uv} uV"
	else
		fail "the range excludes -${unit_uv} uV, which is a real unit's value"
	fi
done

heading "the PMIC is the system power controller"

# drivers/mfd/rohm-bd71828.c:1043-1050 assigns pm_power_off = bd71828_power_off
# only when of_device_is_system_power_controller() is true for the PMIC's own
# node. Without it the kernel has no power-off handler at all: sys_reboot falls
# back to HALT (kernel/reboot.c:757-760) and the board sits there or resets.
# The property has been present since the node was written; this pins it,
# because nothing else did and its loss is silent until somebody tries to turn
# the device off.
# The pattern allows the label round 15 added ("pmic: pmic@4b {"), which the
# rtc0 alias needs to reference the node.
pmic_block="$(awk '/^\t(pmic: )?pmic@4b \{/,/^\t\};/' "${dts}")"
assert_contains "the bd71828 declares itself the system power controller" \
	"${pmic_block}" "system-power-controller"

heading "round 3: the display chain is on and wired to the jd9930"

# docs/plans/round-3-epdc.md. The EPDC was staged disabled in phase 1; round 3
# flips it, and these pin the wiring the flip depends on.
epdc_block="$(awk '/^&epdc \{/,/^\};/' "${dts}")"
assert_contains "the EPDC is enabled" "${epdc_block}" 'status = "okay"'
assert_not_contains "and no longer disabled" "${epdc_block}" 'status = "disabled"'

# The three supplies must point at the jd9930's regulators; a supply that
# quietly moved is a panel driven by the wrong rail.
assert_contains "V3P3 is the jd9930's v3p3" "${epdc_block}" 'V3P3-supply = <&v3p3_reg>'
assert_contains "VCOM is the jd9930's vcom" "${epdc_block}" 'VCOM-supply = <&vcom_reg>'
assert_contains "DISPLAY is the jd9930's vposneg" "${epdc_block}" \
	'DISPLAY-supply = <&vposneg_reg>'
assert_contains "the driver is told the thermal zone by name" "${epdc_block}" \
	'epd-thermal-zone = "epd-thermal"'
assert_contains "and the zone's sensor is the jd9930" "${body}" \
	'thermal-sensors = <&jd9930>'

# The pad group, verified in round 3 against BOTH authorities: device.dtb's
# epdcgrp0 and the vendor tree's (imx6sll-e70k14-base.dts:314-342) agree on
# these 25 pads at 0x100b1. The vendor tree's 26th pad, EPDC_PWR_COM as
# GPIO2_IO11 (the XON line), is NOT in device.dtb's group and must stay out.
epdc_pins="$(awk '/pinctrl_epdc0: epdcgrp0 \{/,/\};/' "${dts}")"
assert_contains "the EPDC node uses pinctrl_epdc0" "${epdc_block}" \
	'pinctrl-0 = <&pinctrl_epdc0>'
assert_eq "all sixteen data pads are muxed" "16" \
	"$(printf '%s\n' "${epdc_pins}" | grep -c '__EPDC_DATA')"
for pad in SDCLK__EPDC_SDCLK_P SDLE__EPDC_SDLE SDOE__EPDC_SDOE \
	SDSHR__EPDC_SDSHR SDCE0__EPDC_SDCE0 GDCLK__EPDC_GDCLK \
	GDOE__EPDC_GDOE GDRL__EPDC_GDRL GDSP__EPDC_GDSP; do
	assert_contains "control pad ${pad%%__*}" "${epdc_pins}" \
		"MX6SLL_PAD_EPDC_${pad}"
done
assert_eq "all 25 pads carry the measured 0x100b1 setting" "25" \
	"$(printf '%s\n' "${epdc_pins}" | grep -c '0x100b1')"
assert_not_contains "EPDC_PWR_COM stays out, as device.dtb has it" \
	"${epdc_pins}" "EPDC_PWR_COM"

heading "round 15: Bluetooth is a node on uart2, and the hog it replaces is gone"

# WHAT CHANGED AND WHY, because this block used to assert the opposite.
#
# Rounds 2c and 6c argued about the polarity of a gpio-hog on gpio5 11
# (DEVIATIONS 96 low, 224 high, 227 back to low), and DEVIATIONS 228 closed
# the argument by measuring all three states, low, high and unhogged, each
# with a real power cycle: the WiFi receiver was equally deaf in every one,
# because that unit's efuse map reads 0xFF end to end. So the hog was never
# protecting anything, and round 15 needs the line for the thing it is
# actually named after. gpiod_hog requests a line at chip registration
# (gpiolib.c:5119-5127), so the H5 driver's own
# devm_gpiod_get_optional(dev, "enable") on the same line would get -EBUSY
# and the node would never probe. The hog and the driver cannot both have it,
# and the driver is the one that can turn the radio on.
#
# These assertions are the DTS half of a change whose other half is
# mainline/config/libra2.fragment (CONFIG_BT_HCIUART_RTL and the rest,
# guarded by tests/56). Neither half is any use alone.
assert_not_contains "no gpio-hog is left anywhere in the tree" "${body}" "gpio-hog"
assert_not_contains "and no &gpio5 override survives with it" "${body}" \
	"&gpio5 {"

# The port. uart2 is what mainline calls the vendor's ttymxc1, the port the
# stock rootfs runs rtk_hciattach on (docs/bluetooth-survey.md section 1).
uart2_block="$(awk '/^&uart2 \{/,/^\};/' "${dts}")"
assert_contains "uart2 is enabled" "${uart2_block}" 'status = "okay"'
assert_contains "with the four-wire port declared the way mainline spells it" \
	"${uart2_block}" "uart-has-rtscts"
assert_contains "and its own pad group" "${uart2_block}" "pinctrl-0 = <&pinctrl_uart2>"
assert_contains "which exists" "${body}" "pinctrl_uart2: uart2grp {"
for pad in MX6SLL_PAD_LCD_ENABLE__UART2_DCE_RX MX6SLL_PAD_LCD_HSYNC__UART2_DCE_TX \
	MX6SLL_PAD_LCD_VSYNC__UART2_DCE_RTS MX6SLL_PAD_LCD_RESET__UART2_DCE_CTS; do
	assert_contains "  and muxes ${pad##*__}" "${body}" "${pad}"
done

# The controller. The compatible is what hci_h5's of table matches to
# h5_data_rtl8723bs (hci_h5.c:1148-1149); get it wrong and nothing binds.
bt_block="$(awk '/^\tbluetooth \{/,/^\t\};/' "${dts}")"
assert_contains "the bluetooth node is under uart2" "${uart2_block}" "bluetooth {"
assert_contains "typed as the chip this board carries" "${bt_block}" \
	'compatible = "realtek,rtl8723ds-bt"'
# BT_DIS, as the driver's line now. Active high because the vendor drives it
# to 1 for "Bluetooth On" and 0 for "Bluetooth Off" (imx_ntx_io.c:395, :400).
assert_contains "BT_DIS is the enable line, gpio5 11, active high" "${bt_block}" \
	"enable-gpios = <&gpio5 11 GPIO_ACTIVE_HIGH>"
assert_contains "BT_INT is recorded as host-wake, gpio5 8" "${bt_block}" \
	"host-wake-gpios = <&gpio5 8 GPIO_ACTIVE_HIGH>"
# Three absences, each of which would be an invention. No host-to-chip wake
# line exists in the vendor tree; the baud rate lives in the firmware config
# blob and not in a max-speed property; and no source says where the chip's
# 32 kHz reference comes from on this board (DEVIATIONS 97).
assert_not_contains "no device-wake line is invented" "${bt_block}" "device-wake-gpios"
assert_not_contains "no max-speed: the baud rate is in the config blob" \
	"${bt_block}" "max-speed"
assert_not_contains "no clocks: the binding has none and the driver asks for none" \
	"${bt_block}" "clocks"

# The pads follow their consumer. The group is on the bluetooth node now, not
# on usdhc3's default state, and it cannot be on both: one pad group, one
# claiming device.
assert_contains "the BT pad group rides the bluetooth node" "${bt_block}" \
	"pinctrl-0 = <&pinctrl_bt_gpio>"
assert_contains "the group still exists" "${body}" "pinctrl_bt_gpio: bt-gpiogrp {"
assert_contains "  muxing BT_DIS" "${body}" "MX6SLL_PAD_SD1_DATA0__GPIO5_IO11"
assert_contains "  and BT_INT" "${body}" "MX6SLL_PAD_SD1_DATA1__GPIO5_IO08"
usdhc3_block="$(awk '/^&usdhc3 \{/,/^\};/' "${dts}")"
assert_not_contains "and usdhc3 has let go of it" "${usdhc3_block}" "pinctrl_bt_gpio"
assert_contains "keeping its own group" "${usdhc3_block}" \
	"pinctrl-0 = <&pinctrl_usdhc3>;"

# And the prose has to agree with the tree, or the file contradicts itself.
assert_not_contains "the absent list no longer says Bluetooth is absent" "${body}" \
	"Bluetooth, as a FUNCTION"

heading "the round 2c pass 2 addition that stands: the fuel gauge fed"

# The fuel gauge (CONFIG_CHARGER_BD71828, built in as of pass 2) binds as an
# MFD cell and reads exactly one devicetree fact from the pmic node.
assert_contains "the charger sense resistor the bd71828-power driver reads" \
	"${body}" "rohm,charger-sense-resistor-micro-ohms = <30000>"
assert_contains "the measured battery is referenced from the pmic" \
	"${body}" "monitored-battery = <&battery>"

# Round 85: patch 0045's gauge reads two more facts from the battery node,
# both also built into the driver so the bench runs the same numbers until
# tools/bench-dtb.sh pushes this tree.
assert_contains "the pack's design capacity, the label figure" \
	"${body}" "charge-full-design-microamp-hours = <1500000>;"
assert_contains "the pack's internal resistance, for the IR correction" \
	"${body}" "factory-internal-resistance-micro-ohms = <130000>;"
assert_contains "and the resistance says where it was measured" \
	"${body}" "50 to 60 mV of terminal-voltage lift"
assert_contains "the capacity says it is the label figure and unverified" \
	"${body}" "UNVERIFIED"
assert_not_contains "the comment no longer says charge-full-design is absent" \
	"${body}" "charge-full-design-microamp-hours are deliberately ABSENT"

heading "round 6: the five properties that make the frontlight light"

# WHY THIS TEST EXISTS AT ALL.
#
# Every property below fails SILENTLY when it is absent. The driver reads
# each one with of_property_read_u32; a missing property makes that call
# fail, the driver only pr_errs, and the field stays zero from
# devm_kzalloc. Zero is a legal-looking value in each case and a wrong one
# in all of them, so an incomplete node produces a device that probes
# clean, reports no fault, and does not light.
#
# That is not hypothetical. It is exactly the state this tree shipped in
# from 29 August until tonight, because the node was a faithful copy of the
# vendor's device.dtb - and the copy was the mistake. Kobo's driver
# revision HARDCODES these values in leds_aw99703.c, so their device tree
# carries no property for any of them. Ours reads them. Anyone tidying this
# node back towards device.dtb "for fidelity" would put the panel out
# again, and nothing else in this suite would notice.
#
# Both chips, because a fix applied to one channel is the other half of the
# same dark screen.
for _fl in 1 2; do
	case "${_fl}" in
	1) _bus="i2c1"; _name="FL1, the warm channel on i2c bus 0" ;;
	2) _bus="i2c2"; _name="FL2, the cool channel on i2c bus 1" ;;
	esac
	_node="$(awk "/^&${_bus} \\{/,/^\\};/" "${dts}" | awk '/backlight@36 \{/,/^\t\};/')"

	assert_contains "${_name}: it is the AW99703" \
		"${_node}" 'compatible = "awinic,aw99703"'

	# MODE bit 4, and the property's polarity is INVERTED between the two
	# driver revisions. Kobo prints "pwm_mode is disable" for 0; ours
	# prints "enable" for that same 0 and takes the other branch, leaving
	# PWM dimming on with nothing driving the PWM pin. The part's PWM
	# timeout then kills the boost after 0.68ms. That is the split-second
	# flash the panel gave when it was <0>.
	assert_contains "${_name}: PWM dimming off, so the boost survives" \
		"${_node}" "aw99703,pwm-mode = <1>"

	# MODE bit 2. Exponential gives 0.054mA at code 512 against linear's
	# 1.20mA, which reads on the panel as warmer and dimmer rather than as
	# a fault.
	assert_contains "${_name}: linear brightness curve, not exponential" \
		"${_node}" "aw99703,map-type = <1>"

	# BSTCTR1 bits 4:2. Measured, not chosen: at brightness 200 on FL1 the
	# flags went 0x80/0x80 at 17.5V and 24V, 0x00/0x80 at 31V, and clean
	# only at 38V. The string's forward voltage therefore sits between 31V
	# and 38V, which is a fact about this hardware worth keeping.
	assert_contains "${_name}: OVP at 38V, above the string's Vf" \
		"${_node}" "aw99703,ovp-level = <3>"

	assert_contains "${_name}: OCP at Kobo's 3.3A" \
		"${_node}" "aw99703,ocp-level = <3>"

	assert_contains "${_name}: 1MHz boost switching, as Kobo runs it" \
		"${_node}" "aw99703,switch-freq = <1>"
done

# The two labels are how userspace tells warm from cool, and sysfs.rs
# addresses the channels by name for that reason. If these ever swapped,
# the warmth slider would run backwards with nothing failing.
assert_contains "FL1 is labelled, and is the warm half" "${body}" \
	'aw99703,label = "FL1"'
assert_contains "FL2 is labelled, and is the cool half" "${body}" \
	'aw99703,label = "FL2"'

heading "the phase 1 decisions the device tree encodes"

# The EPDC's phase 1 "disabled" staging ended in round 3; its enablement is
# asserted above.

# Round 2b Addendum B: the SNVS RTC is the only wake source for a scheduled
# sleep on this device, and both siblings disable it.
snvs_block="$(awk '/^&snvs_rtc \{/,/^\};/' "${dts}")"
assert_contains "the SNVS RTC stays enabled" "${snvs_block}" 'status = "okay"'

otg_block="$(awk '/^&usbotg1 \{/,/^\};/' "${dts}")"
assert_contains "the gadget is forced peripheral, not left to an ambiguous ID pad" \
	"${otg_block}" 'dr_mode = "peripheral"'

heading "it compiles"

# The container mounts the full checkout at /vendor/mainline; on a bare host
# the sparse reference checkout in out/mainline-src carries everything the
# preprocessor needs (imx6sll.dtsi, the pinfunc header, dt-bindings), so the
# compile check runs there too instead of skipping.
tree=/vendor/mainline
[ -d "${tree}/arch/arm/boot/dts/nxp/imx" ] || tree="${REPO}/out/mainline-src"
if [ ! -d "${tree}/arch/arm/boot/dts/nxp/imx" ]; then
	skip "no kernel checkout at /vendor/mainline or out/mainline-src; run ./mainline/fetch.sh to compile the device tree here"
else
	tmp="$(mktemp -d)"
	trap 'rm -rf "${tmp}"' EXIT
	# The same preprocessing kbuild does, so this is a real compile rather
	# than a syntax glance: the includes and the pad macros all have to
	# resolve.
	if cpp -nostdinc -undef -D__DTS__ -x assembler-with-cpp \
		-I "${tree}/include" \
		-I "${tree}/arch/arm/boot/dts/nxp/imx" \
		-I "${tree}/scripts/dtc/include-prefixes" \
		-o "${tmp}/pre.dts" "${dts}" 2>"${tmp}/cpp.err"; then
		pass "the preprocessor resolves every include and macro"
	else
		fail "cpp failed: $(tail -3 "${tmp}/cpp.err")"
	fi

	if [ -f "${tmp}/pre.dts" ]; then
		if dtc -I dts -O dtb -o "${tmp}/out.dtb" "${tmp}/pre.dts" \
			2>"${tmp}/dtc.err"; then
			pass "dtc compiles it"
			assert_eq "and the result has FDT magic" "d00dfeed" \
				"$(hex_at "${tmp}/out.dtb" 0 4)"
		else
			fail "dtc failed: $(tail -3 "${tmp}/dtc.err")"
		fi
		# dtc warns about imx6sll.dtsi's interrupt providers whatever
		# board includes it, so the total is not interesting. A warning
		# that names OUR file is.
		ours="$(grep Warning "${tmp}/dtc.err" 2>/dev/null |
			grep -c 'imx6sll-kobo-libra2\.dts' || true)"
		total="$(grep -c Warning "${tmp}/dtc.err" 2>/dev/null || true)"
		if [ "${ours:-0}" -eq 0 ]; then
			pass "no dtc warning names our device tree (${total:-0} come from imx6sll.dtsi)"
		else
			fail "dtc warned about our device tree:"
			grep Warning "${tmp}/dtc.err" | grep 'imx6sll-kobo-libra2\.dts' |
				sed 's/^/          /'
		fi
	fi
fi

# ROUND 15 MOVED THE finish CALL TO THE END OF THE FILE, WHERE IT BELONGS.
# It used to sit here, above round 8d's block, which meant two things and
# neither was intended: the tally line counted the file's assertions minus
# 8d's, and the script's exit status was whatever the last assert_* left
# behind, which is pass()'s printf and therefore always 0. This file could
# not fail the suite. It can now.
heading "round 8d: the accelerometer, its interrupt and its mount matrix"

accel_block="$(awk '/accelerometer@1e \{/,/\};/' "${dts}")"
assert_contains "the KX122 is instantiated at last" "${body}" \
	'accelerometer@1e {'
# The first compatible is the part that is actually on the board and the
# second is the driver that binds it. Both, in that order: with only the
# fallback the node works and lies about the chip, and with only the first
# it does not bind until patch 0021 lands.
assert_contains "it is typed as a KX122 with the KX022A as the fallback" \
	"${accel_block}" 'compatible = "kionix,kx122", "kionix,kx022a"'
assert_contains "at the address i2cget answered on" "${accel_block}" \
	'reg = <0x1e>'
# kx022a_probe_internal REFUSES a node with no interrupt ("No suitable
# IRQ", kionix-kx022a.c:1361-1368), so this is not decoration: without
# these three lines the driver does not probe at all.
assert_contains "INT1 is on gpio3" "${accel_block}" 'interrupt-parent = <&gpio3>'
assert_contains "at line 27, level low, which is what the driver programs" \
	"${accel_block}" 'interrupts = <27 IRQ_TYPE_LEVEL_LOW>'
assert_contains "and it is named, because the driver looks the name up" \
	"${accel_block}" 'interrupt-names = "INT1"'
assert_contains "the pads come from the vendor's own gs_gpio group" \
	"${accel_block}" 'pinctrl-0 = <&pinctrl_gs_gpio>'
assert_contains "which exists" "${body}" 'pinctrl_gs_gpio: gs-gpiogrp {'
assert_contains "and muxes INT1 as GPIO3_IO27" "${body}" \
	'MX6SLL_PAD_KEY_ROW1__GPIO3_IO27'
assert_contains "and INT2 as GPIO3_IO25" "${body}" \
	'MX6SLL_PAD_KEY_ROW0__GPIO3_IO25'

# THE MOUNT MATRIX, checked as a whole string rather than a row at a time.
# It is the one number set in this node that no probe of the bus can catch
# being wrong: a sign error still reads 9.8 m/s2 and still reports an
# orientation, just the wrong one. Derived from the vendor driver's
# bPCB=101 tilt table (docs/orientation-survey.md 1.4, DEVIATIONS 288) and
# confirmed against the six-position probe.
matrix="$(printf '%s\n' "${accel_block}" | tr -d ' \t\n')"
assert_contains "the mount matrix is the one the six-position probe agrees with" \
	"${matrix}" 'mount-matrix="0","-1","0","-1","0","0","0","0","-1"'
# Its determinant is +1: a proper rotation. A matrix with an even number of
# sign errors passes the string check above only if it IS the string above,
# so this is really a note for whoever changes it - recompute the
# determinant, and if it comes out -1 the change is a reflection and wrong.

# No supplies. The vendor DTB names no rail and the driver tolerates their
# absence; a made-up regulator here would be exactly the invention the
# PROVENANCE discipline exists to stop.
assert_not_contains "no invented io-vdd supply" "${accel_block}" 'io-vdd-supply'
assert_not_contains "no invented vdd supply" "${accel_block}" 'vdd-supply'

# And the two comments that said this chip was absent have to go, or the
# file contradicts itself in prose while being right in the tree.
assert_not_contains "the 'not instantiated' note is gone from &i2c1" \
	"${body}" 'DELIBERATELY NOT INSTANTIATED'
assert_not_contains "and the absent-hardware list no longer claims the KX122" \
	"${body}" 'No mainline driver exists for it'

heading "round 97: a turn and a page key wake a sleep behind the screen"

# Stock's own choices, read from the Libra 2 GPL drop (kx122.c's suspend, and
# imx6sll-e70k14-base.dts's gpio-keys). The accelerometer's tilt wakes the
# shallow tier through patch 0061; both page keys wake the shallow tier and
# never the deep one through patch 0062. The cover wakes every sleep, as it
# always has, so it must not carry the shallow-only mark.
assert_contains "the accelerometer is a wake source, which is patch 0061's opt-in" \
	"${accel_block}" 'wakeup-source;'
for key in pageup pagedown; do
	key_block="$(awk "/key-${key} \\{/,/\\};/" "${dts}")"
	assert_contains "the ${key} key wakes a sleep" "${key_block}" 'wakeup-source;'
	assert_contains "the ${key} key wakes the shallow tier only, stock's own property" \
		"${key_block}" 'gpio-key,do-not-wakeup-hibernation;'
done
cover_block="$(awk '/key-cover \{/,/\};/' "${dts}")"
assert_contains "the cover still wakes a sleep" "${cover_block}" 'wakeup-source;'
assert_not_contains "and every sleep, deep ones included" "${cover_block}" \
	'do-not-wakeup-hibernation'

heading "round 15: the RTC numbering is declared, not raced for"

# WHY THIS IS IN THE DEVICE TREE AND NOT IN THE KERNEL CONFIG.
# CONFIG_RTC_HCTOSYS_DEVICE names "rtc0", and without aliases that number is
# whoever registered first. rtc_device_get_id() (drivers/rtc/class.c) takes an
# alias from the device's own of_node or, when it has none, from its parent's.
# The bd71828-rtc MFD cell has no of_compatible and therefore no of_node, so
# the alias has to name the i2c client that is its parent, which is why
# pmic@4b carries a label now.
#
# The order matters and is not cosmetic: rtc0 is the clock the kernel reads at
# boot, so it has to be the one that survives a power off. That is the PMIC's,
# which runs off the cell and was still reading real wall time on the boot
# after a genuine HBNT (docs/power/sleep.md 10.3). The SNVS counts from boot on
# this board (layout.conf:285-288), and is rtc1, which is also where
# layout.conf already points the wake alarm.
aliases_block="$(awk '/^\taliases \{/,/^\t\};/' "${dts}")"
assert_contains "rtc0 is the PMIC's RTC, the one on the cell" "${aliases_block}" \
	"rtc0 = &pmic;"
assert_contains "rtc1 is the SNVS, which is what can wake a standby" \
	"${aliases_block}" "rtc1 = &snvs_rtc;"
assert_contains "and the mmc aliases are untouched beside them" \
	"${aliases_block}" "mmc0 = &usdhc2;"
# The label the alias needs. Without it the phandle does not resolve and the
# tree does not compile, but a compile error is a worse way to learn this than
# an assertion that names the reason.
assert_contains "pmic@4b carries the label the alias references" "${body}" \
	"pmic: pmic@4b {"

finish

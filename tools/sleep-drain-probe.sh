#!/bin/sh
# sleep-drain-probe.sh - one timed deep sleep, with the battery read at rest
# either side of it, on the device.
#
# The Kobo lost 95% of its pack in a 29 hour sleep on 13-14 September 2026
# (docs/power/kobo-sleep-drain-2026-09-14.md). The device cannot read its
# own current while suspended, so the instrument is the pack VOLTAGE, read
# after the device has sat idle and awake for a rest, before and after a
# sleep of known length. At the drain measured, thirty minutes costs 30 to
# 40 mV; at stock's rate it costs under one. Between the two readings the
# probe snapshots what a sleep leaves powered: every regulator's state, the
# MMC hosts' runtime power, and the kernel's wakeup sources.
#
# Run it DETACHED over ssh, because the ssh session dies with the suspend:
#   nohup sh /tmp/sleep-drain-probe.sh --minutes 30 --label baseline >/dev/null 2>&1 &
# and read the record afterwards. The record is one file per run under
# /mnt/onboard/libra2-linux/log/sleep-drain/, and its last line is "summary".
#
#   --minutes N   how long to sleep (default 30)
#   --rest N      seconds idle and awake before each reading (default 60)
#   --label TEXT  what this leg is (baseline, no-wifi-module, ...)
#   --no-wifi     unload the rtw88 modules for the sleep, reload after
#   --no-usb      unbind the USB gadget for the sleep; pm rebinds it after
#   --sequence    run four legs back to back: baseline, --no-wifi, --no-usb, both
#   --confirm     run two legs: baseline again, then --no-wifi --no-usb together
#   --standby     ask pm for the shallower standby state instead of mem
#   --console-suspend  let the console suspend too (printk console_suspend=Y)
#   --unbind BUS/DRIVER/DEVICE  unbind that device from its driver for the
#                 sleep and bind it again after; may be given more than once
#   --round3      four 20-minute legs: standby, console-suspend, no Wi-Fi
#                 host (modules unloaded), no frontlight
#   --hold-launcher  keep the launcher down for the leg (inittab respawn off,
#                 launcher killed) and bring it back after
#   --gpio-sysfs-low N  export global GPIO N through sysfs, drive it low for
#                 the sleep, high again after, then unexport (a rail's enable
#                 whose driver has been unbound first). NOT devmem: two
#                 devmem writes to a GPIO bank rebooted the bench on 15
#                 September, so the sysfs export is the only way here.
#   --i2c-poke [BUS:ADDR:]REG=VAL  write VAL to register REG of the I2C device
#                 at BUS:ADDR (default 2:0x4b, the BD71828) with i2cset -f
#                 before the sleep, read it back, and put the old value back
#                 after the wake, read back again; may be given more than
#                 once; only for registers whose effect is understood, and on
#                 the PMIC only the round 84 whitelist: 0x0c, 0x16, 0x39,
#                 0x3b, 0x3f (docs/plans/round-84-pmic-suspend-state.md). A
#                 dry run reads and reports the register, it does not write.
#   --ro-root     sync, drop the caches and remount / read-only just before
#                 the sleep, read-write again at the wake; when a file is open
#                 for writing on / the remount is refused, the record says so
#                 and sync plus drop_caches is what happened
#   --dram-check  64 MB of random bytes into a tmpfs file before the sleep,
#                 hashed again straight after the wake: "dram check: ok" or
#                 MISMATCH in the record. With --ro-root this is the 1-minute
#                 on-cable proof the round 84 review asks for before any leg
#                 that changes a PMIC register; the hashing costs a few
#                 seconds of CPU, so it is for proofs, not for drain legs.
#   --round6      round 84's discriminating experiment: does the BD71828
#                 leave RUN while the SoC sleeps? Two 1-minute on-cable
#                 proofs of the LDO1/LDO2 pokes (--ro-root --dram-check),
#                 then it waits for the cable to be pulled by itself and runs
#                 three 20-minute legs: r84-baseline, r84-susp-ldo12-nosusp
#                 (0x39=0x02 0x3b=0x02, SUSP_EN cleared and IDLE_EN kept) and
#                 r84-susp-ldo12-noidle (0x04, IDLE_EN cleared and SUSP_EN
#                 kept). The verdict file <stamp>-r84-round6-verdict.txt in
#                 the record directory carries every step and the cc_delta
#                 arithmetic. It refuses to start unless the whitelisted
#                 registers read their starting values (0x40 0x6a 0x06 0x06
#                 0x0e). Nothing in it can touch a SoC rail.
#   --round6-soc  round 84's leg 3, BUCK2 SUSP_VOLT 0x16=0x48 (0.95 V), ONLY
#                 after --round6 wrote "round6 verdict: positive-suspend":
#                 the 1-minute on-cable proof first, then the 20-minute
#                 off-cable leg r84-susp-soc950 and a verdict against the
#                 baseline. A positive-idle verdict is refused (BUCK2's idle
#                 register 0x15 is not on the whitelist), and so is a flat or
#                 missing one: the coulomb gain of that leg is under the
#                 noise floor and the risk to VDD_SOC is not.
#   --round5      on the mix-off kernel (round 83): four 20-minute legs that split
#                 the 13 mA left: no Wi-Fi host, no frontlight, no panel PMIC,
#                 no USB gadget
#   --round4      three 20-minute legs: panel PMIC off (EPDC and fp9931
#                 unbound, VIN low), touch and accelerometer unbound,
#                 everything above and round three's unbinds together
#   --wait-for-unplug  do nothing until the battery reports Discharging (the
#                 cable pulled), then start; the device is only reachable on
#                 that same cable, so the run is launched plugged in
#   --dry-run     do everything but the sleep
#
# POSIX sh, busybox-clean. Uses pm's own --wake-in, which arms the alarm
# both RTCs on this kernel were measured ending a deep sleep on.
set -u
minutes=30; rest=60; label=""; dry=0; nowifi=0; nousb=0; sequence=0; confirm=0; waitunplug=0; standby=0; consusp=0; unbinds=""; round3=0; hold=0; gpiolow=""; round4=0; round5=0; pokes=""; roroot=0; dramchk=0; round6=0; round6soc=0
while [ $# -gt 0 ]; do
	case "$1" in
	--minutes) minutes="${2:?}"; shift 2 ;;
	--rest) rest="${2:?}"; shift 2 ;;
	--label) label="${2:?}"; shift 2 ;;
	--no-wifi) nowifi=1; shift ;;
	--no-usb) nousb=1; shift ;;
	--sequence) sequence=1; shift ;;
	--confirm) confirm=1; shift ;;
	--standby) standby=1; shift ;;
	--console-suspend) consusp=1; shift ;;
	--unbind) unbinds="$unbinds $2"; shift 2 ;;
	--round3) round3=1; shift ;;
	--hold-launcher) hold=1; shift ;;
	--gpio-sysfs-low) gpiolow="$gpiolow $2"; shift 2 ;;
	--round4) round4=1; shift ;;
	--round5) round5=1; shift ;;
	--i2c-poke) pokes="$pokes $2"; shift 2 ;;
	--ro-root) roroot=1; shift ;;
	--dram-check) dramchk=1; shift ;;
	--round6) round6=1; shift ;;
	--round6-soc) round6soc=1; shift ;;
	--dry-run) dry=1; shift ;;
	--wait-for-unplug) waitunplug=1; shift ;;
	*) echo "sleep-drain-probe: unknown argument $1" >&2; exit 2 ;;
	esac
done
out=/mnt/onboard/libra2-linux/log/sleep-drain
# The daemon holds off while this file exists (its active_work test), so the
# probe owns it for the whole run, from the wait for the cable onwards, and
# removes it on every path out, including a signal. Round 96 was lost without
# that: the probe waited for the cable with nothing held, transparent idle
# put the device to sleep 28 seconds after it was armed, and the unplug came
# while the probe was frozen. The trap is set BEFORE the file is made, and
# the file is removed only if we made it, so a probe run inside somebody
# else's inhibit does not take theirs away. Legs this run starts see
# LIBRA2_PROBE_HOLDS and say whose inhibit they are under.
LIBRA2_NOSUSPEND="${LIBRA2_NOSUSPEND:-/run/libra2-nosuspend}"
probe_inhibit_made=0
probe_uninhibit() {
	[ "$probe_inhibit_made" = 1 ] || return 0
	probe_inhibit_made=0
	rm -f "$LIBRA2_NOSUSPEND" 2>/dev/null || true
}
# A hang-up is IGNORED, not trapped. The probe is started over ssh and that
# session ends straight away; a HUP handler that removes the inhibit and
# lets the script carry on is how the 23 September deep-0060 run lost its
# inhibit within 90 seconds of arming and was slept by transparent idle.
trap '' HUP
trap 'probe_uninhibit' EXIT INT TERM
probe_inhibit() {
	[ "$probe_inhibit_made" = 1 ] && return 0
	if [ ! -e "$LIBRA2_NOSUSPEND" ] && : >"$LIBRA2_NOSUSPEND" 2>/dev/null; then
		probe_inhibit_made=1
		LIBRA2_PROBE_HOLDS=1; export LIBRA2_PROBE_HOLDS
	fi
}
wait_for_unplug() {
	probe_inhibit
	bat=""
	for d in /sys/class/power_supply/*; do
		[ "$(cat "$d/type" 2>/dev/null)" = "Battery" ] && { bat="$d"; break; }
	done
	echo "waiting for the cable to be pulled ($(cat "$bat/status" 2>/dev/null))" > /mnt/onboard/libra2-linux/log/sleep-drain-waiting
	while [ "$(cat "$bat/status" 2>/dev/null)" != "Discharging" ]; do sleep 5; done
	echo "unplugged at $(date -u +%FT%TZ)" >> /mnt/onboard/libra2-linux/log/sleep-drain-waiting
}
# The PMIC registers round 84 is about, on one line: the buck enables (0x08,
# 0x12), the run voltages that must never move (0x0d, 0x17), the suspend
# voltages (0x0c, 0x16) and the LDO enables (0x39, 0x3b, 0x3f).
pmic_line() {
	for r in 0x08 0x0c 0x0d 0x12 0x16 0x17 0x39 0x3b 0x3f; do
		printf '%s=%s ' "$r" "$(i2cget -f -y 2 0x4b "$r" 2>/dev/null || echo '?')"
	done
	echo
}
if [ "${waitunplug:-0}" -eq 1 ] && [ "$round6" -eq 0 ] && [ "$round6soc" -eq 0 ]; then
	wait_for_unplug
fi
if [ "$sequence" -eq 1 ]; then
	# Three legs, the device left alone between them for a rest; each leg is
	# its own record. The whole thing is 3 x (minutes + 2 x rest) plus a bit.
	me="$0"
	sh "$me" --minutes "$minutes" --rest "$rest" --label baseline ${dry:+$( [ "$dry" -eq 1 ] && echo --dry-run )}
	sleep "$rest"
	sh "$me" --minutes "$minutes" --rest "$rest" --label no-wifi-module --no-wifi ${dry:+$( [ "$dry" -eq 1 ] && echo --dry-run )}
	sleep "$rest"
	sh "$me" --minutes "$minutes" --rest "$rest" --label no-usb-gadget --no-usb ${dry:+$( [ "$dry" -eq 1 ] && echo --dry-run )}
	sleep "$rest"
	sh "$me" --minutes "$minutes" --rest "$rest" --label no-wifi-no-usb --no-wifi --no-usb ${dry:+$( [ "$dry" -eq 1 ] && echo --dry-run )}
	exit 0
fi
if [ "$confirm" -eq 1 ]; then
	# The 14 September run said the Wi-Fi module and the USB gadget were the
	# two drains; this repeats the baseline and then removes both at once,
	# which should leave close to nothing. Two legs, about an hour.
	me="$0"
	sh "$me" --minutes "$minutes" --rest "$rest" --label baseline-2 ${dry:+$( [ "$dry" -eq 1 ] && echo --dry-run )}
	sleep "$rest"
	sh "$me" --minutes "$minutes" --rest "$rest" --label no-wifi-no-usb --no-wifi --no-usb ${dry:+$( [ "$dry" -eq 1 ] && echo --dry-run )}
	exit 0
fi
if [ "$round3" -eq 1 ]; then
	# The 15 September four-leg run put every leg at about 60 mA whatever was
	# removed, so the drain is not the Wi-Fi module or the gadget. These legs
	# ask the platform itself: the shallower state for comparison, the
	# console, the USB controller whole, the Wi-Fi host (its 3.0 V rail goes
	# with it) and the frontlight driver (bl_power goes with it).
	me="$0"; m=${minutes}; [ "$m" -gt 20 ] && m=20
	dr=""; [ "$dry" -eq 1 ] && dr="--dry-run"
	sh "$me" --minutes "$m" --rest "$rest" --label standby --standby $dr
	sleep "$rest"
	sh "$me" --minutes "$m" --rest "$rest" --label console-suspend --console-suspend $dr
	sleep "$rest"
	# NOT the USB controller: unbinding ci_hdrc.0 and binding it again leaves
	# a gadget that the kernel refuses to bind (a WARN in
	# configfs_composite_bind, 15 September), and only a reboot gets the
	# USB lifeline back. The gadget leg on 15 September already showed the
	# gadget itself is not the drain.
	sh "$me" --minutes "$m" --rest "$rest" --label no-wifi-host --no-wifi --unbind platform/sdhci-esdhc-imx/2198000.mmc $dr
	sleep "$rest"
	# 1-0036 before 0-0036: they are bound again in reverse order, and the
	# second chip only probes once the first is back.
	sh "$me" --minutes "$m" --rest "$rest" --label no-frontlight --unbind i2c/aw99703/1-0036 --unbind i2c/aw99703/0-0036 $dr
	exit 0
fi
if [ "$round4" -eq 1 ]; then
	# Round three left every leg at 65 to 78 mA. The panel PMIC (JD9930)
	# keeps its VIN and its 3.3 V output on for good (v3p3 is always-on in
	# the DTS, and the fp9931 driver's enable count leaks), so the panel's
	# logic is powered through every sleep. This leg takes the EPDC and the
	# panel PMIC driver away and pulls VIN (gpio-14, GPIO1 bit 14) low.
	me="$0"; m=${minutes}; [ "$m" -gt 20 ] && m=20
	dr=""; [ "$dry" -eq 1 ] && dr="--dry-run"
	# gpio-14 of 20a0000.gpio is GPIO2_IO14, global 46 (gpiochip32 base 32).
	panel="--hold-launcher --unbind platform/mxc_epdc/20f4000.epdc --unbind i2c/fp9931/1-0018 --unbind platform/reg-fixed-voltage/regulator-epd-pmic-in --gpio-sysfs-low 46"
	sh "$me" --minutes "$m" --rest "$rest" --label no-panel-pmic $panel $dr
	sleep "$rest"
	sh "$me" --minutes "$m" --rest "$rest" --label no-touch-accel --hold-launcher --unbind i2c/i2c_hid_of/1-0010 --unbind i2c/kx022a-i2c/0-001e $dr
	sleep "$rest"
	sh "$me" --minutes "$m" --rest "$rest" --label everything-off $panel --unbind i2c/i2c_hid_of/1-0010 --unbind i2c/kx022a-i2c/0-001e --no-wifi --unbind platform/sdhci-esdhc-imx/2198000.mmc --unbind i2c/aw99703/1-0036 --unbind i2c/aw99703/0-0036 --no-usb $dr
	exit 0
fi
if [ "$round5" -eq 1 ]; then
	# Build eight (the Mega/Fast mix off in sleep) measured 13 mA. These
	# legs say how that splits between the rails that stay up.
	me="$0"; m=${minutes}; [ "$m" -gt 20 ] && m=20
	dr=""; [ "$dry" -eq 1 ] && dr="--dry-run"
	sh "$me" --minutes "$m" --rest "$rest" --label r5-no-wifi-host --no-wifi --unbind platform/sdhci-esdhc-imx/2198000.mmc $dr
	sleep "$rest"
	sh "$me" --minutes "$m" --rest "$rest" --label r5-no-frontlight --unbind i2c/aw99703/1-0036 --unbind i2c/aw99703/0-0036 $dr
	sleep "$rest"
	sh "$me" --minutes "$m" --rest "$rest" --label r5-no-panel-pmic --hold-launcher --unbind platform/mxc_epdc/20f4000.epdc --unbind i2c/fp9931/1-0018 --unbind platform/reg-fixed-voltage/regulator-epd-pmic-in --gpio-sysfs-low 46 $dr
	sleep "$rest"
	sh "$me" --minutes "$m" --rest "$rest" --label r5-no-usb-gadget --no-usb $dr
	exit 0
fi
if [ "$round6" -eq 1 ] || [ "$round6soc" -eq 1 ]; then
	# Round 84 (docs/plans/round-84-pmic-suspend-state.md). The i.MX6SLL
	# asserts PMIC_STBY_REQ in every mem sleep (pm-imx6.c, VSTBY and SBYOS
	# in STOP_POWER_OFF) and the BD71828 moves to SUSPEND, or IDLE, on its
	# standby input IF the board wires that ball to it, which nothing on
	# disk proves either way. On our kernel LDO1 (1.8 V) and LDO2 (1.2 V)
	# are off in RUN (regulator_late_cleanup switched them off at boot) and
	# enabled in SUSPEND and IDLE (0x39 = 0x3b = 0x06, stock keeps both
	# always-on), so clearing one of those bits for a sleep can only lower
	# the drain, and only if the PMIC really leaves RUN: a drop of 1 mA
	# (23,500 counts over 20 minutes) on the SUSP_EN leg says SUSPEND is
	# entered, on the IDLE_EN leg says the pin selects IDLE. Nothing here
	# can touch a SoC rail. The SoC rail leg (--round6-soc, BUCK2
	# SUSP_VOLT 0.95 V) runs only after a positive verdict and never on a
	# flat one: its coulomb gain is under the noise floor by the plan's
	# own Table 12 arithmetic and the risk to VDD_SOC on the wake is not
	# (the BD71828's state-transition time is unmeasured). Every leg that
	# writes a PMIC register is preceded by a 1-minute on-cable proof with
	# / read-only and a 64 MB DRAM hash; the off-cable legs run only if
	# the proofs pass. Launch it plugged in, detached:
	#   nohup sh /mnt/onboard/libra2-linux/tools/sleep-drain-probe.sh --round6 --minutes 20 --rest 60 </dev/null >/dev/null 2>&1 &
	# pull the cable when the verdict file says "waiting for the cable",
	# plug it back after the last leg's summary. It waits itself, so
	# --wait-for-unplug is not needed. Every register a leg changed is put
	# back by the leg; after a HUNG leg (no answer 3 minutes after the
	# alarm) the first thing on the next boot is to read 0x0c 0x16 0x39
	# 0x3b 0x3f and write back 0x40 0x6a 0x06 0x06 0x0e by hand (R4).
	# The LDO4 leg of the plan (0x3f=0x0a with --no-wifi) is NOT in this
	# sequence: on this PCB (bPCB 101) nothing in Kobo's code ties LDO4 to
	# the Wi-Fi part, so it is an unidentified 1.1 V rail; if it is ever
	# run, it runs last, by hand, with its own on-cable proof first.
	me="$0"; m=${minutes}; [ "$m" -gt 20 ] && m=20
	dr=""; pfx=""; [ "$dry" -eq 1 ] && { dr="--dry-run"; pfx="dry-"; }
	prest=$rest; [ "$prest" -gt 20 ] && prest=20
	mkdir -p "$out" || exit 1
	if [ "$round6soc" -eq 1 ]; then vname=r84-round6-soc-verdict; else vname=r84-round6-verdict; fi
	vfile="$out/$(date +%Y%m%d-%H%M%S)-$pfx$vname.txt"
	note() { echo "$(date -u +%FT%TZ) $*" >> "$vfile"; }
	leg_record() { ls -t "$out"/*-"$1".txt 2>/dev/null | head -n 1; }
	leg_cc() { [ -n "$1" ] && sed -n 's/^summary .*cc_delta=\([-0-9]*\).*/\1/p' "$1"; }
	# A leg is good when its record has the summary with a cc_delta, the
	# wake came from the alarm (not checked in a dry run) and every poke
	# took and came back.
	leg_ok() {
		why=""
		if [ -z "$1" ] || ! grep -q '^summary ' "$1"; then why="no summary line"; fi
		[ -n "$(leg_cc "$1")" ] || why="${why:+$why, }no cc_delta"
		if [ "$dry" -eq 0 ] && ! grep -q 'wake=alarm' "$1" 2>/dev/null; then why="${why:+$why, }no wake=alarm"; fi
		if grep -qE 'MISMATCH|could NOT be written|could NOT be restored' "$1" 2>/dev/null; then why="${why:+$why, }a register did not take or did not come back"; fi
		[ -z "$why" ]
	}
	proof_ok() {
		leg_ok "$1" || return 1
		grep -q '^dram check: ok' "$1" 2>/dev/null || { why="the dram check did not pass"; return 1; }
	}
	note "$vname start: kernel $(uname -r), minutes $m, rest $rest, dry $dry"
	note "pmic before anything: $(pmic_line)"
	bad=""
	for e in 0x0c=0x40 0x16=0x6a 0x39=0x06 0x3b=0x06 0x3f=0x0e; do
		r=${e%%=*}; v=${e##*=}; got=$(i2cget -f -y 2 0x4b "$r" 2>/dev/null)
		[ "$got" = "$v" ] || bad="$bad $r=${got:-unreadable}(expected $v)"
	done
	if [ -n "$bad" ]; then
		note "STOP: the PMIC is not at its round 84 starting values:$bad. Put them back by hand (i2cset -f -y 2 0x4b REG VAL, R4) before any leg."
		exit 3
	fi
	if [ "$round6" -eq 1 ]; then
		for pair in "ldo12-nosusp:0x39=0x02 0x3b=0x02" "ldo12-noidle:0x39=0x04 0x3b=0x04"; do
			name=${pair%%:*}; pk=""
			for r in ${pair#*:}; do pk="$pk --i2c-poke $r"; done
			note "on-cable proof $name: 1 minute, / read-only, dram check, pokes$pk"
			# shellcheck disable=SC2086
			sh "$me" --minutes 1 --rest "$prest" --label "${pfx}r84-proof-$name" --ro-root --dram-check $pk $dr
			r=$(leg_record "${pfx}r84-proof-$name")
			if proof_ok "$r"; then
				note "proof $name passed ($r)"
			else
				note "STOP: proof $name FAILED ($why) in ${r:-no record}; no off-cable leg was run. Read 0x39 and 0x3b by hand (expected 0x06) before anything else."
				exit 3
			fi
			sleep "$prest"
		done
		note "both proofs passed; waiting for the cable to be pulled (pull it now)"
		[ "$dry" -eq 1 ] || wait_for_unplug
		note "leg 0 ${pfx}r84-baseline, no pokes"
		# shellcheck disable=SC2086
		sh "$me" --minutes "$m" --rest "$rest" --label "${pfx}r84-baseline" $dr
		r0=$(leg_record "${pfx}r84-baseline"); c0=$(leg_cc "$r0")
		if ! leg_ok "$r0"; then note "STOP: leg 0 FAILED ($why) in ${r0:-no record}"; note "round6 verdict: stop"; exit 3; fi
		note "leg 0 cc_delta=$c0 ($r0)"
		# Round five read 317,480 counts (13 mA); the first round six baseline
		# read 301,262 (12 mA) and a 10,000-count gate stopped the sequence
		# for nothing: a milliampere is the leg-to-leg scatter (temperature,
		# the radio's association time, the rest reads). The gate is 35,000
		# counts either way now, about 1.5 mA, which still catches a bench
		# that has really moved (a rail left up, a driver left loaded).
		if [ "$dry" -eq 0 ] && { [ "$c0" -lt 282480 ] || [ "$c0" -gt 352480 ]; }; then
			note "STOP: the baseline is not within 35,000 counts of round five's 317,480 (11.5 to 14.5 mA): the bench moved since round five, find out why before spending legs"
			note "round6 verdict: stop"
			exit 3
		fi
		sleep "$rest"
		note "leg 1a ${pfx}r84-susp-ldo12-nosusp: 0x39=0x02 0x3b=0x02"
		# shellcheck disable=SC2086
		sh "$me" --minutes "$m" --rest "$rest" --label "${pfx}r84-susp-ldo12-nosusp" --i2c-poke 0x39=0x02 --i2c-poke 0x3b=0x02 $dr
		r1=$(leg_record "${pfx}r84-susp-ldo12-nosusp"); c1=$(leg_cc "$r1")
		if ! leg_ok "$r1"; then note "STOP: leg 1a FAILED ($why) in ${r1:-no record}; read 0x39 and 0x3b by hand (expected 0x06)"; note "round6 verdict: stop"; exit 3; fi
		note "leg 1a cc_delta=$c1 ($r1)"
		sleep "$rest"
		note "leg 1b ${pfx}r84-susp-ldo12-noidle: 0x39=0x04 0x3b=0x04"
		# shellcheck disable=SC2086
		sh "$me" --minutes "$m" --rest "$rest" --label "${pfx}r84-susp-ldo12-noidle" --i2c-poke 0x39=0x04 --i2c-poke 0x3b=0x04 $dr
		r2=$(leg_record "${pfx}r84-susp-ldo12-noidle"); c2=$(leg_cc "$r2")
		if ! leg_ok "$r2"; then note "STOP: leg 1b FAILED ($why) in ${r2:-no record}; read 0x39 and 0x3b by hand (expected 0x06)"; note "round6 verdict: stop"; exit 3; fi
		note "leg 1b cc_delta=$c2 ($r2)"
		d1=$((c0 - c1)); d2=$((c0 - c2))
		note "drops against the baseline: leg 1a (SUSP_EN cleared) $d1 counts, leg 1b (IDLE_EN cleared) $d2 counts; 23,500 counts is 1 mA over 20 minutes, 11,700 is 0.5 mA, 4,834 was the repeat spread in round five"
		verdict=flat
		if [ "$d1" -ge 23500 ]; then
			verdict=positive-suspend
			note "SUSPEND is entered on this board: clearing SUSP_EN on LDO1 and LDO2 dropped the drain by $d1 counts"
		elif [ "$d2" -ge 23500 ]; then
			verdict=positive-idle
			note "the standby input selects IDLE, not SUSPEND: clearing IDLE_EN dropped the drain by $d2 counts while SUSP_EN alone did not; the DTS needs the idle properties, which are outside the round 84 whitelist"
		elif [ "$d1" -ge 11700 ] || [ "$d2" -ge 11700 ]; then
			verdict=possible
			note "a drop between 0.5 and 1 mA has to repeat: run that leg again by hand with the same options before anything else; leg 3 is NOT to be run on this alone"
		elif [ "$d1" -le -11700 ] || [ "$d2" -le -11700 ]; then
			verdict=contaminated
			note "a poke leg drew MORE than the baseline, which clearing an enable cannot cause: that leg is contaminated (a cable, a repaint, a network), repeat it"
		else
			note "flat: neither leg moved by 0.5 mA. From userspace the PMIC's state in this sleep stays undetermined (not entered, or LDO1/LDO2 carry no load in the sleep), and leg 3 (BUCK2 SUSP_VOLT) is NOT to be run this round"
		fi
		note "baseline cc_delta=$c0"
		note "pmic at the end: $(pmic_line)"
		note "round6 verdict: $verdict"
		exit 0
	fi
	# --round6-soc: leg 3, only on a positive-suspend verdict.
	v=$(ls -t "$out"/*-"${pfx}r84-round6-verdict.txt" 2>/dev/null | head -n 1)
	vd=$(sed -n 's/.*round6 verdict: //p' "$v" 2>/dev/null | tail -n 1)
	c0=$(sed -n 's/.*baseline cc_delta=\([-0-9]*\).*/\1/p' "$v" 2>/dev/null | tail -n 1)
	case "$vd" in
	positive-suspend) note "--round6 said positive-suspend ($v), baseline cc_delta=$c0; leg 3 may run" ;;
	positive-idle) note "STOP: --round6 said positive-idle: the pin selects IDLE and BUCK2's idle register 0x15 is outside the round 84 whitelist; this needs the lead's decision, not this tool"; exit 3 ;;
	*) note "STOP: no positive-suspend verdict from --round6 (found '${vd:-none}' in ${v:-no verdict file}); leg 3 does not run without one"; exit 3 ;;
	esac
	note "on-cable proof soc950: 1 minute, / read-only, dram check, 0x16=0x48 (BUCK2 SUSP_VOLT 0.95 V, run register 0x17 untouched)"
	# shellcheck disable=SC2086
	sh "$me" --minutes 1 --rest "$prest" --label "${pfx}r84-proof-soc950" --ro-root --dram-check --i2c-poke 0x16=0x48 $dr
	r=$(leg_record "${pfx}r84-proof-soc950")
	if proof_ok "$r"; then
		note "proof soc950 passed ($r)"
	else
		note "STOP: proof soc950 FAILED ($why) in ${r:-no record}; 0x16 must read 0x6a by hand before anything else, and 950000 does not go in the DTS"
		note "round6-soc verdict: fail"
		exit 3
	fi
	note "proof passed; waiting for the cable to be pulled (pull it now)"
	[ "$dry" -eq 1 ] || wait_for_unplug
	note "leg 3 ${pfx}r84-susp-soc950: 0x16=0x48"
	# shellcheck disable=SC2086
	sh "$me" --minutes "$m" --rest "$rest" --label "${pfx}r84-susp-soc950" --i2c-poke 0x16=0x48 $dr
	r3=$(leg_record "${pfx}r84-susp-soc950"); c3=$(leg_cc "$r3")
	if ! leg_ok "$r3"; then
		note "STOP: leg 3 FAILED ($why) in ${r3:-no record}; 0x16 must read 0x6a by hand, and 950000 is banned from the DTS"
		note "round6-soc verdict: fail"
		exit 3
	fi
	note "leg 3 cc_delta=$c3 against the baseline $c0 ($r3)"
	note "pmic at the end: $(pmic_line)"
	if [ -n "$c0" ] && [ "$c3" -le $((c0 + 11700)) ]; then
		note "leg 3 passed: woke on the alarm and drew no more than the baseline within 0.5 mA ($((c0 - c3)) counts less); BUCK2 SUSP 950000 has survived a leg and may go in the DTS"
		note "round6-soc verdict: pass"
	else
		note "leg 3 drew more than the baseline by $((c3 - ${c0:-0})) counts, or the baseline is unknown: 950000 does not go in the DTS"
		note "round6-soc verdict: fail"
	fi
	exit 0
fi
WIFI_MODULES="rtw88_8723ds rtw88_8723d rtw88_8723x rtw88_sdio rtw88_core"
UDC_FILE=""
for u in /sys/kernel/config/usb_gadget/*/UDC; do [ -f "$u" ] && UDC_FILE="$u" && break; done
mkdir -p "$out" || exit 1
rec="$out/$(date +%Y%m%d-%H%M%S)${label:+-$label}.txt"
battery=""
for d in /sys/class/power_supply/*; do
	[ "$(cat "$d/type" 2>/dev/null)" = "Battery" ] && { battery="$d"; break; }
done
# The PMIC keeps a 28-bit coulomb counter (BD71828_REG_CC_CNT3..0, 0xb5 to
# 0xb8). Since round 85 (mainline patch 0045) the kernel publishes it as the
# battery node's charge_counter, in uAh relative to the gauge's full pin
# (positive above it), and that is what cc_read reads first; the raw count
# through the regmap debugfs is kept beside it as cc_count_raw for a
# cross-check, and is the one number here that does not depend on the pack's
# terminal voltage. Calibrated on the bench, 15 September 2026: 439,792 counts
# in 61 s at 368 mA of charge, so about 70,400 counts per mAh.
CC_REGS=/sys/kernel/debug/regmap/2-004b/registers
CC_PER_MAH=70400
cc_read() {
	[ -f "$battery/charge_counter" ] || { echo ""; return; }
	cat "$battery/charge_counter" 2>/dev/null
}
cc_read_raw() {
	[ -r "$CC_REGS" ] || mount -t debugfs none /sys/kernel/debug 2>/dev/null
	[ -r "$CC_REGS" ] || { echo ""; return; }
	hex=$(grep -E '^b[5-8]: ' "$CC_REGS" | sort | sed 's/^b[5-8]: //' | tr -d '\n')
	[ ${#hex} -eq 8 ] || { echo ""; return; }
	printf '%d' "0x$hex"
}
read_pack() {
	# name, then the numbers the PMIC gives: uV, uA (sign: positive is charging), %,
	# the kernel's charge_counter in uAh, and the raw count for a cross-check
	printf '%s voltage_uv=%s current_ua=%s capacity=%s status=%s cc_uah=%s cc_count=%s\n' "$1" \
		"$(cat "$battery/voltage_now" 2>/dev/null)" "$(cat "$battery/current_now" 2>/dev/null)" \
		"$(cat "$battery/capacity" 2>/dev/null)" "$(cat "$battery/status" 2>/dev/null)" \
		"$(cc_read)" "$(cc_read_raw)"
}
snapshot() {
	echo "--- $1: regulators"
	for r in /sys/class/regulator/*; do
		printf '%s %s\n' "$(cat "$r/name" 2>/dev/null)" "$(cat "$r/state" 2>/dev/null)"
	done | sort
	echo "--- $1: mmc runtime power"
	for m in /sys/bus/mmc/devices/* /sys/class/mmc_host/*; do
		[ -e "$m" ] || continue
		printf '%s %s %s\n' "$(basename "$m")" "$(cat "$m/power/runtime_status" 2>/dev/null)" "$(cat "$m/power/control" 2>/dev/null)"
	done
	lsmod 2>/dev/null | grep -E "^rtw88_core|^aw99703" | awk '{print "module", $1, "refs", $3}'
	
	echo "--- $1: wakeup sources (active_since != 0 means armed now)"
	[ -r /sys/kernel/debug/wakeup_sources ] || mount -t debugfs none /sys/kernel/debug 2>/dev/null
	awk 'NR==1 || $6 != 0 || $2 > 0' /sys/kernel/debug/wakeup_sources 2>/dev/null | head -20
	echo "--- $1: cmdline"; cat /proc/cmdline
}
# TRANSPARENT IDLE MUST NOT RUN DURING A LEG, and until round 96 it could.
#
# libra2-powerd now suspends the device behind the screen after 15 s of
# quiet. A leg is 15 s of quiet almost by definition: the probe rests, then
# sleeps, then rests. On 22 September 2026 that froze round 95 in its own
# 60 s rest for half an hour, and the figure it would have produced would
# have been the daemon's sleep, not the leg's.
#
probe_inhibit

{
	echo "sleep-drain-probe label=${label:-none} minutes=$minutes rest=$rest dry=$dry"
	if [ "$probe_inhibit_made" = 1 ]; then
		echo "transparent idle is held off for this leg ($LIBRA2_NOSUSPEND)"
	elif [ "${LIBRA2_PROBE_HOLDS:-0}" = 1 ]; then
		echo "transparent idle is held off by the run that started this leg ($LIBRA2_NOSUSPEND)"
	else
		echo "NOTE: $LIBRA2_NOSUSPEND was already there or could not be made, so this leg does NOT own the inhibit: if libra2-powerd idles during it the numbers are its sleep and not this one's"
	fi
	echo "kernel $(uname -r), boot $(cut -d. -f1 /proc/uptime)s up, $(date -u +%FT%TZ)"
	snapshot before
	[ -n "$pokes" ] && echo "pmic before: $(pmic_line)"
	# The DRAM proof: a file of random bytes in tmpfs, hashed before the
	# sleep and again straight after the wake. Written before the rest so
	# the reading is taken with the CPU idle.
	DRAM_FILE=/tmp/sleep-drain-dram-check.bin; DRAM_MB=64; dram_before=""
	if [ "$dramchk" -eq 1 ]; then
		if head -c $((DRAM_MB * 1024 * 1024)) /dev/urandom > "$DRAM_FILE" 2>/dev/null; then
			dram_before=$(sha256sum "$DRAM_FILE" | cut -d' ' -f1)
			echo "dram check: $DRAM_MB MB of random bytes in $DRAM_FILE (tmpfs), sha256 $dram_before"
		else
			echo "dram check: could NOT write $DRAM_FILE, so no check this leg"
		fi
	fi
	echo "resting ${rest}s awake before the first reading"
	sleep "$rest"
	read_pack before
	udc_was=""
	if [ "$nowifi" -eq 1 ]; then
		echo "unloading the Wi-Fi modules: $WIFI_MODULES"
		for m in $WIFI_MODULES; do rmmod "$m" 2>&1; done
		lsmod | grep -c rtw88 | sed 's/^/rtw88 modules still loaded: /'
	fi
	if [ "$nousb" -eq 1 ] && [ -n "$UDC_FILE" ]; then
		udc_was="$(cat "$UDC_FILE")"
		echo "unbinding the USB gadget from ${udc_was:-nothing} ($UDC_FILE)"
		echo "" > "$UDC_FILE" 2>&1
	fi
	INITTAB=/etc/inittab
	if [ "$hold" -eq 1 ]; then
		cp "$INITTAB" /tmp/inittab.before-probe
		sed -i 's|^::respawn:/usr/sbin/libra2-session|#&|' "$INITTAB"
		kill -HUP 1
		sleep 1
		killall libra2-launcher2 libra2-session 2>/dev/null
		sleep 3
		echo "launcher held down: pids left [$(pidof libra2-launcher2)]"
	fi
	CONS=/sys/module/printk/parameters/console_suspend
	if [ "$consusp" -eq 1 ] && [ -w "$CONS" ]; then
		echo "console_suspend was $(cat "$CONS"), set to Y for this sleep"
		echo Y > "$CONS"
	fi
	# BUS/DRIVER/DEVICE, unbound in the order given, bound again in reverse.
	unbound=""
	for u in $unbinds; do
		bus=${u%%/*}; rest_=${u#*/}; drv=${rest_%%/*}; dev=${rest_#*/}
		d=/sys/bus/$bus/drivers/$drv
		if [ -e "$d/$dev" ]; then
			echo "unbinding $dev from $drv on $bus"
			echo "$dev" > "$d/unbind" 2>&1 && unbound="$u $unbound"
		else
			echo "NOT bound, so not unbound: $dev is not under $d"
		fi
	done
	for g in $gpiolow; do
		if echo "$g" > /sys/class/gpio/export 2>/dev/null && [ -d "/sys/class/gpio/gpio$g" ]; then
			echo out > "/sys/class/gpio/gpio$g/direction"
			echo 0 > "/sys/class/gpio/gpio$g/value"
			echo "gpio $g exported and driven low for the sleep (value now $(cat /sys/class/gpio/gpio$g/value))"
		else
			echo "gpio $g could NOT be exported (still claimed by a driver?), so it stays as it is"
		fi
	done
	# [BUS:ADDR:]REG=VAL, byte writes with i2cset -f, each read back; the
	# old values are kept as BUS:ADDR:REG=OLD and put back in reverse order
	# after the wake. A dry run only reads.
	poked=""
	for pk in $pokes; do
		lhs=${pk%%=*}; val=${pk##*=}
		case "$lhs" in
		*:*:*) bus=${lhs%%:*}; tail_=${lhs#*:}; addr=${tail_%%:*}; reg=${tail_#*:} ;;
		*) bus=2; addr=0x4b; reg=$lhs ;;
		esac
		old=$(i2cget -f -y "$bus" "$addr" "$reg" 2>/dev/null)
		if [ -z "$old" ]; then
			echo "i2c $bus:$addr register $reg: unreadable, so not written"
			continue
		fi
		if [ "$dry" -eq 1 ]; then
			echo "dry run: i2c $bus:$addr register $reg is $old and would be set to $val"
			continue
		fi
		if i2cset -f -y "$bus" "$addr" "$reg" "$val" 2>/dev/null; then
			now=$(i2cget -f -y "$bus" "$addr" "$reg" 2>/dev/null)
			if [ -n "$now" ] && [ $((now)) -eq $((val)) ]; then
				echo "i2c $bus:$addr register $reg was $old, set to $val for the sleep (reads back $now)"
			else
				echo "i2c $bus:$addr register $reg was $old, written $val but reads back ${now:-nothing}: MISMATCH"
			fi
			poked="$bus:$addr:$reg=$old $poked"
		else
			echo "i2c $bus:$addr register $reg: could NOT be written (was $old)"
		fi
	done
	# The on-cable proof's other half: nothing dirty in the page cache and
	# / read-only through the sleep, so a resume that ran with a rail out
	# of spec cannot write a corrupt page to the card. A refused remount
	# (a file open for writing on /) is recorded, with the writers.
	ro_done=0
	if [ "$roroot" -eq 1 ]; then
		sync; echo 3 > /proc/sys/vm/drop_caches 2>/dev/null
		if [ "$dry" -eq 1 ]; then
			echo "dry run: synced and caches dropped, / not remounted read-only"
		elif mount -o remount,ro / 2>/dev/null; then
			ro_done=1
			echo "/ remounted read-only for the sleep, after sync and drop_caches"
		else
			echo "/ could NOT be remounted read-only, so sync and drop_caches only; open for writing on /:"
			for p in /proc/[0-9]*; do
				for f in "$p"/fd/*; do
					t=$(readlink "$f" 2>/dev/null) || continue
					case "$t" in /tmp/*|/run/*|/mnt/*|/dev/*|/proc/*|/sys/*|socket:*|pipe:*|anon_inode:*|"") continue ;; esac
					fl=$(awk '/^flags:/ {print $2; exit}' "$p/fdinfo/${f##*/}" 2>/dev/null)
					case "$fl" in *1|*2|*3|*5|*6|*7) echo "  $(cat "$p/comm" 2>/dev/null) $t" ;; esac
				done
			done 2>/dev/null | sort -u | head -n 10
		fi
	fi
	pm_extra=""
	[ "$standby" -eq 1 ] && pm_extra="--standby"
	if [ "$dry" -eq 1 ]; then
		echo "dry run: no sleep"
	else
		echo "sleeping $((minutes * 60))s on the alarm at $(date -u +%FT%TZ)${pm_extra:+ ($pm_extra)}"
		pm suspend --wake-in $((minutes * 60)) $pm_extra 2>&1
		echo "awake at $(date -u +%FT%TZ)"
		# The pack is read NOW: until 16 September 2026 the after reading
		# came a rest later, so every leg carried a minute of the awake
		# draw (2 mAh at 120 mA, 5 mAh under a load) inside its "sleep"
		# window, 6 to 15 mA on a 20-minute leg. The figures in
		# docs/power/kobo-sleep-drain-2026-09-14.md up to round 84 are high
		# by that much; the gauge's own "resumed after" line (patch 0045)
		# is the clean number.
		read_pack after-at-wake
	fi
	if [ "$ro_done" -eq 1 ]; then
		if mount -o remount,rw / 2>/dev/null; then echo "/ read-write again"; else echo "/ could NOT be remounted read-write"; fi
	fi
	if [ "$dramchk" -eq 1 ] && [ -n "$dram_before" ]; then
		dram_after=$(sha256sum "$DRAM_FILE" 2>/dev/null | cut -d' ' -f1)
		if [ "$dram_after" = "$dram_before" ]; then
			echo "dram check: ok ($DRAM_MB MB hashed the same after the wake)"
		else
			echo "dram check: MISMATCH ($dram_before before, ${dram_after:-nothing} after): the DRAM did not come through the sleep intact"
		fi
		rm -f "$DRAM_FILE"
	fi
	if [ "$dry" -eq 0 ]; then
		# The launcher repaints and the USB link comes back in these seconds.
		sleep "$rest"
	fi
	for pk in $poked; do
		lhs=${pk%%=*}; old=${pk##*=}
		bus=${lhs%%:*}; tail_=${lhs#*:}; addr=${tail_%%:*}; reg=${tail_#*:}
		if i2cset -f -y "$bus" "$addr" "$reg" "$old" 2>/dev/null; then
			now=$(i2cget -f -y "$bus" "$addr" "$reg" 2>/dev/null)
			if [ -n "$now" ] && [ $((now)) -eq $((old)) ]; then
				echo "i2c $bus:$addr register $reg back to $old (reads back $now)"
			else
				echo "i2c $bus:$addr register $reg written back $old but reads back ${now:-nothing}: MISMATCH"
			fi
		else
			echo "i2c $bus:$addr register $reg could NOT be restored to $old"
		fi
	done
	for g in $gpiolow; do
		[ -d "/sys/class/gpio/gpio$g" ] || continue
		echo 1 > "/sys/class/gpio/gpio$g/value"
		echo "$g" > /sys/class/gpio/unexport
		echo "gpio $g high again and unexported"
		sleep 1
	done
	for u in $unbound; do
		bus=${u%%/*}; rest_=${u#*/}; drv=${rest_%%/*}; dev=${rest_#*/}
		echo "binding $dev to $drv again"
		if ! echo "$dev" > "/sys/bus/$bus/drivers/$drv/bind" 2>&1; then
			sleep 2
			# A refused bind is often a device the deferred-probe worker
			# already bound the moment its supplier came back.
			echo "$dev" > "/sys/bus/$bus/drivers/$drv/bind" 2>/dev/null
			[ -e "/sys/bus/$bus/drivers/$drv/$dev" ] && echo "  bound (the kernel had it back already)" || echo "  STILL NOT BOUND: $dev"
		fi
		case "$dev" in
		ci_hdrc.0)
			sleep 2
			/etc/init.d/S05libra2-usbgadget rebind >/dev/null 2>&1
			/etc/init.d/S30libra2-usbnet start >/dev/null 2>&1
			echo "USB gadget and usbnet started again" ;;
		esac
	done
	[ -n "$unbound" ] && sleep 3
	if [ "$consusp" -eq 1 ] && [ -w "$CONS" ]; then
		echo N > "$CONS"; echo "console_suspend back to N"
	fi
	if [ "$hold" -eq 1 ]; then
		cp /tmp/inittab.before-probe "$INITTAB"
		kill -HUP 1
		sleep 10
		echo "launcher back: pids [$(pidof libra2-launcher2)]"
	fi
	if [ "$nousb" -eq 1 ] && [ -n "$UDC_FILE" ] && [ -n "$udc_was" ] && [ -z "$(cat "$UDC_FILE")" ]; then
		echo "rebinding the USB gadget to $udc_was"
		echo "$udc_was" > "$UDC_FILE" 2>&1
	fi
	if [ "$nowifi" -eq 1 ]; then
		echo "reloading rtw88_8723ds and starting Wi-Fi"
		modprobe rtw88_8723ds 2>&1
		/etc/init.d/S40libra2-wifi start >/dev/null 2>&1
	fi
	read_pack after
	[ -n "$pokes" ] && echo "pmic after: $(pmic_line)"
	echo "--- after: dmesg lines of note (mmdc, error, fail, timed out, oops, bug), last 200 lines"
	dmesg 2>/dev/null | tail -n 200 | grep -iE 'mmdc|error|fail|timed out|oops|bug' | tail -n 15
	snapshot after
	b=$(grep '^before voltage_uv=' "$rec" 2>/dev/null | sed 's/.*voltage_uv=\([0-9]*\).*/\1/')
} >"$rec" 2>&1
a=$(grep '^after-at-wake voltage_uv=' "$rec" | sed 's/.*voltage_uv=\([0-9]*\).*/\1/')
[ -n "$a" ] || a=$(grep '^after voltage_uv=' "$rec" | sed 's/.*voltage_uv=\([0-9]*\).*/\1/')
b=$(grep '^before voltage_uv=' "$rec" | sed 's/.*voltage_uv=\([0-9]*\).*/\1/')
ca=$(grep '^after-at-wake ' "$rec" | sed -n 's/.*cc_count=\([0-9]*\).*/\1/p')
[ -n "$ca" ] || ca=$(grep '^after ' "$rec" | sed -n 's/.*cc_count=\([0-9]*\).*/\1/p')
cb=$(grep '^before ' "$rec" | sed -n 's/.*cc_count=\([0-9]*\).*/\1/p')
ua=$(grep '^after ' "$rec" | sed -n 's/.*cc_uah=\(-*[0-9]*\) .*/\1/p')
ub=$(grep '^before ' "$rec" | sed -n 's/.*cc_uah=\(-*[0-9]*\) .*/\1/p')
cc_text=""
if [ -n "$ca" ] && [ -n "$cb" ] && [ "$minutes" -gt 0 ]; then
	# The counter goes up on charge, so before minus after is what left the pack.
	# Tenths of a mAh, and the mean current over the sleep in mA.
	d=$(( cb - ca ))
	cc_text=" cc_delta=$d drain_dmah=$(( d * 10 / CC_PER_MAH )) mean_ma=$(( d * 60 / (CC_PER_MAH * minutes) ))"
elif [ -n "$ua" ] && [ -n "$ub" ] && [ "$minutes" -gt 0 ]; then
	# No debugfs: the kernel's own uAh figure (round 85), the same arithmetic.
	d=$(( ub - ua ))
	cc_text=" cc_uah_delta=$d drain_dmah=$(( d / 100 )) mean_ma=$(( d * 60 / (1000 * minutes) ))"
fi
if [ -n "$a" ] && [ -n "$b" ]; then
	echo "summary label=${label:-none} minutes=$minutes drop_mv=$(( (b - a) / 1000 )) before_uv=$b after_uv=$a$cc_text" >>"$rec"
else
	echo "summary label=${label:-none} minutes=$minutes drop_mv=unknown" >>"$rec"
fi

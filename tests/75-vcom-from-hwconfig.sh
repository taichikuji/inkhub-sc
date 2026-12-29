#!/usr/bin/env bash
#
# This panel's own VCOM, read out of this unit's NTX hwconfig record.
#
# Round 8a part 2, DEVIATIONS 277. VCOM is the panel's common-plane bias and it
# is calibrated per INDIVIDUAL PANEL at the factory. Until this round the
# device tree pinned one number for every device, and that number was not
# either of our panels': it was the vendor driver's own starting placeholder,
# copied out of a dmesg capture 256 lines before the same capture showed the
# vendor reading the real calibration. Our dev unit ran 176 mV off.
#
# The three halves that close it, and what this file asserts about each:
#
#   1. the decoder, mainline/rootfs/usr/sbin/libra2-vcom, run FOR REAL against
#      two synthetic hwconfig records with measured calibrations and mutated copies. This is
#      the part that decides whether a panel gets biased at all, so it is
#      exercised rather than described;
#   2. the record layout it decodes against, which must agree with the wifi
#      test payload's copy on every field they both name;
#   3. the wiring: S20libra2-display passes the value to the module and
#      refuses to load the display stack without one.
#
# Nothing here needs a build. Everything it reads is in the tree.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

conf="${REPO}/mainline/rootfs/etc/libra2-linux/hwconfig.conf"
vcom="${REPO}/mainline/rootfs/usr/sbin/libra2-vcom"
display="${REPO}/mainline/rootfs/etc/init.d/S20libra2-display"
patch="${REPO}/mainline/patches/0019-drm-mxc-epdc-vcom-from-hwconfig.patch"
dts="${REPO}/mainline/dts/imx6sll-kobo-libra2.dts"
ours="${REPO}/tests/fixtures/hwconfig/dev.bin"
theirs="${REPO}/tests/fixtures/hwconfig/working.bin"

heading "the record layout, and its agreement with the wifi test payload"

assert_file "the installed system's hwconfig layout ships in the rootfs" "${conf}"
assert_file "the decoder ships in the rootfs" "${vcom}"

if [ ! -f "${conf}" ]; then
	finish
	exit
fi

# shellcheck source=/dev/null
. "${conf}"
# shellcheck source=mainline/phase2/wifi-test.conf
. "${REPO}/mainline/phase2/wifi-test.conf"

# The two files describe the same 512 byte record for two different readers.
# Where they name the same thing they must say the same thing, or one of them
# is reading the wrong byte off a real device.
assert_eq "both files read the same block device" \
	"${WIFI_TEST_HWCFG_DEV}" "${HWCFG_DEV}"
assert_eq "both files read the same sector" \
	"${WIFI_TEST_HWCFG_SECTOR}" "${HWCFG_SECTOR}"
assert_eq "both files read the same number of sectors" \
	"${WIFI_TEST_HWCFG_SECTORS}" "${HWCFG_SECTORS}"
assert_eq "both files expect the same magic" \
	"${WIFI_TEST_HWCFG_MAGIC}" "${HWCFG_MAGIC}"
assert_eq "both files put bPCB at the same offset" \
	"${WIFI_TEST_HWCFG_BPCB_OFFSET}" "${HWCFG_BPCB_OFFSET}"
assert_eq "both files put bPMIC at the same offset" \
	"${WIFI_TEST_HWCFG_BPMIC_OFFSET}" "${HWCFG_BPMIC_OFFSET}"

# The VCOM field is two bytes and they are adjacent, high byte first. A layout
# that says otherwise decodes to a different number entirely: the high byte on
# both our units is 0xFF, so reading the low byte alone gives 114 and 125,
# which is what DEVIATIONS 229 and the wifi test runbook both record as if it
# were the whole field.
assert_eq "the VCOM low byte follows the high byte" \
	"$((HWCFG_VCOM_HI_OFFSET + 1))" "${HWCFG_VCOM_LO_OFFSET}"
assert_eq "the VCOM field starts at offset 55 (struct index 39)" \
	"55" "${HWCFG_VCOM_HI_OFFSET}"

# The range check is the vendor's own (mxc_epdc_v2_fb.c:2796) and it is
# written down twice, here and in the kernel patch. They have to agree.
assert_eq "the userspace VCOM floor is the vendor's" "-3050000" "${HWCFG_VCOM_MIN_UV}"
assert_eq "the userspace VCOM ceiling is the vendor's" "-500000" "${HWCFG_VCOM_MAX_UV}"
if [ -f "${patch}" ]; then
	assert_contains "the kernel patch uses the same floor" \
		"$(cat "${patch}")" "MXC_EPDC_VCOM_MIN_UV (${HWCFG_VCOM_MIN_UV})"
	assert_contains "the kernel patch uses the same ceiling" \
		"$(cat "${patch}")" "MXC_EPDC_VCOM_MAX_UV (${HWCFG_VCOM_MAX_UV})"
else
	fail "no ${patch}: the kernel half of this is missing"
fi

heading "the decoder, run for real against reproducible records with both measured calibrations"

# run_vcom LABEL FILE EXPECTED_STATUS EXPECTED_OUTPUT
run_vcom() {
	local name="$1" file="$2" want_status="$3" want_out="$4" got_out got_status
	if [ ! -f "${file}" ]; then
		fail "${name}: no ${file}"
		return
	fi
	got_out="$(sh "${vcom}" --conf "${conf}" --file "${file}" 2>/dev/null)"
	got_status=$?
	assert_eq "${name}: exit status" "${want_status}" "${got_status}"
	assert_eq "${name}: the microvolts" "${want_out}" "${got_out}"
}

# The two numbers that matter. The dev unit's is corroborated by its own stock
# dmesg, which prints the vendor kernel reading the same bytes:
#   fake_s1d13522_initEx3:VCOM from HWCONFIG 0xff72=>-142 10mV,-1420000 uV
# The working unit's is corroborated by the stock display snapshot in
# docs/display-perf/, where sysfs reads vcom = -1294mV: -1310000 uV quantised
# down to selector 66 of the PMIC's 19607 uV steps.
run_vcom "development calibration fixture" "${ours}" 0 "${HWCFG_VCOM_UV_DEV_UNIT}"
run_vcom "working calibration fixture" "${theirs}" 0 "${HWCFG_VCOM_UV_WORKING_UNIT}"
assert_eq "the two units do NOT share a calibration" \
	"different" \
	"$([ "${HWCFG_VCOM_UV_DEV_UNIT}" = "${HWCFG_VCOM_UV_WORKING_UNIT}" ] && echo same || echo different)"

heading "the decoder's refusals"

# A decoder that has only ever seen records it likes has not been tested. Each
# mutant below is a way a real record can go wrong, and every one of them must
# end with no number on stdout: the caller's contract is that an empty stdout
# or a non-zero status means the display does not come up.
mutants="$(mktemp -d)"
trap 'rm -rf "${mutants}"' EXIT

if [ -f "${ours}" ]; then
	python3 - "${ours}" "${mutants}" "${HWCFG_VCOM_HI_OFFSET}" "${HWCFG_VCOM_LO_OFFSET}" <<'PY'
import sys

raw = open(sys.argv[1], "rb").read()
work, hi, lo = sys.argv[2], int(sys.argv[3]), int(sys.argv[4])

# VCOM 0: the vendor's own "no value stored", which we have nothing to fall
# back to.
bad = bytearray(raw)
bad[hi] = 0
bad[lo] = 0
open(work + "/zero.bin", "wb").write(bytes(bad))

# -40960000 uV: far outside anything a panel takes, the shape a corrupt or
# half-written record has.
bad = bytearray(raw)
bad[hi] = 0xF0
bad[lo] = 0x00
open(work + "/wild.bin", "wb").write(bytes(bad))

# +1420000 uV: the right magnitude with the sign lost, which is the mistake a
# decoder makes when it forgets the field is signed. VCOM is negative.
bad = bytearray(raw)
bad[hi] = 0x00
bad[lo] = 0x8E
open(work + "/positive.bin", "wb").write(bytes(bad))

# Not a record at all.
open(work + "/no-magic.bin", "wb").write(b"\0" * 512)

# A record truncated below the fields this decodes.
open(work + "/short.bin", "wb").write(raw[:32])
PY
	run_vcom "a record whose VCOM is 0" "${mutants}/zero.bin" 1 ""
	run_vcom "a VCOM far outside the vendor's window" "${mutants}/wild.bin" 1 ""
	run_vcom "a POSITIVE VCOM, the sign-loss mistake" "${mutants}/positive.bin" 1 ""
	run_vcom "a sector that is not a record" "${mutants}/no-magic.bin" 1 ""
	run_vcom "a record too short to hold the field" "${mutants}/short.bin" 2 ""
else
	fail "no ${ours} to mutate: the decoder tests require the documented calibration fixture"
fi

heading "the wiring: what the init script does with the number"

if [ ! -f "${display}" ]; then
	fail "no ${display}"
	finish
	exit
fi
script="$(cat "${display}")"

# shellcheck disable=SC2016  # these are the script's own lines, matched literally
assert_contains "S20libra2-display reads this panel's VCOM" \
	"${script}" 'vcom_uv="$(libra2-vcom'
# shellcheck disable=SC2016
assert_contains "and hands it to the module" \
	"${script}" 'vcom_uv=${vcom_uv}'

# The refusal, which is the point. Two ways it can go wrong and both must end
# the same way: no modprobe of the display stack.
assert_contains "a missing decoder stops the display stack" \
	"${script}" 'libra2-vcom is not installed'
assert_contains "an unreadable record stops the display stack too" \
	"${script}" "this panel's VCOM could not be read"

# The order matters: the VCOM must be in hand BEFORE the EPDC module is
# loaded, because the driver programmes it at probe and refuses without it.
# shellcheck disable=SC2016  # a literal pattern, not an expansion
vcom_line="$(grep -n 'vcom_uv="\$(libra2-vcom' "${display}" | head -1 | cut -d: -f1)"
modprobe_line="$(grep -n 'modprobe mxc_epdc_drm' "${display}" | head -1 | cut -d: -f1)"
if [ -n "${vcom_line}" ] && [ -n "${modprobe_line}" ] && [ "${vcom_line}" -lt "${modprobe_line}" ]; then
	pass "the VCOM is read before the EPDC module is loaded"
else
	fail "S20libra2-display loads the EPDC before it has this panel's VCOM"
fi

# And it must not have quietly grown a fallback. A default here would be
# invisible: the panel would draw, and the DC imbalance would show up as
# ghost retention weeks later.
if grep -qE '^[^#]*vcom_uv="?-?[0-9]' "${display}"; then
	fail "S20libra2-display assigns a literal VCOM somewhere: there is no number to fall back to"
else
	pass "S20libra2-display has no hardcoded VCOM to fall back to"
fi

heading "and the device tree carries a range, not a value"

if [ -f "${dts}" ]; then
	tree="$(cat "${dts}")"
	assert_not_contains "the old per-unit pin is gone from the tree" \
		"${tree}" "<1235241>"
	assert_contains "the vcom node's floor is the vendor's own check" \
		"${tree}" "regulator-min-microvolt = <500000>"
	assert_contains "and its ceiling is the vendor's own check" \
		"${tree}" "regulator-max-microvolt = <3050000>"
else
	fail "no ${dts}"
fi

finish

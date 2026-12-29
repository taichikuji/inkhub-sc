#!/usr/bin/env bash
#
# Round 85: the BD71828 coulomb-counter gauge, on the build host.
#
# Mainline patch 0045 puts the whole algorithm in a header with no regmap
# and no dev_* in it, drivers/power/supply/bd71828-gauge.h, so that the same
# file the kernel compiles can be lifted out of the patch, compiled here with
# tests/gauge/kernel-shim.h in place of the kernel headers, and driven by
# tests/gauge/test_gauge.c against a simulated pack (tests/gauge/cell.c): a
# real internal resistance the driver does not know exactly, a coulombic
# efficiency under one, an ADC with a gain and an offset, a sense resistor
# that may not be the one the driver was told, and the chip's own counter and
# DONE snapshot. The harness prints one "ok NAME" or "not ok NAME" per
# assertion, which this turns into lines of the suite's own.
#
# The rest of this file pins the shape of the patch: what it adds, what it
# must not do, and that it applies on top of 0023 and 0032 in that order.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WORK=/tmp/libra2-gauge-test
patch45="0045-power-supply-bd71828-a-gauge-from-the-coulomb-counter.patch"
p45="${REPO}/mainline/patches/${patch45}"
series="${REPO}/mainline/patches/series"

heading "the series lists 0045 after 0044"

assert_file "the gauge patch exists" "${p45}"
series_active="$(grep -v '^#' "${series}" 2>/dev/null || true)"
assert_contains "and the series applies it" "${series_active}" "${patch45}"
line44="$(grep -n '^0044-' "${series}" | head -1 | cut -d: -f1)"
line45="$(grep -n '^0045-' "${series}" | head -1 | cut -d: -f1)"
if [ -n "${line44}" ] && [ -n "${line45}" ] && [ "${line44}" -lt "${line45}" ]; then
	pass "0045 follows 0044 in the series"
else
	fail "0045 is at ${line45:-nowhere} and 0044 at ${line44:-nowhere}"
fi
series_text="$(cat "${series}")"
assert_contains "the series comment names the round's record" "${series_text}" \
	"docs/plans/round-85-coulomb-gauge.md"
assert_contains "and says the bench proof is a later step" "${series_text}" \
	"the bench proof is a later"

heading "the shape of the patch"

p45_text="$(cat "${p45}")"
p45_body="$(awk '/^(--- a\/|--- \/dev\/null)/{d=1} d' "${p45}")"
p45_add="$(printf '%s\n' "${p45_body}" | grep -E '^\+[^+]' || true)"
p45_del="$(printf '%s\n' "${p45_body}" | grep -E '^-[^-]' || true)"
p45_add_code="$(printf '%s\n' "${p45_add}" | grep -vE '^\+[[:space:]]*(/\*|\*)' || true)"

assert_contains "it adds the gauge header" "${p45_text}" \
	"+++ b/drivers/power/supply/bd71828-gauge.h"
assert_contains "as a new file" "${p45_text}" "--- /dev/null"
assert_contains "and edits the charger driver" "${p45_text}" \
	"--- a/drivers/power/supply/bd71828-power.c"
p45_files="$(grep -cE '^\+\+\+ b/' "${p45}" || true)"
assert_eq "and touches nothing else" "2" "${p45_files}"
assert_contains "the driver includes the header" "${p45_add}" \
	'+#include "bd71828-gauge.h"'

# THE SIGN FIX: dir is set inside the loop, per register.
assert_contains "dir is set inside the loop body" "${p45_add_code}" "		dir = 1;"
assert_contains "and the old once-only initialisation is gone" "${p45_del}" \
	"-	for (dir = 1, i = 0; i < ARRAY_SIZE(regs); i++) {"

# THE REGISTER POLICY.
assert_contains "the counter is stopped and started with CCNTENB" "${p45_add_code}" \
	"BD7182x_MASK_CCNTENB"
assert_contains "the counter is masked to 28 bits" "${p45_add_code}" "0x0FFFFFFF"
if grep -q "CCNTRST" <<<"${p45_add_code}"; then
	fail "0045 names CCNTRST in code: the reset bit is never to be written"
else
	pass "no line of code in 0045 touches CCNTRST"
fi
assert_contains "the calibration bit is written" "${p45_add_code}" "BD7182x_MASK_CCCALIB"
assert_contains "the snapshot is cleared after it is consumed" "${p45_add_code}" \
	"BD7182x_MASK_CC_FULL_CLR"
assert_contains "and read back afterwards" "${p45_add_code}" \
	"bd71828_cc_read(pwr, pwr->regs->cc_full, &snap)"
assert_contains "BATCAP_MON_LIMIT is read back after a write" "${p45_add_code}" \
	"return bd71828_batcap_read(pwr, read_back);"
assert_contains "the VBAT alarm limit is written on every probe" "${p45_add_code}" \
	"if (bd7182x_write16(pwr, pwr->regs->vbat_alm_limit_u, VBAT_LOW_TH))"

# 0023's fwnode fallback stays, line for line.
for keep in "bat_cfg.fwnode		= dev_fwnode(&pdev->dev);" \
	"if (!bat_cfg.fwnode && pdev->dev.parent)" \
	"bat_cfg.fwnode	= dev_fwnode(pdev->dev.parent);"; do
	if grep -qF -- "-	${keep}" <<<"${p45_del}" || grep -qF -- "-		${keep}" <<<"${p45_del}"; then
		fail "0045 removes 0023's fwnode fallback line: ${keep}"
	else
		pass "0045 keeps 0023's line: ${keep}"
	fi
done

# THE SUSPEND HOOKS: the gauge's bookkeeping precedes 0032's early return in
# both, because the device is a wake source by default and nothing after the
# test runs on it. The review of round 85 asked for exactly this check.
# The function signatures sit outside the hunks' context, so each hunk is
# picked by the line it must contain.
hunk_with() {
	awk -v needle="$1" '/^@@/{h=""} {h=h $0 "\n"} index($0, needle){found=h; grab=1; next} grab && /^@@/{exit} grab{found=found $0 "\n"} END{printf "%s", found}' "${p45}"
}
suspend_hunk="$(hunk_with 'cancel_delayed_work_sync(&pwr->gauge_work);')"
cancel_line="$(grep -n 'cancel_delayed_work_sync(&pwr->gauge_work);' <<<"${suspend_hunk}" | head -1 | cut -d: -f1)"
stamp_line="$(grep -n 'pwr->suspend_cc' <<<"${suspend_hunk}" | head -1 | cut -d: -f1)"
wake_line="$(grep -n 'if (device_may_wakeup(dev))' <<<"${suspend_hunk}" | head -1 | cut -d: -f1)"
if [ -n "${cancel_line}" ] && [ -n "${wake_line}" ] && [ "${cancel_line}" -lt "${wake_line}" ]; then
	pass "suspend cancels the gauge work before the wakeup test"
else
	fail "suspend's cancel is at ${cancel_line:-nowhere} and the wakeup test at ${wake_line:-nowhere}"
fi
if [ -n "${stamp_line}" ] && [ -n "${wake_line}" ] && [ "${stamp_line}" -lt "${wake_line}" ]; then
	pass "and stamps the counter before it"
else
	fail "suspend's counter stamp is at ${stamp_line:-nowhere} and the wakeup test at ${wake_line:-nowhere}"
fi
# The critic's item 7: a DCIN or charge-done interrupt thread arriving after
# the cancel would re-queue the work through the kick; a suspending flag,
# set before the cancel and before the wakeup test, makes the kick a no-op
# until resume clears it.
susp_line="$(grep -n 'pwr->suspending = true;' <<<"${suspend_hunk}" | head -1 | cut -d: -f1)"
if [ -n "${susp_line}" ] && [ -n "${cancel_line}" ] && [ "${susp_line}" -lt "${cancel_line}" ]; then
	pass "suspend sets the suspending flag before the cancel"
else
	fail "suspend's suspending flag is at ${susp_line:-nowhere} and the cancel at ${cancel_line:-nowhere}"
fi
if [ -n "${susp_line}" ] && [ -n "${wake_line}" ] && [ "${susp_line}" -lt "${wake_line}" ]; then
	pass "and before the wakeup test"
else
	fail "suspend's suspending flag is at ${susp_line:-nowhere} and the wakeup test at ${wake_line:-nowhere}"
fi
resume_hunk="$(hunk_with 'pwr->resume_pending = true;')"
flag_line="$(grep -n 'pwr->resume_pending = true;' <<<"${resume_hunk}" | head -1 | cut -d: -f1)"
early_line="$(grep -n 'if (!pwr->irqs_disabled)' <<<"${resume_hunk}" | head -1 | cut -d: -f1)"
clear_line="$(grep -n 'pwr->suspending = false;' <<<"${resume_hunk}" | head -1 | cut -d: -f1)"
if [ -n "${flag_line}" ] && [ -n "${early_line}" ] && [ "${flag_line}" -lt "${early_line}" ]; then
	pass "resume flags the gauge before its own early return"
else
	fail "resume's flag is at ${flag_line:-nowhere} and the early return at ${early_line:-nowhere}"
fi
if [ -n "${clear_line}" ] && [ -n "${flag_line}" ] && [ "${clear_line}" -lt "${flag_line}" ]; then
	pass "and clears the suspending flag before it re-queues the work"
else
	fail "resume's clear of the suspending flag is at ${clear_line:-nowhere} and the re-queue at ${flag_line:-nowhere}"
fi
assert_contains "the kick is a no-op while suspending" "${p45_add_code}" \
	"if (!pwr->gauge_ready || pwr->suspending)"
kick_hunk="$(hunk_with 'if (!pwr->gauge_ready || pwr->suspending)')"
assert_contains "and that is inside bd71828_gauge_kick" "${kick_hunk}" \
	"static void bd71828_gauge_kick(struct bd71828_power *pwr, bool dcin_edge)"
work_hunk="$(hunk_with 'if (pwr->suspending)')"
assert_contains "and the work function returns on the flag too" "${work_hunk}" \
	"bd71828_gauge_work_fn"
assert_not_contains "and 0045 adds no second dev_pm_ops" "${p45_add_code}" \
	"DEFINE_SIMPLE_DEV_PM_OPS"

# THE HEADER SAYS WHAT IT MEASURED AND WHAT IT DID NOT READ.
for fact in "439,792" "70.779" "0x0C000000" "120,586,896" "WAS NOT READ" \
	"CHGDONE_LED_EN" "BAT_CC_MON1" "27 VERSUS 30" "THE SIGN FIX" \
	"Never CCNTRST" "50 per mille by the table and not 30" \
	"gauge: resumed after %lld s, counter moved %lld uAh, rest %lld s"; do
	assert_contains "0045's header carries: ${fact}" "${p45_text}" "${fact}"
done
if grep -q $'\xe2\x80\x94' "${p45}"; then
	fail "0045 contains an em-dash"
else
	pass "0045 contains no em-dash"
fi

heading "the gauge header, lifted out of the patch and compiled on the host"

rm -rf "${WORK}"
mkdir -p "${WORK}"
awk '/^\+\+\+ b\/drivers\/power\/supply\/bd71828-gauge\.h/{f=1; next}
     f && /^--- /{exit}
     f && /^@@/{next}
     f && /^\+/{print substr($0, 2)}' "${p45}" >"${WORK}/bd71828-gauge.h"
if [ -s "${WORK}/bd71828-gauge.h" ] && grep -q "BD71828_GAUGE_H" "${WORK}/bd71828-gauge.h"; then
	pass "the header lifts out of the patch"
else
	fail "could not lift bd71828-gauge.h out of 0045"
	finish
	exit
fi
header_lines="$(wc -l <"${WORK}/bd71828-gauge.h")"
if [ "${header_lines}" -gt 400 ]; then
	pass "and is a real file (${header_lines} lines)"
else
	fail "the lifted header is only ${header_lines} lines"
fi
if grep -qE 'regmap_|dev_(info|err|warn|dbg)\(' "${WORK}/bd71828-gauge.h"; then
	fail "the gauge header reaches for regmap or dev_*: it is meant to be pure"
else
	pass "the gauge header has no regmap and no dev_* in it"
fi
# A plain 64-bit division in kernel C is a link error on ARM (__aeabi_ldivmod
# is not exported), so the header divides through the kernel's helpers, which
# the shim defines as plain division for the host.
assert_contains "64-bit division goes through div64_s64" "$(cat "${WORK}/bd71828-gauge.h")" "div64_s64("
assert_contains "and div_s64" "$(cat "${WORK}/bd71828-gauge.h")" "div_s64("

buildlog="$(mktemp)"
if "${CC:-cc}" -std=gnu99 -Wall -Wextra -Werror -O1 -g \
	-I "${WORK}" -I "${REPO}/tests/gauge" \
	-o "${WORK}/test_gauge" \
	"${REPO}/tests/gauge/test_gauge.c" "${REPO}/tests/gauge/cell.c" -lm 2>"${buildlog}"; then
	pass "the harness and the lifted header build with -Wall -Wextra -Werror"
	if [ -s "${buildlog}" ]; then
		fail "the build printed something, and -Werror means it should not have"
		sed 's/^/          /' "${buildlog}"
	fi
else
	fail "the gauge harness would not compile"
	sed 's/^/          /' "${buildlog}"
	rm -f "${buildlog}"
	finish
	exit
fi
rm -f "${buildlog}"

heading "the pack, simulated"

out="$("${WORK}/test_gauge" 2>&1)"
status=$?
not_ok=0
seen=0
while IFS= read -r line; do
	case "${line}" in
	"ok "*)
		pass "${line#ok }"
		seen=$((seen + 1))
		;;
	"not ok "*)
		fail "${line#not ok }"
		not_ok=$((not_ok + 1))
		seen=$((seen + 1))
		;;
	"#"*) printf '        %s\n' "${line}" ;;
	*) printf '          %s\n' "${line}" ;;
	esac
done <<<"${out}"
summary="$(grep -oE '^# [0-9]+ assertions' <<<"${out}" | head -1)"
claimed="$(sed -E 's/^# ([0-9]+) assertions/\1/' <<<"${summary:-# 0 assertions}")"
assert_eq "every assertion the harness claims to have run was reported" \
	"${claimed}" "${seen}"
if [ "${status}" -ne 0 ] && [ "${not_ok}" -eq 0 ]; then
	fail "the harness exited ${status} without failing an assertion, so it died partway"
elif [ "${status}" -eq 0 ]; then
	pass "the harness exited 0"
fi

heading "the three power patches apply in order to the pinned driver"

# The pinned file is fetched rather than taken from a build tree, so this
# checks the order 0023, 0032, 0045 against exactly what mainline/sources.lock
# names. No network is a skip, never a failure.
pinned="$(awk '$1 == "kernel" { print $2 }' "${REPO}/mainline/sources.lock" 2>/dev/null || true)"
raw="https://raw.githubusercontent.com/akemnade/linux/${pinned}/drivers/power/supply/bd71828-power.c"
apply_dir="${WORK}/apply"
mkdir -p "${apply_dir}/drivers/power/supply"
if [ -z "${pinned}" ]; then
	skip "mainline/sources.lock names no kernel commit, so the pinned driver cannot be fetched"
elif ! command -v curl >/dev/null 2>&1; then
	skip "no curl here to fetch the pinned driver"
elif ! curl -sSL --max-time 20 -o "${apply_dir}/drivers/power/supply/bd71828-power.c" "${raw}" 2>/dev/null ||
	! grep -q "ROHM BD71815, BD71828 and BD71878 Charger driver" "${apply_dir}/drivers/power/supply/bd71828-power.c" 2>/dev/null; then
	skip "the pinned bd71828-power.c could not be fetched (no network from this machine)"
else
	pass "the pinned bd71828-power.c was fetched at ${pinned:0:12}"
	for p in 0023-power-supply-bd71828-capacity-from-the-monitored-battery.patch \
		0032-power-supply-bd71828-charger-irqs-respect-wakeup.patch \
		"${patch45}"; do
		if patch -p1 --forward --dry-run --silent --directory="${apply_dir}" <"${REPO}/mainline/patches/${p}" >/dev/null 2>&1 &&
			patch -p1 --forward --silent --directory="${apply_dir}" <"${REPO}/mainline/patches/${p}" >/dev/null 2>&1; then
			pass "${p%%-*} applies"
		else
			fail "${p%%-*} does not apply in order to the pinned driver"
		fi
	done
	assert_file "and the gauge header is in the patched tree" \
		"${apply_dir}/drivers/power/supply/bd71828-gauge.h"
	if cmp -s "${apply_dir}/drivers/power/supply/bd71828-gauge.h" "${WORK}/bd71828-gauge.h"; then
		pass "byte for byte the file the harness compiled"
	else
		fail "the header patch(1) wrote differs from the one lifted by awk"
	fi
fi

# In the build tree, when there is one: the same check tests/56 makes for the
# other power patches.
mlsrc="${LIBRA2_MAINLINE_SRC:-/build/mainline-src}"
if [ ! -f "${mlsrc}/drivers/power/supply/bd71828-power.c" ]; then
	skip "no kernel tree at ${mlsrc} to check 0045 against"
elif patch -p1 --forward --dry-run --silent --directory="${mlsrc}" <"${p45}" >/dev/null 2>&1; then
	pass "0045 applies cleanly to ${mlsrc}"
elif patch -p1 -R --dry-run --silent --directory="${mlsrc}" <"${p45}" >/dev/null 2>&1; then
	pass "0045 is already applied in ${mlsrc}"
else
	fail "0045 does not apply to ${mlsrc} and is not already in it"
fi

heading "the built kernel carries the gauge's symbols"

out="${OUT}/mainline"
if [ ! -f "${out}/zImage" ]; then
	skip "no out/mainline/zImage to look in (run ./mainline/build.sh)"
elif [ ! -f "${mlsrc}/drivers/power/supply/bd71828-gauge.h" ]; then
	skip "the build tree at ${mlsrc} has no bd71828-gauge.h, so the zImage predates 0045"
else
	if strings "${out}/zImage" 2>/dev/null | grep -q "gauge: coulomb counter 0x%07x"; then
		pass "the zImage carries the probe line"
	elif [ -f "${mlsrc}/../mainline/drivers/power/supply/bd71828-power.o" ] &&
		strings "${mlsrc}/../mainline/drivers/power/supply/bd71828-power.o" 2>/dev/null | grep -q "gauge: coulomb counter"; then
		pass "the built bd71828-power.o carries the probe line"
	else
		skip "the zImage is compressed and the object was not found, so the probe line could not be looked for"
	fi
fi

finish

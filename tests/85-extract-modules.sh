#!/usr/bin/env bash
#
# Grafting the stock kernel's modules out of a backup image is what makes
# round 1 possible at all: the device boots the stock kernel, so nothing loads
# without them, including the USB gadget driver that is the only lifeline.
#
# The layout this has to cope with is not the obvious one. A stock Libra 2 has
# FOUR EMPTY directories under /lib/modules and keeps the real modules at
# /drivers/mx6sll-ntx/. An earlier version of this extractor looked only at
# /lib/modules, found the four empty directories, and reported "no modules"
# against a perfectly good backup. Every case below exists because of that.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

work=/build/test-extract
rm -rf "${work}"
mkdir -p "${work}"

RELEASE=4.1.15-00868-g58a2758be07

heading "the stock layout: empty /lib/modules, modules under /drivers"

card="${work}/stock.img"
modules="${work}/stock-out"
if ! "${REPO}/tests/make-synthetic-card.sh" "${card}" 2 "${RELEASE}" stock >/dev/null 2>&1; then
	fail "could not build the synthetic card"
	finish
	exit
fi
before="$(sha256sum "${card}" | cut -d' ' -f1)"

if out="$("${REPO}/scripts/in-container/extract-modules.sh" "${card}" "${modules}" 2>&1)"; then
	pass "extract-modules.sh succeeded on the stock layout"
else
	fail "extract-modules.sh failed on the stock layout: ${out}"
	finish
	exit
fi

assert_contains "it derived the rootfs partition from hwconfig" "${out}" \
	"bSysPartType=2 puts the rootfs on partition 1"
assert_eq "the backup image was not modified" "${before}" \
	"$(sha256sum "${card}" | cut -d' ' -f1)"

heading "the kernel release is read from the modules, not guessed"

# Every /lib/modules directory on this card is empty, so a directory name
# cannot supply the release. The vermagic inside the modules can.
assert_contains "release taken from vermagic" "${out}" \
	"kernel release ${RELEASE}, from the vermagic of the modules themselves"
assert_ok "the release directory exists" test -d "${modules}/lib/modules/${RELEASE}"

heading "both destinations are populated"

assert_ok "the stock path is preserved" test -d "${modules}/drivers/mx6sll-ntx/usb/gadget"
assert_ok "the wifi driver came across at its stock path" \
	test -f "${modules}/drivers/mx6sll-ntx/wifi/8723ds.ko"

for m in configfs libcomposite u_ether usb_f_ecm usb_f_ecm_subset usb_f_rndis g_ether; do
	# Not `find | grep -q .`: the match is on the first byte with find still
	# walking, and a 141 reads as "missing" (tests/lib.sh, DEVIATIONS
	# 208/210).
	if [ -n "$(find "${modules}/lib/modules/${RELEASE}" -name "${m}.ko")" ]; then
		pass "${m}.ko is where depmod will look"
	else
		fail "${m}.ko is missing from /lib/modules/${RELEASE}"
	fi
done

heading "modules for another kernel are not offered to depmod"

# The real device carries 2.6.35-era leftovers under /drivers/freescale. They
# belong in the graft for fidelity but must never reach /lib/modules/<release>,
# or modprobe could pick one and fail in a confusing way.
assert_ok "the foreign module is kept at its stock path" \
	test -f "${modules}/drivers/freescale/wifi/ar6000.ko"
# Same shape, silent direction: a 141 would report the foreign module as kept
# out of /lib/modules when it had reached it.
if [ -n "$(find "${modules}/lib/modules" -name 'ar6000.ko')" ]; then
	fail "a module built for another kernel reached /lib/modules"
else
	pass "the foreign module was kept out of /lib/modules"
fi
assert_contains "it said so" "${out}" "skipped as built for another kernel"

heading "an explicit --kernel-release wins"

modules2="${work}/override-out"
out2="$(LIBRA2_KERNEL_RELEASE=9.9.9-custom \
	"${REPO}/scripts/in-container/extract-modules.sh" "${card}" "${modules2}" 2>&1 || true)"
assert_contains "the override is used" "${out2}" "from the --kernel-release override"
assert_ok "the overridden directory is the one populated" \
	test -d "${modules2}/lib/modules/9.9.9-custom"

heading "the old layout still works"

legacy="${work}/legacy.img"
legacy_out="${work}/legacy-out"
"${REPO}/tests/make-synthetic-card.sh" "${legacy}" 2 "${RELEASE}" legacy >/dev/null 2>&1
if out3="$("${REPO}/scripts/in-container/extract-modules.sh" "${legacy}" "${legacy_out}" 2>&1)"; then
	pass "extract-modules.sh succeeded on a populated /lib/modules"
	assert_contains "release taken from the directory name" "${out3}" \
		"from a populated /lib/modules directory"
	assert_ok "g_ether.ko is present" \
		test -f "${legacy_out}/lib/modules/${RELEASE}/kernel/drivers/usb/gadget/g_ether.ko"
else
	fail "extract-modules.sh failed on the legacy layout: ${out3}"
fi

heading "empty version directories are a hard failure, not a graft"

# This is the exact shape of a stock Libra 2 with the /drivers tree removed:
# four directories under /lib/modules, all empty, and nothing else. Reporting
# success here would produce a rootfs that cannot load a single module.
empty="${work}/empty.img"
"${REPO}/tests/make-synthetic-card.sh" "${empty}" 2 "${RELEASE}" empty >/dev/null 2>&1
out4="$("${REPO}/scripts/in-container/extract-modules.sh" "${empty}" "${work}/empty-out" 2>&1 || true)"
assert_refuses "an all-empty /lib/modules is refused" \
	"${REPO}/scripts/in-container/extract-modules.sh" "${empty}" "${work}/empty-out2"
assert_contains "the refusal explains what it found" "${out4}" "all empty"
assert_contains "the refusal names the way out" "${out4}" "--kernel-release"

heading "it still refuses what it cannot understand"

android="${work}/android.img"
"${REPO}/tests/make-synthetic-card.sh" "${android}" 8 "${RELEASE}" stock >/dev/null 2>&1
assert_refuses "an Android layout is refused rather than guessed" \
	"${REPO}/scripts/in-container/extract-modules.sh" "${android}" "${work}/out2"

assert_refuses "pointing it at the FAT partition is refused" \
	"${REPO}/scripts/in-container/extract-modules.sh" "${card}" "${work}/out3" 3

blank="${work}/blank.img"
truncate -s 8M "${blank}"
assert_refuses "an image with no hwconfig block is refused" \
	"${REPO}/scripts/in-container/extract-modules.sh" "${blank}" "${work}/out4"

rm -rf "${work}"
finish

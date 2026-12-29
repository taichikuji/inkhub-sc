#!/usr/bin/env bash
#
# U-Boot is a secondary deliverable in round 1 (the stock bootloader stays put),
# so these assertions are about the build being real and the result fitting
# where the boot ROM expects it, not about anything being flashed.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"

heading "U-Boot build products"

# Mainline releases do not rebuild this separate historical deliverable.
# Strict runs still require it; a partial build must not be mistaken for absence.
if [ ! -d "${OUT}/uboot" ]; then
    if [ "${LIBRA2_STRICT:-0}" = 1 ]; then
        fail "vendor U-Boot was not built (--strict)"
    else
        skip "vendor U-Boot was not built; mainline artifacts have their own checks"
    fi
    finish
    exit
fi

for f in u-boot.imx u-boot.bin uboot.config DEFCONFIG; do
	assert_file "out/uboot/${f} exists" "${OUT}/uboot/${f}"
done
[ -f "${OUT}/uboot/u-boot.imx" ] || {
	finish
	exit
}

heading "it is an i.MX bootable image"

# The i.MX6 boot ROM reads an IVT at byte 0x400 of the card. mkimage -T imximage
# puts the IVT at the start of u-boot.imx, and an IVT begins with header tag
# 0xD1 followed by a big endian length and version 0x40 or 0x41.
assert_eq "IVT header tag" "d1" "$(hex_at "${OUT}/uboot/u-boot.imx" 0 1)"
ivt_ver="$(hex_at "${OUT}/uboot/u-boot.imx" 3 1)"
case "${ivt_ver}" in
40 | 41) pass "IVT version 0x${ivt_ver}" ;;
*) fail "IVT version 0x${ivt_ver}, expected 0x40 or 0x41" ;;
esac

bytes="$(stat -c%s "${OUT}/uboot/u-boot.imx")"
if [ "${bytes}" -le "$((UBOOT_MAX_LENGTH))" ]; then
	pass "u-boot.imx (${bytes} bytes) fits the 1022 sector bootloader slot"
else
	fail "u-boot.imx is ${bytes} bytes, larger than the $((UBOOT_MAX_LENGTH)) byte slot"
fi

heading "the config is the NTX i.MX6SLL board"

conf="$(cat "${OUT}/uboot/uboot.config")"
assert_contains "board target" "${conf}" "CONFIG_TARGET_MX6SLL_NTX=y"
assert_contains "512 MB LPDDR2 DDR init" "${conf}" "LPDDR2_512M"
assert_contains "imximage config for the mx6sll_ntx board" "${conf}" \
	"board/freescale/mx6sll_ntx/imximage"

defconfig="$(tr -d '\n' <"${OUT}/uboot/DEFCONFIG")"
assert_contains "defconfig is an mx6sll ntx 512m one" "${defconfig}" "mx6sll_ntx_lpddr2_512m"
assert_not_contains "not the factory test build" "${defconfig}" "mfg"

heading "fastboot is linked in, and cannot be entered"

# Both halves of docs/fastboot-entry.md's finding, asserted against the binary
# rather than the sources, because it is the binary that runs.

# Extracted once. Piping strings into "grep -q" under "set -o pipefail" is a
# trap: grep exits at the first match, strings takes SIGPIPE, and the pipeline
# reports failure for a string that is present. Which string it happens to be
# then depends on where in the binary it lies.
uboot_strings="$(mktemp)"
trap 'rm -f "${uboot_strings}"' EXIT
strings -a "${OUT}/uboot/u-boot.bin" >"${uboot_strings}"

# Present. The command, its implementation, and NTX's own way of invoking it.
for s in "use USB Fastboot protocol" "ntx_config_fastboot_layout" "fastboot q0"; do
	if grep -qxF "${s}" "${uboot_strings}"; then
		pass "the binary contains \"${s}\""
	else
		fail "the binary does not contain \"${s}\""
	fi
done

# Unreachable. _detect_bootmode() gets to every fastboot branch only through
# iUSB_in == 1, iUSB_in comes from ntx_detect_usb_plugin(), and on this device
# (bPMIC 6, not 1) that function's whole body is
#
#     if (gpt_ntx_gpio_ACIN) { ... } else { iRet = 0; }
#
# with gpt_ntx_gpio_ACIN a file-scope pointer that is never assigned under
# _MX6SLL_. gt_ntx_gpio_ACIN, the struct it would point at, exists only in the
# _MX6SL_ and _MX7D_ arms of the table, so it is not compiled at all. The
# proof is the absence of its name string, next to the presence of every key
# GPIO's, which is the same table and the same field.
if grep -qxF "ACIN" "${uboot_strings}"; then
	fail "the binary contains \"ACIN\", so ntx_detect_usb_plugin() may reach a GPIO after all"
else
	pass "the binary has no ACIN GPIO, so ntx_detect_usb_plugin() can only return 0"
fi
for s in "[POWER]" "[PGDN]" "[PGUP]"; do
	if grep -qxF "${s}" "${uboot_strings}"; then
		pass "the binary does contain \"${s}\", so the absence above is not a stripped-strings artefact"
	else
		fail "the binary has no \"${s}\", so the ACIN evidence proves nothing"
	fi
done

heading "the environment offset matches layout.conf"

# CONFIG_ENV_OFFSET is (12 * SZ_64K) in include/configs/mx6sll_ntx.h. That is
# the number layout.conf carries and docs/boot-chain.md cites.
assert_eq "U-Boot env offset" "786432" "$((UBOOT_ENV_OFFSET))"

finish

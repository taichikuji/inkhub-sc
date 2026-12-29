#!/usr/bin/env bash
#
# The kernel is a secondary deliverable in round 1 (the device boots the stock
# kernel), but the config contract still has to hold: every option the spec
# requires must survive olddefconfig, not just be asked for in the fragment.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

heading "kernel build products"

# Mainline releases do not rebuild this separate historical deliverable.
# Strict runs still require it; a partial build must not be mistaken for absence.
if [ ! -d "${OUT}/kernel" ]; then
    if [ "${LIBRA2_STRICT:-0}" = 1 ]; then
        fail "vendor kernel was not built (--strict)"
    else
        skip "vendor kernel was not built; mainline artifacts have their own checks"
    fi
    finish
    exit
fi

for f in zImage kernel.config DEFCONFIG PROVENANCE.txt; do
	assert_file "out/kernel/${f} exists" "${OUT}/kernel/${f}"
done
[ -f "${OUT}/kernel/kernel.config" ] || {
	finish
	exit
}

assert_eq "built from Kobo's own product defconfig" \
	"imx_v7_kobo_defconfig" "$(tr -d '\n' <"${OUT}/kernel/DEFCONFIG")"

heading "zImage looks like a zImage"

# Linux ARM zImage magic 0x016F2818, little endian, at offset 0x24.
assert_eq "zImage magic at 0x24" "18286f01" "$(hex_at "${OUT}/kernel/zImage" 36 4)"

kbytes="$(stat -c%s "${OUT}/kernel/zImage")"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"
if [ "${kbytes}" -le "$((KERNEL_MAX_LENGTH))" ]; then
	pass "zImage (${kbytes} bytes) fits the raw kernel slot"
else
	fail "zImage is ${kbytes} bytes, larger than the $((KERNEL_MAX_LENGTH)) byte slot"
fi

heading "device trees"

for d in imx6sll-e70k02.dtb imx6sll-e70k14.dtb imx6sll-e70k14b00.dtb; do
	assert_file "out/kernel/${d} exists" "${OUT}/kernel/${d}"
	# Flattened device tree magic 0xD00DFEED, big endian, at offset 0.
	assert_eq "${d} has FDT magic" "d00dfeed" "$(hex_at "${OUT}/kernel/${d}" 0 4)"
done

heading "required options survived olddefconfig"

config="${OUT}/kernel/kernel.config"

# Straight from the spec: EPDC framebuffer, evdev, USB gadget ether and mass
# storage, ext4, vfat, loop.
declare -A want=(
	[CONFIG_FB_MXC]=y
	[CONFIG_FB_MXC_EINK_PANEL]=y
	[CONFIG_FB_MXC_EINK_V2_PANEL]=y
	[CONFIG_INPUT_EVDEV]=y
	[CONFIG_USB_GADGET]=y
	[CONFIG_USB_ETH]=m
	[CONFIG_USB_ETH_RNDIS]=y
	[CONFIG_USB_MASS_STORAGE]=m
	[CONFIG_USB_CONFIGFS]=m
	[CONFIG_USB_CONFIGFS_ECM]=y
	[CONFIG_USB_F_ECM]=m
	[CONFIG_USB_F_MASS_STORAGE]=m
	[CONFIG_EXT4_FS]=y
	[CONFIG_VFAT_FS]=y
	[CONFIG_BLK_DEV_LOOP]=y
	[CONFIG_MODULES]=y
	[CONFIG_MODULE_UNLOAD]=y
	[CONFIG_MAGIC_SYSRQ]=y
	[CONFIG_NLS_CODEPAGE_437]=y
	[CONFIG_NLS_ISO8859_1]=y
	[CONFIG_NLS_UTF8]=y
)

for sym in $(printf '%s\n' "${!want[@]}" | sort); do
	got="$(sed -n "s/^${sym}=//p" "${config}")"
	if [ -z "${got}" ]; then
		fail "${sym} is not set (wanted ${want[${sym}]})"
	elif [ "${got}" = "${want[${sym}]}" ]; then
		pass "${sym}=${got}"
	else
		fail "${sym}=${got}, wanted ${want[${sym}]}"
	fi
done

heading "the fragment and the generated config agree"

# Nothing hand-edits a generated .config; the fragment is the only input, so
# every line of it must be reflected in the result.
missing=0
while read -r line; do
	case "${line}" in '' | \#*) continue ;; esac
	sym="${line%%=*}"
	val="${line#*=}"
	got="$(sed -n "s/^${sym}=//p" "${config}")"
	[ "${got}" = "${val}" ] || {
		fail "fragment asks for ${sym}=${val} but the config has '${got}'"
		missing=$((missing + 1))
	}
done <"${REPO}/kernel/libra2.fragment"
[ "${missing}" -eq 0 ] && pass "every line of kernel/libra2.fragment is honoured"

heading "the modules the gadget lifeline needs were built"

for m in g_ether.ko usb_f_ecm.ko libcomposite.ko g_mass_storage.ko \
	usb_f_mass_storage.ko; do
	# Not `find | grep -q .`: the match lands on the first byte while find
	# is still walking, and under pipefail a 141 reads as "not built"
	# (tests/lib.sh, DEVIATIONS 208/210).
	if [ -n "$(find "${OUT}/kernel/modules" -name "${m}")" ]; then
		pass "built ${m}"
	else
		fail "did not build ${m}"
	fi
done

finish

#!/usr/bin/env bash
#
# The phase 2 preparation package: the environment block that gets written, the
# files that go on the FAT partition, and the invariants that make the write
# survivable.
#
# The invariant assertions run whether or not the package has been built. The
# artefact assertions skip without it (./mainline/phase2.sh build), or fail
# under --strict.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=mainline/phase2/phase2.conf
. "${REPO}/mainline/phase2/phase2.conf"
# shellcheck source=layout.conf
. "${REPO}/layout.conf"

out="${OUT}/phase2"
strict="${LIBRA2_STRICT:-0}"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

bootcmd="${PHASE2_BOOTCMD_PROLOGUE}${PHASE2_STOCK_BOOTCMD}"

heading "the boot command's construction"

# The entire safety argument for writing the environment at all: if the
# prologue does nothing, what is left is byte for byte the stock command.
case "${bootcmd}" in
*"${PHASE2_STOCK_BOOTCMD}") pass "the new bootcmd ends with the stock one, verbatim" ;;
*) fail "the new bootcmd does not end with the stock bootcmd" ;;
esac

# The stock bootcmd ends in a space. It is invisible, it is Kobo's, and losing
# it would mean the fall-through is not quite the stock command any more.
case "${PHASE2_STOCK_BOOTCMD}" in
*' ') pass "the stock bootcmd's trailing space survived into phase2.conf" ;;
*) fail "the stock bootcmd in phase2.conf has lost its trailing space" ;;
esac

# Every command it names has to be one the bench proved exists.
for c in "mmc read" "itest.l" "mw.l" "mmc write" "fatload" "source"; do
	assert_contains "the prologue uses ${c}" "${PHASE2_BOOTCMD_PROLOGUE}" "${c}"
done

# The script must not be loaded where the kernel goes: source() runs the
# commands out of the buffer (cmd/source.c:141).
assert_contains "the script loads at its own address" "${PHASE2_BOOTCMD_PROLOGUE}" \
	"${PHASE2_SCRIPT_ADDR}"
assert_ne "which is not the kernel load address" "0x80800000" "${PHASE2_SCRIPT_ADDR}"
assert_ne "and not the device tree address" "0x83000000" "${PHASE2_SCRIPT_ADDR}"

# The flag is consumed before the experiment is attempted, not after. Compare
# the offsets of the consume step and the load step within the prologue.
prefix_consume="${PHASE2_BOOTCMD_PROLOGUE%%mw.l*}"
prefix_load="${PHASE2_BOOTCMD_PROLOGUE%%fatload*}"
if [ "${#prefix_consume}" -lt "${#prefix_load}" ]; then
	pass "the flag is cleared before the experiment is loaded"
else
	fail "the flag is cleared after the load; a hang would loop forever"
fi

heading "the fastboot variant of the prologue"

# docs/fastboot-entry.md section 10 procedure A. Same gate, same flag, a
# different payload, and one extra reason the ordering matters: a fastboot
# session entered from bootcmd has no timeout armed and waits forever, so the
# flag has to be gone before it starts.
fb_bootcmd="${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}${PHASE2_STOCK_BOOTCMD}"
case "${fb_bootcmd}" in
*"${PHASE2_STOCK_BOOTCMD}") pass "the fastboot bootcmd also ends with the stock one, verbatim" ;;
*) fail "the fastboot bootcmd does not end with the stock bootcmd" ;;
esac

for c in "mmc read" "itest.l" "mw.l" "mmc write"; do
	assert_contains "the fastboot prologue uses ${c}" \
		"${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}" "${c}"
done

# do_fastboot() returns CMD_RET_USAGE for argc < 2 (cmd/fastboot.c:86-87). A
# bare "fastboot" prints usage and boots on, which is the bug that makes FSL's
# own check_fastboot() hook useless. The controller number is not optional.
assert_contains "it names a USB controller" \
	"${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}" "fastboot 0"
assert_not_contains "and never invokes fastboot with no argument" \
	"${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}" "fastboot;"

# It writes nothing to the FAT partition and loads nothing from it: that is the
# whole reason to prefer it for the first attempt.
assert_not_contains "it does not touch the FAT partition" \
	"${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}" "fatload"
assert_not_contains "and sources no script" \
	"${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}" "source"

fb_consume="${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT%%mw.l*}"
fb_session="${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT%%fastboot*}"
if [ "${#fb_consume}" -lt "${#fb_session}" ]; then
	pass "the flag is cleared before the fastboot session starts"
else
	fail "the flag is cleared after fastboot starts; a host that never arrives would be a soft brick"
fi

# Both prologues gate on the same sector and the same token, so arming is one
# operation whichever payload is chosen.
assert_contains "both prologues read the same flag sector" \
	"${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}" "mmc read \${loadaddr} ${PHASE2_FLAG_SECTOR_HEX} 1"
assert_contains "and compare the same token" \
	"${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}" "== ${PHASE2_FLAG_TOKEN_UBOOT}"

heading "the flag sector, and the token's endianness"

assert_eq "the flag sector is the one section 8 confirmed" "1552" "${PHASE2_FLAG_SECTOR}"
assert_eq "and its hex form agrees" "1552" "$((PHASE2_FLAG_SECTOR_HEX))"
# It has to be past the environment (16 sectors from 1536) and before the raw
# kernel slot, or it is not free space.
if [ "${PHASE2_FLAG_SECTOR}" -ge $((UBOOT_ENV_OFFSET / 512 + UBOOT_ENV_LENGTH / 512)) ] &&
	[ "${PHASE2_FLAG_SECTOR}" -lt $((KERNEL_OFFSET / 512)) ]; then
	pass "the flag sector is past the environment and before the kernel slot"
else
	fail "the flag sector overlaps something that matters"
fi

# itest.l reads a native little endian word, so the bytes written to the card
# are the token's bytes low first. Getting this backwards is silent.
# %b interprets the octal escapes in the value without treating it as a format.
token_bytes="$(printf '%b' "${PHASE2_FLAG_TOKEN_BYTES}" | od -An -tx1 -v | tr -d ' \n')"
want="$(printf '%s' "${PHASE2_FLAG_TOKEN_UBOOT#0x}" |
	sed -E 's/(..)(..)(..)(..)/\4\3\2\1/')"
assert_eq "the on-card bytes are the token, low byte first" "${want}" "${token_bytes}"

# And the tool that writes them agrees with the constant.
armed_hex="$(sed -n 's/^TOKEN_HEX=//p' "${REPO}/tools/arm-experiment.sh")"
assert_eq "tools/arm-experiment.sh writes the same bytes" "${want}" "${armed_hex}"
assert_eq "and targets the same sector" "${PHASE2_FLAG_SECTOR}" \
	"$(sed -n 's/^DEFAULT_SECTOR=//p' "${REPO}/tools/arm-experiment.sh")"

heading "the documented stock environment still matches the real one"

# stock-env.vars exists so the package can be built on a machine without the
# gitignored dump. When the dump IS here, the two must agree exactly, or the
# synthesised block is a fiction.
dump="${REPO}/backups/recon/uboot-env.bin"
if [ ! -f "${dump}" ]; then
	skip "backups/recon/uboot-env.bin is not here (it is gitignored)"
else
	sed -e '/^[[:space:]]*#/d' -e '/^[[:space:]]*$/d' -e 's/<SP>$/ /' \
		"${REPO}/mainline/phase2/stock-env.vars" >"${tmp}/documented.vars"
	"${REPO}/tools/ubootenv.sh" dump --from "${dump}" --offset 0 >"${tmp}/real.vars" 2>/dev/null
	if diff -q "${tmp}/documented.vars" "${tmp}/real.vars" >/dev/null; then
		pass "mainline/phase2/stock-env.vars matches the device's own environment exactly"
	else
		fail "stock-env.vars and the real dump disagree:"
		diff "${tmp}/documented.vars" "${tmp}/real.vars" | head -6 | sed 's/^/          /'
	fi
fi

heading "the package"

if [ ! -d "${out}" ]; then
	if [ "${strict}" -eq 1 ]; then
		fail "out/phase2 is absent: run ./mainline/phase2.sh build (--strict)"
	else
		skip "out/phase2 is absent: run ./mainline/phase2.sh build"
	fi
	finish
	exit
fi

for f in new-env.bin new-env-fastboot.bin ENV-DIFF.md MANIFEST.txt \
	old-env.vars new-env.vars new-env-fastboot.vars \
	arm-experiment.sh ubootenv.sh; do
	assert_file "out/phase2/${f}" "${out}/${f}"
done

heading "the environment block"

assert_eq "it is exactly one environment block" "$((UBOOT_ENV_LENGTH))" \
	"$(stat -c%s "${out}/new-env.bin")"
assert_ok "its CRC verifies" "${REPO}/tools/ubootenv.sh" verify \
	--from "${out}/new-env.bin" --offset 0
assert_eq "bootcmd in the block is the string phase2.conf defines" "${bootcmd}" \
	"$("${REPO}/tools/ubootenv.sh" get bootcmd --from "${out}/new-env.bin" --offset 0 2>/dev/null)"

# One variable changes. Not two, not "a few".
changed="$(diff "${out}/old-env.vars" "${out}/new-env.vars" | grep -c '^[<>]' || true)"
assert_eq "exactly one variable differs from stock" "2" "${changed}"
only="$(diff "${out}/old-env.vars" "${out}/new-env.vars" | grep '^[<>]' |
	sed -E 's/^[<>] ([a-z_]+)=.*/\1/' | sort -u | tr '\n' ' ')"
assert_eq "and it is bootcmd" "bootcmd " "${only}"

heading "the fastboot environment block"

assert_eq "it is exactly one environment block" "$((UBOOT_ENV_LENGTH))" \
	"$(stat -c%s "${out}/new-env-fastboot.bin")"
assert_ok "its CRC verifies" "${REPO}/tools/ubootenv.sh" verify \
	--from "${out}/new-env-fastboot.bin" --offset 0
assert_eq "bootcmd in the block is the fastboot string phase2.conf defines" \
	"${fb_bootcmd}" \
	"$("${REPO}/tools/ubootenv.sh" get bootcmd --from "${out}/new-env-fastboot.bin" --offset 0 2>/dev/null)"

fb_changed="$(diff "${out}/old-env.vars" "${out}/new-env-fastboot.vars" | grep -c '^[<>]' || true)"
assert_eq "exactly one variable differs from stock" "2" "${fb_changed}"
fb_only="$(diff "${out}/old-env.vars" "${out}/new-env-fastboot.vars" | grep '^[<>]' |
	sed -E 's/^[<>] ([a-z_]+)=.*/\1/' | sort -u | tr '\n' ' ')"
assert_eq "and it is bootcmd" "bootcmd " "${fb_only}"

# The two blocks are alternatives. Writing one and then the other is fine;
# believing they are the same file is not.
if cmp -s "${out}/new-env.bin" "${out}/new-env-fastboot.bin"; then
	fail "the two environment blocks are identical, so one of them is not what it says"
else
	pass "the two environment blocks are different files"
fi

heading "the FAT payload"

fat="${out}/${PHASE2_FAT_DIR}"
for f in "${PHASE2_KERNEL_FILE}" "${PHASE2_DTB_FILE}" boot.scr boot.cmd \
	rtw88/rtw8723d_fw.bin rtw88/LICENCE.rtlwifi_firmware.txt; do
	assert_file "${PHASE2_FAT_DIR}/${f}" "${fat}/${f}"
done

assert_eq "the kernel is the mainline zImage" "18286f01" \
	"$(hex_at "${fat}/${PHASE2_KERNEL_FILE}" 36 4)"
assert_eq "the device tree is a real dtb" "d00dfeed" \
	"$(hex_at "${fat}/${PHASE2_DTB_FILE}" 0 4)"

# boot.scr must be a legacy uImage of type script, because that is what
# source() will accept and what gives us a CRC-checked fall-through.
assert_eq "boot.scr has the legacy image magic" "27051956" "$(hex_at "${fat}/boot.scr" 0 4)"
if command -v mkimage >/dev/null 2>&1; then
	info="$(mkimage -l "${fat}/boot.scr" 2>&1)"
	assert_contains "and it is a script image" "${info}" "Script"
	assert_contains "loaded where the boot command sources it" "${info}" "${PHASE2_SCRIPT_ADDR#0x}"
fi

# The script must not load the kernel over itself.
script_body="$(cat "${fat}/boot.cmd")"
assert_not_contains "boot.cmd does not load anything at the script's address" \
	"${script_body}" "${PHASE2_SCRIPT_ADDR}"
assert_contains "boot.cmd sets an explicit root=" "${script_body}" "root=/dev/mmcblk0p1"
assert_contains "and an explicit rootfstype=" "${script_body}" "rootfstype=ext4"

heading "the WiFi firmware, which mainline needs and the vendor driver did not"

fw="${fat}/rtw88/rtw8723d_fw.bin"
want_sha="$(awk '$2 == "rtw88/rtw8723d_fw.bin" { print $1 }' "${REPO}/mainline/phase2/firmware.lock")"
got_sha="$(sha256sum "${fw}" | cut -d' ' -f1)"
assert_eq "the blob matches its pin in firmware.lock" "${want_sha}" "${got_sha}"
if [ "$(stat -c%s "${fw}")" -gt 4096 ]; then
	pass "and it is a real blob, not an error page ($(stat -c%s "${fw}") bytes)"
else
	fail "the firmware is only $(stat -c%s "${fw}") bytes"
fi
assert_contains "the licence came with it" "$(head -c 400 "${fat}/rtw88/LICENCE.rtlwifi_firmware.txt")" \
	"Redistribution"

heading "the E Ink waveform"

wf="${fat}/imx/epdc/epdc.fw"
if [ ! -f "${wf}" ]; then
	skip "no waveform: ./mainline/phase2.sh build --from <backup.img> extracts it"
else
	# The size the stock kernel was told on its own command line.
	assert_eq "it is the size U-Boot reported to the stock kernel" "2126905" \
		"$(stat -c%s "${wf}")"
	# The panel identifier the running kernel printed out of this blob. This
	# is the assertion that catches an offset that silently read the wrong
	# part of the card, which is a mistake this build has already made once.
	if grep -q "ED070KH3" "${wf}"; then
		pass "and it carries this panel's identifier, so it came from the right offset"
	else
		fail "the waveform does not contain ED070KH3; it was read from the wrong place"
	fi
fi

heading "the module set"

release="$(sed -n 's/^module release: *//p' "${out}/MANIFEST.txt")"
assert_file "modules-${release}.tar.gz" "${out}/modules-${release}.tar.gz"
if [ -f "${out}/modules-${release}.tar.gz" ]; then
	listing="$(tar --list --file "${out}/modules-${release}.tar.gz" 2>/dev/null)"
	assert_contains "it unpacks into lib/modules/${release}" "${listing}" \
		"lib/modules/${release}/"
	# It must not collide with the stock module tree the rootfs already has.
	assert_not_contains "and does not touch the stock 4.1.15 tree" "${listing}" "4.1.15"
	# elants_i2c.ko left this list in round 5b: the driver is retired (the
	# controller speaks HID-over-I2C, DEVIATIONS item 153) and its
	# replacement, i2c-hid-of, rides built in: no module to carry. A
	# pre-5b tarball that still contains the old .ko is not failed for it;
	# nothing will load it once the DTS drops the ekth3500 compatible.
	for m in rtw88_8723ds.ko mxc_epdc_drm.ko; do
		assert_contains "carries ${m}" "${listing}" "${m}"
	done
fi

heading "the package says it was never written anywhere"

manifest="$(cat "${out}/MANIFEST.txt")"
assert_contains "the manifest says so" "${manifest}" "NOTHING IN THIS ROUND WAS WRITTEN TO THE DEVICE"
assert_contains "the diff document explains the CRC fallback" \
	"$(cat "${out}/ENV-DIFF.md")" "compiled-in default environment"

finish

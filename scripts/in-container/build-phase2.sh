#!/usr/bin/env bash
#
# Runs INSIDE the build container (docker/Dockerfile), as root.
#
# Assembles everything round 2c phase 2 needs to write, into /out/phase2/.
# NOTHING HERE TOUCHES A DEVICE. Every path it writes is under /out.
#
# Set PHASE2_BACKUP to a whole-card backup image to have the E Ink waveform
# extracted from it (./mainline/phase2.sh build --from IMG mounts it there,
# read only).
set -euo pipefail

repo=/repo
out=/out/phase2
mainline_out=/out/mainline

# shellcheck source=mainline/phase2/phase2.conf
. "${repo}/mainline/phase2/phase2.conf"
# shellcheck source=mainline/phase2/fastboot.conf
. "${repo}/mainline/phase2/fastboot.conf"
# shellcheck source=layout.conf
. "${repo}/layout.conf"

die() {
	printf 'build-phase2: error: %s\n' "$*" >&2
	exit 1
}
say() { printf '==> %s\n' "$*"; }

ubootenv="${repo}/tools/ubootenv.sh"
[ -x "${ubootenv}" ] || die "tools/ubootenv.sh is missing or not executable"

# Everything except bench/, which belongs to ./mainline/phase2.sh bench and
# takes a U-Boot build and an emulator run to reproduce.
mkdir -p "${out}"
find "${out}" -mindepth 1 -maxdepth 1 ! -name bench -exec rm -rf {} +
mkdir -p "${out}/${PHASE2_FAT_DIR}"

bootcmd_new="${PHASE2_BOOTCMD_PROLOGUE}${PHASE2_STOCK_BOOTCMD}"

# ---------------------------------------------------------------------------
# 1. the environment block
# ---------------------------------------------------------------------------
#
# Preference order, recorded in PROVENANCE.txt either way:
#   the real dump off the device, if it is here (it is gitignored, so it is
#   present on Justin's machine and absent everywhere else), otherwise the
#   documented variable list in mainline/phase2/stock-env.vars, which
#   re-encodes to the identical block.

real_dump="${repo}/backups/recon/uboot-env.bin"
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

if [ -f "${real_dump}" ]; then
	env_source="backups/recon/uboot-env.bin (the dump taken off the device)"
	cp "${real_dump}" "${work}/stock-src.bin"
	stock_offset=0
else
	env_source="mainline/phase2/stock-env.vars (synthesised; the real dump is gitignored)"
	say "no dump present, synthesising the stock environment from stock-env.vars"
	# <SP> is the sentinel for a significant trailing space; see that file.
	sed -e '/^[[:space:]]*#/d' -e '/^[[:space:]]*$/d' -e 's/<SP>$/ /' \
		"${repo}/mainline/phase2/stock-env.vars" >"${work}/stock.vars"

	# One record at a time. Most of these values contain spaces, so they
	# cannot go through word splitting as a single argument list.
	first=1
	while IFS= read -r rec; do
		[ -n "${rec}" ] || continue
		if [ "${first}" -eq 1 ]; then
			"${ubootenv}" build "${rec}" --to "${work}/stock-src.bin" 2>/dev/null
			first=0
		else
			"${ubootenv}" set "${rec}" --from "${work}/stock-src.bin" --offset 0 \
				--to "${work}/next.bin" 2>/dev/null
			mv "${work}/next.bin" "${work}/stock-src.bin"
		fi
	done <"${work}/stock.vars"
	stock_offset=0
fi

say "stock environment from: ${env_source}"
"${ubootenv}" verify --from "${work}/stock-src.bin" --offset "${stock_offset}" >/dev/null ||
	die "the stock environment block does not verify"

"${ubootenv}" dump --from "${work}/stock-src.bin" --offset "${stock_offset}" \
	>"${out}/old-env.vars"

"${ubootenv}" set "bootcmd=${bootcmd_new}" \
	--from "${work}/stock-src.bin" --offset "${stock_offset}" \
	--to "${out}/new-env.bin" 2>/dev/null

"${ubootenv}" verify --from "${out}/new-env.bin" --offset 0 >/dev/null ||
	die "the new environment block does not verify"
"${ubootenv}" dump --from "${out}/new-env.bin" --offset 0 >"${out}/new-env.vars"

# The whole safety argument rests on this: a prologue that does nothing must
# leave a bootcmd that is byte for byte the stock one.
case "${bootcmd_new}" in
*"${PHASE2_STOCK_BOOTCMD}")
	say "the new bootcmd ends with the stock bootcmd, verbatim"
	;;
*) die "the new bootcmd does not end with the stock bootcmd; refusing to build" ;;
esac

# The fastboot variant, docs/fastboot-entry.md section 10 procedure A. Same
# stock block, same flag, a bootcmd whose payload is a fastboot session instead
# of a boot script. Built alongside so the procedure is a file to write rather
# than a string to retype.
bootcmd_fastboot="${PHASE2_BOOTCMD_PROLOGUE_FASTBOOT}${PHASE2_STOCK_BOOTCMD}"
case "${bootcmd_fastboot}" in
*"${PHASE2_STOCK_BOOTCMD}") : ;;
*) die "the fastboot bootcmd does not end with the stock bootcmd; refusing to build" ;;
esac
case "${bootcmd_fastboot}" in
*"fastboot 0"*) : ;;
*) die "the fastboot bootcmd does not name a USB controller; do_fastboot would print usage" ;;
esac

"${ubootenv}" set "bootcmd=${bootcmd_fastboot}" \
	--from "${work}/stock-src.bin" --offset "${stock_offset}" \
	--to "${out}/new-env-fastboot.bin" 2>/dev/null

"${ubootenv}" verify --from "${out}/new-env-fastboot.bin" --offset 0 >/dev/null ||
	die "the fastboot environment block does not verify"
"${ubootenv}" dump --from "${out}/new-env-fastboot.bin" --offset 0 \
	>"${out}/new-env-fastboot.vars"
say "fastboot environment block built as new-env-fastboot.bin"

# ---------------------------------------------------------------------------
# 2. the diff document
# ---------------------------------------------------------------------------

old_crc="$(od -An -tx1 -N4 -v <"${work}/stock-src.bin" | tr -d ' \n')"
new_crc="$(od -An -tx1 -N4 -v <"${out}/new-env.bin" | tr -d ' \n')"
changed="$(diff "${out}/old-env.vars" "${out}/new-env.vars" | grep -c '^[<>]' || true)"

{
	echo "# The environment change, variable by variable"
	echo ""
	echo "Generated by \`scripts/in-container/build-phase2.sh\` on"
	echo "$(date -u +%Y-%m-%dT%H:%M:%SZ). Source of the stock block:"
	echo "\`${env_source}\`."
	echo ""
	echo "The block is 8192 bytes at byte 0xC0000 (sector 1536) of"
	echo "/dev/mmcblk0. There is no redundant copy. A CRC mismatch makes U-Boot"
	echo "fall back to its compiled-in default environment, which is the stock"
	echo "boot path: see docs/kernel-boot-experiments.md section 2."
	echo ""
	echo "| | old | new |"
	echo "|---|---|---|"
	echo "| CRC-32, little endian, bytes 0..3 | \`${old_crc}\` | \`${new_crc}\` |"
	echo "| variables | $(wc -l <"${out}/old-env.vars" | tr -d ' ') | $(wc -l <"${out}/new-env.vars" | tr -d ' ') |"
	echo ""
	echo "## What changes"
	echo ""
	if [ "${changed}" -eq 2 ]; then
		echo "**One variable, \`bootcmd\`. Nothing else, at all.**"
	else
		echo "**${changed} changed lines.** Read them below before writing anything."
	fi
	echo ""
	echo "\`\`\`diff"
	diff -u "${out}/old-env.vars" "${out}/new-env.vars" |
		sed -e '1,2d' || true
	echo "\`\`\`"
	echo ""
	echo "## The new bootcmd, read from the outside in"
	echo ""
	echo "\`\`\`"
	printf '%s\n' "${bootcmd_new}" | tr ';' '\n' | sed 's/^/  /'
	echo "\`\`\`"
	echo ""
	echo "The last two lines are the stock bootcmd, unchanged and verbatim,"
	echo "trailing space included. A prologue that does nothing therefore leaves"
	echo "the machine booting exactly as it does today; that is asserted by"
	echo "\`tests/66-phase2-payload.sh\`, not just intended."
	echo ""
	echo "## Regenerating this against the real dump"
	echo ""
	echo "\`backups/\` is gitignored, so on a machine without it the stock block"
	echo "is synthesised from \`mainline/phase2/stock-env.vars\`. On a machine"
	echo "that has the dump, the same command uses it automatically. To do it by"
	echo "hand:"
	echo ""
	echo "\`\`\`sh"
	echo "tools/ubootenv.sh set 'bootcmd=${bootcmd_new}' \\"
	echo "    --from backups/recon/uboot-env.bin --offset 0 \\"
	echo "    --to out/phase2/new-env.bin"
	echo "tools/ubootenv.sh verify --from out/phase2/new-env.bin --offset 0"
	echo "\`\`\`"
	echo ""
	echo "## Writing it (PHASE 2, on the device, not here)"
	echo ""
	echo "\`\`\`sh"
	echo "# 8192 bytes at sector 1536. Read back and compare before rebooting."
	echo "dd if=new-env.bin of=${TARGET_DISK} bs=512 seek=1536 conv=fsync"
	echo "dd if=${TARGET_DISK} bs=512 skip=1536 count=16 | cmp - new-env.bin"
	echo "\`\`\`"
	echo ""
	echo "## The other block in this directory: new-env-fastboot.bin"
	echo ""
	echo "Same stock block, same one variable changed, same flag sector. Its"
	echo "payload is a fastboot session rather than a boot script, so it writes"
	echo "nothing to the FAT partition and boots a kernel entirely from RAM."
	echo "\`docs/fastboot-entry.md\` section 10 procedure A is the whole"
	echo "procedure, including what has to be running on the host first."
	echo ""
	echo "\`\`\`"
	printf '%s\n' "${bootcmd_fastboot}" | tr ';' '\n' | sed 's/^/  /'
	echo "\`\`\`"
	echo ""
	echo "It is written the same way, and it is one or the other, never both:"
	echo ""
	echo "\`\`\`sh"
	echo "dd if=new-env-fastboot.bin of=${TARGET_DISK} bs=512 seek=1536 conv=fsync"
	echo "dd if=${TARGET_DISK} bs=512 skip=1536 count=16 | cmp - new-env-fastboot.bin"
	echo "\`\`\`"
	echo ""
	echo "## What overwrites this block without asking"
	echo ""
	echo "Kobo's own factory reset and its own \`KoboRoot.tgz\` updater both"
	echo "write a 128 KiB vendor blob over sector 1536 and reboot"
	echo "(\`p1 /etc/init.d/rcS:223,252,266\`, \`p2 /etc/init.d/rcS:60,154\`)."
	echo "That is the mechanism that proves U-Boot reads this block at all"
	echo "(\`docs/fastboot-entry.md\` section 3.1), and it is also the reason"
	echo "anything written here, the flag sector at 1552 included, does not"
	echo "survive a firmware update or a factory restore."
} >"${out}/ENV-DIFF.md"

say "environment: ${changed} changed line(s), diff in ENV-DIFF.md"

# ---------------------------------------------------------------------------
# 3. the FAT payload
# ---------------------------------------------------------------------------

fat="${out}/${PHASE2_FAT_DIR}"

[ -f "${mainline_out}/zImage" ] ||
	die "no ${mainline_out}/zImage - run ./mainline/build.sh first"
[ -f "${mainline_out}/${PHASE2_DTB_FILE}" ] ||
	die "no ${mainline_out}/${PHASE2_DTB_FILE} - run ./mainline/build.sh first"

cp -f "${mainline_out}/zImage" "${fat}/${PHASE2_KERNEL_FILE}"
cp -f "${mainline_out}/${PHASE2_DTB_FILE}" "${fat}/${PHASE2_DTB_FILE}"
say "kernel and device tree staged ($(stat -c%s "${fat}/${PHASE2_KERNEL_FILE}") bytes, $(stat -c%s "${fat}/${PHASE2_DTB_FILE}") bytes)"

# boot.scr. mkimage wraps it in a legacy image with a header CRC, which is what
# makes a truncated or corrupted script fail cleanly in the bootloader rather
# than half-executing: source() checks the magic, the header CRC and the type
# (cmd/source.c:54, :59, :71).
cat >"${work}/boot.cmd" <<EOF
echo libra2-linux: experimental kernel, round 2c phase 2
setenv bootargs ${PHASE2_BOOTARGS}
if fatload mmc \${mmcdev}:${PHASE2_FAT_PART} ${PHASE2_KERNEL_ADDR} ${PHASE2_FAT_DIR}/${PHASE2_KERNEL_FILE}; then
	if fatload mmc \${mmcdev}:${PHASE2_FAT_PART} ${PHASE2_DTB_ADDR} ${PHASE2_FAT_DIR}/${PHASE2_DTB_FILE}; then
		echo libra2-linux: booting
		bootz ${PHASE2_KERNEL_ADDR} - ${PHASE2_DTB_ADDR}
	fi
fi
echo libra2-linux: experimental boot failed, falling through to stock
EOF
cp -f "${work}/boot.cmd" "${fat}/boot.cmd"
mkimage -A arm -O linux -T script -C none \
	-a "${PHASE2_SCRIPT_ADDR}" -e "${PHASE2_SCRIPT_ADDR}" \
	-n "libra2-linux phase 2" -d "${work}/boot.cmd" "${fat}/boot.scr" >/dev/null
say "boot.scr built ($(stat -c%s "${fat}/boot.scr") bytes, load ${PHASE2_SCRIPT_ADDR})"

# --- WiFi firmware ---------------------------------------------------------
#
# The vendor 8723ds driver carried its firmware inside itself; rtw88 does not
# and asks for this file. See docs/mainline.md section 5.

lock="${repo}/mainline/phase2/firmware.lock"
[ -f "${lock}" ] || die "mainline/phase2/firmware.lock is missing"

# The lock is never rewritten by a build. An unpinned entry is a hard failure
# that prints the hash it saw, so pinning is a deliberate edit rather than a
# side effect of running the build.
while read -r want name url; do
	case "${want}" in '' | \#*) continue ;; esac
	dest="${fat}/${name}"
	mkdir -p "$(dirname "${dest}")"
	say "fetching ${name}"
	if ! curl --fail --location --silent --show-error --retry 3 \
		--output "${dest}" "${url}"; then
		rm -f "${dest}"
		die "could not fetch ${name} from ${url}"
	fi
	got="$(sha256sum "${dest}" | cut -d' ' -f1)"
	if [ "${want}" != "${got}" ]; then
		rm -f "${dest}"
		die "sha256 mismatch for ${name}
  expected ${want}
  got      ${got}
  from     ${url}
If this is a deliberate re-pin, edit mainline/phase2/firmware.lock by hand."
	fi
	say "sha256 ok: ${name}"
done <"${lock}"

# --- E Ink waveform --------------------------------------------------------
#
# The mainline EPDC driver wants the waveform as a file
# (request_firmware "imx/epdc/epdc.fw", mxc_epdc_drv.c:309), where the vendor
# kernel got a pointer to it from U-Boot. It is already on the card, in the raw
# region: docs/boot-chain.md section 2.

if [ -n "${PHASE2_BACKUP:-}" ] && [ -f "${PHASE2_BACKUP}" ]; then
	# layout.conf carries these as hex. dd does NOT read hex: it reads a
	# number with optional multiplier suffixes, and "x" is one of them, so
	# skip=0x700000 means zero times 700000, which is zero, and dd copies
	# the front of the card instead of the waveform without complaining.
	# Everything below goes through $(( )) first for that reason.
	wf_off=$((WAVEFORM_OFFSET))
	hdr=$((wf_off - 16))
	magic="$(dd if="${PHASE2_BACKUP}" bs=1 skip="${hdr}" count=4 2>/dev/null |
		od -An -tx1 -v | tr -d ' \n')"
	if [ "${magic}" != "fff5afff" ]; then
		die "no NTX blob header at byte ${hdr} of ${PHASE2_BACKUP} (magic ${magic}, wanted fff5afff)"
	fi
	size="$(python3 -c "
import struct,sys
with open(sys.argv[1],'rb') as f:
    f.seek(int(sys.argv[2]))
    print(struct.unpack('<I', f.read(4))[0])" "${PHASE2_BACKUP}" "$((hdr + 8))")"
	[ "${size}" -gt 0 ] || die "the waveform header says ${size} bytes"
	mkdir -p "${fat}/imx/epdc"
	dd if="${PHASE2_BACKUP}" of="${fat}/imx/epdc/epdc.fw" bs=1 \
		skip="${wf_off}" count="${size}" 2>/dev/null

	# The panel identifier the running kernel printed out of this very blob
	# ("Extra Waveform Data: 400_B113_HH3A01_ED070KH3C3_VD1400-GOB_TC" in
	# backups/recon/dmesg.txt). If it is absent, the extraction read the
	# wrong part of the card, which is exactly what a hex offset reaching dd
	# unconverted did the first time this was written.
	if ! grep -q "ED070KH3" "${fat}/imx/epdc/epdc.fw"; then
		die "the extracted waveform does not contain this panel's identifier.
Read ${size} bytes from byte ${wf_off} of ${PHASE2_BACKUP} and got something else."
	fi
	say "waveform extracted: ${size} bytes from byte ${wf_off}, panel id present"
	printf '%s  epdc.fw\n' "$(sha256sum "${fat}/imx/epdc/epdc.fw" | cut -d' ' -f1)" \
		>"${fat}/imx/epdc/epdc.fw.sha256"
else
	say "NO WAVEFORM: pass --from <backup.img> to extract it"
	say "  the first boot has the EPDC disabled, so this is not blocking, but"
	say "  the display experiment cannot start without it"
	printf 'The E Ink waveform was NOT extracted, because no backup image was given.\nRe-run: ./mainline/phase2.sh build --from backups/libra2-dev-system-regions.img\n' \
		>"${fat}/imx-epdc-MISSING.txt"
fi

# ---------------------------------------------------------------------------
# 4. the module set
# ---------------------------------------------------------------------------

release="$(basename "$(find "${mainline_out}/modules/lib/modules" -maxdepth 1 -mindepth 1 -type d | head -1)")"
[ -n "${release}" ] || die "no module tree under ${mainline_out}/modules"
tar --create --gzip --numeric-owner --owner=0 --group=0 \
	--directory "${mainline_out}/modules" \
	--file "${out}/modules-${release}.tar.gz" lib
say "modules-${release}.tar.gz ($(find "${mainline_out}/modules" -name '*.ko' | wc -l | tr -d ' ') modules)"

# ---------------------------------------------------------------------------
# 5. the fastboot boot image
# ---------------------------------------------------------------------------
#
# Fastboot cannot be entered by a key or a cable on this device: every branch
# of _detect_bootmode() that returns NTX_BOOTMODE_FASTBOOT requires
# iUSB_in == 1, and ntx_detect_usb_plugin() cannot return anything but 0 here.
# It CAN be entered from bootcmd, which is what new-env-fastboot.bin above is
# for. docs/fastboot-entry.md sections 2 and 10 are the trace and the
# procedure.
#
# On that route bootargs has not been set yet, so this image's own cmdline is
# the live one rather than the ignored one (common/image-android.c:77, :86-91).

kernel_img="${mainline_out}/zImage"
dtb_img="${mainline_out}/${PHASE2_DTB_FILE}"
fbimg="${out}/fastboot-boot.img"

python3 "${repo}/tools/mkbootimg.py" \
	--kernel "${kernel_img}" \
	--second "${dtb_img}" \
	--cmdline "${FASTBOOT_CMDLINE}" \
	--name "${FASTBOOT_IMAGE_NAME}" \
	--page-size "${FASTBOOT_PAGE_SIZE}" \
	--kernel-addr "${FASTBOOT_KERNEL_ADDR}" \
	--ramdisk-addr "${FASTBOOT_RAMDISK_ADDR}" \
	--second-addr "${FASTBOOT_SECOND_ADDR}" \
	--tags-addr "${FASTBOOT_TAGS_ADDR}" \
	-o "${fbimg}"

fbsize="$(stat -c%s "${fbimg}")"

# The image lands at FASTBOOT_LOAD_ADDR and stays there while do_boota() copies
# out of it. If it reached as far as the kernel's load address, the copy would
# be reading memory it had already overwritten. Checked here rather than only
# in the tests, because a build that cannot state this is not shippable.
if [ "$((FASTBOOT_LOAD_ADDR + fbsize))" -gt "$((FASTBOOT_KERNEL_ADDR))" ]; then
	die "the boot image is ${fbsize} bytes, so it would reach past
${FASTBOOT_KERNEL_ADDR} where its own kernel is loaded. Raise
FASTBOOT_KERNEL_ADDR in mainline/phase2/fastboot.conf."
fi
if [ "${fbsize}" -gt "$((FASTBOOT_BUF_SIZE))" ]; then
	die "the boot image is ${fbsize} bytes and cb_download() refuses anything
over ${FASTBOOT_BUF_SIZE}"
fi

say "fastboot-boot.img built (${fbsize} bytes, kernel at ${FASTBOOT_KERNEL_ADDR}, dtb at ${FASTBOOT_SECOND_ADDR})"
say "  its entry path is new-env-fastboot.bin: docs/fastboot-entry.md section 10"

# ---------------------------------------------------------------------------
# 6. the device-side tool, and the record
# ---------------------------------------------------------------------------

cp -f "${repo}/tools/arm-experiment.sh" "${out}/arm-experiment.sh"
cp -f "${repo}/tools/ubootenv.sh" "${out}/ubootenv.sh"
chmod 0755 "${out}/arm-experiment.sh" "${out}/ubootenv.sh"

{
	echo "libra2-linux round 2c phase 2 preparation package"
	echo "built:            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "version:          $(tr -d '\n' <"${repo}/VERSION")"
	echo "stock env from:   ${env_source}"
	echo "kernel:           $(sed -n 's/^kernel release: *//p' "${mainline_out}/PROVENANCE.txt")"
	echo "kernel commit:    $(sed -n 's/^commit: *//p' "${mainline_out}/PROVENANCE.txt")"
	echo "module release:   ${release}"
	echo "flag sector:      ${PHASE2_FLAG_SECTOR}"
	echo "script load addr: ${PHASE2_SCRIPT_ADDR}"
	echo ""
	echo "NOTHING IN THIS ROUND WAS WRITTEN TO THE DEVICE."
	echo "Read out/phase2/ENV-DIFF.md and out/phase2/bench/transcript.txt first."
	echo ""
	echo "Contents:"
	find "${out}" -type f | sed "s|${out}/|  |" | sort
} >"${out}/MANIFEST.txt"

say "phase 2 package assembled in /out/phase2"

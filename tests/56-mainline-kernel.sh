#!/usr/bin/env bash
#
# The experimental mainline kernel. Nothing it produces is flashed in phase 1,
# so what is checked here is that the build is real, that the config contract
# in mainline/config/libra2.fragment survived olddefconfig, and that the
# drivers this device needs actually got built.
#
# ./mainline/build.sh is a separate entry point from ./build.sh and takes tens
# of minutes, so these assertions SKIP when it has not been run. Run
# ./test.sh --strict to turn that skip into a failure.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

out="${OUT}/mainline"
strict="${LIBRA2_STRICT:-0}"

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1 (--strict)"
	else
		skip "$1"
	fi
}

heading "mainline/config/libra2.fragment says what it must, before any build"

fragment="${REPO}/mainline/config/libra2.fragment"
assert_file "the fragment exists" "${fragment}"
frag="$(cat "${fragment}" 2>/dev/null || true)"
assert_contains "schedutil is built for the governor comparison" "${frag}" "CONFIG_CPU_FREQ_GOV_SCHEDUTIL=y"

# CONTRACT CHANGE (round 13): the legacy ethernet gadget is GONE.
#
# Rounds 2 to 12 built CONFIG_USB_ETH=y, and the argument was
# docs/kernel-boot-experiments.md section 6: a gadget built in enumerates
# before any filesystem, which on a console-less device is the only evidence
# an experimental kernel booted at all. That argument also had a consequence,
# stated in the fragment from the day it was written: a built-in LEGACY gadget
# owns the controller, so no configfs gadget can claim it. The legacy ethernet
# gadget can only ever be an ethernet adapter, so with it there the books
# partition could never be handed to a computer without taking ssh away.
#
# So USB_ETH is off, and the gadget is built in configfs by
# /etc/init.d/S05libra2-usbgadget instead. DEVIATIONS 359.
#
# The fragment's history comment names the old assignment in prose, so the
# "not asked for" assertions run against the fragment's CODE with the comments
# stripped, and the "is not set" line is checked against the whole file, since
# that line is itself a comment.
frag_code="$(grep -v '^[[:space:]]*#' "${fragment}" 2>/dev/null || true)"
assert_contains "the legacy ethernet gadget is switched off by name" "${frag}" \
	"# CONFIG_USB_ETH is not set"
assert_not_contains "and is not built in" "${frag_code}" "CONFIG_USB_ETH=y"
assert_not_contains "and is not asked for as a module either" "${frag_code}" "CONFIG_USB_ETH=m"
assert_contains "the chipidea UDC is built in" "${frag}" "CONFIG_USB_CHIPIDEA_UDC=y"

# The configfs gadget stack, every symbol S05libra2-usbgadget writes a
# directory for. Most restate a kobo_defconfig default and that is the
# item-103 contract: a defconfig change upstream breaks the build here rather
# than producing a kernel with no usb_gadget in configfs and a device with no
# network and no drive.
assert_contains "configfs itself" "${frag}" "CONFIG_CONFIGFS_FS=y"
assert_contains "the composite gadget core" "${frag}" "CONFIG_USB_LIBCOMPOSITE=y"
assert_contains "gadgets configurable from configfs" "${frag}" "CONFIG_USB_CONFIGFS=y"
assert_contains "the CDC ECM function, which is the network" "${frag}" \
	"CONFIG_USB_CONFIGFS_ECM=y"
assert_contains "RNDIS as well, one word in layout.conf away" "${frag}" \
	"CONFIG_USB_CONFIGFS_RNDIS=y"
assert_contains "the mass storage function, which is the drive" "${frag}" \
	"CONFIG_USB_CONFIGFS_MASS_STORAGE=y"
assert_contains "the block layer the LUN needs" "${frag}" "CONFIG_BLOCK=y"

# The three levers the stock kernel does not have, from backups/recon/config.gz.
#
# CONTRACT CHANGE (round 5a'): IPv6 is dropped now (Kconfig rejects =m in this tree), not =y. The a' standalone
# route lives under the stock loader's fixed 5,767,168-byte read window
# (docs/standalone-boot.md section 1.5) and the IPv6 core is one of the
# largest builtins nothing has ever used - every link this project has had
# is IPv4 over RNDIS. The lever survives as a module in the p1 rootfs.
assert_contains "sysrq, which the stock kernel lacks" "${frag}" "CONFIG_MAGIC_SYSRQ=y"
assert_contains "IPv6, dropped by the round 5a' diet (this tree's Kconfig rejects =m)" "${frag}" "# CONFIG_IPV6 is not set"
assert_not_contains "and no longer built in" "${frag}" "CONFIG_IPV6=y"
assert_contains "kexec, which the stock kernel lacks" "${frag}" "CONFIG_KEXEC=y"

# The round 5a' kernel diet's fragment side: the big cut and the keeps it
# makes explicit. The artefact side (the generated .config and the zImage
# size itself) is asserted further down, under the item-99 contract.
assert_contains "the diet turns the lockdep suite off" "${frag}" \
	"# CONFIG_PROVE_LOCKING is not set"
assert_contains "KALLSYMS is kept explicitly now that lockdep no longer selects it" \
	"${frag}" "CONFIG_KALLSYMS=y"
assert_contains "gzip initramfs support stays: the flown RAM payloads are gzip cpio" \
	"${frag}" "CONFIG_RD_GZIP=y"

assert_contains "the BD71828 PMIC" "${frag}" "CONFIG_MFD_ROHM_BD71828=y"
assert_contains "the JD9930 EPD regulator" "${frag}" "CONFIG_REGULATOR_FP9931=m"

# Touch and the fuel gauge became built-in in round 2c DTS pass 2: the field
# boot is a hand-packed RAM initramfs, and section 15 of
# docs/kernel-boot-experiments.md shows what a =m driver that misses it looks
# like: no touch, no /sys/class/power_supply, and nothing to debug.
#
# CONTRACT CHANGE (round 5b): TOUCHSCREEN_ELAN is retired. Section 16 of
# docs/kernel-boot-experiments.md proved the controller speaks Elan's
# HID-over-I2C dialect (finger-correlated "unknown packet 3f 00 01 07",
# vendor HID_I2C_FINGER_HEADER 0x3F at elants_i2c.c:123,:2450), which
# mainline's elants_i2c does not. The route is now the generic i2c-hid
# transport: I2C_HID_OF is the one non-default symbol (kobo_defconfig
# builds no i2c-hid transport driver), =y for the same initramfs reason
# TOUCHSCREEN_ELAN was =y. The HID stack under it is stated as contract
# (item 103's method); DEVIATIONS items 153/155 carry the argument.
assert_contains "the generic i2c-hid transport, built in" "${frag}" \
	"CONFIG_I2C_HID_OF=y"
assert_not_contains "and not as a module" "${frag}" "CONFIG_I2C_HID_OF=m"
assert_not_contains "the retired elants route is gone from the fragment" \
	"${frag}" "CONFIG_TOUCHSCREEN_ELAN"
assert_not_contains "and the elan-specific i2c-hid driver was not chosen" \
	"${frag}" "CONFIG_I2C_HID_OF_ELAN"
assert_contains "the HID bus core, stated as contract" "${frag}" "CONFIG_HID=y"
assert_contains "the generic HID driver" "${frag}" "CONFIG_HID_GENERIC=y"
assert_contains "the multitouch driver that makes evdev events of HID reports" \
	"${frag}" "CONFIG_HID_MULTITOUCH=y"
assert_contains "the i2c-hid menu gate" "${frag}" "CONFIG_I2C_HID=y"
# Round 5b'': the delivery-gap instrument is HID debugfs (the events tap at
# hid-core.c:2157-2158 sits above every silent drop point in hid-core), and
# it rides on CONFIG_DEBUG_FS alone (drivers/hid/Makefile:6). Stated as
# contract; DEVIATIONS items 161-163 carry the argument.
assert_contains "debugfs, which carries the round 5b'' HID events tap" \
	"${frag}" "CONFIG_DEBUG_FS=y"
assert_not_contains "hidraw stays off: the 5b'' instruments are passive (item 162)" \
	"${frag}" "CONFIG_HIDRAW=y"
assert_contains "the BD71828 fuel gauge, built in" "${frag}" "CONFIG_CHARGER_BD71828=y"
assert_not_contains "and not as a module" "${frag}" "CONFIG_CHARGER_BD71828=m"

assert_contains "the SDIO RTL8723DS" "${frag}" "CONFIG_RTW88_8723DS=m"
# The section 15 open item: the radio hears zero BSS and rtw88's debugfs is
# how the coex and RF state get read instead of guessed. Both are bool, so
# they ride =y on top of the =m core.
assert_contains "rtw88 debugfs, for the deaf-RF investigation" "${frag}" \
	"CONFIG_RTW88_DEBUGFS=y"
assert_contains "rtw88 debug prints" "${frag}" "CONFIG_RTW88_DEBUG=y"
assert_contains "the EPDC" "${frag}" "CONFIG_DRM_MXC_EPDC=m"
assert_not_contains "which stays a module for modprobe-order control (round 3)" \
	"${frag}" "CONFIG_DRM_MXC_EPDC=y"
assert_contains "the SNVS RTC, the only scheduled-wake source round 2b found" \
	"${frag}" "CONFIG_RTC_DRV_SNVS=y"

# Round 3, the display round (docs/plans/round-3-epdc.md). The test route is
# fbdev: the EPDC module must yield a /dev/fb0 busybox can draw on.
assert_contains "fbdev emulation for the first-light test route" "${frag}" \
	"CONFIG_DRM_FBDEV_EMULATION=y"
assert_contains "the legacy /dev/fb* node" "${frag}" "CONFIG_FB_DEVICE=y"
# And the epd-thermal zone's plumbing, without which the EPDC probe fails
# outright (epdc_hw.c:455-459): fp9931 hwmon -> thermal_of -> named zone.
assert_contains "the thermal core" "${frag}" "CONFIG_THERMAL=y"
assert_contains "devicetree thermal zones" "${frag}" "CONFIG_THERMAL_OF=y"
assert_contains "hwmon, which carries the jd9930's thermometer" "${frag}" \
	"CONFIG_HWMON=y"

heading "the waveform parser, and the epdc.fw it derives"

# tools/parse-waveform.py proves the NTX waveform container is the
# mxcfb_waveform_data_file the mainline EPDC driver expects, and writes
# out/phase3/epdc.fw (round 3 deliverable 1). The blob itself is a bench-only
# recon artefact, so the run is skipped where it is absent; the tool at least
# has to parse everywhere.
parser="${REPO}/tools/parse-waveform.py"
assert_file "the parser exists" "${parser}"
if command -v python3 >/dev/null 2>&1; then
	assert_ok "and is valid python" python3 -m py_compile "${parser}"
	if [ -f "${OUT}/recon/waveform.bin" ]; then
		assert_ok "it validates the recon waveform blob end to end" \
			python3 "${parser}" "${OUT}/recon/waveform.bin"
	else
		skip "out/recon/waveform.bin is not on this machine; the parser ran on the bench (see DEVIATIONS item 100)"
	fi
else
	skip "no python3 here to run the waveform parser"
fi

heading "the round 3b test pattern generator"

# tools/gen-testpat.py replaces the raster the section 17 field session
# improvised over SSH: 1-px line bands plus a 16-step ramp, one full
# 1680x1264 XRGB8888 frame for cat-into-/dev/fb0. The size is the whole
# contract - a short frame draws garbage rows on an irreplaceable panel's
# console.
genpat="${REPO}/tools/gen-testpat.py"
assert_file "the generator exists" "${genpat}"
if command -v python3 >/dev/null 2>&1; then
	assert_ok "and is valid python" python3 -m py_compile "${genpat}"
	tmppat="$(mktemp)"
	if python3 "${genpat}" "${tmppat}" >/dev/null 2>&1; then
		assert_eq "it emits one full 1680x1264 XRGB8888 frame" \
			"8494080" "$(stat -c%s "${tmppat}")"
	else
		fail "gen-testpat.py did not run to completion"
	fi
	rm -f "${tmppat}"
else
	skip "no python3 here to run the test pattern generator"
fi

heading "the round 3c LUT simulator"

# tools/simulate-epdc-lut.py gets the parse-waveform treatment: it simulates
# every candidate pixel-value-to-LUT-index convention against the two measured
# field sessions (docs/kernel-boot-experiments.md sections 17-18) and prints
# the round 3c verdict, which is an honest NO VERDICT (DEVIATIONS 109). The
# blob is a bench-only recon artefact, so the end-to-end run skips elsewhere.
sim="${REPO}/tools/simulate-epdc-lut.py"
assert_file "the simulator exists" "${sim}"
if command -v python3 >/dev/null 2>&1; then
	assert_ok "and is valid python" python3 -m py_compile "${sim}"
	if [ -f "${OUT}/recon/waveform.bin" ]; then
		assert_ok "it runs the round 3c verdict sweep end to end" \
			python3 "${sim}" "${OUT}/recon/waveform.bin" --verdict
		# Round 3f's fetch-model fit gets the same treatment as --verdict.
		# The full sweep takes minutes; the honest end-to-end run is the
		# point (its verdict is an honest miss, DEVIATIONS round 3f), so it
		# runs where the blob lives and skips elsewhere.
		assert_ok "it runs the round 3f fetch-model fit end to end" \
			python3 "${sim}" "${OUT}/recon/waveform.bin" --fit
		# Round 3g's pre-registered WB_FIELD leg predictions (the tables
		# the field photos are judged against, DEVIATIONS round 3g) get
		# the same end-to-end treatment.
		assert_ok "it prints the round 3g WB_FIELD leg predictions" \
			python3 "${sim}" "${OUT}/recon/waveform.bin" --predict-wb
		# Round 3h's WB_FIELD semantics fit (register values known, the
		# semantics family free: its verdict is an honest NO FAMILY,
		# DEVIATIONS round 3h) and the round-3i next-leg predictions
		# that verdict mandates, both end to end where the blob lives.
		assert_ok "it runs the round 3h WB_FIELD semantics fit end to end" \
			python3 "${sim}" "${OUT}/recon/waveform.bin" --fit-fields
		assert_ok "it prints the round 3i pre-registered leg predictions" \
			python3 "${sim}" "${OUT}/recon/waveform.bin" --predict-3i
	else
		skip "out/recon/waveform.bin is not on this machine; the sweep ran on the bench (DEVIATIONS items 107-110 and round 3f)"
	fi
else
	skip "no python3 here to run the LUT simulator"
fi

heading "mainline/sources.lock pins one commit, by id"

lock="${REPO}/mainline/sources.lock"
assert_file "the lock exists" "${lock}"
record="$(awk '$1 == "kernel" { print }' "${lock}" 2>/dev/null || true)"
commit="$(printf '%s' "${record}" | awk '{ print $2 }')"
url="$(printf '%s' "${record}" | awk '{ print $3 }')"
assert_eq "the commit is a full sha1" "40" "${#commit}"
assert_contains "and it is Kemnade's fork" "${url}" "akemnade/linux"

heading "the patch series"

series="${REPO}/mainline/patches/series"
assert_file "the series file exists" "${series}"
while read -r p; do
	case "${p}" in '' | \#*) continue ;; esac
	assert_file "series entry exists: ${p}" "${REPO}/mainline/patches/${p}"
done <"${series}"

# Round 3b's instrument (docs/plans/round-3b-grayscale.md): the buf_fmt
# module parameter that lets the field session force P4N or P5N without
# rebuilding. The patch has to exist AND be applied, or the knob silently
# never reaches the kernel.
patch3b="0002-drm-mxc-epdc-buf_fmt-format-override-param.patch"
assert_file "the round 3b buf_fmt patch exists" "${REPO}/mainline/patches/${patch3b}"
assert_contains "and the series applies it" "$(cat "${series}")" "${patch3b}"

# CONTRACT CHANGE (round 3e): the old round 3c guard here asserted that any
# 0003 patch must NOT be in series, because 3c's 0003 would have been an
# unreviewed CONVERSION patch gated on a verdict that never came (DEVIATIONS
# 109: no verdict, no patch, and none was ever drafted). Round 3e's 0003 is
# a different animal: an INSTRUMENT patch like 0002 (force_wv_mode, default
# bit-for-bit identical, docs/plans/round-3e-force-mode.md), shipped by a
# reviewed spec. So the guard now runs the same way as 0002's: the patch has
# to exist AND be applied, or the knob silently never reaches the kernel.
patch3e="0003-drm-mxc-epdc-force-wv-mode-pin-param.patch"
assert_file "the round 3e force_wv_mode patch exists" "${REPO}/mainline/patches/${patch3e}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch3e}"

# CONTRACT CHANGE (round 3g): the round 3f guard here asserted that any 0004
# patch must stay OUT of series, because 3f's 0004 would have been a RENDERING
# change gated on a fit verdict that never came (an honest miss, no model
# won, none was drafted). Round 3g's 0004 is a different animal: an INSTRUMENT
# patch under a reviewed spec (docs/plans/round-3g-wb-field.md: wb_field1/
# wb_field2 override + POR readback, default bit-for-bit identical), the same
# contract as 0002/0003. So the 0004 slot now runs the instrument way: the
# patch has to exist AND be applied, or the knob silently never reaches the
# kernel and the field session measures nothing.
patch3g="0004-drm-mxc-epdc-wb-field-override-param.patch"
assert_file "the round 3g wb_field patch exists" "${REPO}/mainline/patches/${patch3g}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch3g}"

# CONTRACT CHANGE (round 4): the guard here used to hold any 0005 patch OUT
# of series, protecting the slot against an unreviewed RENDERING change
# gated on a fit verdict, and no verdict ever came (DEVIATIONS 127, NO
# FAMILY). Round 4's 0005 is the other animal under the same contract: a
# PARAM-GATED ARCHITECTURE patch under a reviewed spec
# (docs/plans/round-4-external-wb.md: wb_mode=internal|external, DEFAULT
# INTERNAL bit-for-bit today's driver), which is the instrument contract in
# substance: nothing renders differently until the operator asks. So the
# 0005 slot now runs the 0002/0003/0004 way: exists AND applied, or the
# mode silently never reaches the kernel and the round-4 field session
# measures nothing. The held-for-review guard moves down to 0006, the next
# slot a verdict-gated rendering change could land in.
patch4="0005-drm-mxc-epdc-wb-mode-external-working-buffer.patch"
assert_file "the round 4 wb_mode patch exists" "${REPO}/mainline/patches/${patch4}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch4}"

# CONTRACT CHANGE (round 4c): the 0006 slot was reserved for the polarity
# fix, held out pending the item-138 discriminating draw, and the draw
# came back NULL 3-for-3 (kernel-boot-experiments.md section 23): the
# polarity patch is dead and no complement ever ships. The same draw
# unmasked the real defect (the 0xFF field is half the panel not driving),
# and round 4c's 0006 is its fix under a reviewed spec
# (docs/plans/round-4c-line-drive.md): the measured-wrong register only
# (EPDC_TCE_CTRL 0x40002 -> the vendor's 0x40007 for this board's 16-bit
# source bus, hwcfg.bin byte 51), gated on a DTS property whose absence
# is bit-for-bit today's driver: the provably-scoped shape the round-4c
# spec ships in series. So the 0006 slot now runs the 0002..0005 way:
# exists AND applied, or the panel keeps rendering half its columns. The
# held-for-review guard moves down to 0007, the next slot an unreviewed
# rendering change could land in.
patch4c="0006-drm-mxc-epdc-sddo-width-panel-bus.patch"
assert_file "the round 4c sddo-width patch exists" "${REPO}/mainline/patches/${patch4c}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch4c}"

# The patch's contract, asserted on its own text: the before/after register
# values the round-4c spec requires in the header, and the default-8 fall
# back that makes the absent-property path today's driver.
p4c_text="$(cat "${REPO}/mainline/patches/${patch4c}")"
assert_contains "the 0006 header prints the before value" "${p4c_text}" "0x00040002"
assert_contains "the 0006 header prints the after value" "${p4c_text}" "0x00040007"
assert_contains "the absent-property default is 8-bit" "${p4c_text}" "priv->imx_mode.sddo_width = 8;"
assert_contains "16 selects the vendor's 16-bit-bus TCE_CTRL bits" \
	"${p4c_text}" "EPDC_TCE_CTRL_SDDO_WIDTH_16BIT"

# CONTRACT CHANGE (round 4c follow-up): the 0007 slot is claimed by the
# reviewed follow-up spec resolving DEVIATIONS 143's watch item: the
# HSCAN2/VSCAN porch-order swap. The verdict came back "mainline WRONG":
# every Freescale-authored user of these registers (vendor v2 kernel
# :2547-2555, vendor v1 kernel :1080-1088, vendor U-Boot :199-207) passes
# the fbdev BACK porch as LINE_BEGIN/FRAME_BEGIN, and the register packs
# SYNC|BEGIN|END in temporal order; mainline's DRM port passed the FRONT
# porch. Provably scoped the round-4c way: two argument swaps, exactly
# two registers change (HSCAN2 0x001800C8 -> 0x00C80018, VSCAN
# 0x00040E01 -> 0x000E0401), and the target values are what the stock
# kernel programs on this glass every boot: the existence proof. So the
# 0007 slot now runs the 0002..0006 way: exists AND applied. The
# held-for-review guard moves down to 0008, the next slot an unreviewed
# rendering change could land in.
patch4c2="0007-drm-mxc-epdc-hscan-vscan-porch-order.patch"
assert_file "the porch-order patch exists" "${REPO}/mainline/patches/${patch4c2}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch4c2}"

# The patch's contract, asserted on its own text: the before/after register
# values for both registers, and the two swapped argument pairs (back porch
# as begin: htotal - hsync_end / vtotal - vsync_end lead the calls).
p4c2_text="$(cat "${REPO}/mainline/patches/${patch4c2}")"
assert_contains "the 0007 header prints the HSCAN2 before value" "${p4c2_text}" "0x001800C8"
assert_contains "the 0007 header prints the HSCAN2 after value" "${p4c2_text}" "0x00C80018"
assert_contains "the 0007 header prints the VSCAN before value" "${p4c2_text}" "0x00040E01"
assert_contains "the 0007 header prints the VSCAN after value" "${p4c2_text}" "0x000E0401"
assert_contains "LINE_BEGIN becomes the back porch" \
	"${p4c2_text}" "+	epdc_set_horizontal_timing(priv, m->htotal - m->hsync_end,"
assert_contains "FRAME_BEGIN becomes the back porch" \
	"${p4c2_text}" "+	epdc_set_vertical_timing(priv, m->vtotal - m->vsync_end,"

# CONTRACT CHANGE (round 4d): the 0008 slot is claimed by the reviewed
# spec answering section 24's hang (docs/plans/round-4d-fifoctrl.md).
# The round's audit convicted the one divergence round 4 had recorded
# and kept (DEVIATIONS 134/143): mainline writes EPDC_FIFOCTRL with
# the priority bit DISABLED, levels 100/200/100 (0x0064C864), where
# the vendor ships ENABLE_PRIORITY with 0/255/254 (0x8000FFFE,
# mxc_epdc_v2_fb.c:2443-2451) unconditionally -- and sddo-width=16
# (0006) doubled the scan fetch per SDCLK that configuration carries.
# The audit also CLEARED the rival suspects on symptom class (the
# 0005 locking re-read and the underrun-visibility check are in the
# patch header and the round-4d DEVIATIONS entries). Provably scoped
# the 0007 way: one register write changes, to the value the stock
# kernel programs on this glass every boot -- the existence proof. So
# the 0008 slot now runs the 0002..0007 way: exists AND applied, or
# the next ramp draw re-runs the hang. The held-for-review guard
# moves down to 0009, the next slot an unreviewed rendering change
# could land in.
patch4d="0008-drm-mxc-epdc-fifoctrl-priority.patch"
assert_file "the round 4d fifoctrl patch exists" "${REPO}/mainline/patches/${patch4d}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch4d}"

# The patch's contract, asserted on its own text: the before/after
# register values the round-4d spec requires in the header, and the
# priority bit actually leading the new write.
p4d_text="$(cat "${REPO}/mainline/patches/${patch4d}")"
assert_contains "the 0008 header prints the before value" "${p4d_text}" "0x0064C864"
assert_contains "the 0008 header prints the after value" "${p4d_text}" "0x8000FFFE"
assert_contains "the write enables the priority bit" \
	"${p4d_text}" "+	reg_val = EPDC_FIFOCTRL_ENABLE_PRIORITY |"
assert_contains "the vendor's H level 255 is transcribed" \
	"${p4d_text}" "+	    | ((255 << EPDC_FIFOCTRL_FIFO_H_LEVEL_OFFSET) &"
assert_contains "the vendor's L level 254 is transcribed" \
	"${p4d_text}" "+	    | ((254 << EPDC_FIFOCTRL_FIFO_L_LEVEL_OFFSET) &"

# CONTRACT CHANGE (round 5b'): the 0009 slot is claimed by the reviewed
# spec answering section 26's silent-reports failure (the touch controller
# self-reported 04F3:0732, hid-multitouch bound five interfaces, and zero
# events ever arrived: the IRQ stormed 3436 interrupts at probe and
# froze). DEVIATIONS 154 pre-registered the gap before that boot: the
# generic i2c-hid-of transport releases reset and talks immediately,
# where Elan's own transport driver waits 300 ms for every Elan part it
# knows (i2c-hid-of-elan.c:157,:165). The 0009 patch is the narrowest
# possible shape: the driver already PARSES post-reset-deassert-delay-ms
# and sleeps it in the right place (i2c-hid-of.c:113-114,:62-63); the
# patch adds the property to the hid-over-i2c binding and retires the
# comment forbidding DT use: zero behavioral code change, a node
# without the property is today's driver bit-for-bit. Not a rendering
# change and nothing near the display stack. So the 0009 slot now runs
# the 0002..0008 way: exists AND applied, or the touch node's 300 ms
# silently never reaches the kernel and section 26 re-runs itself. The
# held-for-review guard moves down to 0010. DEVIATIONS items 157-160.
patch5bp="0009-hid-i2c-hid-of-post-reset-deassert-delay-dt.patch"
assert_file "the round 5b' post-reset-delay patch exists" "${REPO}/mainline/patches/${patch5bp}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch5bp}"

# The patch's contract, asserted on its own text: the binding gains the
# property, the forbidding comment goes, and no executable line changes
# (the only C-file edits are comment lines).
p5bp_text="$(cat "${REPO}/mainline/patches/${patch5bp}")"
assert_contains "the 0009 binding diff adds the property" "${p5bp_text}" \
	"+  post-reset-deassert-delay-ms:"
assert_contains "the 0009 code diff retires the DT prohibition" "${p5bp_text}" \
	"-	 * this MUST not be used in devicetree files without first adding it to"
p5bp_code_changes="$(printf '%s\n' "${p5bp_text}" |
	sed -n '/^--- a\/drivers\/hid\/i2c-hid\/i2c-hid-of\.c/,$p' |
	grep -c '^[+-][^+-]' || true)"
assert_eq "the 0009 C diff touches exactly the 6 comment lines" "6" \
	"${p5bp_code_changes}"

# CONTRACT CHANGE (round 6a-1): the 0010 slot is claimed by the reviewed
# round-6 spec's measurement harness (docs/plans/round-6-snappiness-ui.md
# deliverable 1 - the round that must MEASURE the 2-5 s UI latency before
# anything fixes it). 0010 is an instrument in the 0002/0003/0004 mold:
# update_trace, default off, and on the default path not one new log line
# appears and no register access differs - bit-identical, the standing
# review gate. (The round-6a-1 tasking said "patch 0009" by slot habit;
# 0009 was already the round 5b' touch patch, so the instrument takes
# 0010 - the DEVIATIONS round 6a-1 entries record the renumbering.) So
# the 0010 slot now runs the 0002..0009 way: exists AND applied, or the
# trace silently never reaches the kernel and the field session measures
# nothing. The held-for-review guard moves down to 0011.
patch6a="0010-drm-mxc-epdc-update-trace-latency-instrument.patch"
assert_file "the round 6a-1 update_trace patch exists" "${REPO}/mainline/patches/${patch6a}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch6a}"

# The patch's contract, asserted on its own text: the four stage lines
# with the one greppable prefix, and the deferred-io delay constant in
# the announce (the round's mandatory source finding, HZ/20 = 50 ms,
# drm_fbdev_ttm.c:216).
p6a_text="$(cat "${REPO}/mainline/patches/${patch6a}")"
for stage in "epdc-trace: damage" "epdc-trace: build-start" \
	"epdc-trace: build-end" "epdc-trace: submit" \
	"epdc-trace: drive-complete"; do
	assert_contains "the 0010 patch logs \"${stage}\"" "${p6a_text}" \
		"${stage}"
done
assert_contains "the 0010 announce carries the deferred-io delay (HZ/20)" \
	"${p6a_text}" "jiffies_to_msecs(HZ / 20)"
assert_contains "every trace timestamp is CLOCK_MONOTONIC ns" "${p6a_text}" \
	"ktime_get_ns()"

heading "the round 6a-2 speed patches (0011-0014)"

# 0011: the fast promote walk. The round 6a-1 measurement priced the
# external-WB build stage at 1028 ms of the 2353 ms golden row: a
# per-pixel 16-bit read-modify-write over 2,124,720 pixels against
# UNCACHED dma_alloc_coherent memory, three bus transactions each. The
# patch walks it a word at a time (five transactions per four pixels)
# and elides stores that would not change the entry.
patch11="0011-drm-mxc-epdc-extwb-fast-promote-walk.patch"
assert_file "the 6a-2 fast promote walk exists" "${REPO}/mainline/patches/${patch11}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch11}"
p11_text="$(cat "${REPO}/mainline/patches/${patch11}")"
# The A/B knob is the whole reason the old walk is kept in the tree: the
# field session must be able to measure one against the other on the same
# kernel, on the same content, without a reflash.
assert_contains "0011 keeps the round-4 walk behind extwb_build_v1 for A/B" \
	"${p11_text}" "module_param(extwb_build_v1, bool, 0644)"
assert_contains "0011 refuses to build big-endian (it packs two LE entries per word)" \
	"${p11_text}" "CONFIG_CPU_BIG_ENDIAN"
assert_contains "0011 fences the row walk for the bench" "${p11_text}" \
	"EXTWB-ROW-BEGIN"

# 0012: the mxcfb ioctl surface. Ground truth is KOReader's own
# ffi/mxcfb_kobo_h.lua, which states the numbers in decimal:
#   MXCFB_SEND_UPDATE_V2               1078478382 = 0x4048462e
#   MXCFB_WAIT_FOR_UPDATE_COMPLETE_V3  3221767727 = 0xc008462f
# The patch derives all seven from _IOC() so the direction/type/size
# fields stay legible, then static_asserts them against these literals.
# Asserting the literals here catches drift before the Mac build does.
patch12="0012-drm-mxc-epdc-mxcfb-ioctl-compat-surface.patch"
assert_file "the 6a-2 mxcfb ioctl surface exists" "${REPO}/mainline/patches/${patch12}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch12}"
p12_text="$(cat "${REPO}/mainline/patches/${patch12}")"
for ioc in "MXCFB_SEND_UPDATE_V1 == 0x4040462eU" \
	"MXCFB_SEND_UPDATE_V1_NTX == 0x4044462eU" \
	"MXCFB_SEND_UPDATE_V2 == 0x4048462eU" \
	"MXCFB_WAIT_FOR_UPDATE_COMPLETE_V1 == 0x4004462fU" \
	"MXCFB_WAIT_FOR_UPDATE_COMPLETE_V3 == 0xc008462fU" \
	"MXCFB_SET_PWRDOWN_DELAY == 0x40044630U" \
	"MXCFB_GET_PWRDOWN_DELAY == 0x80044631U"; do
	assert_contains "0012 pins ${ioc%% ==*} to KOReader's value" \
		"${p12_text}" "static_assert(${ioc}"
done
# All three SEND_UPDATE versions share an identical first 36 bytes; that
# is what lets one handler serve v1, v1-ntx and v2.
assert_contains "0012 pins the shared SEND_UPDATE head at 36 bytes" \
	"${p12_text}" "static_assert(sizeof(struct mxcfb_update_head) == 36"
# Unimplemented vendor features are refused, never silently ignored: a
# client that asks for an alternate buffer and gets the main one back
# with no error would render garbage and have no way to know.
assert_contains "0012 refuses the vendor features it does not implement" \
	"${p12_text}" "MXCFB_REFUSED_FLAGS"
# The latch: while a client drives the panel explicitly, the deferred-io
# path must NOT also drive it, or every frame is converted and driven
# twice.
assert_contains "0012 stands the auto path down while a client drives" \
	"${p12_text}" "mxcfb_explicit"

# 0013: AUTO resolved from content. DU is exact for two-level content on
# this glass: the round 3d photographed matrix says to=0 drives black,
# to=15 drives white, to=1..14 hold (section 25), and costs about half
# GC16's 402 ms drive.
patch13="0013-drm-mxc-epdc-auto-waveform-from-content.patch"
assert_file "the 6a-2 content-derived AUTO exists" "${REPO}/mainline/patches/${patch13}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch13}"
p13_text="$(cat "${REPO}/mainline/patches/${patch13}")"
assert_contains "0013 can be switched off entirely (auto_du=0)" "${p13_text}" \
	"module_param(auto_du, bool, 0644)"
assert_contains "0013 only picks DU for a two-level region" "${p13_text}" \
	"epdc_levels_bichrome"
# force_wv_mode is the round 3e operator pin, and it exists so a human
# can nail every AUTO update to one mode while looking at the glass. The
# content resolution must stand down for it or that instrument lies.
assert_contains "0013 leaves the round-3e force_wv_mode pin winning" \
	"${p13_text}" "force_wv_mode < 0"
# The 0010 instrument contract: the five stage lines are the parser's
# input and the golden row's basis. 0013's own trace must be a SEPARATE
# line, so the comparison across this patch stays valid.
assert_contains "0013 traces its histogram decision" "${p13_text}" \
	"epdc-trace: levels"
for stage in "epdc-trace: damage" "epdc-trace: build-start" \
	"epdc-trace: build-end" "epdc-trace: submit" \
	"epdc-trace: drive-complete"; do
	# Grepped straight off the file. Through a pipeline this is the silent
	# direction: a 141 skips the fail and the unconditional pass below then
	# certifies all five lines untouched (tests/lib.sh, DEVIATIONS 208/210).
	if grep -q -- "^-.*${stage}" "${REPO}/mainline/patches/${patch13}"; then
		fail "0013 modifies the 0010 stage line \"${stage}\": the golden row is no longer comparable across it"
	fi
done
pass "0013 leaves all five 0010 stage lines byte-identical"

# 0014: the deferred-io window, exposed rather than guessed at. It stays
# at drm_fbdev_ttm's 50 ms by default: see the patch header for why
# lowering it blind is not free (a window shorter than a client's paint
# burst splits one frame into two full waveform drives).
patch14="0014-drm-mxc-epdc-defio-window-tunable.patch"
assert_file "the 6a-2 defio window knob exists" "${REPO}/mainline/patches/${patch14}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch14}"
p14_text="$(cat "${REPO}/mainline/patches/${patch14}")"
assert_contains "0014 defaults to today's behaviour (50 ms = HZ/20)" \
	"${p14_text}" "defio_delay_ms = 50"
assert_contains "0014 is HZ-agnostic" "${p14_text}" "msecs_to_jiffies(defio_delay_ms)"
# Writable at runtime, or the sweep it exists for means a reflash per
# step on a device that has to be re-cabled to reflash.
assert_contains "0014 applies live, so the window can be swept in one sitting" \
	"${p14_text}" "module_param_cb(defio_delay_ms"
# The cached fb_helper the set callback reaches through is freed by
# drm_fbdev_ttm_fb_destroy(); a sysfs write after unbind would land in
# freed memory.
assert_contains "0014 drops its cached fb_helper on destroy" "${p14_text}" \
	"mxc_epdc_fb_destroy"

heading "the round 7d and 7d-2 page-turn patches (0015, 0016, and the 0017 revert)"

# Captured once, used by every 0015/0016/0017 assertion below. Piping
# `grep -v | grep -q` is the DEVIATIONS 208/210 hazard, and here it would fail
# in the silent direction: a 141 reports a patch as absent from series when it
# is in it.
series_active="$(grep -v '^#' "${series}")"

# 0015 IS CLAIMED NOW. The round 3c contract held this slot from 31 August
# until a reviewed spec asked for it, and round 7d-2's brief does: the field
# bug came back through the probe, which hand-launches KOReader while the
# launcher still holds /dev/fb0, so the open count never reaches zero, the
# latch never releases and the glass stays on the reader's last page. The
# launcher-side fix from round 6c only covers apps the launcher itself starts.
patch15="0015-drm-mxc-epdc-mxcfb-latch-belongs-to-its-client.patch"
assert_file "the latch-ownership patch exists" "${REPO}/mainline/patches/${patch15}"
assert_contains "and the series applies it (claimed by round 7d-2)" \
	"${series_active}" "${patch15}"
p15_text="$(cat "${REPO}/mainline/patches/${patch15}")"
# The latch has an owner, and the owner is a thread group rather than a
# struct pid: a bare tgid needs no reference count and cannot dangle.
assert_contains "0015 gives the latch an owning thread group" "${p15_text}" \
	"pid_t mxcfb_owner"
assert_contains "0015 takes the owner from the task issuing the update" \
	"${p15_text}" "task_tgid_nr(current)"
# The release condition is the whole patch. The owner closing the node
# releases, whoever else still has it open.
assert_contains "0015 releases the latch when its owner closes the node" \
	"${p15_text}" 'why = "its owner closed the node"'
# And 0012's condition is kept as a backstop rather than replaced: no
# userspace openers at all still releases, which is the case 0012 got right.
assert_contains "0015 keeps the last-opener release as a backstop" \
	"${p15_text}" 'why = "the last opener closed the node"'
# `user` has to gate the owner comparison: fb_release is also called on the
# fbcon path, where there is no userspace task to compare `current` against.
assert_contains "0015 gates the owner comparison on the userspace path" \
	"${p15_text}" "if (user && task_tgid_nr(current) == priv->mxcfb_owner)"
# Ownership follows whoever is actually driving, or a second client taking
# over would leave the latch keyed to a pid that has already gone.
assert_contains "0015 passes ownership to a later client that starts driving" \
	"${p15_text}" "priv->mxcfb_owner = client"
# The one thing this patch must NOT do is widen itself into the damage path.
# mxcfb_explicit is read there and is paired with READ_ONCE/WRITE_ONCE for
# that reason; the owner is touched only by the three ops fb_chrdev.c holds
# info->lock across, so a READ_ONCE on it would mean somebody had moved it
# somewhere it is not serialised.
assert_not_contains "0015 keeps mxcfb_owner inside the info->lock ops" \
	"${p15_text}" "READ_ONCE(priv->mxcfb_owner)"

# 0016: REAGL and GL16 answered with GL16. Round 7d deliverable 3, under a
# reviewed spec (docs/plans/round-7d-page-turn.md), so it runs the instrument
# contract the 0002..0006 slots run: exists AND applied, or KOReader keeps
# getting GC16 for every page turn and the panel keeps flashing.
patch16="0016-drm-mxc-epdc-reagl-and-gl16-map-to-gl16.patch"
assert_file "the 7d GL16 mapping patch exists" "${REPO}/mainline/patches/${patch16}"
assert_contains "and the series applies it" "${series_active}" "${patch16}"
p16_text="$(cat "${REPO}/mainline/patches/${patch16}")"
# The glass gate. Mode 3 has never been rendered correctly on this panel
# (section 20's leg 4 predates the external working buffer), so it ships
# behind a knob that can take it back live, on the glass, with no reflash.
assert_contains "0016 gates mode 3 behind a runtime knob" "${p16_text}" \
	"module_param(mxcfb_gl16, bool, 0644)"
assert_contains "0016 defaults the gate ON, so the field session can measure it" \
	"${p16_text}" "static bool mxcfb_gl16 = true"
assert_contains "0016 falls back to GC16 when the gate is shut" "${p16_text}" \
	"if (!mxcfb_gl16)"
# The register number is 3 and comes from the waveform table, not from a
# literal at the call site: client mxcfb numbers and EPDC register numbers are
# different namespaces (DEVIATIONS 113) and a literal here is where they get
# confused.
assert_contains "0016 takes the register mode from wv_modes, not a literal" \
	"${p16_text}" "priv->wv_modes.mode_gl16"
assert_contains "0016 sets that field to container chunk 3" "${p16_text}" \
	"wv_modes.mode_gl16 = 3"
# mode_gc4 also holds 3 and feeds the AUTOWV_LUT programming (item 111). This
# patch must not repurpose it: what that register is told is a separate
# question from what a client request resolves to.
if grep -q -- "^-.*mode_gc4" "${REPO}/mainline/patches/${patch16}"; then
	fail "0016 changes mode_gc4, which feeds AUTOWV_LUT (item 111) and is not this patch's business"
else
	pass "0016 leaves mode_gc4 and the AUTOWV_LUT programming alone"
fi
# REAGL-D (7) is the deep ghost-clearing variant and GC16 is a closer answer
# to it than GL16 is, so it must NOT have been swept into the same arm.
assert_not_contains "0016 does not claim REAGL-D (7) as well" "${p16_text}" \
	"+	case 7:"

# 0017 IS REVERTED, and this guards the revert rather than the patch.
#
# It bounded the external working-buffer build to the sub-rect the RGB-to-Y4
# conversion changed. Flown, it cost about 95 ms of a 55 ms conversion stage
# and returned nothing: the box it found on all twelve turns was 1632x1224 of
# a 1680x1264 rect, so the build had 6 percent to give and the compare, one
# uncached read per four pixels of write-combining memory, cost far more than
# 6 percent of the build. DEVIATIONS 271 carries the numbers.
#
# The name is retired, not recycled. A future patch takes 0018.
if [ -n "$(find "${REPO}/mainline/patches" -maxdepth 1 -name '0017-*.patch')" ]; then
	fail "a 0017 patch is back: 0017 is a RETIRED name (the changed-rect build, reverted in round 7d-2, DEVIATIONS 271) and must not be reused"
else
	pass "0017 is gone from mainline/patches (reverted, DEVIATIONS 271)"
fi
assert_not_contains "and the series does not apply a 0017" "${series_active}" "0017-"
# The revert has to be complete, not just unlisted: no patch the build applies
# may still carry the changed-rect tracking, or the conversion pass pays for a
# bounding box nothing uses.
for token in changed_region changed_rect epdc_from_rgb_tracked EPDC_Y4_WHITE; do
	hit=""
	while read -r applied; do
		[ -n "${applied}" ] || continue
		# ADDED lines only. 0018's header explains at length what it does
		# NOT bring back, and asserting over the whole patch text would
		# fail on the sentence that states the rule.
		if grep -q -- "^+.*${token}" "${REPO}/mainline/patches/${applied}" 2>/dev/null; then
			hit="${applied}"
			break
		fi
	done <<<"${series_active}"
	if [ -n "${hit}" ]; then
		fail "${hit} still carries ${token}: the round 7d-2 revert of the changed-rect build is incomplete"
	else
		pass "no applied patch carries ${token} (the changed-rect build is fully reverted)"
	fi
done

# 0018: the four-wide conversion walk, which is the half of 0017 that was
# paying. Same contract as the other claimed slots.
#
# It is a judgement call and the series file says so out loud: the round 7d-2
# brief claims this slot only by implication, through the acceptance a plain
# revert would have failed ("no regression on a small UI update"). If review
# disagrees, the revert is this block and the series line.
patch18="0018-drm-mxc-epdc-convert-four-pixels-at-a-time.patch"
assert_file "the four-wide conversion patch exists" "${REPO}/mainline/patches/${patch18}"
assert_contains "and the series applies it" "${series_active}" "${patch18}"
p18_text="$(cat "${REPO}/mainline/patches/${patch18}")"
assert_contains "0018 keeps the byte walk behind conv_wide for A/B on the glass" \
	"${p18_text}" "module_param(conv_wide, bool, 0644)"
assert_contains "0018 defaults the wide walk on" "${p18_text}" \
	"static bool conv_wide = true"
assert_contains "0018 refuses to build big-endian (it packs four LE Y4 bytes per word)" \
	"${p18_text}" "CONFIG_CPU_BIG_ENDIAN"
# The alignment is on the destination POINTER, not on x. dst_pitch is
# priv->epdc_mem_width and x1 is the client's; testing (x & 3) would be right
# only if the row base and the pitch were both multiples of four, and an
# unaligned word store to write-combining memory is not something to find out
# about in the field.
assert_contains "0018 aligns its word store on the destination pointer" \
	"${p18_text}" "(((unsigned long)(dst + x)) & 3)"
# And it must NOT have brought 0017 back with it. The compare is the whole
# thing that was reverted; a destination read here would reintroduce 95 ms.
# ADDED lines only: 0018's header names each of these in the paragraph
# explaining that it does not do them.
for gone in "changed_region" "changed_rect" "EPDC_Y4_WHITE" "epdc-trace: changed"; do
	if grep -q -- "^+.*${gone}" "${REPO}/mainline/patches/${patch18}"; then
		fail "0018 reintroduces ${gone}: that is patch 0017, which round 7d-2 reverted (DEVIATIONS 272)"
	else
		pass "0018 does not reintroduce ${gone}"
	fi
done
# The compare itself, named by its shape rather than by a symbol: the wide
# walk must never READ the destination. A "dst[x] !=" or "*wp !=" is the
# 95 ms coming back.
if grep -qE -- "^\+.*(dst\[x\]|\*wp)[[:space:]]*!=" "${REPO}/mainline/patches/${patch18}"; then
	fail "0018 compares against the destination buffer: that read is what cost 95 ms a page turn"
else
	pass "0018 never reads the destination (no compare, no bounding box)"
fi

heading "round 8a: this panel's own VCOM"

# 0019 is claimed by docs/plans/round-8a-inkhub-live-and-second-device.md
# part 2. It reads nothing itself: it takes this unit's VCOM as a module
# parameter and programmes the JD9930 with it, and refuses to probe without
# one. The patch has to exist AND be applied, or the display comes up at
# whatever the PMIC register happened to hold.
patch8a="0019-drm-mxc-epdc-vcom-from-hwconfig.patch"
assert_file "the round 8a vcom patch exists" "${REPO}/mainline/patches/${patch8a}"
assert_contains "and the series applies it" "${series_active}" "${patch8a}"

if [ -f "${REPO}/mainline/patches/${patch8a}" ]; then
	p8a_text="$(cat "${REPO}/mainline/patches/${patch8a}")"

	# The contract, asserted on the patch's own added lines. First: there is
	# a parameter, and it is probe-time only like every other knob here.
	assert_contains "0019 adds a vcom_uv module parameter" \
		"${p8a_text}" "+module_param(vcom_uv, int, 0444);"

	# Second, and this is the whole safety property: NO DEFAULT. An unset
	# vcom_uv must fail the probe, not fall back to anything. If this
	# assertion ever has to be deleted, the panel is being biased by a guess.
	if grep -qE -- '^\+.*vcom_uv == 0' "${REPO}/mainline/patches/${patch8a}" &&
		grep -qE -- '^\+.*dev_err_probe' "${REPO}/mainline/patches/${patch8a}"; then
		pass "0019 fails the probe when vcom_uv is unset (no default, no fallback)"
	else
		fail "0019 no longer refuses an unset vcom_uv: a wrong VCOM is DC stress on glass nobody can replace"
	fi

	# Third: the vendor's own range check, both ends, so a corrupt hwconfig
	# record cannot reach the panel. The same two numbers are in
	# mainline/rootfs/etc/libra2-linux/hwconfig.conf for the userspace half;
	# tests/75 asserts the pair agree.
	assert_contains "0019 keeps the vendor's VCOM floor" \
		"${p8a_text}" "(-3050000)"
	assert_contains "0019 keeps the vendor's VCOM ceiling" \
		"${p8a_text}" "(-500000)"

	# Fourth: the value is programmed BEFORE anything enables the rail. The
	# call sits in mxc_epdc_init_hw, next to the regulator it sets, not in
	# the power-up path where an update would already be in flight.
	assert_contains "0019 programmes VCOM from init_hw, before any enable" \
		"${p8a_text}" "+	ret = mxc_epdc_set_panel_vcom(priv);"

	# Fifth: the step is read out of the regulator rather than copied, so
	# 5000000/255 stays written down only in the driver that owns the chip.
	# It has to come from regulator_get_linear_step(), which returns the
	# descriptor's uV_step and clamps nothing. The first cut of this patch
	# subtracted regulator_list_voltage(vcom, 0) from (vcom, 1) instead, and
	# build 183 died on the dev unit with "selector 0 = 0, selector 1 = 0":
	# the CONSUMER list_voltage call zeroes every voltage outside the rail's
	# DTS constraints, and this rail's two lowest selectors (0 uV and 19607
	# uV) are both below its 500000 uV floor. DEVIATIONS 284.
	assert_contains "0019 takes the step from regulator_get_linear_step" \
		"${p8a_text}" "regulator_get_linear_step(priv->vcom_regulator)"

	# ADDED CODE lines only, same reason as the 5000000/255 grep below: the
	# patch's header and its comment both name regulator_list_voltage() to
	# explain why it is not used, and prose is not what this is hunting.
	if grep -E -- '^\+' "${REPO}/mainline/patches/${patch8a}" |
		grep -vE -- '^\+[[:space:]]*(\*|/\*|//|#)' |
		grep -qE -- 'regulator_list_voltage'; then
		fail "0019 derives the step from regulator_list_voltage again: that call zeroes anything outside the DTS constraints, and it dropped the display in build 183"
	else
		pass "0019 no longer derives a step from regulator_list_voltage"
	fi

	# Sixth: the call shape the fp9931 can actually honour. It has no
	# set_voltage of its own, only set_voltage_sel plus map_voltage_linear,
	# so the target is quantised down to a whole number of steps and asked
	# for across a window one step wide. The core rounds UP inside that
	# window, which leaves exactly one selector it can land on.
	assert_contains "0019 asks for the target across a one-step window" \
		"${p8a_text}" "+	ret = regulator_set_voltage(priv->vcom_regulator, target,"
	assert_contains "0019 gives that window a full step of headroom" \
		"${p8a_text}" "+				    target + step);"
	assert_contains "0019 quantises down to a whole number of steps" \
		"${p8a_text}" "+	target = (magnitude / step) * step;"

	# Seventh: it reads back what it programmed and says both numbers out
	# loud, so a wrong VCOM is visible in dmesg rather than only on glass.
	assert_contains "0019 reads the programmed VCOM back" \
		"${p8a_text}" "+	applied = regulator_get_voltage(priv->vcom_regulator);"
	assert_contains "0019 logs the requested and the programmed value" \
		"${p8a_text}" "requested %d uV, programmed as %d uV"
	# ADDED CODE lines only. The patch's own comments explain where the step
	# comes from and quote it, which is the right thing for a comment to do
	# and the wrong thing for this grep to catch: a diff line beginning
	# "+ *" or "+/*" is prose, not an expression the compiler will see.
	if grep -E -- '^\+' "${REPO}/mainline/patches/${patch8a}" |
		grep -vE -- '^\+[[:space:]]*(\*|/\*|//|#)' |
		grep -qE -- '5000000[[:space:]]*/[[:space:]]*255'; then
		fail "0019 hardcodes the fp9931's 5000000/255 step in code: read it back from the regulator instead"
	else
		pass "0019 does not hardcode the fp9931's voltage step"
	fi
fi

heading "round 8c: the frontlight's full-scale burst on a channel turning on"

# 0020 closes DEVIATIONS 277, which is the owner's report on this build: a
# channel going from 0 to any value bursts to full for about a second before
# it settles, and every later change is smooth. The cause is two lines of
# ordering in aw99703.c, and both halves are asserted here.
patch20="0020-backlight-aw99703-brightness-before-enable.patch"
assert_file "the round 8c aw99703 ordering patch exists" \
	"${REPO}/mainline/patches/${patch20}"
p20file="${REPO}/mainline/patches/${patch20}"

# The series line belongs to the coordinator, not to this patch's author, so
# this reports which of the two states the tree is in rather than asserting
# one of them. It never passes silently on a half-landed change: either the
# line is in, or the exact line that is missing is printed.
if grep -q "^${patch20}\$" <<<"${series_active}"; then
	pass "and the series applies it (the coordinator's line is in)"
else
	skip "0020 is not in series yet: add the line \"${patch20}\" after 0019 (round 8c, DEVIATIONS 282)"
fi

if [ -f "${p20file}" ]; then
	p20_text="$(cat "${p20file}")"

	# HALF ONE: the enable moves. The cold-start branch must no longer
	# enable the part, and the enable must be the thing the brt_val > 0
	# branch does, which is after the two brightness registers are written.
	assert_contains "0020 takes the enable out of the cold-start branch" \
		"${p20_text}" "-		aw99703_backlight_enable(drvdata);"
	assert_contains "0020 enables from the brt_val > 0 branch instead" \
		"${p20_text}" "+		aw99703_backlight_enable(drvdata);"

	# HALF TWO: the full-scale write goes. LEDLSB and LEDMSB are the
	# brightness code, so writing MAX_BRIGHTNESS into them was "start at
	# full" spelled as configuration. The call goes and so does the
	# function, and nothing added may put either back.
	assert_contains "0020 drops the full-scale write from backlight_init" \
		"${p20_text}" "-	aw99703_max_brightness_setting(drvdata);"
	assert_contains "0020 removes the function that did it" \
		"${p20_text}" "-static void aw99703_max_brightness_setting(struct aw99703_data *drvdata)"
	# ADDED lines only, so the prose above the diff cannot satisfy this.
	if grep -qE -- '^\+.*MAX_BRIGHTNESS' "${p20file}"; then
		fail "0020 writes MAX_BRIGHTNESS back somewhere: that value in LEDLSB/LEDMSB IS the burst"
	else
		pass "0020 adds no MAX_BRIGHTNESS write of its own"
	fi

	# THE ORDERING ITSELF, read off the patch's post-image rather than off
	# any one line: in the hunk that changes set_brightness, the LEDMSB
	# write has to come BEFORE the enable. If a later edit ever swaps them
	# back, this is the assertion that catches it.
	#
	# The post-image is the patch's own context and added lines with the
	# removed ones dropped, taken from the first '--- a/' onwards so that
	# the header prose cannot leak into it.
	p20_post="$(awk '/^--- a\//{d=1;next} d' "${p20file}" |
		sed -e '/^+++ /d' -e '/^@@/d' -e '/^-/d' -e 's/^[+ ]//' | tr -d '\r')"
	code_at="$(grep -n -- '(brt_val >> 3)&0xff);' <<<"${p20_post}" | tail -1 | cut -d: -f1)"
	enable_at="$(grep -n -- 'aw99703_backlight_enable(drvdata);' <<<"${p20_post}" | tail -1 | cut -d: -f1)"
	if [ -z "${code_at}" ] || [ -z "${enable_at}" ]; then
		fail "0020's post-image has no LEDMSB write or no enable in it: the ordering cannot be read, so it is not proven"
	elif [ "${code_at}" -lt "${enable_at}" ]; then
		pass "0020 writes the requested code before it enables the part"
	else
		fail "0020 enables the part before the requested code is written: that is DEVIATIONS 277 back again"
	fi

	# aw99703.c is CRLF throughout in this tree, unlike the rest of the
	# kernel, so the hunks carry CR bytes and an editor that normalises the
	# file stops the patch applying. Only the '+++' header line may lack
	# one.
	cr="$(printf '\r')"
	plus_all="$(grep -c '^+' "${p20file}")"
	plus_cr="$(grep '^+' "${p20file}" | grep -c "${cr}")"
	if [ "$((plus_all - plus_cr))" -eq 1 ]; then
		pass "0020 keeps the CRLF endings aw99703.c has in this tree"
	else
		fail "0020 has lost CR bytes: aw99703.c is CRLF here and patch(1) will refuse the hunks"
	fi

	# And the apply itself, against a real tree when there is one to hand.
	# The build tree lives in the libra2-linux-build docker volume, which
	# these tests do not reach into, so this is opt-in.
	mlsrc="${LIBRA2_MAINLINE_SRC:-}"
	if [ -z "${mlsrc}" ] || [ ! -f "${mlsrc}/drivers/video/backlight/aw99703.c" ]; then
		skip "no kernel tree to dry-run 0020 against (point LIBRA2_MAINLINE_SRC at one)"
	elif patch -p1 --forward --dry-run --silent --directory="${mlsrc}" <"${p20file}" >/dev/null 2>&1; then
		pass "0020 applies cleanly to ${mlsrc}"
	elif patch -p1 -R --dry-run --silent --directory="${mlsrc}" <"${p20file}" >/dev/null 2>&1; then
		pass "0020 is already applied in ${mlsrc}"
	else
		fail "0020 does not apply to ${mlsrc} and is not already in it"
	fi
fi

heading "round 8d: the KX122 gets its own name and its own id"

# 0021 is not what makes the accelerometer work, and it says so in its own
# header. The KX122's register map IS the KX022A's, compared register by
# register in docs/orientation-survey.md section 2.1, so the node's fallback
# compatible binds the driver on an unpatched kernel and the sensor reads
# correctly with one "unknown device 0x1b" warning in dmesg. What this buys is
# the warning going away and the IIO device being called kx122-accel, which is
# what the vendor kernel called the same chip.
patch21="0021-iio-accel-kx022a-kx122-name.patch"
assert_file "the round 8d KX122 naming patch exists" "${REPO}/mainline/patches/${patch21}"
p21file="${REPO}/mainline/patches/${patch21}"

# The series line belongs to the coordinator, not to this patch's author, so
# this reports which of the two states the tree is in rather than asserting
# one of them.
if grep -q "^${patch21}\$" <<<"${series_active}"; then
	pass "and the series applies it (the coordinator's line is in)"
else
	skip "0021 is not in series yet: add the line \"${patch21}\" after 0020 (round 8d)"
fi

if [ -f "${p21file}" ]; then
	p21_text="$(cat "${p21file}")"

	# The id, which is the entire hardware difference between this part and
	# the KX022A. 0x1b is what stock dmesg reports and what i2cget read off
	# the dev unit.
	assert_contains "0021 defines the KX122's own WHO_AM_I" "${p21_text}" \
		"+#define KX122_ID"
	assert_contains "and it is 0x1b, the byte the device actually answers with" \
		"${p21_text}" "0x1b"
	assert_contains "it adds a chip_info for the part" "${p21_text}" \
		"+const struct kx022a_chip_info kx122_chip_info = {"
	assert_contains "named the way the vendor kernel named it" "${p21_text}" \
		'+	.name				= "kx122-accel",'
	assert_contains "and exported into the driver's own symbol namespace" \
		"${p21_text}" '+EXPORT_SYMBOL_NS_GPL(kx122_chip_info, "IIO_KX022A");'

	# The of_match entry is what turns the node's FIRST compatible into a
	# match instead of its second. Without it the node still binds, through
	# the fallback, which is why this patch is an improvement rather than a
	# prerequisite.
	assert_contains "the device tree compatible is matched" "${p21_text}" \
		'+	{ .compatible = "kionix,kx122", .data = &kx122_chip_info },'
	assert_contains "and the i2c name, for a board that instantiates by name" \
		"${p21_text}" '+	{ .name = "kx122", .driver_data = (kernel_ulong_t)&kx122_chip_info },'
	# A compatible the driver matches and the schema rejects fails
	# "make dtbs_check", which is half a change.
	assert_contains "the binding document learns the compatible too" "${p21_text}" \
		"+      - kionix,kx122"

	# THE FIFO LENGTH IS DELIBERATELY THE KX022A'S. The KX122's buffer is
	# larger and it is tempting to raise it; the shared buffer code reports
	# the fill through BUF_STATUS_1, an 8-bit byte count, so a watermark set
	# from the larger buffer would be a number that register cannot express.
	assert_contains "the fifo length stays the KX022A's, and the patch says why" \
		"${p21_text}" "KX022A_FIFO_LENGTH is kept deliberately"
	if grep -qE -- '^\+.*KX122_FIFO_LENGTH' "${p21file}"; then
		fail "0021 introduces a KX122 fifo length: BUF_STATUS_1 is an 8-bit byte count and cannot express it"
	else
		pass "0021 adds no KX122-sized fifo length"
	fi

	# DEFAULT-PATH BIT-IDENTITY, and here it is absolute rather than argued:
	# every hunk is an addition, so a kernel with no KX122 on it behaves
	# exactly as it did. A removed line in this patch would mean it had
	# started changing the parts it was only supposed to sit beside.
	removed="$(awk '/^--- a\//{d=1} d' "${p21file}" | grep -cE '^-[^-]' || true)"
	if [ "${removed:-0}" -eq 1 ]; then
		pass "0021 changes one existing line (the binding's title) and adds everything else"
	else
		fail "0021 removes ${removed:-0} lines; it is supposed to be additive, so a kernel with no KX122 behaves exactly as it did"
	fi

	# And the apply itself, against a real tree when there is one to hand.
	mlsrc="${LIBRA2_MAINLINE_SRC:-}"
	if [ -z "${mlsrc}" ] || [ ! -f "${mlsrc}/drivers/iio/accel/kionix-kx022a.c" ]; then
		skip "no kernel tree to dry-run 0021 against (point LIBRA2_MAINLINE_SRC at one)"
	elif patch -p1 --forward --dry-run --silent --directory="${mlsrc}" <"${p21file}" >/dev/null 2>&1; then
		pass "0021 applies cleanly to ${mlsrc}"
	elif patch -p1 -R --dry-run --silent --directory="${mlsrc}" <"${p21file}" >/dev/null 2>&1; then
		pass "0021 is already applied in ${mlsrc}"
	else
		fail "0021 does not apply to ${mlsrc} and is not already in it"
	fi
fi

heading "round 34a: a dedicated bond we asked for survives a No Bonding answer"

# THE BUG IS NOT SUBTLE AND WAS NOT THEORETICAL. Diagnosed on the bench on
# 7 September 2026 with a UE Wonderboom 2 and bluetoothd in debug: pairing runs
# to the end, bluetoothctl prints "Pairing successful", and the next connection
# finds no keys. mgmt asks for HCI_AT_DEDICATED_BONDING; the speaker answers No
# Bonding; hci_get_auth_req() "follows that lead" and overwrites our
# requirement with theirs; hci_persistent_key() then finds an unauthenticated
# P-192 key with neither side at dedicated bonding and returns false, so the
# key is reported with store_hint 0 and bluetoothd keeps nothing.
patch34="0040-bluetooth-a-dedicated-bond-we-asked-for-survives-a-no-bonding-answer.patch"
p34file="${REPO}/mainline/patches/${patch34}"
assert_file "the round 34a bonding patch exists" "${p34file}"
assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${patch34}"

if [ ! -f "${p34file}" ]; then
	fail "no ${patch34} to read"
else
	p34="$(cat "${p34file}")"

	# ONE FILE AND ONE FUNCTION. The round asked for a minimal patch that
	# GUARDS the downgrade rather than rewriting the function, and this is
	# what holds it to that: a patch that had grown a second hunk, or
	# reached into hci_core.c, would be a different change from the one
	# that was reviewed.
	assert_eq "it touches exactly one file" "1" \
		"$(grep -c '^--- a/' <<<"${p34}")"
	assert_contains "and that file is hci_event.c" "${p34}" \
		"--- a/net/bluetooth/hci_event.c"
	assert_eq "in exactly one hunk" "1" "$(grep -c '^@@' <<<"${p34}")"
	# hci_persistent_key() is right and was being lied to about what this
	# side had asked for. Comments stripped, because the header explains
	# that at length and a naive search finds the explanation.
	# The added C COMMENT goes with the header prose: it names
	# hci_persistent_key() to say what the guard is for, and a naive search
	# over the added lines would find that and call it a second edit.
	p34_code="$(grep -E '^[+-]' <<<"${p34}" | grep -v '^[+-][+-][+-]' |
		grep -vE '^\+[[:space:]]*(/\*|\*)')"
	assert_not_contains "it does not touch hci_persistent_key" "${p34_code}" \
		"hci_persistent_key("
	# It ADDS and removes nothing: a guard in front of the existing branch,
	# not a rewrite of it.
	assert_eq "and removes no line at all" "0" "$(grep -c '^-' <<<"${p34_code}")"

	# THE GUARD IS "WE ASKED FOR THIS", in the stack's own words. The flag
	# is set where the kernel itself sends HCI_OP_AUTH_REQUESTED, so it is
	# exactly the local side having initiated, and the requirement tested
	# is the one mgmt's pair_device put there.
	assert_contains "the guard tests that this side initiated" "${p34_code}" \
		"HCI_CONN_AUTH_INITIATOR"
	assert_contains "and that it asked for a dedicated bond" "${p34_code}" \
		"HCI_AT_DEDICATED_BONDING"
	assert_contains "including the MITM spelling of it" "${p34_code}" \
		"HCI_AT_DEDICATED_BONDING_MITM"
	# It returns OUR requirement, unchanged. Raising it, or composing a new
	# one out of the remote's, would be a different patch: each side states
	# its own in the IO Capability Reply.
	assert_contains "and returns the requirement this side already held" \
		"${p34_code}" "return conn->auth_type;"

	# The header has to say why a phone pairs with the same speaker, which
	# is the one fact that makes this a bug rather than a preference.
	assert_contains "the header says why phones bond with the same speaker" \
		"${p34}" "Android"
	assert_contains "and names the store_hint the kernel reports today" \
		"${p34}" "store_hint 0"

	# And the apply itself, against a real tree when there is one to hand.
	mlsrc="${LIBRA2_MAINLINE_SRC:-}"
	if [ -z "${mlsrc}" ] || [ ! -f "${mlsrc}/net/bluetooth/hci_event.c" ]; then
		skip "no kernel tree to dry-run 0040 against (point LIBRA2_MAINLINE_SRC at one)"
	elif patch -p1 --forward --dry-run --silent --directory="${mlsrc}" <"${p34file}" >/dev/null 2>&1; then
		pass "0040 applies cleanly to ${mlsrc}"
	elif patch -p1 -R --dry-run --silent --directory="${mlsrc}" <"${p34file}" >/dev/null 2>&1; then
		pass "0040 is already applied in ${mlsrc}"
	else
		fail "0040 does not apply to ${mlsrc} and is not already in it"
	fi
fi

# The held-for-review guard: it is BACK AT 0039, and 0040 is not a held slot
# at all. 0039 took the slot under the round 14p brief and passed it on to
# 0040 on the reading below, and then it was WITHDRAWN: on the bench on
# 6 September 2026, on the working reader running build 485 with that kernel,
# taps after a wake worked only some of the time, so the patch came out of
# mainline/patches/series whole and the series says why in its own voice. A
# slot no patch occupies is a slot the guard holds, so the guard comes back
# to 0039 with it.
#
# (was: 0039 took the slot under the round 14p brief
# (docs/plans/round-14p-blit-and-the-double-sleep.md, "The touch controller's
# last 60 ms") and PASSED IT ON, for the same reason 0038 did one round
# earlier: it is a power-sequencing change, one file in drivers/hid, gating
# the 60 ms i2c-hid sleeps after a PWR_ON on whether the controller was
# actually powered down. No waveform, no register, no rect, no pixel and not
# a line of the display driver. The guard moved to 0040, the next slot an
# unreviewed rendering change could land in, and came back when the patch was
# withdrawn;
# 0038 took the slot under the round 14o brief
# (docs/plans/round-14o-sleep-wake-latency.md, "Part C, measured") and PASSED
# IT ON, because it is not a rendering change by any reading: one bool on the
# i2c-hid ops struct, one devicetree property and two conditions in the
# i2c-hid core, so that the touch controller is not powered down, held in
# reset and rebooted for every sleep it sits through. No waveform, no
# register, no rect, no pixel and not a line of the display driver. The guard
# moved to 0039, the next slot an unreviewed rendering change could land in;
# 0037 took the slot under the round 19d-2 brief and SPENT it.
# 0037 is the fix without which patch 0036 does nothing at all: the two side
# buffers the WFE pass needs were allocated as the pipe came up and only when
# priv->pxp was already present, and patch 0033 brings the PXP up at the END
# of probe, so on every boot they were allocated on none of them and every
# pass was refused. Nothing about the shipped default moves, pxp_wfe still
# ships 0, and not one register, table, slot or waveform decision is touched.
# But the patch is exactly what makes a different engine ABLE to write the
# entries the panel is driven from, which is the reading 0036 took of itself
# and the reading the guard is for, so it is spent here rather than passed
# on. The guard moved to 0038, the next slot an unreviewed rendering change
# could land in;
# 0036 took the slot under the round 19d brief
# (docs/plans/round-19d-pxp-phase-b.md) and SPENT it: it moves the
# working-buffer build off the CPU and onto the PXP's WFE engine, replayed
# from round 19b's generated tables, with HIST_A's collision report replacing
# the CPU compare and HIST_B's histogram resolving AUTO, which is a rendering
# change by every reading there is: a different engine writes the entries the
# panel is driven from, patch 0005's scrub becomes lazy and its invariant
# weakens to the vendor's, and a waveform is chosen from a register instead
# of from a walk;
# 0035 took the slot under the round 19c brief
# (docs/plans/round-19c-contiguous-shadow.md) and SPENT it: it moves the
# fbdev shadow out of drm_fbdev_ttm's vzalloc and into this driver's own
# contiguous, still-cached allocation, so that the PXP can read the buffer
# the explicit-ioctl door is served from. No byte, no register, no waveform
# and no page protection differs with pxp_convert unset, and the clean it
# adds runs only on the PXP path, but it changes the memory the pixels pass
# through, which is exactly the conservative reading patches 0027 and 0028
# both took of themselves;
# 0033 and 0034 took the slot under the round 19a brief
# (docs/plans/round-19a-pxp-phase-a.md); 0033 passed it on, because it brings
# the PXP up and nothing calls it: no update path reaches a line of
# epdc_pxp.c, no EPDC register differs, no waveform, no rect and no buffer
# changes, and the only visible difference on a boot is one dev_info line
# naming a version and two interrupt numbers. 0034 is a rendering change by
# any reading and spent the guard: a different engine writes the bytes the
# panel is driven from, and although the argument that they are the same
# bytes to within a Y8 step is a good one and is swept over the whole colour
# cube below, it is an argument and the guard is for arguments;
# 0032 took it under the round 14h brief and passed it on, because it
# is not a rendering change by any reading: one file in drivers/power/supply
# giving the BD71828 charger driver dev_pm_ops, so that the interrupts it
# requested are masked in the PMIC across a suspend when the device is not a
# wake source, and the only thing it changes about the glass is that a
# sleeping device keeps the picture it went to sleep with when somebody
# moves a cable;
# 0031 took it under the round 14g brief and passed it on, because it is
# one file in drivers/mfd giving the BD71828's gpio-keys cell a second button
# so that the chip's own mid push arrives in userspace as KEY_POWER2 instead of
# sitting unread in an interrupt status register, and the only pixels it can
# affect are the ones that stop existing when the device is switched off;
# 0030 took it under the round 14 brief and passed it on even though it
# IS a rendering change, because it restores the pre-0024 answer for exactly
# one class of update, a whole-panel page change arriving through deferred-io,
# which is what this driver drove from round 4 to round 7m; there is no
# unphotographed mode in it -- GC16 through the external working buffer is the
# most photographed thing this driver has -- and the owner had already seen
# the alternative on the glass;
# 0029 took it under the owner's warning cleanup brief and passed it on,
# because removing five locals that no load ever observed cannot put a
# different byte on the glass; 0028 took it under the round 7n PXP phase A brief and spent it on the
# conservative reading of its own patch -- nothing rendered differently, only
# the memory attribute of a buffer no device reads, but it is the memory the
# pixels pass through; 0024 took it under the round 7m brief and spent it;
# 0025 is power sequencing and 0026 bus configuration, so both passed it on;
# 0027 is a rendering change and spent it; before that 0022 spent it, 0023
# passed it on, 0015, 0016, 0018, 0019, 0020 and 0021 are claimed and 0017 is
# retired.)
found_next="$(find "${REPO}/mainline/patches" -maxdepth 1 -name '0039-*.patch' | head -1)"
if [ -n "${found_next}" ]; then
	if grep -q '^0039-' <<<"${series_active}"; then
		fail "a 0039 patch is in series: the 0039 slot is held again since the round 14p patch was withdrawn; rendering changes are held for review (round 3c contract)"
	else
		pass "the 0039 patch on file is NOT in series (withdrawn on the bench, and the slot is held for review, round 3c contract)"
	fi
else
	pass "no 0039 patch exists (no reviewed spec has claimed the slot)"
fi

heading "the round 7d-2 conversion walks, proven equal to one another"

# 0018 replaces the walk that has produced every pixel this panel has shown
# since round 4. The ONLY thing that makes that safe is a proof that the new
# walk is indistinguishable from the old one - not "close", identical: the
# same destination bytes and the same levels mask, for every rect shape the
# driver can hand it. Both walks are fenced between CONV-WALK markers in the
# patch text precisely so both can be extracted, compiled natively side by
# side, and run against each other here.
#
# The shapes that matter are the ones the head and tail loops exist for: an
# x1 that is not a multiple of four, an x2 that is not, a width under four,
# and a destination pitch that is odd so that the row base itself is
# unaligned. A walk that is right only on aligned full-width rects would pass
# a lazier generator and wreck the launcher's damage rects on the glass.
#
# The extraction is anchored to '^+' so it takes the patch's ADDED lines and
# cannot pick up prose from the header that happens to name a marker.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to run the conversion-walk equality test"
elif [ ! -f "${REPO}/mainline/patches/${patch18}" ]; then
	skip "no 0018 patch to extract the conversion walks from"
else
	conv_dir="$(mktemp -d)"
	# The fence spans three hunks, so the extraction has to survive a diff
	# rather than assume a solid block of added lines: drop the two marker
	# lines, drop the hunk headers, drop everything the patch REMOVES, and
	# strip the leading '+' or ' ' from what is left. What comes out is the
	# post-patch text of both walks and nothing else.
	sed -n '/^+\/\* CONV-WALK-BEGIN/,/^+\/\* CONV-WALK-END/p' \
		"${REPO}/mainline/patches/${patch18}" |
		sed -e '1d' -e '$d' -e '/^-/d' -e '/^@@/d' -e 's/^[+ ]//' \
			>"${conv_dir}/walks.c"
	cat >"${conv_dir}/main.c" <<'EOF'
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef unsigned char u8;
typedef unsigned int u32;

struct drm_rect { int x1, y1, x2, y2; };

#include "walks.c"

#define W 64
#define H 12

static unsigned long long rnd_state = 0x9e3779b97f4a7c15ULL;
static unsigned int rnd(void)
{
	rnd_state = rnd_state * 6364136223846793005ULL + 1442695040888963407ULL;
	return (unsigned int)(rnd_state >> 33);
}

int main(void)
{
	static u32 srcbuf[W * H];
	/* one spare byte in front so an ODD row base can be exercised too */
	static u8 a[1 + W * H], b[1 + W * H];
	unsigned int iter;

	for (iter = 0; iter < 200000; iter++) {
		struct drm_rect clip;
		u32 la, lb;
		int pitch = W * (int)sizeof(u32);
		int dst_pitch, off, i;

		for (i = 0; i < W * H; i++)
			srcbuf[i] = rnd();

		clip.x1 = (int)(rnd() % W);
		clip.x2 = clip.x1 + (int)(rnd() % (unsigned)(W - clip.x1)) + 1;
		clip.y1 = (int)(rnd() % H);
		clip.y2 = clip.y1 + (int)(rnd() % (unsigned)(H - clip.y1)) + 1;
		/* an odd pitch moves every row base off a word boundary */
		dst_pitch = (rnd() & 1) ? W : W - 1;
		off = (int)(rnd() & 1);

		memset(a, 0xAA, sizeof(a));
		memset(b, 0xAA, sizeof(b));
		la = epdc_from_rgb_wide(&clip, srcbuf, pitch, a + off, dst_pitch);
		lb = epdc_from_rgb_clear_lower_nibble(&clip, srcbuf, pitch,
						      b + off, dst_pitch);

		if (la != lb) {
			printf("levels differ at iter %u: 0x%04x vs 0x%04x "
			       "(rect %d,%d-%d,%d pitch %d off %d)\n",
			       iter, la, lb, clip.x1, clip.y1, clip.x2,
			       clip.y2, dst_pitch, off);
			return 1;
		}
		if (memcmp(a, b, sizeof(a))) {
			for (i = 0; i < (int)sizeof(a); i++)
				if (a[i] != b[i])
					break;
			printf("bytes differ at iter %u byte %d: 0x%02x vs "
			       "0x%02x (rect %d,%d-%d,%d pitch %d off %d)\n",
			       iter, i, a[i], b[i], clip.x1, clip.y1, clip.x2,
			       clip.y2, dst_pitch, off);
			return 1;
		}
	}
	printf("ok\n");
	return 0;
}
EOF
	if cc -O2 -o "${conv_dir}/conv" "${conv_dir}/main.c" \
		-I"${conv_dir}" 2>"${conv_dir}/cc.err"; then
		conv_out="$("${conv_dir}/conv" 2>&1)"
		if [ "${conv_out}" = "ok" ]; then
			pass "the four-wide walk matches the byte walk over 200,000 randomised rects (bytes and levels mask, unaligned x1, x2, row base and widths under four)"
		else
			fail "the four-wide walk DIVERGES from the byte walk: ${conv_out}"
		fi
	else
		fail "the extracted conversion walks do not compile: $(head -3 "${conv_dir}/cc.err")"
	fi
	rm -rf "${conv_dir}"
fi

heading "the page-turn probe hands the panel back"

# The probe and patch 0015 are two halves of one fix, which is why they are
# asserted together. 0015 makes the latch release when its owner closes the
# node; the probe has to work on the kernel that is FLOWN TODAY, which does
# not have 0015, and there the latch releases only when the last opener of
# /dev/fb0 closes. The launcher is a long-lived opener and the probe starts
# KOReader behind its back, so the probe's own cleanup is the only thing that
# can drop the count to zero. It got this wrong once and the owner found the
# glass frozen on the reader's last page.
probe="${REPO}/tools/page-turn-probe.sh"
assert_file "the page-turn probe exists" "${probe}"
probe_text="$(cat "${probe}")"

# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "the probe kills the launcher on the way out" "${probe_text}" \
	'say "launcher ${launcher_pid} killed'
# SIGCONT BEFORE the kill. The launcher is SIGSTOPped for the run, and a
# stopped process never runs its SIGTERM handler: send the TERM first and the
# only thing that ever ends it is the SIGKILL, with no chance to save.
# shellcheck disable=SC2016  # matching literal script text, not expanding it
cont_line="$(grep -n 'kill -CONT "${launcher_pid}"' "${probe}" | head -1 | cut -d: -f1)"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
term_line="$(grep -n '^		kill "${launcher_pid}" 2>/dev/null$' "${probe}" | head -1 | cut -d: -f1)"
if [ -n "${cont_line}" ] && [ -n "${term_line}" ] && [ "${cont_line}" -lt "${term_line}" ]; then
	pass "the probe SIGCONTs the launcher before it signals it to exit"
else
	fail "the probe does not SIGCONT the stopped launcher before killing it (CONT at line '${cont_line}', TERM at '${term_line}'): a stopped process never runs its handler"
fi
# And it waits for inittab to bring one back, rather than assuming.
assert_contains "the probe waits for the respawned launcher" "${probe_text}" \
	"pidof libra2-launcher2"
assert_contains "and says so loudly if inittab does not bring one back" \
	"${probe_text}" "THE LAUNCHER DID NOT COME BACK"
# The check that makes the whole thing honest: the driver's own release line,
# read back from dmesg, rather than a hope.
assert_contains "the probe checks the latch actually released" "${probe_text}" \
	"THE MXCFB LATCH IS STILL HELD"
# Two readers on one panel is a different measurement, not a slower one, and
# the launcher SIGSTOP does not touch an app the launcher already started.
assert_contains "the probe refuses to run with a reader already up" \
	"${probe_text}" "a reader is ALREADY running"
# The standing rule from round 7d, restated as an assertion because this
# round touched the cleanup path: the probe drives page keys and nothing
# else, and must never gain a leg that can power the device off.
#
# Comments stripped first, and for a reason worth naming: the probe's header
# explains at length that KOReader's exit code 88 runs "poweroff -f" and that
# no leg may reach it. Asserting over the raw text would fail on the very
# comment that states the rule.
probe_code="$(sed 's/#.*//' "${probe}")"
assert_not_contains "the probe still cannot power the device off" \
	"${probe_code}" "poweroff"

heading "the round 4 external-WB entry builder, proven on the bench"

# The 0005 patch's CPU entry builder packs the vendor's external16
# working-buffer entry: CP [3:0], NP [7:4] (from the update byte's HIGH
# nibble), PTS [9:8] = 0, LUT [15:10], the round-4 architecture study's
# format, pinned from pxp_dma_v3.c's WFA_ARRAY masks and the WB_FIELD PORs.
# No ARM cross-compiler lives on this bench, so the whole-kernel compile is
# the next Mac build's business, but the pure entry arithmetic is fenced
# between EXTWB-ENTRY-BEGIN/END markers in the patch precisely so it can be
# extracted, compiled NATIVELY and run against known vectors here: the same
# parser-style proof the waveform tooling gets, on the shipped patch text
# itself rather than a copy that could drift.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to run the entry-builder self-test"
else
	extwb_dir="$(mktemp -d)"
	sed -n '/EXTWB-ENTRY-BEGIN/,/EXTWB-ENTRY-END/p' \
		"${REPO}/mainline/patches/${patch4}" |
		sed -e '1d' -e '$d' -e 's/^+//' >"${extwb_dir}/entry.c"
	cat >"${extwb_dir}/main.c" <<'EOF'
#include <stdio.h>
typedef unsigned short u16;
typedef unsigned char u8;
typedef unsigned int u32;
#include "entry.c"
static int check(const char *what, u16 got, u16 want)
{
	if (got != want) {
		printf("FAIL %s: got 0x%04x want 0x%04x\n", what, got, want);
		return 1;
	}
	return 0;
}
int main(void)
{
	int bad = 0;
	u16 e;
	u32 cp, np;

	/* the vendor idle entry promotes to CP=white; black target, LUT 1 */
	bad += check("idle->black lut1", epdc_extwb_entry(0x00F0, 0x00, 1),
		     0x040F);
	/* full (CP, NP) grid: promote + pack, LUT 5 */
	for (cp = 0; cp < 16; cp++) {
		for (np = 0; np < 16; np++) {
			u16 old = (u16)(cp << 4); /* old entry: NP=cp */
			u8 upd = (u8)(np << 4);   /* Y4 in the HIGH nibble */

			e = epdc_extwb_entry(old, upd, 5);
			bad += check("grid cp", e & 0xf, (u16)cp);
			bad += check("grid np", (e >> 4) & 0xf, (u16)np);
			bad += check("grid pts", (e >> 8) & 0x3, 0);
			bad += check("grid lut", (e >> 10) & 0x3f, 5);
		}
	}
	/* the update byte's LOW nibble must be ignored (Y4 rides high) */
	bad += check("low nibble ignored",
		     epdc_extwb_entry(0x00F0, 0x8F, 2),
		     epdc_extwb_entry(0x00F0, 0x80, 2));
	/* LUT numbers are 6 bits, no spill into the flags */
	bad += check("lut 63", (u16)(epdc_extwb_entry(0, 0, 63) >> 10), 63);
	if (bad)
		return 1;
	printf("all vectors ok\n");
	return 0;
}
EOF
	if cc -o "${extwb_dir}/selftest" "${extwb_dir}/main.c" 2>"${extwb_dir}/cc.err"; then
		if "${extwb_dir}/selftest" >/dev/null; then
			pass "the patch's entry builder packs CP/NP/PTS/LUT per the studied format (256-cell grid + edge vectors)"
		else
			fail "the patch's entry builder mispacks: $("${extwb_dir}/selftest" | head -1)"
		fi
	else
		fail "the extracted entry-builder function does not compile: $(head -1 "${extwb_dir}/cc.err")"
	fi
	rm -rf "${extwb_dir}"
fi

heading "the round 6a-2 fast promote walk, proven equal to the shipped one"

# 0011 replaces the walk that has been driving this panel since round 4.
# The ONLY thing that makes that safe is a proof that the new walk is
# indistinguishable from the old one, not "close", identical: same
# working-buffer bytes, same claimed count, same colliding-LUT mask, same
# collision extent. Both walks are fenced between EXTWB-ROW markers in
# the patch text precisely so both can be extracted, compiled natively
# side by side, and run against each other here.
#
# The extraction is anchored to '^+' so it takes the patch's ADDED lines
# and cannot pick up prose from the header that happens to name a marker.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to run the promote-walk equality test"
elif [ ! -f "${REPO}/mainline/patches/${patch11}" ]; then
	skip "no 0011 patch to extract the promote walks from"
else
	row_dir="$(mktemp -d)"
	sed -n '/EXTWB-ENTRY-BEGIN/,/EXTWB-ENTRY-END/p' \
		"${REPO}/mainline/patches/${patch4}" |
		sed -e '1d' -e '$d' -e 's/^+//' >"${row_dir}/entry.c"
	sed -n '/^+.*EXTWB-ROW-BEGIN/,/^+.*EXTWB-ROW-END/p' \
		"${REPO}/mainline/patches/${patch11}" |
		sed -e '1d' -e '$d' -e 's/^+//' >"${row_dir}/row.c"
	cat >"${row_dir}/main.c" <<'EOF'
#include <stdio.h>
#include <string.h>
typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;
typedef unsigned long long u64;
#include "entry.c"
#include "row.c"

#define W 64

static unsigned long long rnd_state = 0x12345678ULL;
static unsigned int rnd(void)
{
	rnd_state = rnd_state * 6364136223846793005ULL + 1442695040888963407ULL;
	return (unsigned int)(rnd_state >> 33);
}

int main(void)
{
	/* static: 4-byte aligned, and the fast walk reads whole words */
	static u16 wb_a[W], wb_b[W], wb0[W];
	static u8 upd[W];
	unsigned int iter;

	for (iter = 0; iter < 200000; iter++) {
		struct extwb_row_stats sa, sb;
		u64 active_luts;
		u32 x1, x2, lut_num;
		int partial, i;

		for (i = 0; i < W; i++) {
			wb0[i] = (u16)(rnd() & 0xffff);
			upd[i] = (u8)(rnd() & 0xff);
		}

		/* every alignment of both ends, including the empty row */
		x1 = rnd() % W;
		x2 = x1 + (rnd() % (W - x1 + 1));
		lut_num = rnd() % 64;
		partial = rnd() & 1;

		switch (rnd() % 4) {
		case 0: active_luts = 0; break;
		case 1: active_luts = 1ULL << (rnd() % 64); break;
		case 2: active_luts = ((u64)rnd() << 32) | rnd(); break;
		default: active_luts = (1ULL << (rnd() % 64)) |
					(1ULL << (rnd() % 64)); break;
		}
		active_luts &= ~1ULL;	/* LUT 0 reserved, as the caller does */

		memcpy(wb_a, wb0, sizeof(wb0));
		memcpy(wb_b, wb0, sizeof(wb0));

		sa.claimed = 0; sa.coll_luts = 0;
		sa.coll_x1 = EXTWB_ROW_NO_COLL; sa.coll_x2 = 0;
		sb = sa;

		epdc_extwb_row_v1(wb_a, upd, x1, x2, lut_num, partial,
				  active_luts, &sa);
		epdc_extwb_row(wb_b, upd, x1, x2, lut_num, partial,
			       active_luts, &sb);

		if (memcmp(wb_a, wb_b, sizeof(wb_a))) {
			printf("buffers differ at iter=%u x1=%u x2=%u lut=%u partial=%d\n",
			       iter, x1, x2, lut_num, partial);
			return 1;
		}
		if (sa.claimed != sb.claimed) {
			printf("claimed differs at iter=%u: %d vs %d\n",
			       iter, sa.claimed, sb.claimed);
			return 1;
		}
		if (sa.coll_luts != sb.coll_luts) {
			printf("coll_luts differs at iter=%u: %llx vs %llx\n",
			       iter, sa.coll_luts, sb.coll_luts);
			return 1;
		}
		if (sa.coll_x1 != sb.coll_x1 || sa.coll_x2 != sb.coll_x2) {
			printf("collision extent differs at iter=%u: [%u,%u) vs [%u,%u)\n",
			       iter, sa.coll_x1, sa.coll_x2,
			       sb.coll_x1, sb.coll_x2);
			return 1;
		}
	}

	printf("the two walks agree on every randomised row\n");
	return 0;
}
EOF
	if cc -O2 -o "${row_dir}/rowtest" "${row_dir}/main.c" 2>"${row_dir}/cc.err"; then
		row_out="$("${row_dir}/rowtest" 2>&1)" && row_rc=0 || row_rc=1
		if [ "${row_rc}" -eq 0 ]; then
			pass "the fast promote walk matches the round-4 walk over 200,000 randomised rows (buffer, claimed count, collision mask, collision extent)"
		else
			fail "the fast promote walk DIVERGES from the round-4 walk: ${row_out}"
		fi
	else
		fail "the extracted promote walks do not compile: $(head -1 "${row_dir}/cc.err")"
	fi
	rm -rf "${row_dir}"
fi

heading "round 7k: the empty build is not submitted, and the EPDC gets the claimed box"

# 0022 is claimed by the round 7k brief and it changes what the panel is asked
# to do, so it is a rendering patch and the round 3c contract applies to it.
# Two changes, both on the external working-buffer submit path:
#
#   1. a build that claimed no pixels and collided with nothing is not
#      submitted at all. The trace priced those at about 344 ms of panel time
#      each, driving nothing, several times per five keystrokes.
#   2. the rect programmed into EPDC_UPD_CORD/EPDC_UPD_SIZE is the bounding
#      box of the pixels the build claimed, aligned outward, and patch 0013's
#      AUTO rule is asked again over that box's histogram.
patch22="0022-drm-mxc-epdc-skip-empty-builds-and-submit-the-claimed-box.patch"
assert_file "the round 7k empty-build patch exists" "${REPO}/mainline/patches/${patch22}"
assert_contains "and the series applies it" "${series_active}" "${patch22}"
p22_text="$(cat "${REPO}/mainline/patches/${patch22}")"

# The gate is BOTH conditions. Dropping an update that claimed nothing because
# every pixel collided would lose the pixels the collision machinery exists to
# redraw: that one has to reach the collision list, and the only route it has
# there is a real submission and its working-buffer completion.
assert_contains "0022 drops an empty build only when it collided with nothing" \
	"${p22_text}" "if (build.claimed == 0 && priv->extwb_colliding_luts == 0) {"

# Nothing may be left waiting on an update that never reaches the hardware.
# Each of these is one waiter the drop path has to satisfy by hand, because no
# interrupt is coming to satisfy it later.
for handback in \
	"epdc_working_buf_intr(priv, false)" \
	"epdc_lut_complete_intr(priv, lut_num, false)" \
	"priv->cur_update = NULL" \
	"list_add_tail(&upd_data_list->list, &priv->upd_buf_free_list)" \
	"complete(&priv->updates_done)" \
	"queue_work(priv->epdc_submit_workqueue"; do
	if grep -qF -- "+	${handback}" "${REPO}/mainline/patches/${patch22}" ||
		grep -qF -- "+		${handback}" "${REPO}/mainline/patches/${patch22}" ||
		grep -qF -- "+			${handback}" "${REPO}/mainline/patches/${patch22}"; then
		pass "0022's drop path hands back ${handback}"
	else
		fail "0022's drop path never does ${handback}: something upstream waits forever on an update that was never submitted"
	fi
done

# The two new trace lines are their own lines. The 0010 instrument contract
# says the five stage lines stay byte-identical, which is why 0013 gave its
# histogram a line of its own and why these get one each.
assert_contains "0022 traces the skip on its own line" "${p22_text}" \
	"epdc-trace: skip t=%llu lut=%u claimed=0"
assert_contains "0022 traces the claimed box on its own line" "${p22_text}" \
	"epdc-trace: box t=%llu lut=%u rect=%d,%d %dx%d levels=0x%04x"
if grep -qE -- '^\+.*"epdc-trace: (damage|build-start|build-end|submit|drive-complete) [^"]*(box|skip|claimed=0)' \
	"${REPO}/mainline/patches/${patch22}"; then
	fail "0022 changed one of the five 0010 stage lines: the instrument contract says they stay byte-identical"
else
	pass "0022 leaves the five 0010 stage lines byte-identical"
fi

# And it must not have brought patch 0017 back in through the side door. The
# box here is gathered from the pixels the promote walk CLAIMS, which it was
# walking anyway; 0017's box came from a compare against the destination,
# which is the 95 ms that got it reverted. ADDED lines only: the patch header
# names each of these in the paragraph explaining that it does not do them.
for gone in "changed_region" "changed_rect" "epdc_from_rgb_tracked" "EPDC_Y4_WHITE"; do
	if grep -q -- "^+.*${gone}" "${REPO}/mainline/patches/${patch22}"; then
		fail "0022 reintroduces ${gone}: that is patch 0017, reverted in round 7d-2 (DEVIATIONS 271)"
	else
		pass "0022 does not reintroduce ${gone}"
	fi
done
# The conversion pass must not have grown a compare either. 0022 touches the
# build, not the conversion, and the CONV-WALK region is 0018's.
if grep -qE -- "^\+.*(dst\[x\]|\*wp)[[:space:]]*!=" "${REPO}/mainline/patches/${patch22}"; then
	fail "0022 puts a destination compare back into the conversion: that read is what cost 95 ms a page turn"
else
	pass "0022 adds no destination compare to the conversion pass"
fi

# The AUTO rule is asked a second time, not moved. force_wv_mode and auto_du
# keep the standing they have in the conversion path, or the operator's pin
# stops being an instrument.
assert_contains "0022 stands down for the force_wv_mode pin" "${p22_text}" \
	"force_wv_mode >= 0 || !epdc_levels_bichrome(levels)"
assert_contains "0022 stands down for auto_du=0" "${p22_text}" \
	"waveform_mode != WAVEFORM_MODE_AUTO || !auto_du"

heading "the round 7k claimed box, proven on the bench"

# The box decides what the EPDC is told to process, so the one thing that
# must never be true is a claimed pixel outside it: those pixels carry this
# update's LUT and would be handed to the panel unscanned. The arithmetic is
# fenced between EXTWB-BOX markers and is free of kernel headers precisely so
# it can be lifted out of the shipped patch text, compiled natively and run
# against synthetic claim maps here, the way 0005's entry builder and 0018's
# conversion walks already are.
#
# The extraction survives a diff rather than assuming a solid block of added
# lines: drop the two marker lines, drop the hunk headers, drop everything the
# patch REMOVES, strip the leading '+' or ' ' from what is left.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to run the claimed-box self-test"
elif [ ! -f "${REPO}/mainline/patches/${patch22}" ]; then
	skip "no 0022 patch to extract the box arithmetic from"
else
	box_dir="$(mktemp -d)"
	sed -n '/^[+ ]\/\* EXTWB-BOX-BEGIN/,/^[+ ]\/\* EXTWB-BOX-END/p' \
		"${REPO}/mainline/patches/${patch22}" |
		sed -e '1d' -e '$d' -e '/^-/d' -e '/^@@/d' -e 's/^[+ ]//' \
			>"${box_dir}/box.c"
	cat >"${box_dir}/main.c" <<'EOF'
#include <stdio.h>
#include <string.h>
typedef unsigned int u32;

#include "box.c"

#define W 64
#define H 24

static int bad;

static void check(const char *what, int ok)
{
	if (!ok) {
		printf("FAIL %s\n", what);
		bad++;
	}
}

/* fold a whole claim map, one row span at a time, the way the build does */
static int fold(const unsigned char map[H][W], u32 cx1, u32 cx2,
		u32 cy1, u32 cy2, struct extwb_box *out)
{
	struct extwb_box b;
	u32 x, y;

	extwb_box_reset(&b);
	for (y = cy1; y < cy2; y++) {
		u32 rx1 = EXTWB_BOX_NONE, rx2 = 0;

		for (x = cx1; x < cx2; x++) {
			if (!map[y][x])
				continue;
			if (x < rx1)
				rx1 = x;
			if (x + 1 > rx2)
				rx2 = x + 1;
		}
		extwb_box_add(&b, y, rx1, rx2);
	}
	return extwb_box_align(&b, cx1, cx2, out);
}

static unsigned long long rnd_state = 0x2718281828459045ULL;
static unsigned int rnd(void)
{
	rnd_state = rnd_state * 6364136223846793005ULL + 1442695040888963407ULL;
	return (unsigned int)(rnd_state >> 33);
}

int main(void)
{
	static unsigned char map[H][W];
	struct extwb_box out;
	unsigned int iter;
	u32 x, y;

	/* 1. nothing claimed: no box, and the caller is told so */
	memset(map, 0, sizeof(map));
	out.x1 = out.y1 = out.x2 = out.y2 = 0xdeadbeef;
	check("empty claim map reports no box", fold(map, 0, W, 0, H, &out) == 0);
	check("and leaves the caller's box untouched", out.x1 == 0xdeadbeef);

	/* 2. one pixel mid-rect: grown out to the group, both sides */
	memset(map, 0, sizeof(map));
	map[7][13] = 1;
	check("single pixel reports a box", fold(map, 0, W, 0, H, &out) == 1);
	check("single pixel x1 aligns down to 8", out.x1 == 8);
	check("single pixel x2 aligns up to 16", out.x2 == 16);
	check("single pixel y1 is exact", out.y1 == 7);
	check("single pixel y2 is exact", out.y2 == 8);

	/* 3. one pixel exactly on a group boundary */
	memset(map, 0, sizeof(map));
	map[0][16] = 1;
	fold(map, 0, W, 0, H, &out);
	check("aligned single pixel keeps x1", out.x1 == 16);
	check("aligned single pixel grows x2 to the group end", out.x2 == 24);

	/* 4. the far corners of the rect */
	memset(map, 0, sizeof(map));
	map[0][0] = 1;
	map[H - 1][W - 1] = 1;
	fold(map, 0, W, 0, H, &out);
	check("corner to corner spans x", out.x1 == 0 && out.x2 == W);
	check("corner to corner spans y", out.y1 == 0 && out.y2 == H);

	/* 5. an origin that is not a multiple of the group: the clamp wins,
	 *    and the box never starts left of the rect the client asked for */
	memset(map, 0, sizeof(map));
	map[3][5] = 1;
	fold(map, 5, 61, 0, H, &out);
	check("x1 clamps to an unaligned rect origin", out.x1 == 5);
	memset(map, 0, sizeof(map));
	map[3][60] = 1;
	fold(map, 5, 61, 0, H, &out);
	check("x2 clamps to an unaligned rect end", out.x2 == 61);

	/* 6. one row in the middle: y is exact, never grown */
	memset(map, 0, sizeof(map));
	for (x = 20; x < 30; x++)
		map[11][x] = 1;
	fold(map, 0, W, 0, H, &out);
	check("one row gives one row", out.y1 == 11 && out.y2 == 12);
	check("one row aligns x1 down", out.x1 == 16);
	check("one row aligns x2 up", out.x2 == 32);

	/* 7. randomised maps, sparse to dense, over random rects. Three
	 *    invariants on every one: the box holds every claimed pixel, the
	 *    box stays inside the rect, and the box is aligned unless the
	 *    rect itself stopped it. */
	for (iter = 0; iter < 200000; iter++) {
		u32 cx1, cx2, cy1, cy2, density;
		int any = 0, got;

		cx1 = rnd() % W;
		cx2 = cx1 + (rnd() % (W - cx1 + 1));
		cy1 = rnd() % H;
		cy2 = cy1 + (rnd() % (H - cy1 + 1));
		density = 1 + (rnd() % 64);

		memset(map, 0, sizeof(map));
		for (y = cy1; y < cy2; y++)
			for (x = cx1; x < cx2; x++)
				if ((rnd() % 64) < density) {
					map[y][x] = 1;
					any = 1;
				}

		out.x1 = out.y1 = out.x2 = out.y2 = 0xdeadbeef;
		got = fold(map, cx1, cx2, cy1, cy2, &out);

		if (got != any) {
			printf("iter %u: claimed=%d but box reported %d\n",
			       iter, any, got);
			return 1;
		}
		if (!any)
			continue;

		for (y = cy1; y < cy2; y++)
			for (x = cx1; x < cx2; x++)
				if (map[y][x] &&
				    (x < out.x1 || x >= out.x2 ||
				     y < out.y1 || y >= out.y2)) {
					printf("iter %u: claimed pixel %u,%u outside box %u,%u-%u,%u\n",
					       iter, x, y, out.x1, out.y1,
					       out.x2, out.y2);
					return 1;
				}

		if (out.x1 < cx1 || out.x2 > cx2 ||
		    out.y1 < cy1 || out.y2 > cy2) {
			printf("iter %u: box %u,%u-%u,%u escapes rect %u,%u-%u,%u\n",
			       iter, out.x1, out.y1, out.x2, out.y2,
			       cx1, cy1, cx2, cy2);
			return 1;
		}
		if ((out.x1 % EXTWB_BOX_ALIGN) && out.x1 != cx1) {
			printf("iter %u: x1=%u is neither aligned nor the rect origin %u\n",
			       iter, out.x1, cx1);
			return 1;
		}
		if ((out.x2 % EXTWB_BOX_ALIGN) && out.x2 != cx2) {
			printf("iter %u: x2=%u is neither aligned nor the rect end %u\n",
			       iter, out.x2, cx2);
			return 1;
		}
	}

	if (bad)
		return 1;
	printf("every claimed pixel is inside the box and the box is inside the rect\n");
	return 0;
}
EOF
	if cc -O2 -o "${box_dir}/boxtest" "${box_dir}/main.c" 2>"${box_dir}/cc.err"; then
		box_out="$("${box_dir}/boxtest" 2>&1)" && box_rc=0 || box_rc=1
		if [ "${box_rc}" -eq 0 ]; then
			pass "the claimed box holds every claimed pixel over 17 named vectors and 200,000 randomised claim maps (empty, single pixel, both edges, every alignment, unaligned origins)"
		else
			fail "the claimed-box arithmetic is wrong: ${box_out}"
		fi
	else
		fail "the extracted box arithmetic does not compile: $(head -1 "${box_dir}/cc.err")"
	fi
	rm -rf "${box_dir}"
fi

heading "the promote walks, re-proven equal over what round 7k added to them"

# 0022 reaches inside the walk that has driven every pixel this panel has
# shown since round 4, to record which columns it claimed and which Y4 levels
# those pixels head to. The 0011 block above proves 0011's own text, which is
# now superseded, so the shipped pair is re-proven here out of 0022: same
# buffer, same claimed count, same colliding LUTs and collision extent, and
# now the same claimed extent and the same levels mask.
#
# Agreement is not enough on its own - both walks could be wrong the same way
# - so the claimed extent and the levels mask are also checked against an
# independent per-column reconstruction of what the promote rule claims.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to run the round 7k promote-walk equality test"
elif [ ! -f "${REPO}/mainline/patches/${patch22}" ]; then
	skip "no 0022 patch to extract the promote walks from"
else
	claim_dir="$(mktemp -d)"
	sed -n '/EXTWB-ENTRY-BEGIN/,/EXTWB-ENTRY-END/p' \
		"${REPO}/mainline/patches/${patch4}" |
		sed -e '1d' -e '$d' -e 's/^+//' >"${claim_dir}/entry.c"
	sed -n '/^[+ ]\/\* EXTWB-ROW-BEGIN/,/^[+ ]\/\* EXTWB-ROW-END/p' \
		"${REPO}/mainline/patches/${patch22}" |
		sed -e '1d' -e '$d' -e '/^-/d' -e '/^@@/d' -e 's/^[+ ]//' \
			>"${claim_dir}/row.c"
	cat >"${claim_dir}/main.c" <<'EOF'
#include <stdio.h>
#include <string.h>
typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;
typedef unsigned long long u64;
#include "entry.c"
#include "row.c"

#define W 64

static unsigned long long rnd_state = 0x12345678ULL;
static unsigned int rnd(void)
{
	rnd_state = rnd_state * 6364136223846793005ULL + 1442695040888963407ULL;
	return (unsigned int)(rnd_state >> 33);
}

int main(void)
{
	/* static: 4-byte aligned, and the fast walk reads whole words */
	static u16 wb_a[W], wb_b[W], wb0[W];
	static u8 upd[W];
	unsigned int iter;

	for (iter = 0; iter < 200000; iter++) {
		struct extwb_row_stats sa, sb;
		u64 active_luts;
		u32 x1, x2, lut_num, x;
		int partial, i;

		for (i = 0; i < W; i++) {
			wb0[i] = (u16)(rnd() & 0xffff);
			upd[i] = (u8)(rnd() & 0xff);
		}

		/* every alignment of both ends, including the empty row */
		x1 = rnd() % W;
		x2 = x1 + (rnd() % (W - x1 + 1));
		lut_num = rnd() % 64;
		partial = rnd() & 1;

		switch (rnd() % 4) {
		case 0: active_luts = 0; break;
		case 1: active_luts = 1ULL << (rnd() % 64); break;
		case 2: active_luts = ((u64)rnd() << 32) | rnd(); break;
		default: active_luts = (1ULL << (rnd() % 64)) |
					(1ULL << (rnd() % 64)); break;
		}
		active_luts &= ~1ULL;	/* LUT 0 reserved, as the caller does */

		memcpy(wb_a, wb0, sizeof(wb0));
		memcpy(wb_b, wb0, sizeof(wb0));

		sa.claimed = 0; sa.coll_luts = 0;
		sa.coll_x1 = EXTWB_ROW_NO_COLL; sa.coll_x2 = 0;
		sa.claim_x1 = EXTWB_ROW_NO_CLAIM; sa.claim_x2 = 0;
		sa.levels = 0;
		sb = sa;

		epdc_extwb_row_v1(wb_a, upd, x1, x2, lut_num, partial,
				  active_luts, &sa);
		epdc_extwb_row(wb_b, upd, x1, x2, lut_num, partial,
			       active_luts, &sb);

		if (memcmp(wb_a, wb_b, sizeof(wb_a))) {
			printf("buffers differ at iter=%u\n", iter);
			return 1;
		}
		if (sa.claimed != sb.claimed) {
			printf("claimed differs at iter=%u: %d vs %d\n",
			       iter, sa.claimed, sb.claimed);
			return 1;
		}
		if (sa.coll_luts != sb.coll_luts ||
		    sa.coll_x1 != sb.coll_x1 || sa.coll_x2 != sb.coll_x2) {
			printf("collision report differs at iter=%u\n", iter);
			return 1;
		}
		if (sa.claim_x1 != sb.claim_x1 || sa.claim_x2 != sb.claim_x2) {
			printf("claim extent differs at iter=%u: [%u,%u) vs [%u,%u)\n",
			       iter, sa.claim_x1, sa.claim_x2,
			       sb.claim_x1, sb.claim_x2);
			return 1;
		}
		if (sa.levels != sb.levels) {
			printf("levels mask differs at iter=%u: 0x%04x vs 0x%04x\n",
			       iter, sa.levels, sb.levels);
			return 1;
		}

		if (sa.claimed == 0) {
			if (sa.claim_x2 > sa.claim_x1) {
				printf("no claims but a non-empty extent at iter=%u\n",
				       iter);
				return 1;
			}
			if (sa.levels != 0) {
				printf("no claims but a non-empty levels mask at iter=%u\n",
				       iter);
				return 1;
			}
			continue;
		}

		if (sa.claim_x1 < x1 || sa.claim_x2 > x2) {
			printf("claim extent escapes the row at iter=%u\n", iter);
			return 1;
		}

		/* the independent reconstruction: a column is claimed when it
		 * did not collide and the promote rule did not decline it */
		for (x = x1; x < x2; x++) {
			u32 old_lut = (wb0[x] >> 10) & 0x3f;
			int collided = (active_luts >> old_lut) & 1;
			int declined = partial &&
				(((wb0[x] >> 4) & 0xf) == ((upd[x] >> 4) & 0xf));
			int claimed = !collided && !declined;

			if (claimed && (x < sa.claim_x1 || x >= sa.claim_x2)) {
				printf("claimed column %u outside extent [%u,%u) at iter=%u\n",
				       x, sa.claim_x1, sa.claim_x2, iter);
				return 1;
			}
			if (!claimed && sa.claim_x1 == x && sa.claim_x2 == x + 1) {
				printf("unclaimed column %u is the whole extent at iter=%u\n",
				       x, iter);
				return 1;
			}
			if (claimed && !(sa.levels & (1u << (upd[x] >> 4)))) {
				printf("claimed level %u missing from mask at iter=%u\n",
				       upd[x] >> 4, iter);
				return 1;
			}
		}
	}

	printf("the two walks agree on buffer, claims, collisions, claimed extent and levels\n");
	return 0;
}
EOF
	if cc -O2 -o "${claim_dir}/claimtest" "${claim_dir}/main.c" 2>"${claim_dir}/cc.err"; then
		claim_out="$("${claim_dir}/claimtest" 2>&1)" && claim_rc=0 || claim_rc=1
		if [ "${claim_rc}" -eq 0 ]; then
			pass "the shipped promote walks agree over 200,000 randomised rows, claimed extent and levels mask included, and both match an independent reconstruction of the promote rule"
		else
			fail "the round 7k promote walks DIVERGE: ${claim_out}"
		fi
	else
		fail "the extracted round 7k promote walks do not compile: $(head -1 "${claim_dir}/cc.err")"
	fi
	rm -rf "${claim_dir}"
fi

heading "round 7m: an AUTO partial resolves to GL16, and a FULL one still does not"

# 0024 is display parity phase 1. It changes the waveform the panel is asked
# for, so it is a rendering patch and the round 3c contract applies to it.
#
# The rule it implements is the vendor's own last rung: resolve AUTO from the
# content, and when the content is not two-level answer GL16 for a PARTIAL
# and GC16 for a FULL (mxc_epdc_v2_fb.c:3889-3935). Everything asserted here
# is about the three ways that could go wrong: answering GL16 for a FULL,
# resolving too early and switching round 7k off, or inventing a second gate
# for a mode that already has one.
patch24="0024-drm-mxc-epdc-auto-partials-are-gl16.patch"
assert_file "the round 7m AUTO-partial patch exists" "${REPO}/mainline/patches/${patch24}"
assert_contains "and the series applies it" "${series_active}" "${patch24}"
p24_text="$(cat "${REPO}/mainline/patches/${patch24}" 2>/dev/null || true)"

# The arm itself. Both halves of the condition matter: PARTIAL, because a FULL
# update is the flashing refresh and GL16 would leave its scrub half done, and
# the gate, because mode 3 is still unphotographed through the external
# working buffer.
assert_contains "0024 answers GL16 only for a PARTIAL update, and only behind the gate" \
	"${p24_text}" "if (update_mode == UPDATE_MODE_PARTIAL && mxcfb_gl16) {"
assert_contains "0024 returns the register mode from the table, not a literal 3" \
	"${p24_text}" "return priv->wv_modes.mode_gl16;"
assert_contains "0024 keeps GC16 as the answer for everything else" \
	"${p24_text}" "return priv->wv_modes.mode_gc16;"

# THE GATE IS 0016'S. A second knob would let mode 3 be off for client REAGL
# requests and on for AUTO partials at the same time, and the photograph leg
# both are waiting for would then be evidence about neither.
if grep -qE -- '^\+.*module_param(_cb|_string)?\(' "${REPO}/mainline/patches/${patch24}"; then
	fail "0024 adds a module parameter: mode 3 already has a gate (mxcfb_gl16, patch 0016) and two gates make the photograph leg meaningless"
else
	pass "0024 adds no second gate: it reuses patch 0016's mxcfb_gl16"
fi

# WHERE THE ARM SITS. Resolving in epdc_send_update, which is what the parity
# report proposed, would take AUTO away before the working-buffer build ran,
# and patch 0022's second question only fires while the update still says
# AUTO. So the resolution has to stay at the end of the chain.
if grep -qE -- '^\+.*waveform_mode = .*mode_gl16' "${REPO}/mainline/patches/${patch24}" &&
	! grep -q -- "^+.*epdc_auto_register_mode" "${REPO}/mainline/patches/${patch24}"; then
	fail "0024 assigns GL16 inline: the resolution must stay behind epdc_auto_register_mode at the end of the AUTO chain, or patch 0022's claimed-box question never sees an AUTO update again"
else
	pass "0024 resolves through epdc_auto_register_mode at the end of the AUTO chain"
fi
assert_contains "0024 still calls the resolver from the submit path" \
	"${p24_text}" "waveform_mode = epdc_auto_register_mode(priv, update_mode);"

# 0013's DU arm and 0022's second question both run BEFORE this and both must
# survive it. Neither may be touched by this patch.
for untouched in "epdc_levels_bichrome" "epdc_extwb_auto_waveform"; do
	if grep -qE -- "^[-+].*${untouched}\(" "${REPO}/mainline/patches/${patch24}"; then
		fail "0024 touches ${untouched}: the AUTO chain's earlier questions are 0013's and 0022's and this patch only adds the last rung"
	else
		pass "0024 leaves ${untouched} alone"
	fi
done

# The instrument contract. The submit line already carries wv, so the change
# is visible with no new line at all, and the five stage lines stay as they
# are.
if grep -qE -- '^\+.*"epdc-trace:' "${REPO}/mainline/patches/${patch24}"; then
	fail "0024 adds a trace line: the submit line already carries wv, and the 0010 instrument contract keeps the five stage lines byte-identical"
else
	pass "0024 adds no trace line (the submit line's wv already says which mode was chosen)"
fi

# It is one arm on the submit path and nothing else: no conversion change, no
# build change, no new walk over pixels.
if grep -qE -- '^\+.*(epdc_from_rgb|extwb_promote|epdc_extwb_row|epdc_extwb_build)' \
	"${REPO}/mainline/patches/${patch24}"; then
	fail "0024 reaches into the conversion or the working-buffer build: it is a waveform choice and nothing else"
else
	pass "0024 touches neither the conversion nor the build"
fi

# One file. The DTS, the ioctl surface and the hardware layer are not in it.
p24_files="$(grep -c '^+++ ' "${REPO}/mainline/patches/${patch24}" 2>/dev/null || echo 0)"
if [ "${p24_files}" = "1" ]; then
	pass "0024 changes exactly one file"
else
	fail "0024 changes ${p24_files} files: display parity phase 1 is one arm in epdc_update.c"
fi

heading "round 7m: the panel rails are held for 20 ms, and the number is one number"

# 0025 is display parity phase 2. It is power sequencing, not rendering: no
# waveform, no register and no pixel differs, so no photograph leg and the
# round 3c guard passes on. What it must get right is the number, its scope,
# and the fact that there is exactly one of it.
patch25="0025-drm-mxc-epdc-pwrdown-delay-holds-the-rails.patch"
assert_file "the round 7m rail-hold patch exists" "${REPO}/mainline/patches/${patch25}"
assert_contains "and the series applies it" "${series_active}" "${patch25}"
p25_text="$(cat "${REPO}/mainline/patches/${patch25}" 2>/dev/null || true)"

# THE VENDOR'S NUMBER, not a rounder one. mxc_epdc_v2_fb.c:8927 is
# "fb_data->pwrdown_delay = 20;" with the zero it replaced commented out
# above it.
assert_contains "0025 defaults to the vendor's 20 ms" "${p25_text}" \
	"static int pwrdown_delay_ms = 20;"
assert_contains "and exposes it at 0644 so it can be swept live" "${p25_text}" \
	"module_param(pwrdown_delay_ms, int, 0644);"

# ONE NUMBER. The struct field has to go, or the driver has two places
# holding the delay and the vendor ioctl writes the one the scheduler does
# not read.
if grep -q -- "^-	int pwrdown_delay;" "${REPO}/mainline/patches/${patch25}"; then
	pass "0025 removes the struct field, leaving one place that holds the delay"
else
	fail "0025 leaves priv->pwrdown_delay in the struct: two places holding one number is how the dead one gets read"
fi
if grep -qE -- "^\+.*priv->pwrdown_delay" "${REPO}/mainline/patches/${patch25}"; then
	fail "0025 still writes or reads priv->pwrdown_delay somewhere it added"
else
	pass "0025 adds no new reader of the removed field"
fi

# THE VENDOR IOCTL STILL OWNS IT. A client that sets the delay must get what
# it asked for, and must read the same number back.
assert_contains "MXCFB_SET_PWRDOWN_DELAY writes the same variable" "${p25_text}" \
	"mxc_epdc_set_pwrdown_delay((int)val);"
assert_contains "MXCFB_GET_PWRDOWN_DELAY reads the same variable" "${p25_text}" \
	"val = (u32)mxc_epdc_pwrdown_delay();"

# ONE READ PER SCHEDULING DECISION. The delay is tested against
# FB_POWERDOWN_DISABLE and then handed to msecs_to_jiffies; if those are two
# separate reads, a sweep can change the value between them and the driver
# schedules something it never tested.
assert_contains "the scheduler takes one local copy of the delay" "${p25_text}" \
	"int delay = mxc_epdc_pwrdown_delay();"
assert_contains "and tests that local against FB_POWERDOWN_DISABLE" "${p25_text}" \
	"if (delay == FB_POWERDOWN_DISABLE)"
assert_contains "and schedules that same local" "${p25_text}" \
	"schedule_delayed_work(&priv->epdc_done_work, msecs_to_jiffies(delay));"

# ALL THREE SITES. The power-down is scheduled from the working-buffer
# completion, the LUT completion and patch 0022's empty-build drop. A site
# left behind would keep the old copied block and read a field that no longer
# exists, so this is a compile error rather than a silent one -- but the count
# is asserted anyway, because the point of the helper is that there is one of
# it.
sched_sites="$(grep -c -- "^+.*epdc_schedule_powerdown(priv);" "${REPO}/mainline/patches/${patch25}" || true)"
if [ "${sched_sites}" = "3" ]; then
	pass "0025 routes all three power-down sites through the one helper"
else
	fail "0025 has ${sched_sites} calls to epdc_schedule_powerdown, not 3 (working-buffer completion, LUT completion, and 0022's empty-build drop)"
fi

# It is power sequencing and nothing else: no waveform choice, no register
# write, no conversion or build change.
if grep -qE -- "^\+.*(waveform_mode|epdc_write|mode_gl16|mode_gc16|epdc_from_rgb|epdc_extwb_build)" \
	"${REPO}/mainline/patches/${patch25}"; then
	fail "0025 touches the rendering path: it is meant to change only how soon the rails go away"
else
	pass "0025 changes no waveform, no register write and no pixel"
fi

heading "round 7m: the QoS patch is written, measured and held OUT of series"

# 0026 programmes the EPDC's slice of the i.MX6SLL QoS controller with the
# vendor's own five writes. It is display parity phase 3 in the report and it
# is NOT in the series, because measured on the dev unit it makes the system
# worse rather than better: under memory contention with the panel driving,
# the unit stops responding and the 60 s hardware watchdog resets it. Five
# runs out of five with it on, none out of four with epdc_qos=0, and the same
# load with no panel updates survives either way. DEVIATIONS 328.
#
# The file is kept because the finding is in it and because reinstating it is
# one line. These assertions are what keeps it from being reinstated by
# accident, and what keeps the values right if it ever is reinstated on
# purpose.
patch26="0026-drm-mxc-epdc-programme-the-epdc-qos-slice.patch"
assert_file "the round 7m QoS patch exists" "${REPO}/mainline/patches/${patch26}"
if grep -q "^0026-" <<<"${series_active}"; then
	fail "0026 is in series: it resets the unit under memory contention with the panel driving (5 runs out of 5), and buys no measurable time (DEVIATIONS 328)"
else
	pass "0026 is NOT in series (written, measured and withdrawn)"
fi
p26_text="$(cat "${REPO}/mainline/patches/${patch26}" 2>/dev/null || true)"

# The header has to carry the reason, or the next person to read the directory
# reinstates it on the strength of the parity report alone.
assert_contains "0026's header says it is withdrawn" "${p26_text}" \
	"WITHDRAWN"
assert_contains "and says what it did to the unit" "${p26_text}" \
	"watchdog"

# The block, and the offsets inside it, from _epdc_qos_setup's mx6sll arm.
# Asserted even though the patch is out of series: if it is ever reinstated,
# these are the values it has to still be carrying.
assert_contains "the QoSC base is the vendor's 0x02094000" "${p26_text}" \
	"#define EPDC_QOSC_BASE			0x02094000"
assert_contains "the EPDC slice is at +0x1800, the mx6sll offset" "${p26_text}" \
	"#define EPDC_QOSC_EPDC			0x1800"
assert_contains "the write-QoS register is at +0xd0" "${p26_text}" \
	"#define EPDC_QOSC_WR			0x00d0"
assert_contains "the read-QoS register is at +0xe0" "${p26_text}" \
	"#define EPDC_QOSC_RD			0x00e0"
assert_contains "and the value is the vendor's own" "${p26_text}" \
	"#define EPDC_QOSC_QOS			0x0f020722"

# The 6SL arm of _epdc_qos_setup uses +0x1400 for the EPDC and this board is
# not a 6SL. Taking the wrong offset would programme the LCDIF's slice.
if grep -q -- "^+.*0x1400" "${REPO}/mainline/patches/${patch26}"; then
	fail "0026 carries the i.MX6SL offset 0x1400: on the 6SLL that slice is the LCDIF, not the EPDC"
else
	pass "0026 does not carry the 6SL offset"
fi

# THE CLOCKS. Getting this wrong does not fail a build or a test: it hangs
# the core on the first boot and the watchdog reboots the unit. Measured that
# way, from userspace, before the patch was written.
assert_contains "the probe window enables epdc_pix as well as epdc_axi" \
	"${p26_text}" "clk_prepare_enable(priv->epdc_clk_pix);"
qos_window="$(sed -n '/^[+ ]	clk_prepare_enable(priv->epdc_clk_axi);/,/^[+ ]	clk_disable_unprepare(priv->epdc_clk_axi);/p' \
	"${REPO}/mainline/patches/${patch26}" | sed -e '/^-/d' -e 's/^[+ ]//')"
if grep -q "clk_prepare_enable(priv->epdc_clk_pix);" <<<"${qos_window}" &&
	grep -q "epdc_qos_setup(priv);" <<<"${qos_window}" &&
	grep -q "clk_disable_unprepare(priv->epdc_clk_pix);" <<<"${qos_window}"; then
	pass "the QoS setup runs inside the EPDC clock window, both clocks enabled"
else
	fail "the QoS setup is not inside a window with both EPDC clocks enabled: reading the QoSC's EPDC slice with them gated does not return, and the watchdog is what ends it"
fi

# The retreat has to exist and has to be reachable without a rebuild of the
# rootfs: modprobe.d is how the measurement turned it off.
assert_contains "0026 carries its own off switch" "${p26_text}" \
	"module_param(epdc_qos, bool, 0444);"

# The mapping is released. An ioremap left behind at probe is a leak for the
# life of the module.
if grep -q -- "^+.*iounmap(qosc);" "${REPO}/mainline/patches/${patch26}"; then
	pass "0026 unmaps the QoS controller again"
else
	fail "0026 ioremaps the QoS controller and never unmaps it"
fi

# One file, and no rendering in it.
p26_files="$(grep -c '^+++ ' "${REPO}/mainline/patches/${patch26}" 2>/dev/null || echo 0)"
if [ "${p26_files}" = "1" ]; then
	pass "0026 changes exactly one file"
else
	fail "0026 changes ${p26_files} files: the QoS block is one function in epdc_hw.c"
fi

heading "round 7m: the cached working-buffer shadow, and the default it must keep"

# 0027 is DEVIATIONS 206, taken in the one shape that has no cache maintenance
# in it. It is a rendering patch: get the copy wrong and the panel drives
# stale entries, which shows on the glass and nowhere else. So the assertions
# here are about the default, the invariant, and the region copied.
patch27="0027-drm-mxc-epdc-cached-working-buffer-shadow.patch"
assert_file "the round 7m cached-shadow patch exists" "${REPO}/mainline/patches/${patch27}"
assert_contains "and the series applies it" "${series_active}" "${patch27}"
p27_text="$(cat "${REPO}/mainline/patches/${patch27}" 2>/dev/null || true)"

# THE DEFAULT. It ships off and stays off until the glass leg exists. A bare
# "static bool extwb_cache;" is C for false, and that is the line to guard.
assert_contains "extwb_cache defaults to off" "${p27_text}" \
	"static bool extwb_cache;"
if grep -qE -- '^\+static bool extwb_cache = (true|1)' "${REPO}/mainline/patches/${patch27}"; then
	fail "extwb_cache defaults to ON: nothing here has been photographed, and a stale working-buffer line shows on the glass and nowhere else (DEVIATIONS 206)"
else
	pass "extwb_cache is not defaulted on"
fi
assert_contains "and is a live knob, so the retreat needs no reflash" "${p27_text}" \
	"module_param(extwb_cache, bool, 0644);"

# THE DMA BUFFER STAYS COHERENT. The whole safety argument is that there is no
# cache maintenance to get wrong, which stops being true the moment this patch
# starts calling for some.
for forbidden in "dma_sync_single" "dma_sync_sgtable" "dma_alloc_noncoherent" \
	"flush_cache" "__cpuc_flush" "dmac_map_area" "outer_clean_range"; do
	if grep -q -- "^+.*${forbidden}" "${REPO}/mainline/patches/${patch27}"; then
		fail "0027 calls ${forbidden}: the point of the shadow is that the DMA buffer stays coherent and there is NO maintenance to get wrong (DEVIATIONS 206)"
	else
		pass "0027 does not reach for ${forbidden}"
	fi
done

# THE RACE. extwb_sync must take the pointer the walk used, not re-read the
# parameter: it is 0644, an operator can flip it between the walk and the
# copy, and a walk whose changes were not copied out leaves the panel driving
# stale entries.
assert_contains "the sync takes the buffer the walk actually used" "${p27_text}" \
	"static void extwb_sync(struct mxc_epdc *priv, const u16 *wb,"
assert_contains "and decides by identity rather than by re-reading the knob" \
	"${p27_text}" "if (wb == priv->extwb_shadow)"

# THE REGION. The claimed box, which patch 0022 already computes, and the
# scrub's own LUT rect. A full-buffer copy would work and would cost the whole
# win; a smaller one would leave entries behind.
assert_contains "the build syncs the claimed box" "${p27_text}" \
	"extwb_sync(priv, wb, &out->box);"
assert_contains "the scrub syncs the LUT rect it swept" "${p27_text}" \
	"extwb_sync(priv, wb, rect);"

# The copy sits before the barrier that stands between the build and
# EPDC_UPD_CTRL, which puts it inside the build's own trace pair: the stage
# table charges the build for it instead of hiding it in the queue gap, and
# the entries are in DRAM before anything is submitted either way.
sync_then_wmb="$(sed -n '/^[+ ]	extwb_sync(priv, wb, &out->box);/,/wmb();/p' \
	"${REPO}/mainline/patches/${patch27}")"
if grep -q "entries must be in DRAM before EPDC_UPD_CTRL is written" <<<"${sync_then_wmb}"; then
	pass "the copy happens before the build's barrier, so the build stage pays for it"
else
	fail "the copy is not immediately before the build's wmb(): either the stage table understates a build, or entries reach the EPDC unordered"
fi

# The shipped default must cost nothing at all, allocation included.
assert_contains "no shadow is allocated unless the knob asked for one" \
	"${p27_text}" "if (!priv->wb_external || !extwb_cache || !priv->working_buffer_virt)"
assert_contains "and the shadow is freed with the buffer it mirrors" \
	"${p27_text}" "mxc_epdc_extwb_shadow_free(priv);"
assert_contains "a failed allocation is announced, not fatal" "${p27_text}" \
	"no memory for a %u byte shadow"

heading "the round 7m working-buffer copy, proven on the bench"

# The copy decides which entries the EPDC is handed. Two things must be true
# of it and only one of them is obvious: every entry inside the box has to
# match the source afterwards, and every entry OUTSIDE it has to be untouched.
# The second is the one that matters, because an entry outside the box belongs
# to another LUT and one of them may be under the TCE's scan right now.
#
# The arithmetic is fenced between EXTWB-COPY markers and is free of kernel
# headers so it can be lifted out of the shipped patch text, compiled natively
# and run here, the way 0005's entry builder, 0018's conversion walks and
# 0022's claimed box already are.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to run the working-buffer copy self-test"
elif [ ! -f "${REPO}/mainline/patches/${patch27}" ]; then
	skip "no 0027 patch to extract the copy from"
else
	cp_dir="$(mktemp -d)"
	sed -n '/^[+ ]\/\* EXTWB-COPY-BEGIN/,/^[+ ]\/\* EXTWB-COPY-END/p' \
		"${REPO}/mainline/patches/${patch27}" |
		sed -e '1d' -e '$d' -e '/^-/d' -e '/^@@/d' -e 's/^[+ ]//' \
			>"${cp_dir}/copy.c"
	cat >"${cp_dir}/main.c" <<'EOF'
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef unsigned short u16;
typedef unsigned int u32;

#include "copy.c"

#define PITCH 64
#define ROWS 40
#define N (PITCH * ROWS)

static int bad;

static void one(u32 x1, u32 x2, u32 y1, u32 y2, unsigned seed)
{
	static u16 src[N], dst[N], before[N];
	u32 i, x, y;

	srand(seed);
	for (i = 0; i < N; i++) {
		src[i] = (u16)(rand() & 0xffff);
		dst[i] = (u16)(rand() & 0xffff);
	}
	memcpy(before, dst, sizeof(dst));

	extwb_copy_rows(dst, src, PITCH, x1, x2, y1, y2);

	for (y = 0; y < ROWS; y++) {
		for (x = 0; x < PITCH; x++) {
			u32 o = y * PITCH + x;
			int in = (x >= x1 && x < x2 && y >= y1 && y < y2);

			if (in && dst[o] != src[o]) {
				printf("inside the box and not copied at %u,%u for box %u..%u x %u..%u\n",
				       x, y, x1, x2, y1, y2);
				bad = 1;
				return;
			}
			if (!in && dst[o] != before[o]) {
				printf("OUTSIDE the box and written at %u,%u for box %u..%u x %u..%u\n",
				       x, y, x1, x2, y1, y2);
				bad = 1;
				return;
			}
		}
	}
}

int main(void)
{
	u32 i;

	/* the degenerate ones first: empty in x, empty in y, both */
	one(10, 10, 5, 9, 1);
	one(10, 20, 5, 5, 2);
	one(20, 10, 9, 5, 3);
	/* the whole buffer, and single rows and columns at both edges */
	one(0, PITCH, 0, ROWS, 4);
	one(0, 1, 0, 1, 5);
	one(PITCH - 1, PITCH, ROWS - 1, ROWS, 6);
	one(0, PITCH, 0, 1, 7);
	one(0, 1, 0, ROWS, 8);

	/* and a sweep of random boxes, including odd and unaligned ends */
	for (i = 0; i < 20000 && !bad; i++) {
		u32 x1 = rand() % PITCH;
		u32 x2 = x1 + rand() % (PITCH - x1 + 1);
		u32 y1 = rand() % ROWS;
		u32 y2 = y1 + rand() % (ROWS - y1 + 1);

		one(x1, x2, y1, y2, 100 + i);
	}

	if (bad)
		return 1;
	printf("the copy fills its box exactly and writes nothing outside it\n");
	return 0;
}
EOF
	if cc -O2 -o "${cp_dir}/copytest" "${cp_dir}/main.c" 2>"${cp_dir}/cc.err"; then
		cp_out="$("${cp_dir}/copytest" 2>&1)" && cp_rc=0 || cp_rc=1
		if [ "${cp_rc}" -eq 0 ]; then
			pass "the shipped working-buffer copy fills its box and writes nothing outside it, over 20,008 boxes"
		else
			fail "the round 7m working-buffer copy is WRONG: ${cp_out}"
		fi
	else
		fail "the extracted working-buffer copy does not compile: $(head -1 "${cp_dir}/cc.err")"
	fi
	rm -rf "${cp_dir}"
fi

heading "round 7n: the update buffer is cached only where the EPDC never reads it"

# 0028 is DEVIATIONS 329's closing finding. In external working-buffer mode
# the EPDC is handed address 0 for the update buffer and never fetches it, so
# the buffer's only users are the conversion that writes it and the promote
# walk that reads it, and both are the CPU. A buffer only the CPU touches
# does not need to be uncached DMA memory, and the walk's 530,880 uncached
# 32-bit loads are what that costs today (DEVIATIONS 271 priced that kind of
# load at 180 ns and found the price the same at 198 MHz and 996 MHz).
#
# The assertions here are about the one thing that could hurt: a cached
# buffer existing in INTERNAL mode, where the EPDC really does fetch from
# EPDC_UPD_ADDR and would fetch from physical address 0 instead.
patch28="0028-drm-mxc-epdc-cached-update-buffer-in-external-mode.patch"
assert_file "the round 7n cached update-buffer patch exists" \
	"${REPO}/mainline/patches/${patch28}"
assert_contains "and the series applies it" "${series_active}" "${patch28}"
p28_text="$(cat "${REPO}/mainline/patches/${patch28}" 2>/dev/null || true)"

# THE DEFAULT. A bare "static bool upd_cached;" is C for false, and the
# shipped path is then the dma_alloc_wc buffer every pixel this panel has
# shown was written into.
assert_contains "upd_cached defaults to off" "${p28_text}" "static bool upd_cached;"
if grep -qE -- '^\+static bool upd_cached = (true|1)' "${REPO}/mainline/patches/${patch28}"; then
	fail "upd_cached defaults to ON: the shipped path must stay the DMA buffer until a field session has seen the panel come up with it set"
else
	pass "upd_cached is not defaulted on"
fi

# 0444 RATHER THAN 0644, and it is the one knob in this driver that should
# not be live. The buffer is allocated once as the pipe comes up and carries
# state between updates (epdc_submit_merge unions two rects and the build
# then reads bytes an earlier conversion wrote), so a value written later
# would either be read by nothing or need a 2 MB mirror per update, which is
# the cost the patch exists to remove.
assert_contains "upd_cached is read once, at load, and says so by its mode" \
	"${p28_text}" "module_param(upd_cached, bool, 0444);"
if grep -q -- '^+module_param(upd_cached, bool, 0644);' "${REPO}/mainline/patches/${patch28}"; then
	fail "upd_cached is 0644: the buffer is allocated at pipe enable and carries state between updates, so a later write is either read by nothing or needs a mirror"
else
	pass "upd_cached is not offered as a live knob it could not honour"
fi

# INTERNAL MODE IS REFUSED, and loudly rather than silently: an operator who
# asks for a cached buffer in a mode that cannot have one has to be told.
assert_contains "a cached buffer is refused in internal mode" "${p28_text}" \
	"upd_cached: refused, wb_mode is internal"
assert_contains "and the refusal is the allocator's own rule, not a comment" \
	"${p28_text}" "epdc_upd_buf_kind(upd_cached, priv->wb_external)"

# AND ASSERTED AGAINST on the other side, where the address is written. If a
# cached buffer ever did exist in internal mode, EPDC_UPD_ADDR would carry
# the zero this driver writes for external mode and the EPDC would fetch
# update data from physical address 0.
assert_contains "epdc_set_update_area asserts the pairing" "${p28_text}" \
	"WARN_ON_ONCE(priv->epdc_mem_cached && !priv->wb_external);"

# And it must not have touched the zeroing itself, which is what makes the
# whole argument true.
if grep -qE -- '^-[[:space:]]*(addr|stride) = 0;' "${REPO}/mainline/patches/${patch28}"; then
	fail "0028 changes the external-mode zeroing of EPDC_UPD_ADDR/EPDC_UPD_STRIDE, which is the reason the buffer can be cached at all"
else
	pass "the external-mode zeroing of the address and stride is untouched"
fi
if grep -q -- '^+.*epdc_write(priv, EPDC_UPD_ADDR' "${REPO}/mainline/patches/${patch28}"; then
	fail "0028 adds a writer of EPDC_UPD_ADDR: the patch rests on there being exactly one, and it writing zero in external mode"
else
	pass "0028 adds no new writer of EPDC_UPD_ADDR"
fi

# NO CACHE MAINTENANCE, for a stronger reason than 0027's: no device reads
# this memory in external mode at all, so there is nothing to clean and
# nothing to invalidate. A maintenance call appearing here would mean the
# patch had stopped believing its own argument.
for forbidden in "dma_sync_single" "dma_sync_sgtable" "dma_alloc_noncoherent" \
	"flush_cache" "__cpuc_flush" "dmac_map_area" "outer_clean_range"; do
	if grep -q -- "^+.*${forbidden}" "${REPO}/mainline/patches/${patch28}"; then
		fail "0028 calls ${forbidden}: no device reads the update buffer in external mode, so maintenance here would mean the argument is wrong"
	else
		pass "0028 does not reach for ${forbidden}"
	fi
done

# ZEROED, NOT MERELY ALLOCATED. dma_alloc_wc hands back zeroed memory, and
# DEVIATIONS 271 deleted the EPDC_Y4_WHITE memset on the grounds that nothing
# reads an unwritten update byte. vzalloc keeps that argument off the
# critical path instead of making it load-bearing.
assert_contains "the cached buffer starts zeroed, as the DMA one did" \
	"${p28_text}" "vzalloc(size);"
if grep -q -- '^+.*[^z]vmalloc(size)' "${REPO}/mainline/patches/${patch28}"; then
	fail "0028 uses vmalloc: dma_alloc_wc returned zeroed memory and DEVIATIONS 271 removed the update buffer's memset, so the replacement has to zero"
else
	pass "0028 does not leave the update buffer uninitialised"
fi

# FREED BY WHOEVER ALLOCATED IT, with the same size expression on both sides.
assert_contains "the cached buffer is freed with vfree" "${p28_text}" \
	"vfree(priv->epdc_mem_virt);"
assert_contains "and the DMA one still with dma_free_wc" "${p28_text}" \
	"dma_free_wc(priv->drm.dev,"
assert_contains "both paths take the size from one expression" "${p28_text}" \
	"epdc_upd_buf_size(priv->epdc_mem_width,"
assert_contains "a failed allocation is announced, not fatal" "${p28_text}" \
	"no memory for a %lu byte cached update buffer"

# DEFAULT-PATH BIT IDENTITY, stated as arithmetic rather than argued: the
# patch removes exactly the old allocation and the old free and nothing else.
# A ninth removed line would mean it had started changing something it was
# only supposed to sit beside.
p28_removed="$(awk '/^--- a\//{d=1} d' "${REPO}/mainline/patches/${patch28}" |
	grep -cE '^-[^-]' || true)"
if [ "${p28_removed:-0}" -eq 8 ]; then
	pass "0028 removes exactly the eight lines of the old allocate and free, and adds everything else"
else
	fail "0028 removes ${p28_removed:-0} lines, not the eight of the old allocate and free: it is changing something it was only supposed to sit beside"
fi

# And it stays inside the three files it needs: the struct field, the
# assertion, and the allocator. The conversion and the promote walk are
# untouched, which is what makes "not one byte differs" checkable rather
# than merely claimed.
p28_files="$(grep -c '^--- a/' "${REPO}/mainline/patches/${patch28}" || true)"
assert_eq "0028 touches three files" "3" "${p28_files}"
for f in mxc_epdc.h epdc_update.c mxc_epdc_drv.c; do
	assert_contains "and one of them is ${f}" "${p28_text}" \
		"--- a/drivers/gpu/drm/mxc-epdc/${f}"
done

heading "the round 7n allocator's rule, proven on the bench"

# The whole safety case is one sentence: a cached update buffer is never
# chosen unless the working buffer is external, because external mode is the
# only one in which no device reads that buffer. That sentence is a function
# of two booleans, so it can be checked exhaustively rather than argued -- all
# four combinations, not a sample.
#
# The rule and the size arithmetic are fenced between UPD-BUF markers and are
# free of kernel headers so they can be lifted out of the shipped patch text,
# compiled natively and run here, the way 0005's entry builder, 0018's
# conversion walks, 0022's claimed box and 0027's copy already are.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to run the update-buffer allocator self-test"
elif [ ! -f "${REPO}/mainline/patches/${patch28}" ]; then
	skip "no 0028 patch to extract the allocator's rule from"
else
	ub_dir="$(mktemp -d)"
	sed -n '/^[+ ]\/\* UPD-BUF-BEGIN/,/^[+ ]\/\* UPD-BUF-END/p' \
		"${REPO}/mainline/patches/${patch28}" |
		sed -e '1d' -e '$d' -e '/^-/d' -e '/^@@/d' -e 's/^[+ ]//' \
			>"${ub_dir}/kind.c"
	cat >"${ub_dir}/main.c" <<'EOF'
#include <stdio.h>

#include "kind.c"

static int bad;

/*
 * The panel this driver runs on, and the load count DEVIATIONS 271 priced:
 * the promote walk reads the update buffer one 32-bit word per four pixels.
 */
#define PANEL_W 1680
#define PANEL_H 1264

int main(void)
{
	int want, ext;
	unsigned long size;

	for (want = 0; want <= 1; want++) {
		for (ext = 0; ext <= 1; ext++) {
			int kind = epdc_upd_buf_kind(want, ext);

			/* the safety property, stated directly */
			if (kind == EPDC_UPD_BUF_CACHED && !ext) {
				printf("cached update buffer chosen with wb_external=0 (want_cached=%d)\n",
				       want);
				bad = 1;
			}
			/* and that it is not simply always DMA */
			if (want && ext && kind != EPDC_UPD_BUF_CACHED) {
				printf("external mode with upd_cached=1 did not get a cached buffer\n");
				bad = 1;
			}
			if (!(want && ext) && kind != EPDC_UPD_BUF_DMA) {
				printf("want_cached=%d wb_external=%d should be the DMA buffer\n",
				       want, ext);
				bad = 1;
			}
		}
	}

	size = epdc_upd_buf_size(PANEL_W, PANEL_H);
	if (size != 2123520UL) {
		printf("the update buffer is %lu bytes, not this panel's 2,123,520\n",
		       size);
		bad = 1;
	}
	if (size / 4 != 530880UL) {
		printf("the promote walk would make %lu word loads, not 530,880\n",
		       size / 4);
		bad = 1;
	}

	if (bad)
		return 1;
	printf("cached is chosen only in external mode, over all four settings; the buffer is 2,123,520 bytes and 530,880 word loads\n");
	return 0;
}
EOF
	if cc -O2 -o "${ub_dir}/ubtest" "${ub_dir}/main.c" 2>"${ub_dir}/cc.err"; then
		ub_out="$("${ub_dir}/ubtest" 2>&1)" && ub_rc=0 || ub_rc=1
		if [ "${ub_rc}" -eq 0 ]; then
			pass "the shipped rule never picks a cached update buffer outside external mode, and the size arithmetic is this panel's"
		else
			fail "the round 7n allocator rule is WRONG: ${ub_out}"
		fi
	else
		fail "the extracted allocator rule does not compile: $(head -1 "${ub_dir}/cc.err")"
	fi
	rm -rf "${ub_dir}"
fi

heading "the warning cleanup removes five locals and nothing else"

# 0029 is the owner's warning-cleanup brief. The mainline EPDC build has
# printed five -Wunused-but-set-variable warnings since round 2c, all of them
# in epdc_update.c, and scripts/in-container/build-mainline.sh adds no -Wno-
# wall on purpose, so the only way they go quiet is for the dead locals to go.
#
# The assertions here are about the one thing that could hurt: a cleanup that
# quietly took a call, a register access or a branch with it. This patch is
# allowed to delete stores no load ever observed and nothing else.
#
# The five, and where the build reports them:
#   epdc_update.c:1835  update_addr_virt   epdc_submit_work_func
#   epdc_update.c:1837  ret                epdc_submit_work_func
#   epdc_update.c:2169  upd_buf_ptr        mxc_epdc_draw_mode0
#   epdc_update.c:2607  wb_lut_done        epdc_intr_work_func
#   epdc_update.c:2609  epdc_luts_avail    epdc_intr_work_func
patch29="0029-drm-mxc-epdc-five-dead-locals-in-the-update-path.patch"
assert_file "the warning-cleanup patch exists" \
	"${REPO}/mainline/patches/${patch29}"
assert_contains "and the series applies it" "${series_active}" "${patch29}"
p29_text="$(cat "${REPO}/mainline/patches/${patch29}" 2>/dev/null || true)"
p29_body="$(awk '/^--- a\//{d=1} d' "${REPO}/mainline/patches/${patch29}" 2>/dev/null || true)"

# ONE FILE. The five locals all live in epdc_update.c, so a second file in
# this patch would mean it had started doing something else.
p29_files="$(grep -c '^--- a/' "${REPO}/mainline/patches/${patch29}" || true)"
assert_eq "0029 touches one file" "1" "${p29_files}"
assert_contains "and it is epdc_update.c" "${p29_text}" \
	"--- a/drivers/gpu/drm/mxc-epdc/epdc_update.c"

# EACH OF THE FIVE GOES, and none of them comes back on an added line. The
# added lines are checked separately below and are three of code plus a
# comment, so a name appearing on one would mean a local was renamed rather
# than removed.
for dead in update_addr_virt upd_buf_ptr wb_lut_done epdc_luts_avail; do
	if grep -qE -- "^-.*\b${dead}\b" "${REPO}/mainline/patches/${patch29}"; then
		pass "0029 removes ${dead}"
	else
		fail "0029 does not remove ${dead}, which is one of the five the build warns about"
	fi
	if grep -qE -- "^\+.*\b${dead}\b" "${REPO}/mainline/patches/${patch29}"; then
		fail "0029 puts ${dead} back on an added line: the local is meant to be gone, not renamed"
	else
		pass "and does not put ${dead} back"
	fi
done
assert_contains "0029 removes the dead ret in epdc_submit_work_func" \
	"${p29_body}" "-	int ret;"

# THE TWO CALLS STAY, and this is the whole difference between a cleanup and
# a behaviour change. epdc_choose_next_lut fills in upd_data_list->lut_num,
# which the four statements after it use; epdc_any_luts_available reads
# EPDC_STATUS_LUTS and EPDC_STATUS_LUTS2 through readl, and a warning cleanup
# does not get to decide this driver touches the panel controller one bus
# read less often than it has since round 2c.
assert_contains "the LUT chooser is still called, just not assigned" \
	"${p29_body}" "+	epdc_choose_next_lut(priv, &upd_data_list->lut_num);"
assert_contains "the available-LUT status is still read, its answer discarded" \
	"${p29_body}" "+	epdc_any_luts_available(priv);"
if grep -qE -- '^-.*epdc_any_luts_available' "${REPO}/mainline/patches/${patch29}" &&
	! grep -qE -- '^\+.*epdc_any_luts_available\(priv\);' "${REPO}/mainline/patches/${patch29}"; then
	fail "0029 deletes the epdc_any_luts_available call outright: that is a register read fewer, which is a measurement's decision and not this patch's"
else
	pass "0029 does not delete the available-LUT read"
fi

# NO REGISTER TRAFFIC MOVES. Neither an added nor a removed line may touch
# epdc_read or epdc_write: what this driver does to the EPDC is identical
# before and after.
for side in '+' '-'; do
	if grep -qE -- "^\\${side}.*epdc_(read|write)\(" "${REPO}/mainline/patches/${patch29}"; then
		fail "0029 has a '${side}' line touching epdc_read/epdc_write: the cleanup is not allowed to change the driver's register traffic"
	else
		pass "0029 adds and removes no epdc_read/epdc_write ('${side}' side)"
	fi
done

# AND NO ALLOCATION, NO PARAMETER, NO PREPROCESSOR. A dead-local removal that
# needed any of these would be a different patch.
p29_add_lines="$(printf '%s\n' "${p29_body}" | grep -E '^\+[^+]' || true)"
for forbidden in "alloc" "free(" "module_param" "#define" "#include"; do
	assert_not_contains "0029 adds no ${forbidden}" "${p29_add_lines}" "${forbidden}"
done

# THE ARITHMETIC, stated rather than argued, the way 0021's and 0028's are.
# Eleven added lines, eight of which are the comment explaining why the
# available-LUT read stays, so THREE lines of code are added: the unassigned
# chooser call, the shortened u32 declaration, and the unassigned status
# read. Everything else in this patch is a deletion.
p29_added="$(printf '%s\n' "${p29_body}" | grep -cE '^\+[^+]' || true)"
p29_added_code="$(printf '%s\n' "${p29_body}" | grep -E '^\+[^+]' |
	grep -vcE '^\+[[:space:]]*(/\*|\*)' || true)"
p29_removed="$(printf '%s\n' "${p29_body}" | grep -cE '^-[^-]' || true)"
assert_eq "0029 adds eleven lines" "11" "${p29_added}"
assert_eq "three of which are code, the rest the comment that keeps the read" \
	"3" "${p29_added_code}"
assert_eq "and it removes eighteen" "18" "${p29_removed}"

# IT APPLIES, against a real tree when there is one to hand. Same shape as
# 0021's dry run.
mlsrc29="${LIBRA2_MAINLINE_SRC:-}"
if [ -z "${mlsrc29}" ] || [ ! -f "${mlsrc29}/drivers/gpu/drm/mxc-epdc/epdc_update.c" ]; then
	skip "no kernel tree to dry-run 0029 against (point LIBRA2_MAINLINE_SRC at one)"
elif patch -p1 --forward --dry-run --silent --directory="${mlsrc29}" <"${REPO}/mainline/patches/${patch29}" >/dev/null 2>&1; then
	pass "0029 applies cleanly to ${mlsrc29}"
elif patch -p1 -R --dry-run --silent --directory="${mlsrc29}" <"${REPO}/mainline/patches/${patch29}" >/dev/null 2>&1; then
	pass "0029 is already applied in ${mlsrc29}"
else
	fail "0029 does not apply to ${mlsrc29} and is not already in it"
fi

# THE BUILD KEEPS ITS WARNINGS ON. The five going quiet is only worth
# anything while the compiler is still allowed to speak: the mainline build
# script says in its own header that no -Wno- wall is added, and this is that
# sentence made checkable.
build_ml="$(cat "${REPO}/scripts/in-container/build-mainline.sh" 2>/dev/null || true)"
# Comment lines are skipped, because the sentence asserted just below is
# itself the string being looked for.
if grep -v '^[[:space:]]*#' "${REPO}/scripts/in-container/build-mainline.sh" 2>/dev/null |
	grep -qE -- '-Wno-'; then
	fail "the mainline build script has grown a -Wno- flag: the five warnings this patch removes would have been silenced instead of fixed"
else
	pass "the mainline build still adds no -Wno- wall"
fi
assert_contains "and says so where the next reader will look" "${build_ml}" \
	"No -Wno-* wall is needed and none is added"

heading "round 97: a turn and a page key wake a sleep behind the screen, and only that one"

# Justin, 23 September 2026: transparent sleep in books, with tilt wake and
# the page keys as wake sources, as stock has them. Both patches are
# kernel-side halves of that and are asserted on their own text, because the
# property they read, the tier they gate on and the latch they release are
# the three things a later edit could quietly lose.
p61="0061-iio-accel-kx022a-tilt-wakes-a-shallow-sleep.patch"
p62="0062-input-gpio-keys-shallow-tier-only-wake.patch"
for p in "${p61}" "${p62}"; do
	assert_file "${p} exists" "${REPO}/mainline/patches/${p}"
	assert_contains "and the series applies it" "$(grep -v '^#' "${series}")" "${p}"
done
series_code="$(grep -v '^#' "${series}")"
# 0061 edits what 0059 added (the suspend and resume), so it must come after.
if printf '%s\n' "${series_code}" | awk -v a="0059-" -v b="${p61}" '
	index($0, a) == 1 { seen = NR } $0 == b { at = NR } END { exit !(seen && at > seen) }'; then
	pass "0061 comes after the 0059 restore it builds on"
else
	fail "0061 must come after 0059 in the series: it edits 0059's suspend and resume"
fi

t61="$(cat "${REPO}/mainline/patches/${p61}" 2>/dev/null)"
assert_contains "0061 is opt-in through the standard property" "${t61}" \
	'device_property_read_bool(dev, "wakeup-source")'
assert_contains "and only for the KX122" "${t61}" \
	'data->tilt_wake = chip_info == &kx122_chip_info &&'
assert_contains "it arms the tilt engine with stock's lower angle" "${t61}" \
	'#define KX122_TILT_ANGLE_LL_STOCK	0x11'
assert_contains "at stock's register" "${t61}" '#define KX022A_REG_TILT_ANGLE_LL	0x32'
assert_contains "turns on TPE in CNTL" "${t61}" 'KX022A_MASK_TPE);'
assert_contains "and routes the tilt to the pin" "${t61}" \
	'regmap_set_bits(data->regmap, data->ien_reg, KX022A_MASK_TPI);'
assert_contains "the hard handler wakes the thread for a tilt" "${t61}" \
	'data->tilt_wake)'
assert_contains "the thread reads INS2 first" "${t61}" \
	'regmap_read(data->regmap, KX022A_REG_INS2, &ins2);'
assert_contains "claims only a tilt" "${t61}" \
	'if (!(ins2 & KX022A_MASK_INS2_TPS))'
assert_contains "releases the latch with INT_REL" "${t61}" \
	'regmap_read(data->regmap, KX022A_REG_INT_REL, &rel);'
assert_contains "and makes the turn this device's wakeup event" "${t61}" \
	'pm_wakeup_event(data->dev, 0);'
assert_contains "a failed read is IRQ_NONE and said, never a silent HANDLED" "${t61}" \
	'dev_err_ratelimited(data->dev,'
assert_contains "the wake is armed only when userspace enabled it" "${t61}" \
	'if (data->tilt_wake && device_may_wakeup(dev) &&'
assert_contains "and only in the shallow tier" "${t61}" '!gSleep_Mode_Suspend) {'
assert_contains "the suspend arms the line instead of disabling it" "${t61}" \
	'ret = enable_irq_wake(data->irq);'
assert_contains "the resume undoes exactly what the suspend did" "${t61}" \
	'disable_irq_wake(data->irq);'
assert_contains "the I2C core's own wake IRQ is taken back" "${t61}" \
	'dev_pm_clear_wake_irq(dev);'
assert_contains "and wake starts disabled, as touch's does" "${t61}" \
	'ret = device_set_wakeup_enable(dev, false);'

t62="$(cat "${REPO}/mainline/patches/${p62}" 2>/dev/null)"
assert_contains "0062 reads stock's property under stock's name" "${t62}" \
	'"gpio-key,do-not-wakeup-hibernation"'
assert_contains "such a key wakes the shallow tier only" "${t62}" \
	'!(button->wakeup_shallow_only && gSleep_Mode_Suspend);'
assert_contains "a key skipped for the deep tier is not armed or marked suspended" "${t62}" \
	'!gpio_keys_button_wakes_now(bdata->button))'
assert_contains "and the unwind disarms only what was armed" "${t62}" \
	'if (gpio_keys_button_wakes_now(bdata->button))'

for p in "${p61}" "${p62}"; do
	if grep -q "$(printf '\342\200\224')" "${REPO}/mainline/patches/${p}"; then
		fail "${p} has an em dash in it"
	else
		pass "${p} is house style: no em dash"
	fi
done

heading "build products"

if [ ! -d "${out}" ]; then
	missing "out/mainline is absent: run ./mainline/build.sh"
	finish
	exit
fi

for f in zImage imx6sll-kobo-libra2.dtb kernel.config DEFCONFIG PROVENANCE.txt; do
	assert_file "out/mainline/${f} exists" "${out}/${f}"
done
[ -f "${out}/kernel.config" ] || {
	finish
	exit
}

assert_eq "built from the fork's own kobo_defconfig" "kobo_defconfig" \
	"$(tr -d '\n' <"${out}/DEFCONFIG")"

# Linux ARM zImage magic 0x016F2818, little endian, at offset 0x24.
assert_eq "zImage magic at 0x24" "18286f01" "$(hex_at "${out}/zImage" 36 4)"
assert_eq "the device tree has FDT magic" "d00dfeed" \
	"$(hex_at "${out}/imx6sll-kobo-libra2.dtb" 0 4)"

prov="$(cat "${out}/PROVENANCE.txt")"
assert_contains "the provenance records the pinned commit" "${prov}" "${commit}"
assert_contains "and says nothing was flashed" "${prov}" "NOT FLASHED"

# The raw kernel slot is 12284 sectors (ntx_comm.c:2064). A zImage that does
# not fit cannot be installed by any of the mechanisms in
# docs/kernel-boot-experiments.md that use that slot, and it is better to know
# now than at flash time.
# shellcheck source=/dev/null
. "${REPO}/layout.conf"
kbytes="$(stat -c%s "${out}/zImage")"
if [ "${kbytes}" -le "$((KERNEL_MAX_LENGTH))" ]; then
	pass "zImage (${kbytes} bytes) fits the raw kernel slot"
else
	fail "zImage is ${kbytes} bytes, larger than the $((KERNEL_MAX_LENGTH)) byte slot"
fi

# The round 5a' gate, and the reason the diet above exists: the stock loader
# reads a FIXED 11,264-sector window of the slot (5,767,168 bytes,
# DEFAULT_LOAD_KERNEL_SZ, ntx_comm.c:60,:1268-1270) and silently drops the
# rest - a zImage one byte over boots as a truncated kernel that crashes with
# no console. The a' route (docs/kernel-boot-experiments.md section 29: the
# env is never read, this is the ONLY standalone route) flashes the slot, so
# every kernel from round 5a' on must clear the window with margin.
#
# Under the item-99 stale-artefact contract: an out/mainline built before the
# 5a' diet (kernel #16 measured 5,818,992 bytes) FAILS here, and that failure
# is the contract saying "rebuild with ./mainline/build.sh before any field
# session flashes the kernel slot". It clears on the next Mac build.
window=$((KERNEL_LOADER_WINDOW))
ceiling=$((KERNEL_LOADER_WINDOW - KERNEL_LOADER_MARGIN))
if [ "${kbytes}" -le "${ceiling}" ]; then
	pass "zImage (${kbytes} bytes) fits the stock loader window (${window}) with $((window - kbytes)) bytes of headroom (>= $((KERNEL_LOADER_MARGIN)) required)"
elif [ "${kbytes}" -le "${window}" ]; then
	fail "zImage is ${kbytes} bytes: inside the ${window}-byte loader window but without the $((KERNEL_LOADER_MARGIN))-byte margin; trim the config further before flashing the kernel slot"
else
	fail "zImage is ${kbytes} bytes, $((kbytes - window)) bytes OVER the stock loader's fixed ${window}-byte read window: flashed to the kernel slot it would boot truncated. out/mainline predates the round 5a' diet - rebuild with ./mainline/build.sh"
fi

heading "every line of the fragment survived olddefconfig"

config="${out}/kernel.config"
missing_syms=0
while read -r line; do
	case "${line}" in '' | \#*) continue ;; esac
	sym="${line%%=*}"
	val="${line#*=}"
	got="$(sed -n "s/^${sym}=//p" "${config}")"
	if [ "${got}" != "${val}" ]; then
		fail "the fragment asks for ${sym}=${val} but the config has '${got}'"
		missing_syms=$((missing_syms + 1))
	fi
done <"${fragment}"
[ "${missing_syms}" -eq 0 ] && pass "every line of mainline/config/libra2.fragment is honoured"

heading "the watchdog cannot reset an experimental boot"

# docs/kernel-boot-experiments.md section 9.2. Nothing in U-Boot enables the
# SoC watchdog on this device, so the mainline kernel should never see one
# running; if it ever does, these four settings are what stop it resetting the
# machine a minute into a boot, which would look exactly like a kernel hang.
assert_contains "the driver is built in, so it can notice" "$(cat "${config}")" \
	"CONFIG_IMX2_WDT=y"
assert_contains "the core takes over a bootloader-enabled watchdog" \
	"$(cat "${config}")" "CONFIG_WATCHDOG_HANDLE_BOOT_ENABLED=y"
assert_contains "and keeps doing so indefinitely" "$(cat "${config}")" \
	"CONFIG_WATCHDOG_OPEN_TIMEOUT=0"
# The one that has to be OFF. The fragment's own checker only reads
# assignments, so it is checked here against the generated config directly.
if grep -q '^CONFIG_WATCHDOG_NOWAYOUT=y' "${config}"; then
	fail "CONFIG_WATCHDOG_NOWAYOUT is set; a watchdog opened once could never be stopped"
else
	pass "CONFIG_WATCHDOG_NOWAYOUT is not set"
fi

heading "the drivers this device needs were actually built"

# A symbol set to =m that produced no .ko is a config that looks right and
# does nothing.
# `find | grep -q .` is the shape DEVIATIONS 210 flagged and left: the match
# lands on the first byte while find keeps walking. Testing the captured output
# reads all of it and cannot depend on the timing (tests/lib.sh).
# rtc-bd70528.ko WAS IN THIS LIST UNTIL ROUND 15 and is now in the one below
# it, because a module that nothing on this image can load is not a driver.
# docs/power/sleep.md section 10: no autoloader, no modprobe of it anywhere,
# so it never registered, so rtc0 was the SNVS and the system clock started at
# 1970 plus uptime on every boot.
for m in mxc_epdc_drm.ko fp9931.ko aw99703.ko rtw88_8723ds.ko \
	rtw88_sdio.ko gpio-bd71828.ko; do
	if [ -n "$(find "${out}/modules" -name "${m}")" ]; then
		pass "built ${m}"
	else
		fail "did not build ${m}"
	fi
done

# And the things that must NOT be modules, because the field boot is a
# hand-packed initramfs a module can silently miss: the touch route (i2c-hid
# since round 5b; elants_i2c is retired, not demoted) and the fuel gauge
# (round 2c DTS pass 2).
# Same shape, but this one is the silent direction: a 141 would report a
# module as built in.
#
# g_ether.ko was in this list until round 13 and is not any more, and the
# reason it left matters: with CONFIG_USB_ETH off the file does not exist, so
# an assertion of this shape would keep passing while saying something untrue.
# The legacy gadget is checked for absence in the built config instead, below.
for m in i2c-hid.ko i2c-hid-of.ko bd71828-power.ko rtc-bd70528.ko; do
	if [ -n "$(find "${out}/modules" -name "${m}")" ]; then
		fail "${m} is a module; it has to be built in"
	else
		pass "${m%.ko} is built in, not a module"
	fi
done

# Round 5b, artefact side, under the item-99 stale-artefact contract: an
# out/mainline built before the touch retype has no i2c-hid transport and
# still carries the retired elants driver. Both failures name the one
# action, and both clear on the next ./mainline/build.sh.
if grep -q '^CONFIG_I2C_HID_OF=y' "${config}"; then
	pass "the built config has the round 5b i2c-hid transport"
else
	fail "the built config lacks CONFIG_I2C_HID_OF=y: out/mainline predates round 5b, rebuild with ./mainline/build.sh"
fi
if grep -q '^CONFIG_TOUCHSCREEN_ELAN=y' "${config}"; then
	fail "the built config still has the retired CONFIG_TOUCHSCREEN_ELAN: out/mainline predates round 5b, rebuild with ./mainline/build.sh"
else
	pass "the retired elants driver is out of the built config"
fi

# Round 5b'', artefact side: the delivery-gap instrument is HID debugfs,
# riding CONFIG_DEBUG_FS alone (drivers/hid/Makefile:6); and CONFIG_HIDRAW has
# to stay OFF: its absence from the kernel that flew section 27 is what
# exonerates hidraw_open for the network death (DEVIATIONS item 162). Like
# WATCHDOG_NOWAYOUT above, the off-state is checked against the generated
# config directly, because the fragment's own checker only reads assignments.
if grep -q '^CONFIG_DEBUG_FS=y' "${config}"; then
	pass "the built config carries debugfs, the round 5b'' HID events tap"
else
	fail "the built config lacks CONFIG_DEBUG_FS=y: the touch-trace instrument would have no events file"
fi
if grep -q '^CONFIG_HIDRAW=y' "${config}"; then
	fail "CONFIG_HIDRAW is set in the built config; the 5b'' instruments are passive and item 162's exoneration rests on its absence"
else
	pass "CONFIG_HIDRAW stays out of the built config"
fi

heading "round 13: the gadget is built in configfs, not in the kernel"

# The artefact side of the fragment change, under the item-99 stale-artefact
# contract: an out/mainline built before round 13 still has the legacy gadget
# in the controller, and on that kernel S05libra2-usbgadget cannot bind and
# the device has no drive. Each failure names the one action that clears it.
#
# Checked against the generated config rather than the fragment, because the
# fragment states this one as a comment and its own checker only reads
# assignments - the same shape as WATCHDOG_NOWAYOUT and HIDRAW above.
if grep -q '^CONFIG_USB_ETH=' "${config}"; then
	fail "the built config still has CONFIG_USB_ETH: the legacy gadget owns the controller at kernel init, so the configfs gadget can never bind and the card can never be shared. out/mainline predates round 13 - rebuild with ./mainline/build.sh"
else
	pass "the legacy ethernet gadget is out of the built config"
fi
# It cannot come back through the RNDIS sub-option either, which is a
# different symbol with a similar name and depends on the one above.
if grep -q '^CONFIG_USB_ETH_RNDIS=' "${config}"; then
	fail "the built config still has CONFIG_USB_ETH_RNDIS: the legacy gadget is still being built"
else
	pass "and so is its RNDIS half"
fi

for sym in CONFIG_CONFIGFS_FS CONFIG_USB_LIBCOMPOSITE CONFIG_USB_CONFIGFS \
	CONFIG_USB_CONFIGFS_ECM CONFIG_USB_CONFIGFS_RNDIS \
	CONFIG_USB_CONFIGFS_MASS_STORAGE CONFIG_USB_F_ECM CONFIG_USB_F_RNDIS \
	CONFIG_USB_F_MASS_STORAGE CONFIG_BLOCK; do
	if grep -q "^${sym}=y" "${config}"; then
		pass "the built config has ${sym}=y"
	else
		fail "the built config lacks ${sym}=y: S05libra2-usbgadget would have no directory to create and the device would boot with no network. out/mainline predates round 13 - rebuild with ./mainline/build.sh"
	fi
done

# None of the three may be a module. The gadget is assembled by the sixth
# script in rcS, before anything that could modprobe on its behalf, and a
# function that is not there when the directory is created is a gadget that
# comes up missing half of itself with nothing to say so.
for sym in CONFIG_USB_CONFIGFS CONFIG_USB_F_ECM CONFIG_USB_F_MASS_STORAGE; do
	if grep -q "^${sym}=m" "${config}"; then
		fail "${sym} is a module; S05libra2-usbgadget loads nothing and would find no function to create"
	else
		pass "${sym} is not a module"
	fi
done

heading "the round 5a' diet reached the built config"

# Artefact side of the diet, item-99 guarded like everything else in this
# section: an out/mainline built before round 5a' still carries the fat
# (kobo_defconfig's PROVE_LOCKING suite, perf, io_uring, FUSE, builtin IPv6)
# and fails each line below; the failures name the one action and clear on
# the next ./mainline/build.sh. Off-state has to be checked here because the
# fragment's own build-time checker only reads assignments (the
# WATCHDOG_NOWAYOUT precedent). Only symbols nothing can re-select are
# asserted; the best-effort trims (RD_*, XZ_DEC, CRASH_DUMP) are not, so a
# Kconfig select can never turn this heading into a permanent failure.
for sym in PROVE_LOCKING LOCKDEP DEBUG_SPINLOCK PERF_EVENTS KALLSYMS_ALL \
	IO_URING FUSE_FS; do
	if grep -q "^CONFIG_${sym}=y" "${config}"; then
		fail "CONFIG_${sym} is still built in: out/mainline predates the round 5a' diet, rebuild with ./mainline/build.sh"
	else
		pass "CONFIG_${sym} is out of the built config"
	fi
done
if ! grep -q "^CONFIG_IPV6=y" "${config}"; then
	pass "IPv6 is absent from the built config"
else
	fail "CONFIG_IPV6 is still built in: out/mainline predates the round 5a' diet, rebuild with ./mainline/build.sh"
fi
if grep -q '^CONFIG_KALLSYMS=y' "${config}"; then
	pass "KALLSYMS survives the diet (oops text over SSH is the debugger here)"
else
	fail "the built config lost CONFIG_KALLSYMS=y: an unsymbolized oops on a consoleless device"
fi

heading "the built EPDC module carries the round 3b, 3e, 3g and 4 knobs"

# Artefact-side asserts, under the item-99 stale-artefact contract: an
# out/mainline built before the 0002 (buf_fmt), 0003 (force_wv_mode),
# 0004 (wb_field1/wb_field2) or 0005 (wb_mode) patch landed fails here,
# and that failure is the contract saying "rebuild before the field
# session". It clears on the next ./mainline/build.sh.
epdc_ko="$(find "${out}/modules" -name mxc_epdc_drm.ko | head -1)"
if [ -z "${epdc_ko}" ]; then
	skip "no mxc_epdc_drm.ko to inspect (its absence already failed above)"
elif ! command -v modinfo >/dev/null 2>&1; then
	skip "no modinfo here to read the module's parameters"
else
	# Read the parameter list ONCE into an array, then test membership.
	# These used to be one `modinfo ... | grep -q` pipeline per parameter,
	# which is the DEVIATIONS 208/210 hazard: under `set -o pipefail` such
	# a pipeline can report 141 when grep matches and exits while the
	# producer still has writes pending, and the else branch here says
	# "rebuild with ./mainline/build.sh", a cross-machine kernel build,
	# ordered at random. That is precisely the damage tests/57 was doing.
	# No pipeline, no such status, and one modinfo instead of six.
	mapfile -t parm_list < <(modinfo "${epdc_ko}" 2>/dev/null |
		sed -n 's/^parm:[[:space:]]*\([A-Za-z_0-9]*\):.*/\1/p')

	has_parm() {
		local p
		for p in "${parm_list[@]}"; do
			[ "${p}" = "$1" ] && return 0
		done
		return 1
	}

	# name:patch pairs. Each failure names the one action that fixes it.
	for spec in buf_fmt:0002 force_wv_mode:0003 wb_mode:0005 \
		update_trace:0010 extwb_build_v1:0011 mxcfb_du:0012 \
		auto_du:0013 defio_delay_ms:0014 mxcfb_gl16:0016 \
		conv_wide:0018 upd_cached:0028 defio_full_panel_gc16:0030 \
		pxp_convert:0034; do
		parm="${spec%%:*}"
		patch_no="${spec##*:}"
		if has_parm "${parm}"; then
			pass "mxc_epdc_drm.ko exposes the ${parm} parameter"
		else
			fail "mxc_epdc_drm.ko has no ${parm} parameter: out/mainline predates the ${patch_no} patch, rebuild with ./mainline/build.sh"
		fi
	done

	# One assert for the pair: 0004 adds both or neither, and a single
	# failure line names the one action (the rebuild) either way.
	if has_parm wb_field1 && has_parm wb_field2; then
		pass "mxc_epdc_drm.ko exposes the wb_field1 and wb_field2 parameters"
	else
		fail "mxc_epdc_drm.ko lacks wb_field1/wb_field2: out/mainline predates the 0004 patch, rebuild with ./mainline/build.sh"
	fi
fi

heading "round 14: a whole-panel deferred-io AUTO partial is cleaned, and a page turn is not"

# The launcher draws through the framebuffer and issues no ioctl, so it cannot
# ask for a waveform; patch 0024 took every AUTO partial to GL16, and the
# cleaning went with the flash. 0030 gives one class of update back to GC16:
# an AUTO partial whose damage rect is the whole panel AND which arrived
# through deferred-io. The three ways this could go wrong are the three things
# guarded here: catching KOReader's page turn, which looks identical from the
# rect (DEVIATIONS 334: 1680x1264, PARTIAL, AUTO, GL16 at 273 ms); catching
# something smaller than the whole frame and putting the flash back on a row
# highlight; and disturbing patch 0013's or 0022's two-level DU questions,
# which run before this one and must keep running.
patch30="0030-drm-mxc-epdc-defio-whole-panel-auto-is-gc16.patch"
p30file="${REPO}/mainline/patches/${patch30}"
assert_file "the round 14 whole-panel patch exists" "${p30file}"
assert_contains "and the series applies it" "${series_active}" "${patch30}"
p30_text="$(cat "${p30file}" 2>/dev/null || true)"

# THE DISCRIMINATOR, and it is the whole round. The two entry points are one
# caller wide each: mxc_epdc_send_single_update is the framebuffer damage path
# (mxc_epdc_drv.c:401 and :456) and mxc_epdc_send_explicit_update is the mxcfb
# ioctl (epdc_ioctl.c:318). The flag is set at the door, on the descriptor,
# and read where the waveform is chosen. Asserted by reading the argument each
# call site actually passes, rather than by trusting the prose.
assert_contains "0030 carries the path on the update descriptor" \
	"${p30_text}" "	bool defio;"
assert_contains "0030 records it at the entry point" \
	"${p30_text}" "upd_desc->defio = defio;"
implicit_arg="$(awk '/^\+.*WAVEFORM_MODE_AUTO, UPDATE_MODE_PARTIAL,$/ { getline l; sub(/^\+[[:space:]]*/, "", l); print l }' "${p30file}" 2>/dev/null || true)"
explicit_arg="$(awk '/^\+.*UPDATE_MODE_FULL : UPDATE_MODE_PARTIAL,$/ { getline l; sub(/^\+[[:space:]]*/, "", l); print l }' "${p30file}" 2>/dev/null || true)"
assert_eq "the deferred-io path declares itself deferred-io" "true);" "${implicit_arg}"
assert_eq "the mxcfb ioctl path declares itself not deferred-io" "false);" "${explicit_arg}"

# A MERGE MAY ONLY MOVE THE ANSWER TOWARDS GL16. Two updates that merge
# produce one descriptor, and if either half came through the ioctl the result
# is not a page change. Cleared beside the two fields upstream already
# collapses on disagreement, which is before the overlap test, so even a merge
# that FAILS cannot leave an ioctl update looking like a defio one.
assert_contains "0030 clears the flag when a merge sees an ioctl update" \
	"${p30_text}" "	if (!update_to_merge->defio)"
assert_contains "and clears it rather than setting it" \
	"${p30_text}" "		upd_desc_list->defio = false;"

# THE RECT IS THE DAMAGE RECT, not patch 0022's claimed box. They differ: on
# the b231 capture a 0,0 1680x1264 damage came out of the build as a
# 240,105 1312x1099 box. The question is "did the client replace the screen",
# and only the damage rect answers it.
assert_contains "0030 reads the damage rect off the descriptor" \
	"${p30_text}" "r = &desc->upd_data.update_region;"
if grep -qE -- '^\+.*build\.box' "${p30file}"; then
	fail "0030 reads patch 0022's claimed box: the box is what the build narrowed the submitted rect to, and a whole-panel page change routinely produces a smaller one"
else
	pass "0030 does not read the claimed box"
fi

# WHERE THE ARM SITS. Same place 0024 put the last rung, and for 0024's
# reason: resolving earlier takes AUTO away before the working-buffer build
# runs and switches patch 0022's second question off silently.
assert_contains "0030 resolves inside epdc_auto_register_mode, at the end of the AUTO chain" \
	"${p30_text}" "	if (epdc_defio_whole_panel(priv, update_mode, desc)) {"
assert_contains "and answers GC16 there, from the table rather than a literal 2" \
	"${p30_text}" "		return priv->wv_modes.mode_gc16;"

# 0013's DU arm and 0022's second question run BEFORE this and must survive
# it untouched, which is what keeps a full-panel TWO-LEVEL update -- the
# launcher's hand-over card, for instance -- on DU rather than GC16.
for untouched in "epdc_levels_bichrome" "epdc_extwb_auto_waveform"; do
	if grep -qE -- "^[-+].*${untouched}\(" "${p30file}"; then
		fail "0030 touches ${untouched}: the two-level questions are 0013's and 0022's, and a full-panel two-level update must still resolve to DU before this arm is ever asked"
	else
		pass "0030 leaves ${untouched} alone (a full-panel two-level update still picks DU)"
	fi
done

# ONE KNOB, AND IT IS NOT PATCH 0016'S. mxcfb_gl16 gates register mode 3,
# which has never been photographed through the external working buffer; this
# change takes none of that risk and must not be switched off by the retreat
# from mode 3. Equally it must not add a second gate for mode 3.
added_params="$(grep -cE -- '^\+.*module_param(_cb|_string)?\(' "${p30file}" 2>/dev/null || true)"
if [ "${added_params:-0}" = "1" ]; then
	pass "0030 adds exactly one module parameter"
else
	fail "0030 adds ${added_params:-0} module parameters; the round is one rule and one knob"
fi
assert_contains "the knob is defio_full_panel_gc16 and it defaults ON" \
	"${p30_text}" "static bool defio_full_panel_gc16 = true;"
assert_contains "and it is writable at runtime, so the bench A/B is one write" \
	"${p30_text}" "module_param(defio_full_panel_gc16, bool, 0644);"
if grep -qE -- '^[-+].*module_param\(mxcfb_gl16' "${p30file}"; then
	fail "0030 redeclares patch 0016's mxcfb_gl16: the mode-3 gate is 0016's and this change does not take mode-3 risk"
else
	pass "0030 leaves patch 0016's mxcfb_gl16 declaration alone"
fi

# The instrument contract: the submit line already carries wv, so a launcher
# page change reads wv=2 after this and wv=3 before it with no new line at all,
# and the five stage lines the 0010 contract names stay byte-identical.
if grep -qE -- '^\+.*"epdc-trace:' "${p30file}"; then
	fail "0030 adds a trace line: the submit line's wv already says which mode was chosen, and the 0010 instrument contract keeps the five stage lines byte-identical"
else
	pass "0030 adds no trace line (the submit line's wv already says which mode was chosen)"
fi

# One file. The DTS, the hardware layer and the ioctl surface are not in it:
# the flag is set in epdc_update.c's own wrappers around both entry points.
p30_files="$(grep -c '^+++ ' "${p30file}" 2>/dev/null || echo 0)"
if [ "${p30_files}" = "1" ]; then
	pass "0030 changes exactly one file"
else
	fail "0030 changes ${p30_files} files: the round is one rule in epdc_update.c"
fi

heading "the round 14 whole-panel rule, proven on the bench"

# The rule is arithmetic over six numbers and two booleans, so it does not
# have to be argued: it can be run. It is fenced between DEFIO-FULL markers
# and written with no kernel type in it precisely so that it can be lifted out
# of the shipped patch text, compiled natively and swept here, the way 0005's
# entry builder, 0018's conversion walks, 0022's claimed box, 0027's copy and
# 0028's allocator rule already are.
#
# The case that matters most is the one that must come out FALSE: KOReader's
# page turn, which is the same 1680x1264 AUTO partial as the launcher's page
# change and differs only in the door it came through. If that ever returns
# true, every page turn flashes and costs 70 ms more, which is the regression
# this whole line of work exists to avoid.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to run the whole-panel rule sweep"
elif [ ! -f "${p30file}" ]; then
	skip "no 0030 patch to extract the whole-panel rule from"
else
	df_dir="$(mktemp -d)"
	sed -n '/^[+ ]\/\* DEFIO-FULL-BEGIN/,/^[+ ]\/\* DEFIO-FULL-END/p' \
		"${p30file}" |
		sed -e '1d' -e '$d' -e '/^-/d' -e '/^@@/d' -e 's/^[+ ]//' \
			>"${df_dir}/rule.c"
	cat >"${df_dir}/main.c" <<'EOF'
#include <stdio.h>

#include "rule.c"

/*
 * This panel, in the driver's own coordinates: the mode's hdisplay and
 * vdisplay, which is what priv->epdc_mem_width and epdc_mem_height are
 * assigned from (mxc_epdc_drv.c:359-360) and what the trace prints as
 * "damage rect=0,0 1680x1264".
 */
#define PANEL_W 1680
#define PANEL_H 1264

static int bad;

/* the trace's own notation: x,y WxH, since that is what a capture reads */
static void want(const char *what, int expect, int enabled, int defio,
		 int partial, int x, int y, int w, int h)
{
	int got = epdc_defio_page_change(enabled, defio, partial,
					 x, y, x + w, y + h,
					 PANEL_W, PANEL_H);

	if (got != expect) {
		printf("%s: got %d, wanted %d\n", what, got, expect);
		bad = 1;
	}
}

int main(void)
{
	int y, h, x;

	/*
	 * THE TWO THAT LOOK IDENTICAL. Same rect, same update mode, same
	 * histogram; different door. DEVIATIONS 334 for the second one.
	 */
	want("launcher page change, 0,0 1680x1264 through deferred-io",
	     1, 1, 1, 1, 0, 0, 1680, 1264);
	want("KOReader page turn, 0,0 1680x1264 through the mxcfb ioctl",
	     0, 1, 0, 1, 0, 0, 1680, 1264);

	/* A FULL update is the scrub already and never asks this question. */
	want("a whole-panel deferred-io AUTO FULL", 0, 1, 1, 0, 0, 0, 1680, 1264);

	/* The knob off is patch 0024's answer exactly. */
	want("the same page change with defio_full_panel_gc16=N",
	     0, 0, 1, 1, 0, 0, 1680, 1264);

	/*
	 * Every other damage rect in docs/display-perf/round7m-pt/
	 * b0-baseline/trace.log, by name. Two of them are the near-misses
	 * a fraction rule would have caught: 1004 rows is 79 percent of
	 * the frame and 1225 is 97.
	 */
	want("a card opening across the page, 0,92 1680x1004",
	     0, 1, 1, 1, 0, 92, 1680, 1004);
	want("0,20 1680x1225", 0, 1, 1, 1, 0, 20, 1680, 1225);
	want("the round 7k keyboard band, 0,51 1680x1161",
	     0, 1, 1, 1, 0, 51, 1680, 1161);
	want("one key, 0,51 1680x117", 0, 1, 1, 1, 0, 51, 1680, 117);
	want("a row, 0,980 1680x116", 0, 1, 1, 1, 0, 980, 1680, 116);
	want("a KOReader menu, 239,105 1288x1053", 0, 1, 0, 1, 239, 105, 1288, 1053);

	/* One pixel short in each direction is short. */
	want("0,0 1680x1263", 0, 1, 1, 1, 0, 0, 1680, 1263);
	want("0,0 1679x1264", 0, 1, 1, 1, 0, 0, 1679, 1264);
	want("1,0 1679x1264", 0, 1, 1, 1, 1, 0, 1679, 1264);
	want("0,1 1680x1263", 0, 1, 1, 1, 0, 1, 1680, 1263);

	/*
	 * And the sweep, because a deferred-io damage rect is always full
	 * width and its height is a row span: every span the panel can
	 * produce, and exactly one of them is the whole frame.
	 */
	for (y = 0; y <= PANEL_H; y++) {
		for (h = 0; y + h <= PANEL_H; h++) {
			int expect = (y == 0 && h == PANEL_H);
			int got = epdc_defio_page_change(1, 1, 1, 0, y,
							 PANEL_W, y + h,
							 PANEL_W, PANEL_H);

			if (got != expect) {
				printf("full-width span %d..%d: got %d, wanted %d\n",
				       y, y + h, got, expect);
				bad = 1;
				y = PANEL_H + 1;
				break;
			}
		}
	}

	/* The width half, for completeness: nothing narrower counts. */
	for (x = 0; x <= PANEL_W; x += 1) {
		int got = epdc_defio_page_change(1, 1, 1, x, 0, PANEL_W,
						 PANEL_H, PANEL_W, PANEL_H);

		if (got != (x == 0)) {
			printf("x1=%d to the right edge: got %d, wanted %d\n",
			       x, got, x == 0);
			bad = 1;
			break;
		}
	}

	if (bad)
		return 1;
	printf("the launcher's page change is cleaned, KOReader's page turn is not, and of every full-width row span on this panel exactly one is the whole frame\n");
	return 0;
}
EOF
	if cc -O2 -o "${df_dir}/dftest" "${df_dir}/main.c" 2>"${df_dir}/cc.err"; then
		df_out="$("${df_dir}/dftest" 2>&1)" && df_rc=0 || df_rc=1
		if [ "${df_rc}" -eq 0 ]; then
			pass "the shipped rule fires on the whole frame through deferred-io and on nothing else"
		else
			fail "the round 14 whole-panel rule is WRONG: ${df_out}"
		fi
	else
		fail "the extracted whole-panel rule does not compile: $(head -1 "${df_dir}/cc.err")"
	fi
	rm -rf "${df_dir}"
fi

heading "round 19a: the PXP is claimed, clocked and read, and nothing calls it yet"

# 0033 is the survey's phase 0 (docs/display-parity/pxp-survey.md section 4):
# find pxp@20f0000, map it, clock it, soft reset it, read HW_PXP_VERSION and
# print it, and add a register dump to debugfs. NO UPDATE PATH CALLS IT. The
# things guarded here are the two that could hurt: a failure inside it
# reaching the EPDC's probe, so that a device with no PXP loses its panel;
# and the register header pretending the copied text is ours.
patch33="0033-drm-mxc-epdc-claim-the-pxp-and-read-its-version.patch"
p33file="${REPO}/mainline/patches/${patch33}"
patch34="0034-drm-mxc-epdc-convert-on-the-pxp-legacy-path.patch"
p34file="${REPO}/mainline/patches/${patch34}"
assert_file "the round 19a PXP bring-up patch exists" "${p33file}"
assert_file "the round 19a PXP conversion patch exists" "${p34file}"
assert_contains "and the series applies the bring-up" "${series_active}" "${patch33}"
assert_contains "and the series applies the conversion" "${series_active}" "${patch34}"
p33_text="$(cat "${p33file}" 2>/dev/null || true)"
p34_text="$(cat "${p34file}" 2>/dev/null || true)"

# IN ORDER, because 0034 patches the file 0033 creates and would not apply
# the other way round.
p33_line="$(printf '%s\n' "${series_active}" | grep -n "${patch33}" | cut -d: -f1)"
p34_line="$(printf '%s\n' "${series_active}" | grep -n "${patch34}" | cut -d: -f1)"
if [ -n "${p33_line}" ] && [ -n "${p34_line}" ] && [ "${p33_line}" -lt "${p34_line}" ]; then
	pass "the series applies the bring-up before the conversion"
else
	fail "0034 is listed before 0033: it patches the file 0033 creates"
fi

# TWO NEW FILES AND THE MAKEFILE THAT BUILDS THEM. A new source file that no
# Makefile names compiles into nothing and fails silently.
assert_contains "0033 adds epdc_pxp.c" "${p33_text}" \
	"+++ b/drivers/gpu/drm/mxc-epdc/epdc_pxp.c"
assert_contains "0033 adds epdc_pxp.h" "${p33_text}" \
	"+++ b/drivers/gpu/drm/mxc-epdc/epdc_pxp.h"
assert_contains "and the Makefile builds the new object" "${p33_text}" \
	"epdc_ioctl.o epdc_pxp.o"

# THE HEADER IS A COPY AND SAYS WHOSE. The register block comes out of
# drivers/media/platform/nxp/imx-pxp.h, so that file's SPDX line, its
# provenance line and the Freescale copyright come with it.
assert_contains "epdc_pxp.h keeps the copied file's SPDX line" "${p33_text}" \
	"+/* SPDX-License-Identifier: GPL-2.0+ */"
assert_contains "and the Freescale copyright above the registers" "${p33_text}" \
	"Copyright 2014-2015 Freescale Semiconductor, Inc. All Rights Reserved."
assert_contains "and says which file it was copied from" "${p33_text}" \
	"drivers/media/platform/nxp/imx-pxp.h"
# And it must not reach across the subsystem boundary for the original: our
# kernel does not build drivers/media at all (CONFIG_MEDIA_SUPPORT is unset),
# and no Makefile here grants that include path.
if grep -q -- '^+#include .*media/platform' "${p33file}"; then
	fail "0033 includes a header from drivers/media: CONFIG_MEDIA_SUPPORT is not set in this kernel and that path is not on any include list here"
else
	pass "0033 copies the registers rather than including across subsystems"
fi

# A MISSING PXP MUST NEVER COST THE PANEL. Every failure inside the bring-up
# is a dev_info and a NULL pointer, never a return value the EPDC's probe
# could fail on. mxc_epdc_pxp_probe returning void is what makes that
# checkable rather than merely claimed.
assert_contains "the bring-up cannot fail the EPDC's probe" "${p33_text}" \
	"void mxc_epdc_pxp_probe(struct mxc_epdc *priv);"
assert_contains "and a failed bring-up leaves the pointer NULL" "${p33_text}" \
	"priv->pxp = NULL;"
if grep -qE -- '^\+[[:space:]]*ret = mxc_epdc_pxp_probe' "${p33file}"; then
	fail "0033 assigns the bring-up's result: it must not be able to fail the EPDC's probe"
else
	pass "the EPDC's probe does not read a status from the bring-up"
fi

# THE SOFT RESET AND THE VERSION READ, which are the whole of phase 0's
# measurement: a version of 0 or 0xffffffff on the bench would say the clock
# is not really on and the mapping is reading air.
assert_contains "the block is soft reset before it is read" "${p33_text}" \
	"BM_PXP_CTRL_SFTRST"
assert_contains "and the reset waits for the block to gate its own clock" \
	"${p33_text}" "BM_PXP_CTRL_CLKGATE"
assert_contains "the version is read" "${p33_text}" "HW_PXP_VERSION"
assert_contains "and printed with both interrupt numbers" "${p33_text}" \
	"legacy irq %d, wfe irq %d (not requested)"

# ONE INTERRUPT IS TAKEN AND ONE IS ONLY READ. Line 102 is the WFE store
# line; nothing in this round or the next can raise it, and a handler on a
# level-triggered line with no source is a storm waiting for the round that
# adds one.
assert_contains "the legacy interrupt is requested" "${p33_text}" \
	"request_irq(pxp->irq_legacy"
if grep -q -- '^+.*request_irq(pxp->irq_wfe' "${p33file}"; then
	fail "0033 requests the WFE interrupt: nothing in this round can raise it and an unserviced level-triggered line is a storm"
else
	pass "0033 reads the WFE interrupt number without requesting it"
fi

# TEARDOWN, in the order that matters: the debugfs file reads through the
# mapping, so it goes before the unmap rather than being left to the DRM
# device's own recursive removal, which runs after mxc_epdc_remove returns.
for undo in "debugfs_remove(pxp->dbg_regs);" "free_irq(pxp->irq_legacy, pxp);" \
	"clk_disable_unprepare(pxp->clk);" "iounmap(pxp->base);"; do
	assert_contains "the teardown does ${undo}" "${p33_text}" "${undo}"
done

# AND IT TOUCHES NO EPDC REGISTER. 0033 and 0034 are about a different block
# at a different address; epdc_hw.c is where this driver's EPDC register
# writes live and neither patch may go near it.
for pf in "${p33file}" "${p34file}"; do
	if grep -q -- '^--- a/drivers/gpu/drm/mxc-epdc/epdc_hw.c' "${pf}"; then
		fail "$(basename "${pf}") touches epdc_hw.c, which is where this driver writes the EPDC's own registers"
	else
		pass "$(basename "${pf}") leaves epdc_hw.c alone"
	fi
	if grep -qE -- '^\+.*epdc_write\(priv, EPDC_' "${pf}"; then
		fail "$(basename "${pf}") adds an EPDC register write: the PXP is a different block at a different address"
	else
		pass "$(basename "${pf}") adds no EPDC register write"
	fi
done

heading "round 19a: the conversion on the PXP ships off, and refuses what it cannot do"

# THE DEFAULT. A bare "static bool pxp_convert;" is C for false, and with it
# false not one PXP register is written by any update and the CPU walk runs
# exactly as it has since round 4.
assert_contains "pxp_convert defaults to off" "${p34_text}" \
	"static bool pxp_convert;"
if grep -qE -- '^\+static bool pxp_convert = (true|1)' "${p34file}"; then
	fail "pxp_convert defaults to ON: nothing converted by this engine has been photographed on this panel"
else
	pass "pxp_convert is not defaulted on"
fi
assert_contains "and it is live at 0644, so the A/B is a write" "${p34_text}" \
	"module_param(pxp_convert, bool, 0644);"

# THE GUARDS, each of which is a refusal rather than a resolution.
assert_contains "internal working-buffer mode is refused" "${p34_text}" \
	"pxp_convert: refused, the working buffer is internal"
assert_contains "and 0028's cached update buffer is refused" "${p34_text}" \
	"pxp_convert: refused, upd_cached put the update buffer in cached kernel memory"
assert_contains "the external-WB guard is on the flag itself" "${p34_text}" \
	"if (!priv->wb_external) {"
assert_contains "and the cached-buffer guard on 0028's own field" "${p34_text}" \
	"if (priv->epdc_mem_cached) {"
# upd_cached and pxp_convert are mutually exclusive BY CONSTRUCTION: 0028's
# buffer is cached precisely because no device reads it, and the PXP is a
# device that writes it. One dev_warn_once, path off, CPU converts.
assert_contains "the refusals are said once rather than every update" \
	"${p34_text}" "dev_warn_once(priv->drm.dev,"

# THE SOURCE ADDRESS, which is this patch's deviation from its brief and is
# guarded here so that it cannot quietly become something else. The mxcfb
# ioctl path is served from the vmalloc'd fbdev shadow, so it has no DMA
# address to give and passes 0; the deferred-io path passes the GEM object's
# own dma_addr, because there the source really IS the GEM object.
#
# ROUND 19c CHANGED THE DRIVER AND NOT THIS PATCH, which is why these two
# assertions still read the way they do: 0035 gives the shadow a contiguous
# allocation of its own and rewrites the ioctl call site on top of 0034's
# text, so what is asserted here is 0034's own before-and-after, and the
# after is asserted in the round 19c block below.
assert_contains "the ioctl path passes no DMA address" "${p34_text}" \
	"info->screen_buffer, 0, priv,"
assert_contains "the deferred-io path passes the GEM object's" "${p34_text}" \
	"return gem->dma_addr;"
assert_contains "and a source without one converts on the CPU" "${p34_text}" \
	"if (!src_dma) {"
# The format is checked rather than assumed: the PXP is told RGB888, which is
# XRGB8888's byte order and nothing else's.
assert_contains "and a framebuffer that is not XRGB8888 does too" "${p34_text}" \
	"DRM_FORMAT_XRGB8888"

# THE TIMEOUT AND THE FALLBACK. The pass is synchronous because the client
# owns the source buffer again the moment the ioctl returns (DEVIATIONS 251),
# and a pass that does not answer inside the budget hands its update back to
# the CPU rather than losing it.
assert_contains "the pass is budgeted at 200 ms" "${p34_text}" \
	"#define EPDC_PXP_CONVERT_TIMEOUT_MS	200"
assert_contains "and waits on the interrupt's completion" "${p34_text}" \
	"wait_for_completion_timeout(&pxp->done,"
assert_contains "a timeout stands the engine down for the boot" "${p34_text}" \
	"pxp->healthy = false;"
assert_contains "and says so once" "${p34_text}" \
	"the PXP is stood down for this boot and the CPU converts from here"
# The fallback is the point: epdc_convert_on_pxp returns false and the caller
# runs the CPU walk over the same clip, so no update is ever lost.
assert_contains "a refused or failed pass falls back to the CPU walk" \
	"${p34_text}" "levels = epdc_from_rgb_y4(clip, vaddr, pitch,"

# NO CACHE MAINTENANCE, and for the same reason patch 0028 has none: both
# ends of this pass are write-combining memory no cache holds. A maintenance
# call appearing here would mean the argument had stopped being true.
for forbidden in "dma_sync_single" "dma_sync_sgtable" "dma_alloc_noncoherent" \
	"flush_cache" "__cpuc_flush" "dmac_map_area" "outer_clean_range"; do
	if grep -q -- "^+.*${forbidden}" "${p34file}"; then
		fail "0034 calls ${forbidden}: the source is a dma_alloc_wc GEM object and the destination is the dma_alloc_wc update buffer, so maintenance here would mean the argument is wrong"
	else
		pass "0034 does not reach for ${forbidden}"
	fi
done

# THE INSTRUMENT CONTRACT. The five 0010 stage lines and 0013's levels line
# are the stage table's input, so the PXP pass must sit BETWEEN "damage" and
# "levels" without touching either: that is what makes a before-and-after
# capture comparable column for column. The compare's own report is a line of
# its own, exactly as 0022 gave its box and its skip lines of theirs.
for stage in "epdc-trace: damage" "epdc-trace: build-start" \
	"epdc-trace: build-end" "epdc-trace: submit" \
	"epdc-trace: drive-complete" "epdc-trace: levels"; do
	if grep -q -- "^-.*${stage}" "${p34file}"; then
		fail "0034 modifies the trace line \"${stage}\": the before-and-after stage tables are no longer comparable across it"
	fi
done
pass "0034 leaves the five 0010 stage lines and 0013's levels line byte-identical"
assert_contains "the compare reports on a line of its own" "${p34_text}" \
	"epdc-trace: pxp-diff t=%llu"
# One new trace kind and no more. tools/page-turn-report.py ignores a kind it
# does not know, so a capture with these lines in it reads identically.
p34_new_trace="$(grep -oE -- '^\+.*"epdc-trace: [a-z-]+' "${p34file}" |
	sed -E 's/.*"epdc-trace: //' | sort -u | tr '\n' ' ')"
assert_eq "0034 adds exactly one new trace kind" "pxp-diff " "${p34_new_trace}"

# THE COMPARE IS ONE SHOT AND ARMS NOTHING BY DEFAULT.
assert_contains "the compare is armed through debugfs" "${p34_text}" \
	"\"pxp_diff\", 0644,"
assert_contains "and taking it disarms it" "${p34_text}" \
	"WRITE_ONCE(pxp->diff_armed, false);"
assert_contains "the scratch buffer is the clip's size and is freed" \
	"${p34_text}" "kvfree(scratch);"
assert_contains "and the line carries all four numbers" "${p34_text}" \
	"pixels=%zu maxdiff=%u nibbles=%u pxp_ns=%llu cpu_ns=%llu"

# WHAT PHASE A ALONE COSTS, asserted so that it cannot be quietly forgotten:
# the PXP says nothing about what it wrote, so the histogram is unknown and
# patch 0013's AUTO-to-DU question cannot fire on this path.
assert_contains "the histogram is unknown on the PXP path" "${p34_text}" \
	"levels = EPDC_LEVELS_UNKNOWN;"

heading "round 19a: the PXP's luminance row against the CPU walk, over the whole cube"

# The CSC2 row has to reproduce epdc_y4_from_rgb, not ITU BT.601, because
# that walk is what has produced every pixel this panel has shown since round
# 4 and a photograph leg comparing two different pictures would prove
# nothing. The walk computes (3 * r + 6 * g + b) / 10; its own comment names
# BT.601, which is 0.299 / 0.587 / 0.114, and the two are not the same thing.
#
# So the three coefficients are lifted out of 0034's PXP-CSC2 fence and the
# walk out of 0018's own CONV-WALK fence, and the two are swept against each
# other over ALL 16,777,216 colours rather than a sample. The PXP's internal
# rounding is not documented, so both models are checked: truncation and
# round to nearest.
if ! command -v cc >/dev/null 2>&1; then
	skip "no C compiler here to sweep the PXP's luminance row"
elif [ ! -f "${p34file}" ] || [ ! -f "${REPO}/mainline/patches/${patch18}" ]; then
	skip "no 0034 or 0018 patch to extract the two conversions from"
else
	csc_dir="$(mktemp -d)"
	sed -n '/^[+ ]\/\* PXP-CSC2-BEGIN/,/^[+ ]\/\* PXP-CSC2-END/p' "${p34file}" |
		sed -e '1d' -e '$d' -e '/^-/d' -e '/^@@/d' -e 's/^[+ ]//' \
			>"${csc_dir}/coef.c"
	sed -n '/^+\/\* CONV-WALK-BEGIN/,/^+\/\* CONV-WALK-END/p' \
		"${REPO}/mainline/patches/${patch18}" |
		sed -e '1d' -e '$d' -e '/^-/d' -e '/^@@/d' -e 's/^[+ ]//' \
			>"${csc_dir}/walks.c"
	cat >"${csc_dir}/main.c" <<'EOF'
#include <stdio.h>
typedef unsigned char u8;
typedef unsigned int u32;

struct drm_rect { int x1, y1, x2, y2; };

#include "walks.c"
#include "coef.c"

static int bad;

/* the CSC2 row as the register applies it: 8 fractional bits, clamped */
static int y_trunc(int r, int g, int b)
{
	int y = (EPDC_PXP_CSC2_A1 * r + EPDC_PXP_CSC2_A2 * g +
		 EPDC_PXP_CSC2_A3 * b) >> 8;

	return y > 255 ? 255 : y;
}

static int y_round(int r, int g, int b)
{
	int y = (EPDC_PXP_CSC2_A1 * r + EPDC_PXP_CSC2_A2 * g +
		 EPDC_PXP_CSC2_A3 * b + 128) >> 8;

	return y > 255 ? 255 : y;
}

int main(void)
{
	long long nib_t = 0, nib_r = 0, n = 0;
	int maxt = 0, maxr = 0;
	int r, g, b, v;

	/*
	 * UNITY GAIN, which is the property the whole choice rests on: the
	 * three weights sum to exactly 256, so nothing is brightened or
	 * darkened overall.
	 */
	if (EPDC_PXP_CSC2_A1 + EPDC_PXP_CSC2_A2 + EPDC_PXP_CSC2_A3 != 256) {
		printf("the three coefficients sum to %d, not 256\n",
		       EPDC_PXP_CSC2_A1 + EPDC_PXP_CSC2_A2 + EPDC_PXP_CSC2_A3);
		bad = 1;
	}

	/*
	 * THE GREY AXIS IS EXACT, and it is where an e-ink page's pixels
	 * actually live. Unity gain means r = g = b = v converts to v under
	 * either rounding, which is what the walk's (10 * v) / 10 does.
	 */
	for (v = 0; v <= 255; v++) {
		u32 px = ((u32)v << 16) | ((u32)v << 8) | (u32)v;
		u8 cpu = epdc_y4_from_rgb(px);

		if ((y_trunc(v, v, v) & 0xf0) != cpu ||
		    (y_round(v, v, v) & 0xf0) != cpu) {
			printf("grey %d: the walk says 0x%02x, the PXP row 0x%02x truncated and 0x%02x rounded\n",
			       v, cpu, y_trunc(v, v, v), y_round(v, v, v));
			bad = 1;
		}
	}

	for (r = 0; r <= 255; r++)
		for (g = 0; g <= 255; g++)
			for (b = 0; b <= 255; b++) {
				u32 px = ((u32)r << 16) | ((u32)g << 8) |
					 (u32)b;
				int cpu = (3 * r + 6 * g + b) / 10;
				int t = y_trunc(r, g, b);
				int q = y_round(r, g, b);
				int dt = t - cpu;
				int dq = q - cpu;

				/*
				 * The walk's own quantiser, read back out of
				 * the shipped patch rather than retyped: if
				 * the arithmetic above is not what
				 * epdc_y4_from_rgb does, the whole sweep is
				 * measuring the wrong thing.
				 */
				if ((epdc_y4_from_rgb(px) >> 4) != (cpu >> 4)) {
					printf("the CPU walk and (3r + 6g + b) / 10 disagree at %06x\n",
					       px);
					bad = 1;
				}

				if (dt < 0)
					dt = -dt;
				if (dq < 0)
					dq = -dq;
				if (dt > maxt)
					maxt = dt;
				if (dq > maxr)
					maxr = dq;
				if ((t >> 4) != (cpu >> 4))
					nib_t++;
				if ((q >> 4) != (cpu >> 4))
					nib_r++;
				n++;
			}

	/*
	 * The acceptance leg on the glass asks for a maximum Y8 difference
	 * of at most 2 and high-nibble mismatches under 0.5 percent of a
	 * real page. This is the whole uniform cube, which is far harsher
	 * than a page: every colour counts once, including the saturated
	 * ones no book contains.
	 */
	if (maxt > 2 || maxr > 2) {
		printf("the largest Y8 difference is %d truncated and %d rounded, over 2\n",
		       maxt, maxr);
		bad = 1;
	}
	if (100.0 * nib_t / n > 4.0 || 100.0 * nib_r / n > 4.0) {
		printf("the high nibble disagrees on %.3f%% truncated and %.3f%% rounded of the cube\n",
		       100.0 * nib_t / n, 100.0 * nib_r / n);
		bad = 1;
	}

	if (bad)
		return 1;
	printf("%lld colours: greys exact, max |dY8| %d truncated and %d rounded, high nibble differs on %.3f%% and %.3f%%\n",
	       n, maxt, maxr, 100.0 * nib_t / n, 100.0 * nib_r / n);
	return 0;
}
EOF
	if cc -O2 -o "${csc_dir}/csctest" "${csc_dir}/main.c" 2>"${csc_dir}/cc.err"; then
		csc_out="$("${csc_dir}/csctest" 2>&1)" && csc_rc=0 || csc_rc=1
		if [ "${csc_rc}" -eq 0 ]; then
			pass "the shipped CSC2 row reproduces the CPU walk: ${csc_out}"
		else
			fail "the round 19a CSC2 row is WRONG: ${csc_out}"
		fi
	else
		fail "the extracted CSC2 row does not compile: $(head -1 "${csc_dir}/cc.err")"
	fi
	rm -rf "${csc_dir}"
fi

heading "round 19a: the built module carries the PXP object and its knob"

# Artefact side, under the item-99 stale-artefact contract: an out/mainline
# built before 0033 and 0034 landed fails here, and that failure is the
# contract saying "rebuild before the field session".
if [ -z "${epdc_ko}" ]; then
	missing "no mxc_epdc_drm.ko to inspect for the PXP object"
elif ! command -v strings >/dev/null 2>&1; then
	skip "no strings here to read the module's text"
else
	ko_strings="$(strings "${epdc_ko}" 2>/dev/null || true)"

	# The bring-up's one boot line, which is the whole of phase 0's
	# evidence and which only exists if epdc_pxp.o was linked in.
	assert_contains "the module carries the PXP bring-up line" \
		"${ko_strings}" "legacy irq %d, wfe irq %d (not requested)"
	assert_contains "and the register dump's file name" \
		"${ko_strings}" "pxp_regs"
	assert_contains "and the compare's arming file" \
		"${ko_strings}" "pxp_diff"

	# THE CONVERT STAGE'S TWO ENDS, still one apiece. The stage table's
	# "convert" column is the interval between these two lines, so a
	# second copy of either would make an update's convert time
	# ambiguous, and none at all would make it absent.
	for fmt in "epdc-trace: damage t=%llu rect=%d,%d %dx%d" \
		"epdc-trace: levels t=%llu mask=0x%04x wv=%u"; do
		n="$(printf '%s\n' "${ko_strings}" | grep -cF -- "${fmt}" || true)"
		if [ "${n}" -eq 1 ]; then
			pass "the module carries \"${fmt%% t=*}\" exactly once"
		else
			fail "the module carries \"${fmt%% t=*}\" ${n} times, not once: the convert stage's boundaries have to be unambiguous"
		fi
	done
fi

heading "round 19c: the fbdev shadow is contiguous, and it is still cached"

# 0035 is the round 19c brief (docs/plans/round-19c-contiguous-shadow.md) and
# the line 0034's own header said it was waiting for. The explicit-ioctl door
# -- KOReader's page turns (DEVIATIONS 334) and every launcher paint since
# round 16a (DEVIATIONS 374) -- is served from the fbdev shadow, and while
# that shadow was drm_fbdev_ttm's vzalloc the PXP could not read it at all.
#
# THE ONE TRADE THIS ROUND MUST NOT MAKE is making the shadow write-combining
# to please the engine: DEVIATIONS 272 priced those reads at about 158 ns per
# pixel against about 21 cached, and the CPU walk is still the fallback and
# still the only path on a device whose PXP is down. So the assertions below
# are mostly about cacheability, on both sides of the mapping.
patch35="0035-drm-mxc-epdc-contiguous-cached-fbdev-shadow.patch"
p35file="${REPO}/mainline/patches/${patch35}"
assert_file "the round 19c contiguous-shadow patch exists" "${p35file}"
assert_contains "and the series applies it" "${series_active}" "${patch35}"
p35_text="$(cat "${p35file}" 2>/dev/null || true)"
# The added CODE, with the added COMMENTS dropped. The refusals below are
# about what this patch calls, and this patch's header and comments name
# every one of those calls in order to say why it does not make them; a plain
# grep over the diff would read the explanation as the offence.
p35_added_code="$(grep -E '^\+' "${p35file}" |
	grep -vE '^\+[[:space:]]*(\*[[:space:]]|\*$|/\*|//|\*/)' || true)"

# IN ORDER, because 0035 rewrites lines 0034 wrote and would not apply before
# it.
s35_line="$(grep -n "^${patch35}\$" "${series}" | cut -d: -f1)"
s34_line="$(grep -n "^${patch34}\$" "${series}" | cut -d: -f1)"
if [ -n "${s35_line}" ] && [ -n "${s34_line}" ] && [ "${s34_line}" -lt "${s35_line}" ]; then
	pass "the series applies 0034 before 0035"
else
	fail "the series does not apply 0034 before 0035: 0035 rewrites the call site 0034 wrote"
fi

# THE PROBE IS OURS NOW, and the shared helper is no longer named anywhere in
# the driver. Not a style point: while that symbol is still called, the
# shadow is still the vzalloc one and the whole round is inert.
assert_contains "the driver supplies its own fbdev probe" "${p35_text}" \
	"int mxc_epdc_fbdev_probe_shadow(struct drm_fb_helper *fb_helper,"
assert_contains "and the graft point calls it" "${p35_text}" \
	"+	ret = mxc_epdc_fbdev_probe_shadow(fb_helper, sizes);"
assert_contains "the call to the shared helper is removed" "${p35_text}" \
	"-	ret = drm_fbdev_ttm_driver_fbdev_probe(fb_helper, sizes);"
# The copied code keeps the file it came from, which is what makes the two
# diffable when the helper moves, and keeps that file's licence.
assert_contains "the copy carries drm_fbdev_ttm's own SPDX line" "${p35_text}" \
	"+// SPDX-License-Identifier: MIT"
assert_contains "and says where the text came from" "${p35_text}" \
	"THIS FILE IS A COPY of drivers/gpu/drm/drm_fbdev_ttm.c"
assert_contains "and the new object is built" "${p35_text}" \
	"epdc_ioctl.o epdc_pxp.o epdc_fbdev.o"

# THE ALLOCATION, and the two things about it that are the round.
assert_contains "the shadow is a contiguous DMA allocation" "${p35_text}" \
	"dma_alloc_pages(dev, size, &dma, DMA_TO_DEVICE, GFP_KERNEL);"
assert_contains "and its kernel mapping is the cached linear one" "${p35_text}" \
	"page_address(page)"
assert_contains "and it is freed by the allocator that made it" "${p35_text}" \
	"dma_free_pages(priv->drm.dev, priv->fbdev_shadow_size,"

# CACHED, AND IT MUST STAY CACHED. dma_alloc_wc and the coherent allocator
# both hand back memory no cache holds, and either of them here would be the
# regression this round exists to avoid. So they are refused by name.
for forbidden in "dma_alloc_wc" "dma_alloc_coherent" "dma_alloc_attrs" \
	"DMA_ATTR_WRITE_COMBINE" "DMA_ATTR_NON_CONSISTENT"; do
	if grep -qF -- "${forbidden}" <<<"${p35_added_code}"; then
		fail "0035 allocates the shadow with ${forbidden}: that is uncached or write-combining memory, and DEVIATIONS 272 prices the CPU walk over it at about 158 ns per pixel against about 21 cached"
	else
		pass "0035 does not reach for ${forbidden}"
	fi
done

# AND THE CLIENT'S OWN MAPPING MUST STAY CACHED TOO, which is the other half
# of the same question and the half a patch could get wrong quietly.
# fb_deferred_io_mmap() touches vm_page_prot exactly once, through
# pgprot_decrypted(), and this patch must not add a second toucher.
for forbidden in "pgprot_writecombine" "pgprot_noncached" "pgprot_dmacoherent" \
	"vm_page_prot"; do
	if grep -qF -- "${forbidden}" <<<"${p35_added_code}"; then
		fail "0035 sets ${forbidden} on the shadow's mapping: a client's reads back from its own mmap would stop being cached, which is the regression this round exists to avoid"
	else
		pass "0035 does not touch ${forbidden}"
	fi
done
# It must not have taken over mmap at all: the graft replaces four fb_ops and
# mmap is not one of them.
if grep -qE -- '^\+[[:space:]]*\.fb_mmap[[:space:]]*=' <<<"${p35_added_code}"; then
	if grep -qE -- '^\+[[:space:]]*\.fb_mmap[[:space:]]*=[[:space:]]*fb_deferred_io_mmap' <<<"${p35_added_code}"; then
		pass "0035 keeps fb_deferred_io_mmap as the mmap op"
	else
		fail "0035 installs an mmap op of its own: the page protection a client gets is fb_deferred_io_mmap's and must stay that way"
	fi
else
	pass "0035 adds no fb_mmap op of its own (FB_DEFAULT_DEFERRED_OPS still supplies it)"
fi
assert_contains "and it says what protection that mapping gets" "${p35_text}" \
	"pgprot_decrypted(vma->vm_page_prot)"

# fix.smem_start IS WHAT KEEPS DEFERRED I/O WORKING on a non-vmalloc shadow.
# fb_deferred_io_get_page() reaches the pages through
# pfn_to_page((smem_start + offs) >> PAGE_SHIFT) (fb_defio.c:136-137); without
# it the fault handler returns NULL and every write to the mapping is a
# SIGBUS.
assert_contains "fix.smem_start is set from the allocation's own page" \
	"${p35_text}" "info->fix.smem_start = page_to_phys(priv->fbdev_shadow_page);"
assert_contains "and only when there is one to set it from" "${p35_text}" \
	"if (priv->fbdev_shadow_page)"
assert_contains "and the length beside it is still the buffer's" "${p35_text}" \
	"info->fix.smem_len = screen_size;"
# THE PHYSICAL ADDRESS AND THE BUS ADDRESS ARE KEPT APART. fb_defio does
# arithmetic on physical memory; the PXP is given the dma_addr_t. They are the
# same number on this SoC and are not the same thing.
if grep -q -- '^+.*smem_start = .*fbdev_shadow_dma' <<<"${p35_added_code}"; then
	fail "0035 sets fix.smem_start from the bus address: fb_defio feeds it to pfn_to_page, which is arithmetic on physical memory"
else
	pass "fix.smem_start is not taken from the bus address"
fi
# No get_page hook, because the branch that already exists is the one wanted.
if grep -qE -- '^\+[[:space:]]*(fb_helper->fbdefio|info->fbdefio)?\.?get_page[[:space:]]*=' <<<"${p35_added_code}"; then
	fail "0035 installs an fb_deferred_io get_page hook: the smem_start branch is the one this design uses and a hook would hide which"
else
	pass "0035 adds no get_page hook to the deferred-io state"
fi

# THE FALLBACK, which is a fallback and not a knob. An 8.5 MB contiguous
# allocation comes out of CMA and a CMA that cannot give it at probe is a real
# state; falling back to vzalloc leaves the driver exactly what it was before
# this round, and it says so once.
assert_contains "a failed contiguous allocation falls back to vzalloc" \
	"${p35_text}" "shadow = vzalloc(size);"
assert_contains "and announces it" "${p35_text}" \
	"falling back to vzalloc"
assert_contains "and the fallback leaves the PXP no address" "${p35_text}" \
	"if (!priv->fbdev_shadow_dma || vaddr != priv->fbdev_shadow_virt)"
# NO MODULE PARAMETER, which is tests/56's own rule for 0024: the CPU path
# cannot tell which allocator won, so a knob would buy no A/B and would only
# leave the field photograph ambiguous about what it photographed.
if grep -qE -- '^\+(static )?(bool|int|uint) (shadow|fbdev)_' <<<"${p35_added_code}" ||
	grep -qE -- '^\+module_param' <<<"${p35_added_code}"; then
	fail "0035 adds a module parameter: the shadow is contiguous cached memory unconditionally, and a second knob would make the photograph leg meaningless"
else
	pass "0035 adds no module parameter for the allocation"
fi
# And 0034's own knob is untouched: this round does not open the glass gate.
if grep -qE -- '^[-+].*pxp_convert = (true|1)' "${p35file}"; then
	fail "0035 changes pxp_convert's default: the glass gate is 0034's and this round does not open it"
else
	pass "0035 leaves pxp_convert's default alone"
fi

# THE CLEAN, which is the whole cost of the design. It is on the PXP path and
# only there, it is guarded by the source being the cached shadow, and it is a
# clean rather than an invalidate because the PXP only reads this buffer.
assert_contains "the clip's rows are cleaned before the PXP reads them" \
	"${p35_text}" "dma_sync_single_for_device(priv->drm.dev, src_dma + offset, bytes,"
assert_contains "and cleaned rather than invalidated" "${p35_text}" \
	"DMA_TO_DEVICE);"
assert_contains "the clean is guarded by the source being cached" "${p35_text}" \
	"if (src_cached)"
assert_contains "and src_cached is threaded down from each door" "${p35_text}" \
	"bool src_cached,"
assert_contains "the deferred-io door passes false, having nothing to clean" \
	"${p35_text}" "false, priv);"
assert_contains "and the ioctl door passes true" "${p35_text}" \
	"true, priv,"
# ONE CALL AND NO MORE. A clean in the deferred-io path would mean the patch
# had stopped believing 0034's own argument that write-combining memory needs
# none; an invalidate anywhere would mean it had stopped believing this one.
n_sync="$(grep -cF -- 'dma_sync_single_for_device' <<<"${p35_added_code}" || true)"
if [ "${n_sync}" -eq 1 ]; then
	pass "0035 adds exactly one cache-maintenance call"
else
	fail "0035 adds ${n_sync} dma_sync_single_for_device calls, not one: the clean belongs on the PXP path and nowhere else"
fi
for forbidden in "dma_sync_single_for_cpu" "dma_sync_sgtable" "invalidate_dcache" \
	"__cpuc_flush" "dmac_unmap_area" "outer_inv_range"; do
	if grep -qF -- "${forbidden}" <<<"${p35_added_code}"; then
		fail "0035 calls ${forbidden}: the PXP reads this buffer and never writes it, so there is nothing to invalidate and an invalidate could throw away a client's own store"
	else
		pass "0035 does not reach for ${forbidden}"
	fi
done
assert_contains "and the absence of an invalidate is stated, not left to be noticed" \
	"${p35_text}" "NO INVALIDATE IS NEEDED AND NONE IS OMITTED"

# THE INSTRUMENT CONTRACT, exactly as 0034 had to meet it: the convert stage
# the probe reads is the interval between "damage" and "levels", so a
# before-and-after capture is only comparable column for column if neither
# line moved and the clean sits between them.
for stage in "epdc-trace: damage" "epdc-trace: build-start" \
	"epdc-trace: build-end" "epdc-trace: submit" \
	"epdc-trace: drive-complete" "epdc-trace: levels" \
	"epdc-trace: pxp-diff"; do
	if grep -q -- "^-.*${stage}" "${p35file}"; then
		fail "0035 modifies the trace line \"${stage}\": the before-and-after stage tables are no longer comparable across it"
	fi
done
pass "0035 leaves the five 0010 stage lines, 0013's levels line and 0034's pxp-diff line byte-identical"
p35_new_trace="$(grep -oE -- '^\+.*"epdc-trace: [a-z-]+' "${p35file}" |
	sed -E 's/.*"epdc-trace: //' | sort -u | tr '\n' ' ')"
assert_eq "0035 adds exactly one new trace kind" "pxp-clean " "${p35_new_trace}"
assert_contains "and it carries the bytes and the microseconds" "${p35_text}" \
	"pxp-clean t=%llu rows=%d bytes=%zu us=%lld"
assert_contains "on the same gate as the five stage lines" "${p35_text}" \
	"	if (update_trace)"

# THE FILES IT TOUCHES, so that a later edit cannot widen it quietly. Two new
# files, the Makefile that builds them, the struct that holds the handle, the
# two call sites and the signature they share.
p35_files="$(grep -c '^+++ b/' "${p35file}" || true)"
assert_eq "0035 touches eight files" "8" "${p35_files}"
for f in Makefile epdc_fbdev.c epdc_fbdev.h epdc_ioctl.c epdc_update.c \
	epdc_update.h mxc_epdc.h mxc_epdc_drv.c; do
	assert_contains "and one of them is ${f}" "${p35_text}" \
		"+++ b/drivers/gpu/drm/mxc-epdc/${f}"
done
# It stays out of the shared tree: a change under drivers/video or elsewhere
# in drivers/gpu/drm would mean it had stopped being a driver-local patch.
if grep -E '^\+\+\+ b/' "${p35file}" |
	grep -qv '^+++ b/drivers/gpu/drm/mxc-epdc/'; then
	fail "0035 changes a file outside drivers/gpu/drm/mxc-epdc: the fbdev probe is copied into this driver precisely so that no shared DRM or fbdev code has to move"
else
	pass "0035 touches nothing outside drivers/gpu/drm/mxc-epdc"
fi

heading "round 19c: the built module carries the shadow's own probe"

# Artefact side, under the item-99 stale-artefact contract: an out/mainline
# built before 0035 landed fails here, and that failure is the contract
# saying "rebuild before the field session".
if [ -z "${epdc_ko}" ]; then
	missing "no mxc_epdc_drm.ko to inspect for the contiguous shadow"
elif ! command -v strings >/dev/null 2>&1; then
	skip "no strings here to read the module's text"
else
	ko19c="$(strings "${epdc_ko}" 2>/dev/null || true)"

	# The allocator's two boot lines, which are the whole of this round's
	# evidence on a device and which only exist if epdc_fbdev.o was linked.
	assert_contains "the module carries the contiguous shadow's boot line" \
		"${ko19c}" "bytes of contiguous CACHED memory"
	assert_contains "and the vzalloc fallback's warning" \
		"${ko19c}" "falling back to vzalloc"

	# The clean's trace line, once: two copies would make a pass's clean
	# time ambiguous and none at all would make it unmeasurable, which is
	# the one number this design added.
	n="$(printf '%s\n' "${ko19c}" |
		grep -cF -- "epdc-trace: pxp-clean" || true)"
	if [ "${n}" -eq 1 ]; then
		pass "the module carries \"epdc-trace: pxp-clean\" exactly once"
	else
		fail "the module carries \"epdc-trace: pxp-clean\" ${n} times, not once: the clean's cost has to be unambiguous"
	fi

	# And 0034's own refusal line has been rewritten rather than left
	# claiming that the ioctl door always lands on the CPU, which stopped
	# being true with this patch.
	if printf '%s\n' "${ko19c}" |
		grep -qF -- "which is vmalloc'd and which the GEM copy trails by one deferred-io flush, so it always lands here"; then
		fail "the module still says the ioctl path always converts on the CPU: 0035 is the patch that stopped that being true"
	else
		pass "the module no longer claims the ioctl path always converts on the CPU"
	fi
fi

heading "round 19d: the working-buffer build on the WFE engine, off and refusing"

# 0036 is the round 19d brief (docs/plans/round-19d-pxp-phase-b.md) and the
# survey's phases B and C: the build the CPU has done since round 4 moves to
# the PXP's WFE engine, replayed from round 19b's generated tables, and
# HIST_B gives back the AUTO answer patch 0034 took away.
#
# The things guarded here are the ones that could hurt: a default that is not
# off, a register value typed by a person instead of read out of the tables,
# a refusal that quietly became a resolution, an interrupt requested on a boot
# that cannot raise it, a lazy scrub with nothing stopping LUT reuse, and the
# five trace lines the stage table is built from.
patch36="0036-drm-mxc-epdc-working-buffer-build-on-the-wfe-engine.patch"
p36file="${REPO}/mainline/patches/${patch36}"
assert_file "the round 19d WFE build patch exists" "${p36file}"
assert_contains "and the series applies it" "${series_active}" "${patch36}"
p36_text="$(cat "${p36file}" 2>/dev/null || true)"

# IN ORDER, because it patches the files 0033 and 0035 created or rewrote.
p35_line="$(printf '%s\n' "${series_active}" | grep -n "${patch35}" | cut -d: -f1)"
p36_line="$(printf '%s\n' "${series_active}" | grep -n "${patch36}" | cut -d: -f1)"
if [ -n "${p35_line}" ] && [ -n "${p36_line}" ] && [ "${p35_line}" -lt "${p36_line}" ]; then
	pass "the series applies 0036 after 0035"
else
	fail "0036 is listed before 0035: it patches files those patches wrote"
fi

# THE DEFAULT. A bare "static bool pxp_wfe;" is C for false, and with it false
# not one WFE register is written, no side buffer is allocated and the WFE
# interrupt is never requested.
assert_contains "pxp_wfe defaults to off" "${p36_text}" \
	"static bool pxp_wfe;"
if grep -qE -- '^\+static bool pxp_wfe = (true|1)' "${p36file}"; then
	fail "pxp_wfe defaults to ON: nothing this engine has built has been photographed on this panel"
else
	pass "pxp_wfe is not defaulted on"
fi
assert_contains "and it is live at 0644, so the A/B is a write" "${p36_text}" \
	"module_param(pxp_wfe, bool, 0644);"

# THE THREE REFUSALS the brief names, each a refusal rather than a resolution
# and each said once rather than every update.
assert_contains "internal working-buffer mode is refused" "${p36_text}" \
	"pxp_wfe: refused, the working buffer is internal"
assert_contains "0028's cached update buffer is refused" "${p36_text}" \
	"pxp_wfe: refused, upd_cached put the update buffer in cached kernel memory"
assert_contains "and 0027's cached shadow is refused" "${p36_text}" \
	"pxp_wfe: refused, extwb_cache and the engine cannot both write the working buffer"
assert_contains "the external-WB guard is on the flag itself" "${p36_text}" \
	"if (!priv->wb_external) {"
assert_contains "the cached-buffer guard on 0028's own field" "${p36_text}" \
	"if (priv->epdc_mem_cached) {"
assert_contains "and the shadow guard on 0027's own knob" "${p36_text}" \
	"if (extwb_cache) {"
assert_contains "the refusals are said once rather than every update" \
	"${p36_text}" "dev_warn_once(priv->drm.dev,"

# THE WFE INTERRUPT is requested by THIS patch and by no earlier one, and only
# when a pass actually wants it. 0033 deliberately read the number and left
# the line alone because nothing could raise it, and an unserviced
# level-triggered line is a storm.
assert_contains "0036 requests the WFE interrupt" "${p36_text}" \
	"request_irq(pxp->irq_wfe, epdc_pxp_wfe_irq"
for pf in "${p33file}" "${p34file}" "${p35file}"; do
	if grep -q -- '^+.*request_irq(pxp->irq_wfe' "${pf}"; then
		fail "$(basename "${pf}") requests the WFE interrupt: 0036 is the first patch with anything that can raise it"
	else
		pass "$(basename "${pf}") still leaves the WFE interrupt alone"
	fi
done
# Taken lazily, on the first pass, so a kernel that never sets pxp_wfe never
# takes the line at all; and handed back only if it was ever taken.
assert_contains "the line is taken on the first pass rather than at probe" \
	"${p36_text}" "if (pxp->wfe_irq_taken)"
assert_contains "and handed back only if it was taken" "${p36_text}" \
	"free_irq(pxp->irq_wfe, pxp);"
# The waiter must not wake on the y4c channel alone: CH0 is the side buffer
# and CH1 is the working buffer, so returning on CH0 would hand the EPDC a
# buffer still being written.
assert_contains "the waiter wakes on the combined store or on both channels" \
	"${p36_text}" "BM_PXP_IRQ_WFE_B_CH0_STORE_IRQ) &&"

# THE TIMEOUT AND THE FALLBACK, patch 0034's shape exactly.
assert_contains "the pass is budgeted at 200 ms" "${p36_text}" \
	"#define EPDC_PXP_WFE_TIMEOUT_MS		200"
assert_contains "and waits on the WFE interrupt's completion" "${p36_text}" \
	"wait_for_completion_timeout(&pxp->wfe_done,"
assert_contains "a timeout resets the block before the CPU rebuilds" \
	"${p36_text}" "epdc_pxp_soft_reset(pxp);"
assert_contains "and stands the engine down for the boot" "${p36_text}" \
	"the PXP is stood down for this boot and the CPU builds from here"
# The fallback is the point: the build function returns false and
# epdc_submit_work_func runs epdc_extwb_build over the same rect.
assert_contains "a refused or failed pass falls back to the CPU build" \
	"${p36_text}" "} else if (priv->wb_external) {"
assert_contains "and the CPU build is still called with its own arguments" \
	"${p36_text}" "&build, NULL);"

heading "round 19d: every register value comes from the generated tables"

# THE TABLES ARE INCLUDED BY PATH AND NOT RETYPED. The copy the patch adds to
# the kernel tree must be the generated file, and the ONE difference it is
# allowed is the comment-terminator substitution without which the file does
# not compile at all (the vendor's own inline comment inside a block comment,
# pxp_dma_v3.c:3875). Anything else is a hand edit of a generated file.
assert_contains "the tables are included by path" "${p36_text}" \
	"+#include \"pxp_wfe_v3p_tables.h\""
gen_tables="${REPO}/mainline/src/pxp-tables/pxp_wfe_v3p_tables.h"
if [ ! -f "${gen_tables}" ]; then
	fail "mainline/src/pxp-tables/pxp_wfe_v3p_tables.h is missing: 0036 replays it"
else
	tdir="$(mktemp -d)"
	# the copy as the patch adds it, with the leading '+' stripped
	sed -n '/^+++ b\/drivers\/gpu\/drm\/mxc-epdc\/pxp_wfe_v3p_tables.h$/,/^diff /p' \
		"${p36file}" | sed -e '1,2d' -e '/^diff /d' -e '/^-/d' \
		-e 's/^+//' >"${tdir}/copy.h"
	sed -e 's:/\*TODO check\*/:/ *TODO check* /:' "${gen_tables}" \
		>"${tdir}/want.h"
	if [ ! -s "${tdir}/copy.h" ]; then
		fail "0036 adds no pxp_wfe_v3p_tables.h: the replay has no tables"
	elif diff -q "${tdir}/want.h" "${tdir}/copy.h" >/dev/null 2>&1; then
		pass "the tables 0036 adds are the generated file, to one comment-terminator substitution"
	else
		fail "the tables 0036 adds are NOT the generated file: $(diff "${tdir}/want.h" "${tdir}/copy.h" | head -4 | tr '\n' ' ')"
	fi
	rm -rf "${tdir}"
fi

# AND NO OFFSET IS TYPED OUTSIDE THEM. Every HW_PXP_WFE_B_*, HW_PXP_WFB_*,
# HW_PXP_ALU_B_* and HW_PXP_HIST_* offset this driver writes comes out of the
# tables, so no line the patch adds outside the tables file may name one.
p36_outside="$(awk '
	/^\+\+\+ b\/drivers\/gpu\/drm\/mxc-epdc\/pxp_wfe_v3p_tables\.h$/ { skip = 1; next }
	/^\+\+\+ b\// { skip = 0 }
	skip == 0 && /^\+/ { print }
' "${p36file}")"
for typed in "HW_PXP_WFE_B_" "HW_PXP_WFB_" "HW_PXP_ALU_B_" "HW_PXP_HIST_"; do
	if printf '%s\n' "${p36_outside}" | grep -q -- "${typed}"; then
		fail "0036 names ${typed}... outside the generated tables: every offset of those blocks must come from the tables"
	else
		pass "no ${typed}... offset is typed outside the tables"
	fi
done
# And no bare hexadecimal register value is written to the engine either: the
# writes outside the tables go through named BF_ macros or through a table
# entry's own .off and .val.
if printf '%s\n' "${p36_outside}" | grep -qE 'epdc_pxp_write\(pxp, 0x'; then
	fail "0036 writes a literal offset to the PXP: every offset comes from the tables"
else
	pass "no literal PXP offset is written outside the tables"
fi

# THE FIELD MACROS ARE A COPY AND SAY WHOSE, and every line of the copy is
# checked against the vendor's own header in the build volume.
assert_contains "0036 adds the field-macro subset" "${p36_text}" \
	"+++ b/drivers/gpu/drm/mxc-epdc/pxp_wfe_v3p_regs.h"
assert_contains "it keeps the copied file's copyright" "${p36_text}" \
	"Copyright 2014-2015 Freescale Semiconductor, Inc. All Rights Reserved."
assert_contains "and says which file it was copied from" "${p36_text}" \
	"drivers/dma/pxp/regs-pxp_v3.h"
if grep -q -- '^+#include .*regs-pxp_v3.h' "${p36file}"; then
	fail "0036 includes the vendor's regs-pxp_v3.h: that tree is not this kernel and is on no include path here"
else
	pass "0036 copies the field macros rather than including the vendor tree"
fi

# The vendor drop lives in the build volume, at the path tests/88 already
# reads it from; an override is honoured for a bench that keeps it elsewhere.
vregs="${LIBRA2_VENDOR_PXP_REGS:-/build/kernel-src/drivers/dma/pxp/regs-pxp_v3.h}"
if [ ! -f "${vregs}" ]; then
	missing "no vendor regs-pxp_v3.h at ${vregs} to check the copied field macros against"
else
	rdir="$(mktemp -d)"
	sed -n '/^+\/\* WFE-REGS-BEGIN/,/^+\/\* WFE-REGS-END/p' "${p36file}" |
		sed -e '1d' -e '$d' -e 's/^+//' >"${rdir}/copy.h"
	bad=0
	total=0
	while IFS= read -r line; do
		[ -n "${line}" ] || continue
		total=$((total + 1))
		grep -qxF -- "${line}" "${vregs}" || {
			bad=$((bad + 1))
			[ "${bad}" -gt 3 ] || printf '    not in the vendor header: %s\n' "${line}"
		}
	done <"${rdir}/copy.h"
	if [ "${total}" -eq 0 ]; then
		fail "the WFE-REGS fence in 0036 is empty: the field macros are not carried"
	elif [ "${bad}" -eq 0 ]; then
		pass "all ${total} copied field-macro lines appear verbatim in the vendor's regs-pxp_v3.h"
	else
		fail "${bad} of ${total} copied field-macro lines are not in the vendor's regs-pxp_v3.h"
	fi
	rm -rf "${rdir}"
fi

heading "round 19d: the lazy scrub, the clear pass and the new invariant"

# PATCH 0005'S INVARIANT WEAKENS, and the thing that makes that safe is that
# a completed LUT the engine built is not available again until its entries
# have been swept. Both halves are asserted: the record and the two readers.
assert_contains "completed engine-built LUTs go into the unswept set" \
	"${p36_text}" "priv->extwb_luts_unscrubbed |= 1ULL << i;"
assert_contains "and CPU-built LUTs are still scrubbed on the spot" \
	"${p36_text}" "epdc_extwb_scrub_lut(priv, i);"
assert_contains "the chooser treats an unswept LUT as used" "${p36_text}" \
	"used_luts |= priv->extwb_luts_unscrubbed;"
assert_contains "and so does the availability test" "${p36_text}" \
	"(u32)priv->extwb_luts_unscrubbed) != 0xFFFFFFFE)"
# THE CLEAR PATH EXISTS, on the engine and on the CPU behind it. Without the
# CPU twin a stood-down engine is a deadlock and then a corruption.
assert_contains "the engine's full-screen clear pass exists" "${p36_text}" \
	"static bool epdc_extwb_clear_on_wfe(struct mxc_epdc *priv, u64 pending)"
assert_contains "it is the lut_cleanup variant of the tables" "${p36_text}" \
	"pass.lut_cleanup = true;"
assert_contains "and it fetches the black buffer, as the vendor's does" \
	"${p36_text}" "pass.upd_paddr = priv->pxp_black_phys;"
assert_contains "the CPU twin exists for a stood-down engine" "${p36_text}" \
	"static void epdc_extwb_scrub_all(struct mxc_epdc *priv, u64 pending)"
assert_contains "and the release runs one or the other" "${p36_text}" \
	"if (!epdc_extwb_clear_on_wfe(priv, pending))"

heading "round 19d: WFE complete, then UPD_CTRL, and the trace the probe reads"

# THE ORDERING IS THE VENDOR'S AND MUST NOT BE REORDERED. The pass is
# synchronous, so the ordering is structural: the build call returns before
# epdc_submit_work_func reaches epdc_set_update_area, which is the only
# writer of the update area, and epdc_submit_update writes EPDC_UPD_CTRL
# after that. Asserted textually, the way 0005's order already is: in the
# patched function, the WFE build call must appear before the update-area
# call, which must appear before the submit.
# The three calls are in one function, epdc_submit_work_func, and only the
# first of them is a line this patch adds, so the order is checked in the
# PATCHED TREE rather than in the diff: the update area and the submit are
# context this patch does not touch and would not appear in a hunk at all.
mlsrc36="${LIBRA2_MAINLINE_SRC:-/build/mainline-src}"
swfile="${mlsrc36}/drivers/gpu/drm/mxc-epdc/epdc_update.c"
if [ ! -f "${swfile}" ]; then
	missing "no patched epdc_update.c at ${swfile} to check the WFE-then-UPD_CTRL order in"
else
	wfe_at="$(grep -n 'epdc_extwb_build_on_wfe(priv, &adj_update_region,' "${swfile}" | tail -1 | cut -d: -f1)"
	area_at="$(grep -n 'epdc_set_update_area(priv, update_addr,' "${swfile}" | tail -1 | cut -d: -f1)"
	submit_at="$(grep -n 'epdc_submit_update(priv, upd_data_list->lut_num,' "${swfile}" | tail -1 | cut -d: -f1)"
	if [ -z "${wfe_at}" ]; then
		fail "the patched epdc_update.c has no WFE build call: 0036 is not applied in ${mlsrc36}"
	elif [ -n "${area_at}" ] && [ -n "${submit_at}" ] &&
		[ "${wfe_at}" -lt "${area_at}" ] && [ "${area_at}" -lt "${submit_at}" ]; then
		pass "the WFE pass completes before the update area and EPDC_UPD_CTRL are written"
	else
		fail "0036 reorders the submit path: the vendor's order is WFE complete, then the update area, then EPDC_UPD_CTRL"
	fi
fi

# The pass is synchronous, which is what makes the order above structural
# rather than conventional.
assert_contains "the pass is synchronous" "${p36_text}" \
	"if (mxc_epdc_pxp_wfe(priv, &pass, &res)) {"

# THE FIVE 0010 STAGE LINES AND 0013'S LEVELS LINE stay byte-identical, so a
# before-and-after capture reads column for column. The build-start and
# build-end pair the WFE path emits is the SAME text: it has to be, or the
# build stage disappears from the table when the engine is on.
for stage in "epdc-trace: damage" "epdc-trace: submit" \
	"epdc-trace: drive-complete" "epdc-trace: levels"; do
	if grep -q -- "^-.*${stage}" "${p36file}"; then
		fail "0036 removes the trace line \"${stage}\": the before-and-after stage tables are no longer comparable across it"
	fi
done
pass "0036 removes none of the stage lines the probe reads"
assert_contains "the WFE path emits the same build-start line" "${p36_text}" \
	"epdc-trace: build-start t=%llu lut=%u rect=%d,%d %dx%d"
assert_contains "and the same build-end line" "${p36_text}" \
	"epdc-trace: build-end t=%llu lut=%u claimed=%d collisions=0x%llx"
# Three new kinds and no more; tools/page-turn-report.py ignores a kind it
# does not know, so a capture with these in it reads identically.
p36_new_trace="$(grep -oE -- '^\+.*"epdc-trace: [a-z-]+' "${p36file}" |
	sed -E 's/.*"epdc-trace: //' | sort -u | tr '\n' ' ')"
assert_eq "0036 adds exactly the three new trace kinds" \
	"build-end build-start wfe-clear wfe-diff wfe-diff-entry wfe-pass " \
	"${p36_new_trace}"

heading "round 19d: the compare is one shot, and AUTO comes back from HIST_B"

# THE INSTRUMENT. One write arms one comparison, and the line carries every
# number the acceptance leg asks for: the two spans that must agree, the one
# the survey says is the engine's own, and the microseconds of each path.
assert_contains "the compare is armed through debugfs" "${p36_text}" \
	"\"wfe_diff\", 0644,"
assert_contains "and taking it disarms it" "${p36_text}" \
	"WRITE_ONCE(pxp->wfe_diff_armed, false);"
assert_contains "the CPU leg builds into a scratch copy" "${p36_text}" \
	"memcpy(scratch, priv->working_buffer_virt,"
assert_contains "and the scratch is freed" "${p36_text}" "vfree(scratch);"
assert_contains "the line carries all six numbers" "${p36_text}" \
	"compared=%u low=%u lut=%u pts_only=%u engine_us=%llu cpu_us=%llu"
assert_contains "and the first differing entries carry their coordinates" \
	"${p36_text}" "i=%u at=%u,%u engine=0x%04x cpu=0x%04x"
assert_contains "the armed update's own collision answer is put back" \
	"${p36_text}" "priv->extwb_colliding_luts = saved_luts;"

# PHASE C. The vendor's ladder, with 0013's two knobs still standing and the
# sixteen-level rung left to 0024 and round 14.
assert_contains "the operator pin still wins" "${p36_text}" \
	"if (waveform_mode != WAVEFORM_MODE_AUTO || force_wv_mode >= 0)"
assert_contains "the DU rung is 0013's, gated by auto_du" "${p36_text}" \
	"if (!auto_du)"
assert_contains "the four-level rung goes behind 0016's gate" "${p36_text}" \
	"if (!mxcfb_gl16)"
assert_contains "and the sixteen-level rung stays AUTO for 0024 and round 14" \
	"${p36_text}" "if (hist_status & 0x8) {"
# HIST_A's victims land in the field the resubmission lists already read.
assert_contains "HIST_A's victims become the collision mask" "${p36_text}" \
	"priv->extwb_colliding_luts = res.victim_luts & ~1ULL;"
assert_contains "and the collision box is rebased onto the update's rect" \
	"${p36_text}" "rect->x1 + res.coll_min_x,"

# THE 8X8 MATRIX IS NOT CARRIED. The brief asked for it; it belongs to
# pxp_wfe_b_configure, the REAGL pass, and no WFE-A path in the vendor
# uploads it. A copy of the vendor's array appearing here later without its
# copyright is the thing this catches.
if grep -q -- '^+.*active_matrix_data_8x8\[' "${p36file}"; then
	if grep -q -- '^+.*Freescale' "${p36file}"; then
		pass "the sram array is carried and carries a copyright line"
	else
		fail "0036 carries active_matrix_data_8x8 without the vendor's copyright"
	fi
else
	pass "the sram array is NOT carried: it belongs to the REAGL pass, which no WFE-A path uploads"
fi

# AND IT TOUCHES NO EPDC REGISTER WRITE. The PXP is a different block at a
# different address; epdc_hw.c is where this driver writes the EPDC's own
# registers.
if grep -q -- '^--- a/drivers/gpu/drm/mxc-epdc/epdc_hw.c' "${p36file}"; then
	fail "0036 touches epdc_hw.c, which is where this driver writes the EPDC's own registers"
else
	pass "0036 leaves epdc_hw.c alone"
fi
if grep -qE -- '^\+.*epdc_write\(priv, EPDC_' "${p36file}"; then
	fail "0036 adds an EPDC register write: this round programmes the PXP and reads the EPDC's LUT status, nothing more"
else
	pass "0036 adds no EPDC register write"
fi
# And it stays inside this driver.
if grep -E '^\+\+\+ b/' "${p36file}" |
	grep -qv '^+++ b/drivers/gpu/drm/mxc-epdc/'; then
	fail "0036 changes a file outside drivers/gpu/drm/mxc-epdc"
else
	pass "0036 touches nothing outside drivers/gpu/drm/mxc-epdc"
fi

heading "round 19d: the built module carries the engine and its knob"

# Artefact side, under the item-99 stale-artefact contract: an out/mainline
# built before 0036 landed fails here, and that failure is the contract
# saying "rebuild before the field session".
if [ -z "${epdc_ko}" ]; then
	missing "no mxc_epdc_drm.ko to inspect for the WFE engine"
elif ! command -v strings >/dev/null 2>&1; then
	skip "no strings here to read the module's text"
else
	ko19d="$(strings "${epdc_ko}" 2>/dev/null || true)"

	assert_contains "the module carries the engine's boot line" \
		"${ko19d}" "the working-buffer build moves to the WFE engine"
	assert_contains "and the compare's arming file" "${ko19d}" "wfe_diff"
	assert_contains "and the parameter's description" "${ko19d}" \
		"build the working buffer on the PXP's WFE engine"

	# The build stage's two ends, still one apiece even though two paths
	# now emit them: the stage table's "working buffer build" column is
	# the interval between them, and the format string is shared, so the
	# module must carry each exactly once.
	for fmt in "epdc-trace: build-start" "epdc-trace: build-end"; do
		n="$(printf '%s\n' "${ko19d}" | grep -cF -- "${fmt}" || true)"
		if [ "${n}" -eq 1 ]; then
			pass "the module carries \"${fmt}\" exactly once"
		else
			fail "the module carries \"${fmt}\" ${n} times, not once: the build stage's boundaries have to be unambiguous"
		fi
	done

	# The pass's own line, once.
	n="$(printf '%s\n' "${ko19d}" | grep -cF -- "epdc-trace: wfe-pass" || true)"
	if [ "${n}" -eq 1 ]; then
		pass "the module carries \"epdc-trace: wfe-pass\" exactly once"
	else
		fail "the module carries \"epdc-trace: wfe-pass\" ${n} times, not once"
	fi
fi

heading "round 19d-2: the WFE side buffers are taken on first use, or refused loudly"

# 0037 is one defect and its fix. Patch 0036's WFE path could never run on any
# boot: it allocated the y4c and black side buffers as the display pipe came
# up and only when priv->pxp was already present, and patch 0033 brings the
# PXP up at the END of probe, after drm_client_setup, deliberately
# (DEVIATIONS 389). The pipe comes up inside that same probe, so priv->pxp was
# NULL at every pipe enable, the pair was allocated on no boot at all, and
# epdc_wfe_usable refused every pass the parameter asked for. Measured on
# build 328 with pxp_wfe=1 in /etc/modprobe.d, where the refusal prints a
# second BEFORE the PXP announces itself.
#
# The things guarded here are the ones that could hurt: a default that moved,
# an allocation that still consults priv->pxp, a failure that retries on every
# page turn instead of refusing, a buffer allocated and never freed, and a
# patch that took the chance to touch the pass itself.
patch37="0037-drm-mxc-epdc-wfe-side-buffers-on-first-use.patch"
p37file="${REPO}/mainline/patches/${patch37}"
assert_file "the round 19d-2 side-buffer patch exists" "${p37file}"
assert_contains "and the series applies it" "${series_active}" "${patch37}"
p37_text="$(cat "${p37file}" 2>/dev/null || true)"

# IN ORDER, because every line it changes is a line 0036 wrote.
p36_line="$(printf '%s\n' "${series_active}" | grep -n "${patch36}" | cut -d: -f1)"
p37_line="$(printf '%s\n' "${series_active}" | grep -n "${patch37}" | cut -d: -f1)"
if [ -n "${p36_line}" ] && [ -n "${p37_line}" ] && [ "${p36_line}" -lt "${p37_line}" ]; then
	pass "the series applies 0037 after 0036"
else
	fail "0037 is listed before 0036: every line it changes is a line 0036 wrote"
fi

# THE GUARD MOVED WITH THE ROUND, and the series file has to say so as well as
# the block at the top of this file: 0037 spends the round 3c held slot,
# because it is what makes a different engine able to write the entries the
# panel is driven from at all, and 0038 is the held slot now.
assert_contains "the series records the guard moving to 0038" \
	"$(cat "${series}" 2>/dev/null || true)" "The guard goes to 0038."

# NO DEFAULT MOVES. This patch is a fix to an allocation and nothing else: it
# must not touch pxp_wfe's default, its mode, or the parameter at all.
if grep -qE -- '^[-+].*static bool pxp_wfe' "${p37file}"; then
	fail "0037 changes pxp_wfe's declaration: the knob still has to ship 0, and this patch is about when a buffer is allocated"
else
	pass "0037 leaves pxp_wfe's default alone"
fi
if grep -qE -- '^[-+].*module_param\(pxp_wfe' "${p37file}"; then
	fail "0037 changes pxp_wfe's module_param: the knob is 0644 and stays 0644"
else
	pass "0037 leaves pxp_wfe's 0644 mode alone"
fi

# THE DEFECT IS QUOTED IN THE HEADER, both lines, verbatim, because the patch
# that fixes a measured defect should carry the measurement.
assert_contains "the header quotes the refusal it fixes" "${p37_text}" \
	"pxp_wfe: refused, the y4c and black side buffers were not allocated as the pipe came up; building on the CPU"
assert_contains "and the PXP bring-up line that printed a second later" \
	"${p37_text}" \
	"pxp: version 3.0.0 at /soc/bus@2000000/pxp@20f0000, legacy irq 265, wfe irq 266 (not requested)"

# THE PIPE-UP ALLOCATION IS GONE, both the call and the priv->pxp condition
# that made it a no-op. These are the two removals the fix consists of.
assert_contains "the pipe-enable call is removed" "${p37_text}" \
	"-	mxc_epdc_pxp_wfe_bufs_alloc(priv);"
assert_contains "and the condition that could never be true with it" \
	"${p37_text}" \
	"-	if (!pxp_wfe || !priv->wb_external || !priv->pxp)"

# ON THE FIRST-USE PATH INSTEAD, which is the shape 0036 already uses one line
# below for the WFE interrupt.
assert_contains "the allocator becomes a first-use ensure" "${p37_text}" \
	"+static bool epdc_wfe_bufs_ensure(struct mxc_epdc *priv)"
assert_contains "already-allocated is the first thing it answers" "${p37_text}" \
	"+	if (priv->pxp_y4c_virt && priv->pxp_black_virt)"
assert_contains "and the gate calls it" "${p37_text}" \
	"+	return epdc_wfe_bufs_ensure(priv);"
assert_contains "behind the readiness check that takes the interrupt" \
	"${p37_text}" "+	if (!mxc_epdc_pxp_wfe_ready(priv))"

# IN THE PATCHED TREE, because the absence of a call is not a hunk: no caller
# of the old pipe-up allocator may be left anywhere in the driver, and the
# allocation itself must no longer read priv->pxp.
mlsrc37="${LIBRA2_MAINLINE_SRC:-/build/mainline-src}"
d37="${mlsrc37}/drivers/gpu/drm/mxc-epdc"
if [ ! -f "${d37}/epdc_update.c" ]; then
	missing "no patched epdc_update.c at ${d37} to check the first-use allocation in"
else
	if grep -rq 'mxc_epdc_pxp_wfe_bufs_alloc' "${d37}"; then
		fail "the patched tree still names mxc_epdc_pxp_wfe_bufs_alloc: the pipe-up allocation is what could never see the PXP"
	else
		pass "no pipe-up side-buffer allocator is left in the patched driver"
	fi

	ensure_body="$(awk '/^static bool epdc_wfe_bufs_ensure/,/^}/' "${d37}/epdc_update.c")"
	if [ -z "${ensure_body}" ]; then
		fail "the patched epdc_update.c has no epdc_wfe_bufs_ensure: 0037 is not applied in ${mlsrc37}"
	else
		pass "the patched epdc_update.c allocates the side buffers in epdc_wfe_bufs_ensure"
		if printf '%s\n' "${ensure_body}" | grep -qE 'priv->pxp[^_]'; then
			fail "the first-use allocation still consults priv->pxp: that is the condition the defect was, and the caller has already answered it"
		else
			pass "the first-use allocation does not consult priv->pxp"
		fi
		assert_contains "it takes both buffers with dma_alloc_wc, as 0036 did" \
			"${ensure_body}" "dma_alloc_wc(priv->drm.dev, size,"
	fi

	# The gate's order, asserted textually in the patched tree the way the
	# WFE-then-UPD_CTRL order above is: the interrupt is the cheaper thing
	# to hold if the other resource cannot be had, so readiness comes
	# first and the 4.2 MB comes last.
	ready_at="$(grep -n 'if (!mxc_epdc_pxp_wfe_ready(priv))' "${d37}/epdc_update.c" | tail -1 | cut -d: -f1)"
	ensure_at="$(grep -n 'return epdc_wfe_bufs_ensure(priv);' "${d37}/epdc_update.c" | tail -1 | cut -d: -f1)"
	if [ -n "${ready_at}" ] && [ -n "${ensure_at}" ] && [ "${ready_at}" -lt "${ensure_at}" ]; then
		pass "the gate takes the WFE interrupt before it takes 4.2 MB of contiguous memory"
	else
		fail "the gate allocates the side buffers before checking the engine is ready: the memory is the larger resource and goes last"
	fi

	# And the pipe-up path must not have kept a second opinion about it:
	# mxc_epdc_pipe_enable allocates the update buffer, the working buffer
	# and 0027's shadow, and nothing else.
	enable_body="$(awk '/^static void mxc_epdc_pipe_enable/,/^}/' "${d37}/mxc_epdc_drv.c")"
	if printf '%s\n' "${enable_body}" | grep -q 'pxp_y4c\|pxp_black'; then
		fail "mxc_epdc_pipe_enable still touches the side buffers: nothing there can see the PXP, which is the whole of DEVIATIONS 389's ordering"
	else
		pass "mxc_epdc_pipe_enable touches neither side buffer"
	fi
fi

# A FAILED ALLOCATION IS A REFUSAL AND THE CPU BUILD, said once. dev_warn_once
# rather than 0036's dev_warn, because a function that used to run once at
# pipe enable now runs on a page turn.
assert_contains "a failed allocation refuses the engine" "${p37_text}" \
	"pxp_wfe: refused, no memory for the %lu byte y4c and black side buffers; building on the CPU"
assert_contains "and says it once rather than every update" "${p37_text}" \
	"+		dev_warn_once(priv->drm.dev,"
if grep -q -- '^+.*dev_warn(priv->drm.dev,$' "${p37file}"; then
	fail "0037 leaves a dev_warn on the first-use path: it runs on a page turn now, so a warning there repeats for the life of the boot"
else
	pass "0037 leaves no repeating warning on the first-use path"
fi
assert_contains "the refusal is a false return, not a resolution" "${p37_text}" \
	"+		priv->pxp_side_failed = true;"
assert_contains "and the failure is remembered rather than retried" "${p37_text}" \
	"+	if (priv->pxp_side_failed)"
assert_contains "one attempt per pipe-up: the free clears it" "${p37_text}" \
	"+	priv->pxp_side_failed = false;"

# AN ALLOCATION AFTER THE FREE WOULD NEVER BE FREED, which is the one hole the
# lazy shape opens, and it is closed rather than argued away: the working
# buffer these two sit beside is gone at pipe disable.
assert_contains "a pass with no working buffer allocates nothing" "${p37_text}" \
	"+	if (!priv->working_buffer_virt)"

# THE FREE STAYS WHERE 0036 PUT IT, at pipe disable, and stays guarded on the
# pointers, so a pipe no pass ever ran on frees nothing.
if grep -qE -- '^-.*(dma_free_wc|mxc_epdc_pxp_wfe_bufs_free\(priv\);|if \(priv->pxp_y4c_virt\)|if \(priv->pxp_black_virt\))' "${p37file}"; then
	fail "0037 changes how or whether the side buffers are freed: it is a patch about when they are allocated"
else
	pass "0037 leaves the guarded free at pipe disable exactly as 0036 wrote it"
fi

# AND IT TOUCHED NOTHING ELSE. No register, no table, no slot, no waveform
# decision, and none of the trace lines the stage table is built from.
if grep -q -- '^+.*epdc_write(priv,' "${p37file}"; then
	fail "0037 adds an EPDC register write: it allocates two buffers earlier and does nothing else"
else
	pass "0037 adds no EPDC register write"
fi
if grep -qE -- '^[-+].*epdc-trace:' "${p37file}"; then
	fail "0037 changes a trace line: the before-and-after stage tables have to stay comparable across it"
else
	pass "0037 changes none of the trace lines the probe reads"
fi
if grep -qE -- '^[-+].*(epdc_extwb_build\(priv|mxc_epdc_pxp_wfe\(priv)' "${p37file}"; then
	fail "0037 changes the pass or its CPU fallback: neither is this patch's business"
else
	pass "0037 leaves the WFE pass and the CPU build it falls back to untouched"
fi
if grep -E '^\+\+\+ b/' "${p37file}" |
	grep -qv '^+++ b/drivers/gpu/drm/mxc-epdc/'; then
	fail "0037 changes a file outside drivers/gpu/drm/mxc-epdc"
else
	pass "0037 touches nothing outside drivers/gpu/drm/mxc-epdc"
fi
p37_files="$(grep -c '^--- a/' "${p37file}" || true)"
assert_eq "0037 touches four files" "4" "${p37_files}"
for f in epdc_update.c epdc_update.h mxc_epdc.h mxc_epdc_drv.c; do
	assert_contains "and one of them is ${f}" "${p37_text}" \
		"--- a/drivers/gpu/drm/mxc-epdc/${f}"
done


heading "round 14o part C: the touch controller keeps its power across a sleep"

# THE MEASUREMENT IS THE WHOLE ARGUMENT. On the working reader with
# pm_print_times at 1, "PM: resume devices took 0.410 seconds" and
# i2c_hid_core_pm_resume on 1-0010 was 399,063 us of it: every wake asserted
# TP_RST on the way in and, on the way out, released it and slept the 300 ms
# our own 0009 property makes the driver sleep before the first byte of I2C,
# so the touch firmware was rebooted and waited for on every press of the
# power key. The core has always had the other path, the one it takes for a
# wakeup source: I2C_HID_PWR_SLEEP in, I2C_HID_PWR_ON out, a few milliseconds
# of I2C. 0038 makes that path askable for without asking to be a wake source,
# which wakeup-source would have armed the INT line for.
#
# What is guarded here is the shape of the ask and the four things it must not
# touch: the IRQ across the sleep, the two SET_POWER commands, force_poweroff,
# and any existing user of these transports.
patch38="0038-hid-i2c-hid-keep-power-in-suspend-dt.patch"
p38file="${REPO}/mainline/patches/${patch38}"
assert_file "the round 14o keep-power patch exists" "${p38file}"
assert_contains "and the series applies it" "${series_active}" "${patch38}"
p38_text="$(cat "${p38file}" 2>/dev/null || true)"

# IN ORDER, after 0009: the i2c-hid-of.c hunk is anchored on the comment 0009
# rewrote, so a 0038 applied first would not apply at all.
p9_line="$(printf '%s\n' "${series_active}" | grep -n "${patch5bp}" | cut -d: -f1)"
p38_line="$(printf '%s\n' "${series_active}" | grep -n "${patch38}" | cut -d: -f1)"
if [ -n "${p9_line}" ] && [ -n "${p38_line}" ] && [ "${p9_line}" -lt "${p38_line}" ]; then
	pass "the series applies 0038 after 0009"
else
	fail "0038 is listed before 0009: its i2c-hid-of.c hunk is anchored on the comment 0009 rewrites"
fi

# THE THREE DRIVER FILES AND THE BINDING, and nothing else in the tree.
p38_files="$(grep -c '^--- a/' "${p38file}" 2>/dev/null || true)"
assert_eq "0038 touches four files" "4" "${p38_files}"
for f in drivers/hid/i2c-hid/i2c-hid.h \
	drivers/hid/i2c-hid/i2c-hid-of.c \
	drivers/hid/i2c-hid/i2c-hid-core.c \
	Documentation/devicetree/bindings/input/hid-over-i2c.yaml; do
	assert_contains "and one of them is ${f}" "${p38_text}" "--- a/${f}"
done
if grep -E '^\+\+\+ b/' "${p38file}" 2>/dev/null |
	grep -qvE '^\+\+\+ b/(drivers/hid/i2c-hid/|Documentation/devicetree/bindings/input/hid-over-i2c\.yaml)'; then
	fail "0038 changes a file outside drivers/hid/i2c-hid and the hid-over-i2c binding"
else
	pass "0038 touches nothing outside drivers/hid/i2c-hid and its binding"
fi

# THE FLAG IS ON THE OPS STRUCT, which is where a transport can set it and the
# core can read it, and it is a bool rather than a fifth function pointer
# because there is no sequencing to do.
assert_contains "the ops struct gains the flag" "${p38_text}" \
	"+	bool keep_power_in_suspend;"
assert_contains "documented in the struct's own kernel-doc block" "${p38_text}" \
	"+ * @keep_power_in_suspend:"

# THE DEVICETREE SIDE, parsed as a boolean by the OF transport.
assert_contains "i2c-hid-of parses the property" "${p38_text}" \
	'+		device_property_read_bool(dev, "keep-power-in-suspend");'
assert_contains "into the flag the core reads" "${p38_text}" \
	"+	ihid_of->ops.keep_power_in_suspend ="

# THE TWO CONDITIONS. Read beside device_may_wakeup, not instead of it.
assert_contains "suspend skips the power-down when either is true" "${p38_text}" \
	"+	if (force_poweroff || !(device_may_wakeup(&client->dev) ||"
assert_contains "and it is the new flag that joins it" "${p38_text}" \
	"+				ihid->ops->keep_power_in_suspend))"
assert_contains "resume skips the power-up on the same test" "${p38_text}" \
	"+	if (!(device_may_wakeup(&client->dev) ||"
assert_contains "reading the same flag" "${p38_text}" \
	"+	      ihid->ops->keep_power_in_suspend))"

# FORCE_POWEROFF SURVIVES. A remove, a shutdown and an unpreparing panel all
# reach i2c_hid_core_suspend with it true, and none of them may keep power.
if printf '%s\n' "${p38_text}" | grep -qE '^-.*force_poweroff \|\|'; then
	if printf '%s\n' "${p38_text}" | grep -qE '^\+.*force_poweroff \|\|'; then
		pass "the force_poweroff term is rewritten and kept"
	else
		fail "0038 removes the force_poweroff term: a remove or a shutdown would then leave the controller powered"
	fi
else
	fail "0038 does not touch the force_poweroff line it is supposed to be rewriting"
fi

# NOTHING ABOUT WAKE SOURCES MOVES, which is the point of not using
# wakeup-source: the INT line must not become a wake IRQ, or a finger on the
# glass in a bag takes the device out of deep sleep.
if grep -qE -- '^[-+].*(disable_irq|enable_irq)\(' "${p38file}" 2>/dev/null; then
	fail "0038 changes the IRQ handling across the sleep: the INT line stays disabled and unarmed, exactly as before"
else
	pass "0038 leaves the disabled IRQ across the sleep alone"
fi
for w in device_set_wakeup_enable device_set_wakeup_capable device_init_wakeup \
	enable_irq_wake dev_pm_set_wake_irq; do
	if grep -qE -- "^\+.*${w}" "${p38file}" 2>/dev/null; then
		fail "0038 adds ${w}: this patch arms nothing for wake, that is what wakeup-source was refused for"
	else
		pass "0038 adds no ${w}"
	fi
done

# THE CONTROLLER STILL SLEEPS AND STILL WAKES ON THE HID COMMAND. Neither
# SET_POWER call may be added, removed or moved: the saving is the reset and
# the firmware boot, not the protocol.
if grep -qE -- '^[-+].*i2c_hid_set_power\(ihid, I2C_HID_PWR_(SLEEP|ON)\)' "${p38file}" 2>/dev/null; then
	fail "0038 changes a SET_POWER call: the core still sends SLEEP on the way in and ON on the way out"
else
	pass "0038 leaves both SET_POWER calls where they were"
fi

# THE BINDING CARRIES THE PROPERTY, as a boolean, the way 0009 added its own.
assert_contains "the binding gains the property" "${p38_text}" \
	"+  keep-power-in-suspend:"
assert_contains "typed as a boolean" "${p38_text}" "+    type: boolean"
assert_contains "and described for the controllers it is for" "${p38_text}" \
	"+    description: Keep the controller powered and out of reset across a system"

# THE HEADER CARRIES THE MEASUREMENT, because a patch that buys 340 ms should
# say which 340 ms and on which cycle.
assert_contains "the header quotes the resume it fixes" "${p38_text}" \
	"PM: resume devices took 0.410 seconds"
assert_contains "and the one device that was 399 ms of it" "${p38_text}" \
	"i2c_hid_of 1-0010 i2c_hid_core_pm_resume   399,063 us"
assert_contains "and names the 300 ms property it stops paying on every wake" \
	"${p38_text}" "post-reset-deassert-delay-ms"
assert_contains "and says why wakeup-source was refused" "${p38_text}" \
	"arms the INT line as a wake IRQ"

# THE GUARD MOVED. 0038 is not a rendering change by any reading: no waveform,
# no register, no rect, no pixel and not a line of the display driver. So it
# takes the held slot and passes the guard on rather than spending it, the way
# 0031 and 0032 did, and the series file has to say so.
assert_contains "the series records the guard moving to 0039" \
	"$(cat "${series}" 2>/dev/null || true)" "THE GUARD GOES TO 0039"
if grep -qE '^\+\+\+ b/drivers/gpu/drm/' "${p38file}" 2>/dev/null; then
	fail "0038 touches the display driver: it took the held slot as a power-sequencing patch"
else
	pass "0038 touches no display driver file"
fi

# AND THE APPLY ITSELF, against a real tree when there is one to hand. The
# 0009 comment is the anchor, so this catches a reordering as well as a rot.
mlsrc38="${LIBRA2_MAINLINE_SRC:-/build/mainline-src}"
if [ ! -f "${mlsrc38}/drivers/hid/i2c-hid/i2c-hid-core.c" ]; then
	missing "no kernel tree at ${mlsrc38} to check 0038 against"
elif patch -p1 --forward --dry-run --silent --directory="${mlsrc38}" <"${p38file}" >/dev/null 2>&1; then
	pass "0038 applies cleanly to ${mlsrc38}"
elif patch -p1 -R --dry-run --silent --directory="${mlsrc38}" <"${p38file}" >/dev/null 2>&1; then
	pass "0038 is already applied in ${mlsrc38}"
else
	fail "0038 does not apply to ${mlsrc38} and is not already in it"
fi

# IN THE PATCHED TREE, because a patch that is in the series and not in the
# tree is round 3b's silent failure over again.
if [ ! -f "${mlsrc38}/drivers/hid/i2c-hid/i2c-hid.h" ]; then
	missing "no patched i2c-hid.h at ${mlsrc38} to read the flag in"
elif grep -q 'bool keep_power_in_suspend;' "${mlsrc38}/drivers/hid/i2c-hid/i2c-hid.h"; then
	pass "the patched i2c-hid.h carries the flag"
	if grep -q 'keep_power_in_suspend' "${mlsrc38}/drivers/hid/i2c-hid/i2c-hid-core.c" &&
		grep -q 'keep-power-in-suspend' "${mlsrc38}/drivers/hid/i2c-hid/i2c-hid-of.c"; then
		pass "and the core reads it while the OF transport parses it"
	else
		fail "the patched tree has the flag but not both of its ends: 0038 applied partially"
	fi
else
	fail "the patched i2c-hid.h has no keep_power_in_suspend: 0038 is in the series and not in ${mlsrc38}"
fi

heading "round 14p part C: the 60 ms after a PWR_ON, tried on the glass and withdrawn"

# WITHDRAWN, AND THIS SECTION IS THE RECORD OF IT. The patch below is still in
# mainline/patches, because an attempt that cost a bench session is worth
# keeping legible, but it is NOT in the series and no kernel is built with it.
# What it did on the device is in the series paragraph and in
# docs/round-14p-daemon-and-kernel.md: on 6 September 2026, on the working
# reader with build 485 and that kernel, taps after a wake landed only some of
# the time. After the wake at 400.4 s no touch reached the reader for the four
# seconds until the next sleep; after the wake at 387.9 s taps turned pages at
# once. dmesg carries no i2c-hid error either way, so the controller did not
# report rather than failing. The kernel on the device is the 0038-only build.
#
# So what is asserted here is that the file is on record, that the series does
# NOT apply it, and that the series says why. The assertions on the patch text
# that follow are unchanged: they hold the attempt to what it claimed to be,
# so that a second attempt starts from a patch nobody quietly edited.
#
# WHAT IS LEFT AFTER 0038, measured on the working reader on 5 September 2026:
# "PM: resume devices took 0.190 s", of which the touch controller is 115 ms
# and the frontlight's two channels are 58 ms in parallel. 60 ms of that 115
# is one unconditional msleep in i2c_hid_set_power, written for controllers
# that have just been powered up or reset and cannot answer yet. With 0038 in,
# this one was neither: the supplies never dropped, TP_RST never moved, and
# the controller sat in HID sleep waiting for the command.
#
# So the sleep is gated, on the flag 0038 already added, on the one path that
# knows the controller kept its power. What is guarded here is that it is
# gated and not deleted, that it is gated on that one path and not on the
# probe or the reset, and that nothing else in the driver moves.
patch39="0039-hid-i2c-hid-no-power-on-settle-when-power-was-kept.patch"
p39file="${REPO}/mainline/patches/${patch39}"
assert_file "the round 14p patch is still on file" "${p39file}"
assert_not_contains "and the series does NOT apply it" "${series_active}" "${patch39}"
p39_text="$(cat "${p39file}" 2>/dev/null || true)"

# AND THE SERIES SAYS WHY, in its own voice and with the bench in it: a patch
# file sitting next to a series that does not mention it is a patch somebody
# will put back.
series_text="$(cat "${series}" 2>/dev/null || true)"
assert_contains "the series records 0039 as withdrawn" "${series_text}" \
	"0039  WITHDRAWN"
assert_contains "and dates the bench that withdrew it" "${series_text}" \
	"6 September 2026"
assert_contains "and names the wake whose taps went nowhere" "${series_text}" \
	"400.4 s"
assert_contains "and the wake in the same session whose taps worked" \
	"${series_text}" "387.9 s"
assert_contains "and that no i2c-hid error explains either" "${series_text}" \
	"no i2c-hid error"
assert_contains "and the kernel that is on the device instead" "${series_text}" \
	"9842e78f77efd454092b28635ea3882b"
assert_contains "and what a second attempt would have to measure" \
	"${series_text}" "10, 20 and 30 ms"

# ONE FILE. The whole patch is the i2c-hid core.
p39_files="$(grep -c '^--- a/' "${p39file}" 2>/dev/null || true)"
assert_eq "0039 touches one file" "1" "${p39_files}"
assert_contains "and it is the i2c-hid core" "${p39_text}" \
	"--- a/drivers/hid/i2c-hid/i2c-hid-core.c"
if grep -E '^\+\+\+ b/' "${p39file}" 2>/dev/null |
	grep -qv '^+++ b/drivers/hid/i2c-hid/i2c-hid-core\.c$'; then
	fail "0039 changes a file outside the i2c-hid core"
else
	pass "0039 touches nothing else in the tree"
fi

# NO NEW DEVICETREE PROPERTY, which the brief asked for by name: 0038's
# keep-power-in-suspend already says the only thing this needs to know, and a
# second property would be a second way to get the same sentence half right.
if grep -qE '^\+.*(device_property_read|of_property|fwnode_property)' "${p39file}" 2>/dev/null; then
	fail "0039 parses a new property: the existing keep-power-in-suspend implies this"
else
	pass "0039 parses no new devicetree property"
fi
if grep -qE '^\+\+\+ b/(Documentation|arch/arm/boot/dts)/' "${p39file}" 2>/dev/null; then
	fail "0039 touches a binding or a devicetree: it adds no property to document"
else
	pass "0039 touches no binding and no devicetree"
fi

# THE SLEEP IS GATED, NOT DELETED. A patch that removed it would be a patch
# for every device on every transport, which is exactly what this is not.
assert_contains "the sleep is now conditional" "${p39_text}" \
	"+	if (!ret && power_state == I2C_HID_PWR_ON && settle_after_power_on)"
if grep -qE '^-.*msleep\(60\)' "${p39file}" 2>/dev/null; then
	fail "0039 removes the msleep(60): it is meant to be skipped on one path, not deleted"
else
	pass "0039 leaves the msleep(60) itself in place"
fi
assert_contains "the workhorse takes the decision as an argument" "${p39_text}" \
	"+static int __i2c_hid_set_power(struct i2c_hid *ihid, int power_state,"
assert_contains "named for what it is" "${p39_text}" \
	"+			       bool settle_after_power_on)"

# EVERY OTHER CALLER IS UNCHANGED BY CONSTRUCTION, not by argument: the old
# name keeps its signature and passes true, so the probe path, both hardware
# reset paths, the QTEC re-power quirk and the two shutdown calls cannot skip
# the sleep at all.
assert_contains "i2c_hid_set_power survives with its own signature" "${p39_text}" \
	"+static int i2c_hid_set_power(struct i2c_hid *ihid, int power_state)"
assert_contains "as a wrapper that always waits" "${p39_text}" \
	"+	return __i2c_hid_set_power(ihid, power_state, true);"

# ONE CALL SITE READS THE FLAG, and it is the PWR_ON in i2c_hid_core_resume.
assert_contains "the resume asks for it without the settle" "${p39_text}" \
	"+		ret = __i2c_hid_set_power(ihid, I2C_HID_PWR_ON,"
assert_contains "when and only when the controller kept its power" "${p39_text}" \
	"+					  !ihid->ops->keep_power_in_suspend);"
n39_calls="$(grep -c '^+.*__i2c_hid_set_power(ihid, I2C_HID_PWR_ON,$' "${p39file}" 2>/dev/null || true)"
assert_eq "and it is the only call site that does" "1" "${n39_calls}"

# THE RESET PATHS ARE NOT TOUCHED. A controller that was reset on resume was
# reset, so it still pays: the quirk branch above this one is left alone.
for f in i2c_hid_start_hwreset i2c_hid_finish_hwreset i2c_hid_core_power_up \
	i2c_hid_core_power_down; do
	if grep -qE -- "^[-+].*${f}\(" "${p39file}" 2>/dev/null; then
		fail "0039 changes a call to ${f}: it changes one sleep and nothing about power sequencing"
	else
		pass "0039 leaves ${f} alone"
	fi
done

# AND NOTHING ABOUT WAKE SOURCES OR THE IRQ, the same list 0038 is held to.
if grep -qE -- '^[-+].*(disable_irq|enable_irq)\(' "${p39file}" 2>/dev/null; then
	fail "0039 changes the IRQ handling across the sleep"
else
	pass "0039 leaves the IRQ handling alone"
fi
for w in device_set_wakeup_enable device_set_wakeup_capable device_init_wakeup \
	enable_irq_wake dev_pm_set_wake_irq; do
	if grep -qE -- "^\+.*${w}" "${p39file}" 2>/dev/null; then
		fail "0039 adds ${w}: nothing here arms anything for wake"
	else
		pass "0039 adds no ${w}"
	fi
done

# THE HEADER CARRIES THE MEASUREMENT AND THE RETREAT, because a patch that
# spends somebody else's 60 ms of margin has to say whose and how to get it
# back.
assert_contains "the header quotes the resume it is trimming" "${p39_text}" \
	"PM: resume devices took 0.190 s"
assert_contains "and the 115 ms that is the touch controller" "${p39_text}" \
	"115 ms"
assert_contains "and the frontlight's 58 ms, which is the ceiling under it" \
	"${p39_text}" "58 ms"
assert_contains "and says what the sleep was written to guard" "${p39_text}" \
	"a controller coming up from cold"
assert_contains "and that the check it cannot make is a tap after a wake" \
	"${p39_text}" "a tap after a wake that does not"
assert_contains "and names the retreat" "${p39_text}" "THE RETREAT IS THIS PATCH"

# THE GUARD CAME BACK. 0039 passed the held slot to 0040 while it was applied,
# and the withdrawal returns it: no patch occupies 0039 now, so the guard holds
# 0039 again and 0040 is not a held slot.
assert_contains "the series records the guard returning to 0039" \
	"${series_text}" "THE GUARD RETURNS TO 0039"
if grep -qE '^\+\+\+ b/drivers/gpu/drm/' "${p39file}" 2>/dev/null; then
	fail "0039 touches the display driver: it took the held slot as a power-sequencing patch"
else
	pass "0039 touches no display driver file"
fi

# AND IT IS STILL A REAL PATCH, against a real tree when there is one. Nothing
# applies it, but a withdrawn patch that has rotted into something that cannot
# apply is not a record of anything, and a second attempt starts from this
# file. A tree that still carries it from the build that was withdrawn passes
# on the reverse dry-run, which is the same answer.
if [ ! -f "${mlsrc38}/drivers/hid/i2c-hid/i2c-hid-core.c" ]; then
	missing "no kernel tree at ${mlsrc38} to check 0039 against"
elif patch -p1 --forward --dry-run --silent --directory="${mlsrc38}" <"${p39file}" >/dev/null 2>&1; then
	pass "0039 applies cleanly to ${mlsrc38}"
elif patch -p1 -R --dry-run --silent --directory="${mlsrc38}" <"${p39file}" >/dev/null 2>&1; then
	pass "0039 is already applied in ${mlsrc38}"
else
	fail "0039 does not apply to ${mlsrc38} and is not already in it"
fi

# THERE IS NO "AND IN THE PATCHED TREE" HERE ANY MORE. That assertion existed
# for one reason, round 3b's silent failure: a patch listed in the series and
# missing from the tree. 0039 is in no series, so the tree is free to have it
# or not, and demanding the gate in i2c-hid-core.c would fail the next clean
# build for doing exactly the right thing.

heading "round 14g: the PMIC's mid push is a key, and the short push is untouched"

# 0031 is the answer to the owner's report on build 294: holding the power key
# for two seconds or more did not switch the device off.
#
# THE HOLD DID NOT EXIST. bd71828-pwrkey is an IRQ-only gpio-keys button
# (.gpio = -1) with no debounce_interval, so gpio_keys_irq_isr reports the
# press and the release in the same instant. MEASURED on the dev unit, build
# 294, on a raw capture of the node: KEY_POWER value 1 at 1788387083.844139
# and value 0 at .844169, thirty microseconds apart. A four-second hold
# delivered no KEY_POWER at all and left MIDPUSH (0x08) and PUSH (0x20)
# latched in the DCIN2 status register 0xe2, with the mask register 0xd5
# unmasking only SHORTPUSH (0x10).
#
# So the chip measures the hold and this patch asks to hear the answer. What
# is guarded here is the shape of that ask, and above all the three things it
# must not touch: KEY_POWER on SHORTPUSH, the LONGPUSH hardware cut, and every
# chip in this driver that is not the BD71828.
patch31="0031-mfd-rohm-bd71828-mid-push-is-a-key-of-its-own.patch"
assert_file "the mid-push patch exists" "${REPO}/mainline/patches/${patch31}"
assert_contains "and the series applies it" "${series_active}" "${patch31}"
p31_text="$(cat "${REPO}/mainline/patches/${patch31}" 2>/dev/null || true)"
p31_body="$(awk '/^--- a\//{d=1} d' "${REPO}/mainline/patches/${patch31}" 2>/dev/null || true)"
p31_add="$(printf '%s\n' "${p31_body}" | grep -E '^\+[^+]' || true)"
p31_del="$(printf '%s\n' "${p31_body}" | grep -E '^-[^-]' || true)"
# The comment this patch adds NAMES the things the code must not do -
# debounce_interval, LONGPUSH - so the "must not" assertions run against the
# CODE with the added comment stripped, the way 0029's line arithmetic does.
p31_add_code="$(printf '%s\n' "${p31_add}" | grep -vE '^\+[[:space:]]*(/\*|\*)' || true)"
p31_del_code="$(printf '%s\n' "${p31_del}" | grep -vE '^-[[:space:]]*(/\*|\*)' || true)"

# ONE FILE, and it is the PMIC MFD driver. A second file would mean the round
# had started deciding what a mid push means, and that decision is userspace's.
p31_files="$(grep -c '^--- a/' "${REPO}/mainline/patches/${patch31}" || true)"
assert_eq "0031 touches one file" "1" "${p31_files}"
assert_contains "and it is the ROHM MFD driver" "${p31_text}" \
	"--- a/drivers/mfd/rohm-bd71828.c"

# THE KEY, AND THE INTERRUPT IT IS BOUND TO.
assert_contains "the new button is KEY_POWER2" "${p31_add}" ".code = KEY_POWER2,"
assert_contains "it is IRQ-only, like the one beside it" "${p31_add}" ".gpio = -1,"
assert_contains "and it is bound to the chip's MID push" "${p31_add}" \
	"midpush_irq = BD71828_INT_MIDPUSH;"
assert_contains "through the same regmap virq lookup the short push uses" \
	"${p31_add}" "regmap_irq_get_virq(irq_data, midpush_irq)"
assert_contains "and the virq lands on the mid button" "${p31_add}" \
	"bd71828_two_buttons[BD71828_PWRKEY_MID].irq = ret;"
# A failure to get it is fatal, not logged and shrugged off: a device that
# cannot be switched off is broken, not degraded.
assert_contains "a mid-push IRQ that cannot be had fails the probe" "${p31_add}" \
	"return dev_err_probe(&i2c->dev, ret,"
assert_contains "with a message of its own" "${p31_add}" \
	"Failed to get the mid-push IRQ"

# KEY_POWER ON SHORTPUSH IS UNTOUCHED. This is the assertion that keeps
# libra2-powerd's sleep working: the short press has to behave exactly as it
# did. The patch may not remove the SHORTPUSH binding or the KEY_POWER button
# it feeds.
if grep -qE -- '^-.*BD71828_INT_SHORTPUSH' "${REPO}/mainline/patches/${patch31}"; then
	fail "0031 removes the SHORTPUSH binding: KEY_POWER is the sleep gesture and this round does not touch it"
else
	pass "0031 leaves the SHORTPUSH binding alone"
fi
if grep -qE -- '^-.*\.code = KEY_POWER,' "${REPO}/mainline/patches/${patch31}"; then
	fail "0031 removes a KEY_POWER button"
else
	pass "0031 removes no KEY_POWER button"
fi
assert_contains "and the short push still gets its virq" "${p31_add}" \
	"shortpush_button->irq = ret;"

# LONGPUSH IS NOT TOUCHED, on either side of the diff. The chip's long push is
# the hardware rail cut and is the last resort that works when software does
# not.
if grep -qF "LONGPUSH" <<<"${p31_add_code}"; then
	fail "0031 adds a line of code touching LONGPUSH: the chip's long push is the hardware cut and stays one"
else
	pass "0031 adds no code touching LONGPUSH"
fi
if grep -qF "LONGPUSH" <<<"${p31_del_code}"; then
	fail "0031 removes a line touching LONGPUSH"
else
	pass "0031 removes no code touching LONGPUSH"
fi

# THE OTHER CHIPS ARE BYTE-IDENTICAL. midpush_irq starts at 0 and
# shortpush_button starts at &button, so the BD71815 and BD72720 paths do
# exactly what they did.
assert_contains "the second IRQ defaults to none" "${p31_add}" "int midpush_irq = 0;"
assert_contains "and the short-push button defaults to the existing struct" \
	"${p31_add}" "struct gpio_keys_button *shortpush_button = &button;"
for other in bd71815_mfd_cells bd72720_mfd_cells BD72720_INT_SHORTPUSH; do
	if grep -qE -- "^[-+].*${other}" "${REPO}/mainline/patches/${patch31}"; then
		fail "0031 touches ${other}: the round is the BD71828's power key and nothing else"
	else
		pass "0031 leaves ${other} alone"
	fi
done

# NO WAKEUP ON THE MID PUSH. Waking the device in order to switch it off is
# not a gesture anybody makes, and the short push already wakes it.
assert_contains "the mid push does not wake the device" "${p31_add}" ".wakeup = 0,"

# AND NO DEBOUNCE INTERVAL. A debounce_interval would make gpio_keys hold the
# release back behind a timer, which is the very mechanism that cannot measure
# a hold on this button. There is nothing left here to time.
assert_not_contains "0031 adds no debounce_interval" "${p31_add_code}" "debounce_interval"

# THE PATCH SAYS WHAT IT MEASURED, in the register numbers a bench session
# would read back. A patch header that argued instead of measuring is the
# thing this repository's whole patch shape exists to prevent.
for fact in "1788387083.844139" "0xe2" "0xd5" "0x28" "MIDPUSH" "gpio_keys_irq_isr"; do
	assert_contains "0031's header carries ${fact}" "${p31_text}" "${fact}"
done
assert_contains "and says the threshold itself is still the bench's to measure" \
	"${p31_text}" "docs/power/sleep.md 13"

# NOTHING IS DELETED BUT THE ONE ASSIGNMENT THAT MOVED. The old
# "button.irq = ret;" becomes "shortpush_button->irq = ret;", and the BD71828
# cell's platform data changes to the two-button one. Three removed lines,
# and a fourth would mean something else went with them.
p31_removed="$(printf '%s\n' "${p31_del}" | grep -c '^-' || true)"
assert_eq "0031 removes three lines" "3" "${p31_removed}"
assert_contains "the moved assignment" "${p31_del}" "-		button.irq = ret;"
assert_contains "and the cell now points at the two-button platform data" \
	"${p31_add}" ".platform_data = &bd71828_two_key_data,"

# IT APPLIES, against a real tree when there is one to hand. Same shape as
# 0021's and 0029's dry runs.
mlsrc31="${LIBRA2_MAINLINE_SRC:-}"
if [ -z "${mlsrc31}" ] || [ ! -f "${mlsrc31}/drivers/mfd/rohm-bd71828.c" ]; then
	skip "no kernel tree to dry-run 0031 against (point LIBRA2_MAINLINE_SRC at one)"
elif patch -p1 --forward --dry-run --silent --directory="${mlsrc31}" <"${REPO}/mainline/patches/${patch31}" >/dev/null 2>&1; then
	pass "0031 applies cleanly to ${mlsrc31}"
elif patch -p1 -R --dry-run --silent --directory="${mlsrc31}" <"${REPO}/mainline/patches/${patch31}" >/dev/null 2>&1; then
	pass "0031 is already applied in ${mlsrc31}"
else
	fail "0031 does not apply to ${mlsrc31} and is not already in it"
fi

# THE ROOTFS HALF HAS TO SHIP IN THE SAME IMAGE, the way 0019's did. Without
# the patch S46libra2-powerkey waits for a key nothing reports and the device
# cannot be switched off from userspace at all; without S46's half the key is
# reported and nothing acts on it.
s46_31="$(cat "${REPO}/mainline/rootfs/etc/init.d/S46libra2-powerkey" 2>/dev/null || true)"
assert_contains "S46 waits for KEY_POWER2" "${s46_31}" "KEY_POWER2=356"
assert_contains "and the helper has the verb it waits with" \
	"$(cat "${REPO}/mainline/src/libra2-input/libra2-input.c" 2>/dev/null || true)" \
	"static int cmd_keywait(const char *path, unsigned int code)"
assert_contains "and the daemon knows the code as well" \
	"$(cat "${REPO}/br2-external/package/libra2-powerd/src/powerd_core.h" 2>/dev/null || true)" \
	"#define PD_KEY_POWER2 356"

heading "round 14h: the charger's interrupts respect the wakeup setting"

# 0032 is the answer to the owner's report on build 300: pulling the USB cable
# out of a sleeping device woke it at once, and pushing it back in woke it
# again.
#
# IT IS NOT A BUG AND THE PATCH IS STILL RIGHT. Justin's stock Libra 2 was
# tested on the same bench and does the same thing, so a cable wake is what
# this hardware does. What the patch fixes is that the switch which is supposed
# to control it did nothing at all, and our userspace leaves the switch at
# stock's answer. That is why nothing here asserts a changed default.
#
# THE PMIC HAS ONE INTERRUPT LINE and every child is behind it, so a child left
# unmasked across a suspend wakes the SoC whether or not anybody wanted one.
# That line is a wake source because the power key needs it to be. MEASURED on
# the dev unit, build 300, 2026-09-03: /sys/power/pm_wakeup_irq read 148, which
# is "gpio-mxc 19 Level bd71828_irq"; bd71828-pwr-dcin-out went 2 to 3 on the
# unplug and bd71828-pwr-dcin-in 2 to 3 on the replug, while the power key's
# own child stayed at 1. Writing "disabled" to the device's power/wakeup first
# read back "disabled" and changed nothing, because no code in the driver had
# ever called device_may_wakeup().
#
# What is pinned here is the shape of the fix, and above all the two things it
# must not do: change anything when the device IS a wake source, and touch any
# interrupt this driver did not request itself.
patch32="0032-power-supply-bd71828-charger-irqs-respect-wakeup.patch"
assert_file "the charger-wakeup patch exists" "${REPO}/mainline/patches/${patch32}"
assert_contains "and the series applies it" "${series_active}" "${patch32}"
p32_text="$(cat "${REPO}/mainline/patches/${patch32}" 2>/dev/null || true)"
p32_body="$(awk '/^--- a\//{d=1} d' "${REPO}/mainline/patches/${patch32}" 2>/dev/null || true)"
p32_add="$(printf '%s\n' "${p32_body}" | grep -E '^\+[^+]' || true)"
p32_del="$(printf '%s\n' "${p32_body}" | grep -E '^-[^-]' || true)"
# Most of what this patch adds is the comment that carries the measurement, and
# the comment names the things the code must not do, so the "must not"
# assertions run against the CODE with the added comment stripped, the way
# 0031's and 0029's do.
p32_add_code="$(printf '%s\n' "${p32_add}" | grep -vE '^\+[[:space:]]*(/\*|\*)' || true)"

# ONE FILE, and it is the charger driver. A second file would mean the round
# had started deciding something else's wake policy, and that decision is
# userspace's: S45libra2-power's, one write at boot.
p32_files="$(grep -c '^--- a/' "${REPO}/mainline/patches/${patch32}" || true)"
assert_eq "0032 touches one file" "1" "${p32_files}"
assert_contains "and it is the BD71828 charger driver" "${p32_text}" \
	"--- a/drivers/power/supply/bd71828-power.c"

# THE READER THE FLAG NEVER HAD. This is the whole patch in one line: probe
# sets the wakeup flag and, until now, nothing asked for it back.
assert_contains "suspend asks whether this device may wake the system" \
	"${p32_add}" "if (device_may_wakeup(dev))"
assert_contains "and does nothing at all when it may" "${p32_add}" \
	"		return 0;"

# THE MASK ITSELF, which has to be disable_irq and not a register write of our
# own: on a regmap-irq child that is what sets the mask bit and flushes it to
# the chip over I2C before the call returns.
assert_contains "suspend disables every interrupt the driver holds" "${p32_add}" \
	"disable_irq(pwr->irqs[i]);"
assert_contains "and resume enables them again" "${p32_add}" \
	"enable_irq(pwr->irqs[i]);"
assert_contains "over the interrupts it recorded when it requested them" \
	"${p32_add}" "pwr->irqs[pwr->num_irqs++] = irq;"
assert_contains "which are allocated once, for the chip's own table" \
	"${p32_add}" "pwr->irqs = devm_kcalloc(&pdev->dev, num_irqs, sizeof(*pwr->irqs),"

# NO REGISTER OF OUR OWN. A driver that wrote the PMIC's mask registers itself
# would be racing regmap-irq's cached copy of them, and the next unmask would
# put back whatever the cache believed.
for forbidden in "regmap_write" "regmap_update_bits" "BD71828_REG_INT_MASK"; do
	if grep -qF "${forbidden}" <<<"${p32_add_code}"; then
		fail "0032 writes ${forbidden}: the mask bits are regmap-irq's cache, and writing them behind it is a race"
	else
		pass "0032 does not write ${forbidden} itself"
	fi
done

# RESUME UNDOES WHAT SUSPEND DID, not what it would decide again.
# disable_irq/enable_irq are depth counted and an unbalanced enable_irq is a
# WARN, so the flag suspend set is what resume reads.
assert_contains "resume reads the flag suspend set" "${p32_add}" \
	"if (!pwr->irqs_disabled)"
assert_contains "and the flag is part of the driver's state" "${p32_add}" \
	"	bool irqs_disabled;"
if grep -qF "device_may_wakeup" <<<"$(printf '%s\n' "${p32_add_code}" | sed -n '/bd71828_power_resume/,$p')"; then
	fail "0032's resume re-asks device_may_wakeup: an unbalanced enable_irq is a WARN, so resume must undo what suspend did"
else
	pass "0032's resume does not re-ask device_may_wakeup"
fi

# THE SUPPLIES ARE REPORTED ON THE WAY BACK UP. The whole point of masking the
# cable's interrupts is that the cable can move unseen, so a resume that did
# not say so would leave a wrong charge state on the glass.
assert_contains "resume reports the charger" "${p32_add}" \
	"power_supply_changed(pwr->ac);"
assert_contains "and the battery with it" "${p32_add}" \
	"power_supply_changed(pwr->bat);"
assert_contains "and the patch says why that is not left to the latched bits" \
	"${p32_text}" "documented in the datasheet this driver was written from"

# THE PLAIN SUSPEND CALLBACK, not late and not noirq. disable_irq() here is an
# I2C transfer and needs the bus alive and a context that can sleep.
assert_contains "it is DEFINE_SIMPLE_DEV_PM_OPS, which is the ->suspend stage" \
	"${p32_add}" "static DEFINE_SIMPLE_DEV_PM_OPS(bd71828_power_pm_ops, bd71828_power_suspend,"
assert_contains "and pm_sleep_ptr hangs it off the driver" "${p32_add}" \
	".pm = pm_sleep_ptr(&bd71828_power_pm_ops),"
for late in "suspend_noirq" "resume_noirq" "suspend_late" "resume_early"; do
	if grep -qF "${late}" <<<"${p32_add_code}"; then
		fail "0032 uses ${late}: disable_irq on this chip is an I2C transfer and the controller is already down by then"
	else
		pass "0032 does not use ${late}"
	fi
done
assert_contains "and the patch says why the stage matters" "${p32_text}" \
	"needs the I2C bus alive"

# NOTHING ELSE'S WAKE IS TOUCHED. The power key, the cover and both RTCs are
# other devices on other cells.
for other in "enable_irq_wake" "disable_irq_wake" "device_set_wakeup_enable" \
	"device_init_wakeup" "BD71828_INT_SHORTPUSH" "gpio_keys"; do
	if grep -qF "${other}" <<<"${p32_add_code}"; then
		fail "0032 touches ${other}: the round masks the interrupts this driver requested and nothing else"
	else
		pass "0032 leaves ${other} alone"
	fi
done

# DEFAULT-PATH BIT-IDENTITY, and here it is exact rather than argued: probe
# sets the wakeup flag true, so on a kernel whose userspace never writes that
# file both callbacks return before doing anything. The patch must therefore
# not remove or change the probe lines that set it.
if grep -qE -- '^-.*device_set_wakeup_(capable|enable)' "${REPO}/mainline/patches/${patch32}"; then
	fail "0032 changes what probe sets the wakeup flag to: the default path would stop being bit-identical"
else
	pass "0032 leaves probe's wakeup default alone"
fi

# IT ADDS. The only existing lines it may disturb are the ones it inserts
# beside, and a removal here would mean it had started changing the parts it
# was supposed to sit next to.
p32_removed="$(printf '%s\n' "${p32_del}" | grep -c '^-' || true)"
assert_eq "0032 removes no existing line" "0" "${p32_removed:-0}"

# THE PATCH SAYS WHAT IT MEASURED, in the numbers a bench session would read
# back. A header that argued instead of measuring is what this repository's
# whole patch shape exists to prevent.
for fact in "148" "bd71828_irq" "bd71828-pwr-dcin-out" "bd71828-pwr-dcin-in" \
	"pm_wakeup_irq" "bd71828-power.4.auto" "00:58:32"; do
	assert_contains "0032's header carries ${fact}" "${p32_text}" "${fact}"
done
assert_contains "and says the sysfs switch was tried first and did nothing" \
	"${p32_text}" "It read back \"disabled\" and changed nothing"

# IT APPLIES, against a real tree when there is one to hand. Same shape as
# 0021's, 0029's and 0031's dry runs.
mlsrc32="${LIBRA2_MAINLINE_SRC:-}"
if [ -z "${mlsrc32}" ] || [ ! -f "${mlsrc32}/drivers/power/supply/bd71828-power.c" ]; then
	skip "no kernel tree to dry-run 0032 against (point LIBRA2_MAINLINE_SRC at one)"
elif patch -p1 --forward --dry-run --silent --directory="${mlsrc32}" <"${REPO}/mainline/patches/${patch32}" >/dev/null 2>&1; then
	pass "0032 applies cleanly to ${mlsrc32}"
elif patch -p1 -R --dry-run --silent --directory="${mlsrc32}" <"${REPO}/mainline/patches/${patch32}" >/dev/null 2>&1; then
	pass "0032 is already applied in ${mlsrc32}"
else
	fail "0032 does not apply to ${mlsrc32} and is not already in it"
fi

# THE PATCH SAYS THE DEFAULT DOES NOT MOVE, which is the ruling this round was
# given from the bench: stock wakes on the cable too, so parity keeps it.
assert_contains "0032's header says a stock device does the same" "${p32_text}" \
	"A stock Libra 2 was"
assert_contains "and that the patch is still right, because the switch was a lie" \
	"${p32_text}" "IT IS NOT A BUG, AND THE PATCH IS STILL RIGHT"
assert_contains "and that our userspace leaves it at stock's answer" "${p32_text}" \
	"userspace leaves it at the stock answer"

# THE ROOTFS HALF HAS TO SHIP IN THE SAME IMAGE, the way 0019's and 0031's do,
# and by default it changes nothing. Without S45's half this patch gives the
# flag a reader that always says yes; without the patch the write succeeds,
# reads back "disabled" and changes nothing.
s45_32="$(cat "${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S45libra2-power" 2>/dev/null || true)"
assert_contains "S45 reads the setting that decides it" "${s45_32}" \
	"apply_cable_wakes"
assert_contains "and the default is stock's, which is yes" "${s45_32}" \
	"CFG_cable_wakes=yes"
assert_contains "writing through the charger's own wakeup switch when it is no" \
	"${s45_32}" "/sys/bus/platform/devices/bd71828-power.*/power/wakeup"
assert_contains "and pm reports what actually woke the device" \
	"$(cat "${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/pm" 2>/dev/null || true)" \
	"WAKEUP_IRQ_FILE="

heading "round 15: the Bluetooth half of the RTL8723DS was built"

# THE OTHER HALF OF THIS IS THE DEVICE TREE, and tests/57 guards it. The node
# under &uart2 has nothing to bind to without CONFIG_BT_HCIUART_RTL, and this
# driver has nothing to probe without the node. Neither assertion set is worth
# anything alone.
#
# The fragment side first, which is the contract; the built side after it,
# under the item-99 stale-artefact rule.
assert_contains "the Realtek H5 protocol, which is the one genuine addition" \
	"${frag}" "CONFIG_BT_HCIUART_RTL=y"
assert_contains "the H5 framing it selects, stated rather than left implied" \
	"${frag}" "CONFIG_BT_HCIUART_3WIRE=y"
assert_contains "the serdev half of hci_uart" "${frag}" "CONFIG_BT_HCIUART_SERDEV=y"
assert_contains "the tty serdev controller the RTL protocol depends on" \
	"${frag}" "CONFIG_SERIAL_DEV_CTRL_TTYPORT=y"
assert_contains "the firmware loader" "${frag}" "CONFIG_BT_RTL=m"
assert_contains "classic HID in the kernel, for keyboards and page turners" \
	"${frag}" "CONFIG_BT_HIDP=m"
assert_contains "and the node bluetoothd's hog plugin writes for the BLE ones" \
	"${frag}" "CONFIG_UHID=m"

# THE STACK MUST BE MODULAR, and this is the off-by-default contract rather
# than a size preference. S47libra2-bluetooth implements "off" by not loading
# hci_uart: loading it opens the serdev port, and h5_btrtl_open() takes the
# enable line low and then high (hci_h5.c:1014-1021). Built in, that would
# happen at every boot for every owner whatever the switch on the card said.
assert_contains "the Bluetooth core is a module, not a builtin" "${frag}" "CONFIG_BT=m"
assert_not_contains "and is not asked for built in" "${frag_code}" "CONFIG_BT=y"
assert_contains "and so is the UART driver" "${frag}" "CONFIG_BT_HCIUART=m"
assert_not_contains "which is likewise not built in" "${frag_code}" "CONFIG_BT_HCIUART=y"

# BlueZ's own kernel requirement, which is not about the radio at all:
# bt_crypto_new() binds two AF_ALG sockets, skcipher/ecb(aes) and
# hash/cmac(aes) (bluez 5.79 src/shared/crypto.c:85-127), and returns NULL if
# either bind fails. Its callers generate the adapter's IRK, generate a static
# LE address and hash the GATT database, and none of them treats NULL as an
# error worth stopping for - so without these the daemon runs and quietly does
# less, which is the failure mode this tree refuses.
assert_contains "the AF_ALG hash interface bluetoothd binds cmac(aes) through" \
	"${frag}" "CONFIG_CRYPTO_USER_API_HASH=y"
assert_contains "and the skcipher one it binds ecb(aes) through" \
	"${frag}" "CONFIG_CRYPTO_USER_API_SKCIPHER=y"
assert_contains "cmac built in, not left to a request_module alias" \
	"${frag}" "CONFIG_CRYPTO_CMAC=y"

# The built side. Everything in the fragment is already checked line by line
# against the generated .config above; what is worth checking here is what
# that loop cannot see - that the modules exist, that the driver carries the
# match for the compatible in our device tree, and that the firmware names it
# will ask for are the names layout.conf tells the installer to harvest.
for m in bluetooth.ko btrtl.ko hci_uart.ko hidp.ko uhid.ko crc-ccitt.ko; do
	if [ -n "$(find "${out}/modules" -name "${m}")" ]; then
		pass "built ${m}"
	else
		fail "did not build ${m}: out/mainline predates round 15, rebuild with ./mainline/build.sh"
	fi
done

hci_uart_ko="$(find "${out}/modules" -name hci_uart.ko | head -1)"
btrtl_ko="$(find "${out}/modules" -name btrtl.ko | head -1)"
if [ -z "${hci_uart_ko}" ] || [ -z "${btrtl_ko}" ]; then
	skip "no hci_uart.ko or btrtl.ko to inspect (their absence already failed above)"
elif ! command -v modinfo >/dev/null 2>&1; then
	skip "no modinfo here to read the module's tables"
else
	# One modinfo per module, read into a variable, for the reason
	# tests/lib.sh gives: never end a pipeline with grep -q.
	aliases="$(modinfo -F alias "${hci_uart_ko}" 2>/dev/null)"
	assert_contains "hci_uart.ko matches the compatible our device tree uses" \
		"${aliases}" "realtek,rtl8723ds-bt"

	# btrtl's UART 8723D entry (btrtl.c:175-181) asks request_firmware() for
	# these two, and both are mandatory: the config blob is the only source
	# of the 1,500,000 baud rate and the flow-control flag. layout.conf is
	# what tells installer/harvest-bt-firmware.sh where to put them, so a
	# disagreement between the two is a device that harvests a file nothing
	# will ever ask for.
	fw_list="$(modinfo -F firmware "${btrtl_ko}" 2>/dev/null)"
	assert_contains "btrtl.ko asks for the firmware layout.conf harvests" \
		"${fw_list}" "rtl_bt/${BT_FIRMWARE_FW}"
	assert_contains "and the config blob beside it" \
		"${fw_list}" "rtl_bt/${BT_FIRMWARE_CONFIG}"
	assert_eq "which is the directory layout.conf names" "/lib/firmware/rtl_bt" \
		"${BT_FIRMWARE_DIR}"
fi

# Load order, cross-checked against the built dependency the init script does
# not name. hci_uart pulls crc-ccitt (H5's framing checksum) and bluetooth
# pulls ecdh_generic; neither is in layout.conf's BT_MODULES and neither needs
# to be, because build-p1-image.sh runs depmod over the installed tree and
# busybox modprobe follows modules.dep. This asserts the module that
# dependency resolves to actually exists, since a missing one would fail the
# modprobe at the far end with a message about the wrong module.
if [ -n "$(find "${out}/modules" -name ecdh_generic.ko)" ]; then
	pass "built ecdh_generic.ko, which bluetooth.ko depends on"
else
	fail "did not build ecdh_generic.ko: modprobe bluetooth would fail on the device"
fi

heading "round 15: the clock that survives a power off, and the one suspend instrument"

# THE RTC HALF. docs/power/sleep.md section 10 is the whole argument and it
# comes to one sentence: hctosys reads whichever device is rtc0 at the moment
# it registers (drivers/rtc/class.c), this image has no module autoloader and
# nothing modprobes the PMIC's RTC, so as a module it never registered and the
# built-in SNVS took rtc0. The SNVS counter on this board reads seconds since
# boot, so the system clock started at 1970 plus uptime every time.
#
# The device tree's rtc0/rtc1 aliases are the other half and tests/57 guards
# them. Neither half works alone: built in with no alias is a race between two
# drivers for rtc0, and an alias with no driver is an alias pointing at a
# device that never appears.
assert_contains "the BD71828's RTC is built in, not a module nothing can load" \
	"${frag}" "CONFIG_RTC_DRV_BD70528=y"
assert_not_contains "and is not asked for as a module any more" "${frag_code}" \
	"CONFIG_RTC_DRV_BD70528=m"
assert_contains "the SNVS RTC stays built in beside it" "${frag}" \
	"CONFIG_RTC_DRV_SNVS=y"
if grep -q '^CONFIG_RTC_DRV_BD70528=y' "${config}"; then
	pass "the built config has the PMIC RTC built in"
else
	fail "the built config lacks CONFIG_RTC_DRV_BD70528=y: out/mainline predates round 15, rebuild with ./mainline/build.sh"
fi
# HCTOSYS_DEVICE is deliberately left at its default. Sleep.md 10.5: without
# aliases a string here names nothing stable, and with them "rtc0" is exactly
# right. This asserts the default has not moved under us.
assert_eq "hctosys still reads rtc0, which the aliases now define" '"rtc0"' \
	"$(sed -n 's/^CONFIG_RTC_HCTOSYS_DEVICE=//p' "${config}")"

# THE SUSPEND HALF. Four lines that change nothing and are stated so a
# defconfig change cannot take sleep away quietly, and one that is a real
# change: PM_ADVANCED_DEBUG is the only thing in this build that will name
# which device blocked a suspend (sleep.md 5.1). It is a bench instrument and
# whoever proves a sleep cycle may take it out again.
for sym in CONFIG_SUSPEND=y CONFIG_PM=y CONFIG_PM_SLEEP=y CONFIG_SUSPEND_FREEZER=y; do
	assert_contains "the fragment states ${sym%%=*}" "${frag}" "${sym}"
done
assert_contains "and asks for the per-device suspend instrument" "${frag}" \
	"CONFIG_PM_ADVANCED_DEBUG=y"
if grep -q '^CONFIG_PM_ADVANCED_DEBUG=y' "${config}"; then
	pass "the built config carries it, so pm_print_times exists on the device"
else
	fail "the built config lacks CONFIG_PM_ADVANCED_DEBUG=y: out/mainline predates round 15, rebuild with ./mainline/build.sh"
fi
# The three that must stay out, sleep.md 5.3: nothing here uses
# /sys/power/wake_lock, and autosleep is the kernel deciding to suspend on its
# own. That was the failure S45libra2-power was neutered to prevent
# (DEVIATIONS 172); round 14f un-neutered it, and these three stay out anyway,
# for the better reason. When the device sleeps it is because libra2-powerd
# decided so, against an idle clock, an inhibit file and a marker for a card
# that belongs to somebody else's computer. A kernel that sleeps by itself
# knows none of that (DEVIATIONS 376).
for sym in PM_WAKELOCKS PM_AUTOSLEEP PM_USERSPACE_AUTOSLEEP; do
	if grep -q "^CONFIG_${sym}=y" "${config}"; then
		fail "CONFIG_${sym} is set: autosleep would put the device to sleep out from under an acceptance test"
	else
		pass "CONFIG_${sym} stays out"
	fi
done

finish

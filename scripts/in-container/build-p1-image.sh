#!/usr/bin/env bash
#
# Runs INSIDE the build container, as root (tar ownership and device nodes
# have to survive, same reason as make-rootfs-image.sh).
#
# Builds out/p1-mainline.ext4 - the round 5a' rootfs for partition 1, the
# third payload of the a' standalone-boot route (docs/standalone-boot.md
# section 5). It is the round-1 rootfs (out/rootfs.tar: busybox init,
# dropbear, fbink, the libra2 init scripts) with the round-1 stock-kernel
# graft REPLACED by what a mainline standalone boot needs:
#
#   - /lib/modules/<release>/ from out/mainline/modules (the mainline
#     kernel's own modules_install tree), depmod run so busybox modprobe
#     works at boot, plus - when out/rtl8723ds/ exists - the out-of-tree
#     rtl8723ds driver at extra/rtl8723ds.ko, ALONGSIDE rtw88_8723ds and
#     never in place of it (round 6d, path (b) for the radio);
#   - /lib/firmware per the section 16 flown manifest: rtw88/rtw8723d_fw.bin
#     (+ licence) fetched and sha256-pinned via mainline/phase2/firmware.lock,
#     and regulatory.db and regulatory.db.p7s from the staged flown copies
#     (sha256-pinned below). NOT imx/epdc/epdc.fw: round 11a took the E Ink
#     waveform out of the image for good. It is E Ink's per-panel blob, this
#     project may not hand it out (DEVIATIONS 316 and 321), and it never had
#     to be shipped - every Libra 2 carries its own in a raw slot at sector
#     14336, so usr/sbin/libra2-waveform reads it off the device at boot,
#     before the EPDC module loads;
#   - the mainline overlay (mainline/rootfs/): S20libra2-display, which loads
#     fp9931 + mxc_epdc_drm with the field-proven parameters so the launcher
#     has a /dev/fb0 to render into, then aw99703 so it has a LIT panel to
#     render onto. Round 14f took the S45libra2-power STUB out of that
#     overlay: from build 284 the image ships the real script out of
#     out/rootfs.tar, which starts libra2-powerd, so the device sleeps on
#     its own. The stub's three reasons were all answered on the dev unit on
#     2026-09-02 (DEVIATIONS 376); the guard below now asserts the opposite
#     of what it used to;
#   - S00libra2-logs is deliberately KEPT live (unlike the RAM-boot
#     initramfs, which neuters it): a standalone boot has no host, so the
#     FAT partition is the only place evidence can land. DEVIATIONS 172.
#
# Round 5c-1 adds the launcher and the app model (docs/apps.md), all of it
# entering through THIS build per the rebuild-from-nothing rule:
#
#   - /etc/libra2-linux-release is REWRITTEN from the repo's VERSION file,
#     so the version the launcher shows on home and About can never again
#     be older than the build that produced the image (section 30's
#     stale-string note);
#   - /usr/bin/libra2-input, the one evdev reader launcher and apps share,
#     cross-compiled STATIC here from mainline/src/libra2-input/ with the
#     container's arm-linux-gnueabihf toolchain (the rootfs is static-musl,
#     a static binary owes it nothing);
#   - /apps/<name>/ from mainline/apps/* - the system apps, each checked
#     against the contract (app.conf with name= and exec=, exec present)
#     before it is allowed in;
#   - /apps-user/ (empty) - where libra2-appsync unpacks the artifacts on
#     the card and, from round 25, where libra2-appmount loop-mounts the
#     app images on it. KOReader is one of those now and is not on p1.
#     artifacts at boot - and /var/lib/libra2/ for app state;
#   - an /etc/inittab respawn entry for /usr/bin/libra2-launcher: init is
#     the launcher's supervisor, and boot ends in the menu.
#
# Round 6c retired the boot splash and round 7c brings a different one back.
# What 6c killed was S99libra2-splash: three fbink lines at the end of rcS, and
# fbink draws in the framebuffer's NATIVE orientation, landscape 1680x1264,
# while only the launcher rotates to portrait. Every boot showed a landscape
# frame before the portrait UI replaced it, which reads as a device that has
# not finished booting.
#
# 7c does not undo that finding, it removes its cause. The new splash is a
# full-panel picture drawn by /usr/bin/libra2-splash, which turns the image by
# the same rule fb.rs uses and therefore lands portrait, and which issues no
# MXCFB ioctl (see its header for why that matters more than the orientation
# did). It is generated here from tools/gen-splash.py and the product name in
# usr/share/libra2-linux/os-name, and drawn by S21libra2-splash at boot and by
# the same script's stop on every halt. The fbink rule stands and is now
# absolute: nothing in rc.d calls fbink at all.
#
# Everything the OLD splash said in words still lives in the launcher: version
# on home and About, kernel on About, and the USB SSH address beside them. The LED still lights, from S00libra2-logs onwards, and
# the logs on the FAT partition still carry the whole boot.
#
# Round 5c-2 adds KOReader as a payload app (docs/koreader-port.md): the
# app's wrapper/patches live in mainline/apps/koreader/ but its 42 MB
# release + glibc runtime come from the out/dl cache that
# scripts/fetch-koreader.sh assembles. Present, it is merged and a
# /lib/ld-linux-armhf.so.3 symlink makes the shipped loader reachable at
# the interp path; absent, the app is skipped loudly. A staging-size budget
# is asserted before mke2fs either way.
#
# What has changed since: KOReader is the ONLY system app. The txt reader
# that used to ride beside it in git is gone, so "skipped loudly and the
# image still builds" no longer holds - with no payload cache there are no
# apps at all, and the build now stops there rather than shipping a home
# screen with no tiles. See the app_count guard below.
#
# Round 12c adds one more thing a payload app must carry: the first-start
# seed named by PAYLOAD_SEED_DIR, which is KOReader's own first start done
# once at payload assembly time (DEVIATIONS 350 measured 23 seconds for it on
# a fresh card against 5.9 warm). Merged with the rest of the payload and
# checked for by name, because a payload cache assembled before that round
# would otherwise ship an image whose only symptom is a slow first start on
# somebody else's device.
#
# Deterministic in the round-1 sense: every input is named and hash-pinned
# (rootfs.tar from the pinned Buildroot, modules from the pinned kernel
# commit, all four firmware files pinned here or in firmware.lock), the
# same mke2fs invocation and layout.conf parameters as the round-1 image,
# and the output's sha256 + a full content manifest are recorded. Bit-level
# reproducibility is not claimed (mke2fs stamps UUIDs and times), same as
# round 1: the manifest and hashes are the provenance.
set -euo pipefail

die() {
	printf 'build-p1-image: error: %s\n' "$*" >&2
	exit 1
}
say() {
	printf '==> %s\n' "$*"
}

# shellcheck source=/dev/null
. /repo/layout.conf

repo=/repo
tar_in=/out/rootfs.tar
mods_in=/out/mainline/modules/lib/modules
img_out=/out/p1-mainline.ext4
manifest_out=/out/p1-manifest.txt
staging=/build/p1-staging
overlay="${repo}/mainline/rootfs"
fwlock="${repo}/mainline/phase2/firmware.lock"

# The flown firmware bytes, pinned. The regulatory pair is the copy that
# flew section 16 (staged at out/phase2/initramfs-build/fw; item 165
# provenance) - the hash is the contract, the location is convenience.
#
# There is no epdc.fw pin any more and there is no epdc.fw. Round 11a moved
# the waveform to the device: DEVIATIONS 321, and the whole argument is in
# mainline/rootfs/etc/libra2-linux/waveform.conf. The dev unit's own blob
# stays in backups/build-inputs/fw/ for the bench, and this build must not
# want it: an image that carries it cannot be published (item 316).
REGDB_SHA256=2fb33ca0074db573e05ef7dd50bb45b63c0ff98b7e852e1105ebad536fae8e6b
REGDB_P7S_SHA256=c941c08f51c93e46722293b85631604c3740d86c3de0c75f79aef50d2e919179
EPDC_FW_PATH=lib/firmware/imx/epdc/epdc.fw

fw_stage="${P1_FW_DIR:-/out/phase2/initramfs-build/fw}"

[ "$(id -u)" = "0" ] || die "must run as root inside the container"
[ -f "${tar_in}" ] || die "${tar_in} is missing - run ./build.sh rootfs first"
[ -f "${fwlock}" ] || die "${fwlock} is missing"
[ -d "${mods_in}" ] ||
	die "${mods_in} is missing - run ./mainline/build.sh first (the p1 image carries the mainline kernel's own modules, not stock's)"

# Exactly one kernel release, and it has to contain real modules: an image
# whose modprobe finds nothing boots to a blank panel with no display stack.
releases=()
for d in "${mods_in}"/*/; do
	[ -d "${d}" ] && releases+=("$(basename "${d}")")
done
[ "${#releases[@]}" -eq 1 ] ||
	die "expected exactly one kernel release under ${mods_in}, found: ${releases[*]:-none}"
release="${releases[0]}"
kocount="$(find "${mods_in}/${release}" -name '*.ko' | wc -l | tr -d ' ')"
[ "${kocount}" -gt 0 ] || die "no .ko files under ${mods_in}/${release}"
for must in mxc_epdc_drm.ko fp9931.ko; do
	find "${mods_in}/${release}" -name "${must}" | grep -q . ||
		die "${must} is not in the module tree - the launcher has nothing to render into without the display stack"
done
# aw99703.ko is held to the same standard, one line down rather than in the
# loop above, because the consequence is different and the message has to say
# so: without it the machine boots and renders, and the panel is simply dark.
# Round 6c is the round where a frontlight that lights on the bench was found
# to be dark on every boot because nothing loaded it, so this build refuses to
# ship an image whose S20 has nothing to load.
find "${mods_in}/${release}" -name aw99703.ko | grep -q . ||
	die "aw99703.ko is not in the module tree - the image would boot with the frontlight dark (CONFIG_BACKLIGHT_AW99703=m, mainline/config/libra2.fragment)"
say "mainline modules: ${release}, ${kocount} .ko files"

# --- staging -----------------------------------------------------------------

say "unpacking ${tar_in} into ${staging}"
rm -rf "${staging}"
mkdir -p "${staging}"
tar --extract --file "${tar_in}" --directory "${staging}" --numeric-owner ||
	die "unpacking ${tar_in} failed"

for required in bin/busybox usr/bin/flock usr/bin/fbink usr/sbin/dropbear \
	etc/init.d/S30libra2-usbnet etc/libra2-linux/layout.conf; do
	[ -e "${staging}/${required}" ] || die "the rootfs is missing ${required}"
done

# --- round 6c: the boot splash is retired -------------------------------------
#
# S99libra2-splash is deleted from the tree, but out/rootfs.tar is baked by
# Buildroot in a separate, much longer build, so a tar made before this change
# still carries the script. Removing it here is what makes the change reach the
# flashable artefact, and it is the same shape as the v1 launcher's retirement
# further down: an image that still has the file is an image that still draws
# the landscape splash, whatever the tree says.
rm -f "${staging}/etc/init.d/S99libra2-splash"

# The two files this change edits, taken from the tree rather than from the
# tar, for the same reason. They are the canonical copies - Buildroot installs
# exactly these - so on a freshly built tar this is a no-op, and on an older
# one it is the difference between an image that draws at boot and one that
# does not. Absent, the build FAILS: silently shipping the tar's older copy is
# how a fix gets reported as flashed when it was not.
#
# Two files, named one at a time rather than looped over: a loop over a single
# word is SC2043, and the second of these does not come from the same place as
# the first.
br2_overlay="${repo}/br2-external/board/kobo/libra2/rootfs-overlay"
# A cached Buildroot archive supplies compiled dependencies, not older policy
# scripts. Refresh the complete source overlay before the mainline overlay.
cp -a "${br2_overlay}/." "${staging}/"
# Release assembly must not silently reuse an older power daemon from the tar.
if [ "${P1_RELEASE_BUILD:-0}" = 1 ]; then
    [ -s /out/powerd/libra2-powerd ] || die "missing current out/powerd/libra2-powerd"
    install -m 0755 /out/powerd/libra2-powerd "${staging}/usr/sbin/libra2-powerd"
    [ -s /out/orientd/libra2-orientd ] || die "missing current out/orientd/libra2-orientd"
    install -m 0755 /out/orientd/libra2-orientd "${staging}/usr/sbin/libra2-orientd"
fi
# Keep sleep and startup persistence current even when rootfs.tar predates them.
for helper in pm libra2-light-state; do
    install -m 0755 "${br2_overlay}/usr/sbin/${helper}" "${staging}/usr/sbin/${helper}" ||
        die "could not stage current ${helper}"
done
# Refresh the lease hook even when the cached base rootfs predates it.
install -D -m 0755 "${br2_overlay}/usr/share/udhcpc/default.script.d/50libra2-network-up" \
    "${staging}/usr/share/udhcpc/default.script.d/50libra2-network-up" ||
    die "could not install the network freshness hook"
[ -f "${br2_overlay}/etc/init.d/S40libra2-wifi" ] ||
	die "the br2-external overlay is missing etc/init.d/S40libra2-wifi"
cp -f "${br2_overlay}/etc/init.d/S40libra2-wifi" "${staging}/etc/init.d/S40libra2-wifi" ||
	die "could not refresh S40libra2-wifi from the tree"
cp -f "${repo}/layout.conf" "${staging}/etc/libra2-linux/layout.conf" ||
	die "could not refresh /etc/libra2-linux/layout.conf from the tree"
chmod 0755 "${staging}/etc/init.d/S40libra2-wifi"
chmod 0644 "${staging}/etc/libra2-linux/layout.conf"

# Round 13, and refreshed from the tree for the same reason as the two above.
# This file decides where syslogd writes, and it is what lets libra2-usb move
# the log off the card for as long as a computer has it. The tar's older copy
# names the card unconditionally, so an image built with it has a logger that
# pins the mount and a "connect to computer" that can never unmount anything.
[ -f "${br2_overlay}/etc/default/syslogd" ] ||
	die "the br2-external overlay is missing etc/default/syslogd"
cp -f "${br2_overlay}/etc/default/syslogd" "${staging}/etc/default/syslogd" ||
	die "could not refresh /etc/default/syslogd from the tree"
chmod 0644 "${staging}/etc/default/syslogd"
grep -q 'USB_SHARE_SYSLOG_MARKER' "${staging}/etc/default/syslogd" ||
	die "/etc/default/syslogd in staging does not read the share marker: the
log would stay on the card and the card could never be handed to a computer"

# And the same for S00libra2-logs, which since round 13 takes its mount
# options from layout.conf rather than carrying its own copy of them. A tar
# older than that change mounts the card with a second set of options that
# nothing here can see.
[ -f "${br2_overlay}/etc/init.d/S00libra2-logs" ] ||
	die "the br2-external overlay is missing etc/init.d/S00libra2-logs"
cp -f "${br2_overlay}/etc/init.d/S00libra2-logs" "${staging}/etc/init.d/S00libra2-logs" ||
	die "could not refresh S00libra2-logs from the tree"
chmod 0755 "${staging}/etc/init.d/S00libra2-logs"

# The product name, from the ONE file that holds it. Refreshed from the tree
# for the same reason as the two above: out/rootfs.tar is baked in a much
# longer Buildroot run, so a tar made before this file existed carries no name
# at all and a tar made before a rename carries the old one. Everything that
# draws the name reads this file, so a stale copy is a stale product.
[ -f "${br2_overlay}/usr/share/libra2-linux/os-name" ] ||
	die "the br2-external overlay is missing usr/share/libra2-linux/os-name"
mkdir -p "${staging}/usr/share/libra2-linux"
cp -f "${br2_overlay}/usr/share/libra2-linux/os-name" \
	"${staging}/usr/share/libra2-linux/os-name" ||
	die "could not refresh /usr/share/libra2-linux/os-name from the tree"
chmod 0644 "${staging}/usr/share/libra2-linux/os-name"
os_name="$(tr -d '\r\n' <"${staging}/usr/share/libra2-linux/os-name")"
[ -n "${os_name}" ] || die "usr/share/libra2-linux/os-name is empty"

say "S40libra2-wifi, layout.conf and the name (${os_name}) refreshed from the tree"

# The round-1 tar may carry a stock-kernel graft (/lib/modules/4.1.15,
# /drivers). Neither belongs in a mainline image; both mislead modprobe.
rm -rf "${staging}/lib/modules" "${staging}/drivers"

# --- modules -----------------------------------------------------------------

say "grafting /lib/modules/${release}"
mkdir -p "${staging}/lib/modules"
cp -a "${mods_in}/${release}" "${staging}/lib/modules/" ||
	die "module copy failed"
# modules_install writes symlinks into the build tree; they point nowhere on
# the device and confuse nothing once removed.
find "${staging}/lib/modules/${release}" -maxdepth 1 -type l -delete

# Round 6d: the out-of-tree rtl8723ds, path (b) for the radio, grafted in
# BESIDE rtw88_8723ds and never over it. Both drivers claim the same SDIO
# card, so the field session can load one, unload it and load the other on a
# single boot and compare. rtw88 stays the boot default: layout.conf's
# WIFI_MODULES_MAINLINE is untouched and S40libra2-wifi still names it.
#
# Optional, the same shape as the KOReader payload cache: built by
# ./mainline/build-rtl8723ds.sh, which needs network and so cannot run from
# inside this offline build. Absent, the image is built without it and said
# so plainly. Present, it must be the right kernel or it is a fault, not a
# skip - a module that cannot load is worse than a module that is not there.
rtl_ko=/out/rtl8723ds/rtl8723ds.ko
rtl_bundled=0
if [ -f "${rtl_ko}" ]; then
	command -v modinfo >/dev/null 2>&1 ||
		die "no modinfo in the container, so the rtl8723ds vermagic cannot be
checked against this image's kernel. Shipping it unchecked is not an option."
	rtl_vermagic="$(modinfo -F vermagic "${rtl_ko}")"
	ref_ko="$(find "${staging}/lib/modules/${release}" -name 'rtw88_8723ds.ko*' -print -quit)"
	[ -n "${ref_ko}" ] ||
		die "no rtw88_8723ds.ko in the grafted modules - rtl8723ds ships alongside it, not instead of it"
	ref_vermagic="$(modinfo -F vermagic "${ref_ko}")"
	[ "${rtl_vermagic}" = "${ref_vermagic}" ] ||
		die "out/rtl8723ds/rtl8723ds.ko has vermagic '${rtl_vermagic}' but this
image's kernel is '${ref_vermagic}'. It was built against a different kernel
and would never load. Re-run ./mainline/build.sh then ./mainline/build-rtl8723ds.sh."
	install -D -m 0644 "${rtl_ko}" \
		"${staging}/lib/modules/${release}/extra/rtl8723ds.ko"
	rtl_bundled=1
	say "rtl8723ds: grafted into /lib/modules/${release}/extra (vermagic ok)"
else
	say "rtl8723ds: NOT bundled - no out/rtl8723ds/rtl8723ds.ko."
	say "  ./mainline/build-rtl8723ds.sh (needs network), then rebuild with"
	say "  ./mainline/mkp1.sh. rtw88_8723ds is unaffected either way."
fi

command -v depmod >/dev/null 2>&1 || die "no depmod in the container"
depmod -a -b "${staging}" "${release}" ||
	die "depmod failed - busybox modprobe would find nothing at boot"
[ -s "${staging}/lib/modules/${release}/modules.dep" ] ||
	die "depmod produced no modules.dep"

# Both drivers have to be reachable by name. depmod indexes extra/ like any
# other directory, so this is an assertion, not a hope - and the two are named
# apart on purpose so nothing can confuse them.
if [ "${rtl_bundled}" = "1" ]; then
	grep -q '^extra/rtl8723ds\.ko' "${staging}/lib/modules/${release}/modules.dep" ||
		die "depmod did not index extra/rtl8723ds.ko - modprobe rtl8723ds would fail"
	grep -q 'rtw88_8723ds\.ko' "${staging}/lib/modules/${release}/modules.dep" ||
		die "depmod lost rtw88_8723ds.ko"
	say "both radio drivers are in modules.dep: rtl8723ds and rtw88_8723ds"
fi

# --- firmware ----------------------------------------------------------------

fwdir="${staging}/lib/firmware"
mkdir -p "${fwdir}"

# rtw88: fetched and pinned exactly the way build-phase2.sh does it. The
# lock is never rewritten by a build.
while read -r want name url; do
	case "${want}" in '' | \#*) continue ;; esac
	dest="${fwdir}/${name}"
	mkdir -p "$(dirname "${dest}")"
	if [ -f "${fw_stage}/${name}" ]; then
		cp "${fw_stage}/${name}" "${dest}"
	elif ! curl --fail --location --silent --show-error --retry 3 \
		--output "${dest}" "${url}"; then
		rm -f "${dest}"
		die "could not fetch ${name} from ${url}"
	fi
	got="$(sha256sum "${dest}" | cut -d' ' -f1)"
	[ "${want}" = "${got}" ] || {
		rm -f "${dest}"
		die "sha256 mismatch for ${name}: expected ${want}, got ${got}"
	}
	say "sha256 ok: ${name}"
done <"${fwlock}"

# regulatory.db + .p7s: staged flown copies, hash-verified. cfg80211 is
# built in (kobo_defconfig) and asks for these at boot; without them the
# parked radio investigation loses its regulatory baseline (section 16 ran
# WITH them loaded, so the p1 system matches the flown state).
for pair in "regulatory.db ${REGDB_SHA256}" "regulatory.db.p7s ${REGDB_P7S_SHA256}"; do
	name="${pair%% *}"
	want="${pair##* }"
	src="${fw_stage}/${name}"
	[ -f "${src}" ] ||
		die "${src} is missing. The regulatory pair is a staged input (the
section-16 flown copies); point P1_FW_DIR at a directory holding
regulatory.db and regulatory.db.p7s with the pinned hashes."
	got="$(sha256sum "${src}" | cut -d' ' -f1)"
	[ "${want}" = "${got}" ] ||
		die "sha256 mismatch for ${name}: expected ${want}, got ${got}"
	install -m 0644 "${src}" "${fwdir}/${name}"
	say "sha256 ok: ${name}"
done

# epdc.fw: NOT STAGED, and this is the assertion that keeps it out.
#
# Round 11a. The waveform is E Ink's, calibrated per panel batch, and every
# image before this one baked the development unit's copy into p1 - which made
# a public release impossible (DEVIATIONS 316) and gave every reader another
# unit's panel data. It is now read off the device's own raw slot at boot by
# /usr/sbin/libra2-waveform, which S20libra2-display runs in front of the EPDC
# modprobe. DEVIATIONS 321.
#
# The directory is made all the same, so the helper writes into a path that
# already exists with the right mode, and because an empty imx/epdc in the
# manifest says out loud that the absence is deliberate rather than a build
# that lost its input.
#
# A blob staged at ${fw_stage} or left over in the phase-2 payload is IGNORED,
# not copied: the bench keeps its copy in backups/build-inputs/fw/ and mkp1.sh
# --fw-dir points at that directory for the regulatory pair. Passing the
# waveform in must not put it back in an image.
mkdir -p "${fwdir}/imx/epdc"
for stray in "${fw_stage}/epdc.fw" /out/phase2/libra2-linux/imx/epdc/epdc.fw; do
	[ -f "${stray}" ] || continue
	say "ignoring ${stray}: the waveform is read off the device at boot and is not shipped (DEVIATIONS 321)"
done
say "epdc.fw is NOT staged: libra2-waveform reads it off the device at boot"
# The assertion that this stayed true is NOT here. It is one step above the
# image build, over the finished staging tree, because "no step staged it" and
# "no step staged it and no later step put it back" are different claims and
# only the second one is worth anything.

# The Bluetooth pair, harvested rather than shipped, and OPTIONAL here.
#
# rtl_bt/rtl8723ds_fw.bin and rtl8723ds_config.bin are Realtek's, proprietary,
# with no licence text anywhere and absent from linux-firmware, so this project
# ships neither. Every Libra 2 has its own copy under Kobo's names, and on the
# bench there is a whole stock partition sitting in backups/ to take it from -
# so the image built here carries it and the RAM-boot and field sessions do not
# have to run the installer's harvest first.
#
# Optional means optional: a checkout without those backups (they are
# gitignored) builds an image with no Bluetooth firmware, says so on the
# console and says so in the manifest. It does not fail. What it must never do
# is claim to have harvested and not have; bt_firmware_state carries that fact
# into the provenance block below.
#
# On a user's device the same two files come from their own stock rootfs, taken
# by installer/flash-rootfs.sh before it overwrites the partition, and
# S47libra2-bluetooth installs them from the card at boot.
bt_firmware_state="absent"
bt_harvest="${repo}/installer/harvest-bt-firmware.sh"
bt_src="${P1_BT_FIRMWARE_SRC:-}"
if [ "${P1_RELEASE_BUILD:-0}" = 1 ]; then
    # Every customer's installer harvests their own stock copy. Never pull a
    # development device's blobs into a distributable image, even implicitly.
    [ -z "${bt_src}" ] || die "release assembly refuses P1_BT_FIRMWARE_SRC"
    rm -rf "${fwdir}/rtl_bt"
elif [ -z "${bt_src}" ]; then
	# First match wins, newest layout first. Both are whole-p1 filesystem
	# images of the dev unit; neither is committed.
	for cand in "${repo}"/backups/*/p1-stock.img \
		"${repo}"/backups/libra2-dev-p1-fresh.img.gz; do
		if [ -f "${cand}" ]; then
			bt_src="${cand}"
			break
		fi
	done
fi

if [ ! -x "${bt_harvest}" ]; then
	die "${bt_harvest} is missing or not executable. It is the one place the
known-good firmware hashes live, and the installer needs it too."
elif [ -z "${bt_src}" ]; then
	say "no stock p1 image under ${repo}/backups - no Bluetooth firmware in this image"
	say "  set P1_BT_FIRMWARE_SRC to one, or let the installer harvest it on the device"
elif "${bt_harvest}" --layout "${repo}/layout.conf" --from-image "${bt_src}" \
	--to "${fwdir}/rtl_bt"; then
	bt_firmware_state="harvested from $(basename "${bt_src}")"
	say "Bluetooth firmware staged into lib/firmware/rtl_bt"
else
	# Loud, and not fatal. A refused hash is a firmware version nobody has
	# looked at, which is a thing to report rather than a thing to stop an
	# image build over.
	say "the Bluetooth firmware harvest from ${bt_src} REFUSED - no rtl_bt in this image"
	rm -rf "${fwdir}/rtl_bt"
fi

# --- the mainline overlay ----------------------------------------------------

say "applying the mainline overlay (S05libra2-usbgadget, S15libra2-cpufreq, S20libra2-display, S46libra2-powerkey, S47libra2-bluetooth, S48libra2-orientd)"
[ -f "${overlay}/etc/init.d/S20libra2-display" ] ||
	die "mainline/rootfs is missing S20libra2-display"
[ -x "${overlay}/etc/init.d/S16libra2-led" ] ||
	die "mainline/rootfs is missing the power LED startup policy"
# Round 14f: the overlay must NOT carry an S45libra2-power any more. One here
# would be laid over the real script and would be a stub again by definition,
# because the only reason to override the rootfs one is to stop it (DEVIATIONS
# 172, answered by 376). Said as a refusal rather than left to the content
# check further down, so the reason is at the file rather than at the symptom.
[ ! -e "${overlay}/etc/init.d/S45libra2-power" ] ||
	die "mainline/rootfs/etc/init.d/S45libra2-power is back: the overlay must not
override the real power script any more (DEVIATIONS 376). Delete it, or if the
device genuinely has to stop sleeping again, say so in DEVIATIONS and change
this build rather than shadowing the script"
[ -f "${overlay}/etc/init.d/S15libra2-cpufreq" ] ||
	die "mainline/rootfs is missing S15libra2-cpufreq: the governor would be left at the shipped ondemand defaults and the page turn goes back to a second (DEVIATIONS 245)"
[ -f "${overlay}/etc/init.d/S47libra2-bluetooth" ] ||
	die "mainline/rootfs is missing S47libra2-bluetooth: this image would carry
bluetoothd and no way to start it, and nothing would read the switch file the
launcher writes (docs/apps.md section 9)"
[ -x "${overlay}/usr/sbin/libra2-radio-power" ] ||
	die "mainline/rootfs is missing shared radio power ownership"
[ -f "${overlay}/etc/init.d/S48libra2-orientd" ] ||
	die "mainline/rootfs is missing S48libra2-orientd: this image would carry
libra2-orientd and no way to start it, and nothing would read the switch file
the launcher writes (docs/apps.md section 10)"
[ -f "${overlay}/usr/sbin/libra2-bt" ] ||
	die "mainline/rootfs is missing usr/sbin/libra2-bt: the launcher's only
Bluetooth verb"
# Round 11a. These two are the whole of the display's firmware supply now:
# without them the image ships no waveform AND no way to get one, which is a
# device that boots to ssh and a dark panel every time.
[ -f "${overlay}/usr/sbin/libra2-waveform" ] ||
	die "mainline/rootfs is missing usr/sbin/libra2-waveform: this image carries
no epdc.fw (DEVIATIONS 321) and would have nothing to read this panel's own
waveform off the device with, so the EPDC would never probe"
[ -f "${overlay}/etc/libra2-linux/waveform.conf" ] ||
	die "mainline/rootfs is missing etc/libra2-linux/waveform.conf: the slot's
position and the length rule live there and libra2-waveform refuses without it"
# Round 13. The gadget is not in the kernel any more (CONFIG_USB_ETH is off in
# mainline/config/libra2.fragment), so without this script the image boots with
# NO network at all: no usb0, no address, no ssh, on a device whose only link
# is the cable. It is the one file in this overlay whose absence costs the
# lifeline itself.
[ -f "${overlay}/etc/init.d/S05libra2-usbgadget" ] ||
	die "mainline/rootfs is missing S05libra2-usbgadget: this kernel builds no
legacy ethernet gadget, so nothing would create one and the image would boot
with no USB network and no way in"
[ -f "${overlay}/usr/sbin/libra2-usb" ] ||
	die "mainline/rootfs is missing usr/sbin/libra2-usb: the image would carry
a drive in its gadget and no way to put the card in it (docs/apps.md section 15)"
cp -a "${overlay}"/. "${staging}/"
# The overlay copy does not always carry the execute bit through (the
# post-build.sh lesson), and a non-executable init script fails silently.
chmod 0755 "${staging}"/etc/init.d/S*libra2-*
# And the same for the sbin helpers the overlay carries, for the same reason:
# a helper without its execute bit is a launcher button that does nothing.
for h in "${staging}"/usr/sbin/libra2-*; do
	[ -e "${h}" ] || continue
	chmod 0755 "${h}"
done

# --- S45libra2-power, the real one ------------------------------------------
#
# Round 14f. This used to assert the opposite: that the staged S45 was the
# neutered stub. Item 172's three reasons are all answered on hardware
# (DEVIATIONS 376), so the image ships the script that starts libra2-powerd
# and the device sleeps on its own.
#
# IT IS RE-STAGED FROM THE REPO rather than taken on trust from out/rootfs.tar,
# for exactly the reason /etc/libra2-linux-release is rewritten from VERSION
# above: the tar is baked by Buildroot separately and much more slowly than the
# tree changes, so a tar made before a change to this script still carries the
# old one, and nothing downstream would say so. The repo's copy is the single
# source of truth and this step re-reads it on every p1 build. Round 14f is the
# round that proves it matters: the capability scan it grew is what stops
# powerd watching three stock node numbers that are not the mainline ones.
real_s45="${repo}/br2-external/board/kobo/libra2/rootfs-overlay/etc/init.d/S45libra2-power"
[ -f "${real_s45}" ] ||
	die "the rootfs overlay has no S45libra2-power: nothing would start
libra2-powerd and the image would never sleep on its own"
install -m 0755 "${real_s45}" "${staging}/etc/init.d/S45libra2-power" ||
	die "could not stage the real S45libra2-power"
cmp -s "${real_s45}" "${staging}/etc/init.d/S45libra2-power" ||
	die "the staged S45libra2-power is not the repo's"
# And the content, said in its own terms, so a future stub cannot arrive by
# some other route and pass the byte comparison above with itself.
grep -qF 'DAEMON=/usr/sbin/libra2-powerd' "${staging}/etc/init.d/S45libra2-power" ||
	die "the staged S45libra2-power never names libra2-powerd, so it starts nothing"
# -F: the needle is a literal shell fragment and a BRE would read the $ as an
# anchor and match nothing, which is the lesson S20's guards below already
# carry. It is the actual start line, so a script that only mentions the daemon
# in a comment does not pass.
# shellcheck disable=SC2016  # the needle IS literal script text
grep -qF '"${DAEMON}" -B -p "${PIDFILE}"' "${staging}/etc/init.d/S45libra2-power" ||
	die "the staged S45libra2-power does not start the daemon"
if grep -q 'NEUTERED' "${staging}/etc/init.d/S45libra2-power"; then
	die "S45libra2-power in staging is the neutered stub again (DEVIATIONS 376
un-neutered it; if the device must stop sleeping, argue it in DEVIATIONS rather
than shipping a stub with an assertion that no longer matches)"
fi
# The paths that script needs, checked HERE rather than discovered at boot on a
# device with no console. Each of these is a thing S45 hands the daemon, and a
# missing one is a power manager that cannot do the job it was started for.
# usr/bin/libra2-input is the fifth thing it needs and it is not here yet: it
# is cross-compiled into the staging tree further down, and the assertion that
# ties it to this script sits beside that step.
for need in usr/sbin/libra2-powerd usr/sbin/pm sbin/poweroff \
	etc/libra2-linux/layout.conf; do
	[ -e "${staging}/${need}" ] ||
		die "the image has no /${need}, which S45libra2-power needs to start
libra2-powerd (the daemon itself, the only thing that writes /sys/power, the
clean stop at a flat battery, and every path it passes)"
done
# layout.conf's power block, by key. S45 sources this file and joins its
# values; an absent key would expand to nothing and the daemon would be handed
# an empty path with no complaint from the shell.
for key in POWER_INHIBIT_NAME POWER_LOW_BATTERY_NAME POWER_SLEEP_CARD_NAME \
	POWER_SLEEP_CARD_ACK_NAME POWER_FRONTLIGHT_STATE_NAME POWER_LOG_NAME \
	POWER_CONF_NAME POWER_SUPPLY_DIR POWER_SUPPLY_BATTERY POWER_SUPPLY_AC \
	POWER_SUPPLY_USB POWER_LAUNCHER_PROCESS POWER_SLEEP_AFTER_MINUTES \
	POWER_POWEROFF_AFTER_MINUTES POWER_INPUT_DEVICES USB_SHARE_RUN_DIR \
	USB_SHARE_SYSLOG_MARKER; do
	grep -q "^${key}=" "${staging}/etc/libra2-linux/layout.conf" ||
		die "the image's layout.conf has no ${key}, which S45libra2-power joins
into an argument for libra2-powerd"
done
# The daemon's version, for the manifest, read from the Buildroot package that
# builds it rather than from the binary: the binary is ARM and this container
# cannot run it to ask "-V". A field session identifies a powerd by that
# number, so the manifest has to be able to say which one shipped.
powerd_mk="${repo}/br2-external/package/libra2-powerd/libra2-powerd.mk"
[ -f "${powerd_mk}" ] || die "no libra2-powerd package makefile at ${powerd_mk}"
powerd_version="$(sed -n 's/^LIBRA2_POWERD_VERSION *= *//p' "${powerd_mk}" | head -1)"
[ -n "${powerd_version}" ] ||
	die "${powerd_mk} names no LIBRA2_POWERD_VERSION"
say "S45libra2-power is the real script: this image starts libra2-powerd ${powerd_version} and sleeps on its own"
# Round 6a-2 un-pinned the waveform mode. The pin's stated reason was that
# AUTOWV is unproven on this panel (section 19), but external mode resolves
# AUTO in software and never reaches the AUTOWV classifier, so the pin had
# been guarding nothing since round 4, while still overriding the
# content-derived DU/GC16 choice that is the only way ioctl-less clients
# (the launcher, fbink) get a shorter waveform. DEVIATIONS 205.
#
# The default must therefore be UNPINNED, and this guard asserts that
# rather than the old =2. FORCE_WV_MODE survives as an A/B handle read
# from /etc/libra2-linux/display.conf, a file absent by default.
grep -q '^FORCE_WV_MODE=""$' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display default FORCE_WV_MODE is not unpinned (expected FORCE_WV_MODE=\"\")"
# And only the two section-proven modes may ever be pinned: DU (1) and
# GC16 (2). Anything else must fall back to unpinned, never reach modprobe.
#
# -F throughout below: these are literal shell fragments, not patterns, and
# one of them contains "$@", where a BRE reads the $ as an anchor and the
# match silently fails. That cost a build here; fixed strings cannot.
grep -qF '1 | 2)' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display lost the DU/GC16-only guard on FORCE_WV_MODE"
# The external working buffer stays non-negotiable: it is the round-4
# architecture that ended the scrambled grayscale (sections 22-25).
grep -qF 'set -- wb_mode=external' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display lost the field-proven module parameters"
# shellcheck disable=SC2016  # "$@" is a literal to find, not to expand
grep -qF 'modprobe mxc_epdc_drm "$@"' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display lost its modprobe invocation"
# Round 11a: and the waveform read that has to happen in front of it. The
# image carries no epdc.fw, so an S20 that goes straight to the modprobe asks
# the driver for a file nobody has written and the panel never comes up.
grep -qF 'libra2-waveform 2>' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display does not run libra2-waveform - this image ships no
epdc.fw (DEVIATIONS 321), so nothing would put this panel's waveform where the
EPDC asks for it"
# And the order, asserted rather than assumed: the read comes BEFORE the load.
# grep -n gives ascending line numbers, so the first match has to be the read.
[ "$(grep -n 'libra2-waveform 2>\|modprobe mxc_epdc_drm' \
	"${staging}/etc/init.d/S20libra2-display" | head -1 |
	grep -c libra2-waveform)" = "1" ] ||
	die "S20libra2-display runs libra2-waveform AFTER modprobe mxc_epdc_drm.
The driver asks for the firmware while it probes, so a read that lands after
the load is a read that comes one boot too late."
# Round 6c-2: the frontlight is part of this stack and part of these guards.
# The device tree was correct and the panel was still dark on every boot
# because no script loaded the driver (DEVIATIONS 223 fixed the tree; nothing
# fixed the load). An S20 without this line ships that bug back.
grep -qF 'modprobe aw99703' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display lost the frontlight load - the panel would come up dark on every boot"
# And loading it is only half of it: the launcher ADOPTS the live level
# rather than imposing one, so an S20 that loads the module and writes no
# level hands the reader whatever the driver powered on at.
grep -qF 'FRONTLIGHT_BOOT_DEFAULT=200' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display lost its boot brightness default - the frontlight would keep its power-on level"
# The cool channel, by name. FL2 is the cool half (DEVIATIONS 223) and the
# launcher reads warmth back as warm/(warm+cool), so writing the boot level
# anywhere else comes up the wrong colour with nothing to say so.
grep -qF 'FRONTLIGHT_COOL=1-0036' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display no longer names 1-0036 as the cool channel"
# Round 6c-3: and the WARM channel by name too, because it is now written
# rather than assumed. Round 6c-2 wrote cool only, on the stated ground that
# the driver registers both channels at 0. It does not: a fresh 0.6.1-round6c
# boot read 0-0036 at 2047 of 2047, so the panel came up full warm and the
# launcher, reading total = (warm + cool) / max, opened past 100%.
grep -qF 'FRONTLIGHT_WARM=0-0036' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display no longer names 0-0036 as the warm channel"
# The warm write itself. A staged S20 that names the warm channel and never
# writes to it is the shipped bug, so the guard is on the write, not the name.
# shellcheck disable=SC2016  # the needle IS literal script text
grep -qF 'bl_warm="/sys/class/backlight/${FRONTLIGHT_WARM}"' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display no longer resolves the warm channel to write it"
# shellcheck disable=SC2016  # ditto: the ${bl_warm} is S20's, not ours
grep -qF '> "${bl_warm}/brightness"' "${staging}/etc/init.d/S20libra2-display" ||
	die "S20libra2-display no longer writes the warm channel - it would come up at its power-on level, which was full scale on the dev unit"

# Round 7d: the governor. The image must carry the script AND the two measured
# numbers in it, because the script existing with the kernel's own defaults
# inside it would look exactly like the fix having landed. up_threshold 40 is
# what moved the working-buffer build from a random 155-or-350 ms to 155 ms on
# every partial page turn; io_is_busy 1 is what stops the epub read looking
# like idleness to the sampler (DEVIATIONS 245).
grep -qF 'ONDEMAND_UP_THRESHOLD=40' "${staging}/etc/init.d/S15libra2-cpufreq" ||
	die "S15libra2-cpufreq lost its up_threshold default - the page turn's working-buffer build goes back to 350 ms at random"
grep -qF 'ONDEMAND_IO_IS_BUSY=1' "${staging}/etc/init.d/S15libra2-cpufreq" ||
	die "S15libra2-cpufreq lost io_is_busy - the card read before a page draw reads as idle and holds the core at 198 MHz"
# Round 77: enforce the executable default, not a historical comment that
# happens to mention a governor assignment. cpufreq.conf remains overridable.
grep -qx 'GOVERNOR=schedutil' "${staging}/etc/init.d/S15libra2-cpufreq" ||
    die "S15libra2-cpufreq default is not schedutil (see round-77-schedutil.md)"

# --- round 7c: the splash, and the rule it did not repeal ---------------------
#
# The tool that draws it, cross-compiled STATIC here from
# mainline/src/libra2-splash/ with the container's arm-linux-gnueabihf
# toolchain, exactly as libra2-input is. The rootfs is static-musl and a static
# binary owes it nothing.
splash_src="${repo}/mainline/src/libra2-splash/libra2-splash.c"
[ -f "${splash_src}" ] || die "missing ${splash_src}"
command -v arm-linux-gnueabihf-gcc >/dev/null 2>&1 ||
	die "no arm-linux-gnueabihf-gcc in the container - rebuild the docker image"
arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -O2 -static \
	-o "${staging}/usr/bin/libra2-splash" "${splash_src}" ||
	die "libra2-splash would not cross-compile"
chmod 0755 "${staging}/usr/bin/libra2-splash"
say "libra2-splash cross-compiled ($(stat -c%s "${staging}/usr/bin/libra2-splash") bytes, static)"
python3 "${repo}/tools/gen-update-font.py" "${staging}/usr/share/libra2-linux/update-font.pgm"

# And the picture, GENERATED HERE from the geometry in tools/gen-splash.py and
# the name in the file refreshed above. It is not committed: a two megabyte
# raster in git is a binary blob nobody can review, and one generated from a
# script and a name file is a diff anybody can. tests/36-splash.sh regenerates
# it and compares.
command -v python3 >/dev/null 2>&1 ||
	die "no python3 in the container - rebuild the docker image"
# Both files come off ONE run of the generator, which is one compose and one
# render (tools/gen-splash.py, the --asset/--asset-png block). The PGM is
# libra2-splash's, at boot and on every halt; the PNG is round 17a's, and it is
# the face KOReader puts on the panel when a book goes to sleep, because inside
# a book KOReader owns sleep and its sleep screen wants an image file it can
# open (DEVIATIONS 377, docs/power/sleep.md). One canvas, so the mark on the
# glass is the same mark whichever program drew it.
python3 "${repo}/tools/gen-splash.py" --repo "${repo}" \
	--asset "${staging}/usr/share/libra2-linux/splash.pgm" ||
	die "the splash asset would not generate"
chmod 0644 "${staging}/usr/share/libra2-linux/splash.pgm"
splash_candidate="$(python3 "${repo}/tools/gen-splash.py" --print-shipped)"

# Round 17c: the same picture twice more, with one word under the name. The
# powered-off face and the sleep face ARE the splash with a caption - same
# mark, same name, one line under it and the group re-centred, which is a 47 px
# lift and nothing else (tools/gen-splash.py group_layout). S21libra2-splash
# draws the off one on every halt; the launcher draws the sleep one on its
# sleep card.
#
# THE TWO WORDS ARE ENGLISH AND THEY ARE WRITTEN HERE. They are deliberately
# NOT read from usr/share/libra2-linux/os-name: that file holds the product's
# name and nothing else, and "Sleeping" is not a name, it is what the device is
# doing. Renaming the product is still editing that one file, and it must not
# touch these two lines.
python3 "${repo}/tools/gen-splash.py" --repo "${repo}" \
	--asset "${staging}/usr/share/libra2-linux/splash-off.pgm" \
	--caption "Powered off" ||
	die "the powered-off splash asset would not generate"
chmod 0644 "${staging}/usr/share/libra2-linux/splash-off.pgm"
python3 "${repo}/tools/gen-splash.py" --repo "${repo}" \
	--asset "${staging}/usr/share/libra2-linux/splash-sleep.pgm" \
	--asset-png "${staging}/usr/share/libra2-linux/splash.png" \
	--caption "Sleeping" ||
	die "the sleep splash asset would not generate"
chmod 0644 "${staging}/usr/share/libra2-linux/splash-sleep.pgm"
chmod 0644 "${staging}/usr/share/libra2-linux/splash.png"

# The init script that calls it has to have arrived with the mainline overlay.
[ -f "${staging}/etc/init.d/S21libra2-splash" ] ||
	die "mainline/rootfs is missing S21libra2-splash - the image would boot and
halt with nothing on the panel"

# The asset and the panel have to agree before the image is built, not on the
# glass. --check parses the file the device will parse, with the code the
# device will run, so a generator that changed shape is caught here.
splash_check="${staging}/usr/bin/libra2-splash.check"
gcc -std=gnu99 -Wall -Wextra -O2 -o "${splash_check}" "${splash_src}" ||
	die "libra2-splash would not build for the container's own architecture"
# All three faces, because all three are read by that same C reader on the
# device: the plain one at boot, the off one at every halt, the sleep one by
# the launcher's sleep card.
for splash_face in splash.pgm splash-off.pgm splash-sleep.pgm; do
	"${splash_check}" --check \
		--asset "${staging}/usr/share/libra2-linux/${splash_face}" ||
		die "the generated ${splash_face} does not satisfy the reader that will draw it"
done
rm -f "${splash_check}"
say "splash asset generated: candidate ${splash_candidate}, ${os_name}, $(stat -c%s "${staging}/usr/share/libra2-linux/splash.pgm") bytes"
say "and its two captioned faces: splash-off.pgm (Powered off), splash-sleep.pgm (Sleeping)"

# The PNG has no --check of its own, because nothing on the device parses it
# with code we wrote: KOReader opens it through its own image pipeline. What
# CAN be checked here is that it is a PNG at the panel's portrait size, which
# is the pair of things a sleep screen scaled to fit would otherwise hide.
splash_png="${staging}/usr/share/libra2-linux/splash.png"
[ -s "${splash_png}" ] || die "the splash PNG was not written"
png_magic="$(head -c 8 "${splash_png}" | od -An -tx1 | tr -d ' \n')"
[ "${png_magic}" = "89504e470d0a1a0a" ] ||
	die "${splash_png} does not start with the PNG signature (got ${png_magic})"
# Width and height are the two big-endian 32-bit words of IHDR, at bytes 16-23.
png_w="$((0x$(dd if="${splash_png}" bs=1 skip=16 count=4 2>/dev/null | od -An -tx1 | tr -d ' \n')))"
png_h="$((0x$(dd if="${splash_png}" bs=1 skip=20 count=4 2>/dev/null | od -An -tx1 | tr -d ' \n')))"
if [ "${png_w}" != "1264" ] || [ "${png_h}" != "1680" ]; then
	die "the splash PNG is ${png_w}x${png_h}, not the panel's portrait 1264x1680"
fi
say "splash PNG generated: ${png_w}x${png_h}, $(stat -c%s "${splash_png}") bytes (KOReader's sleep face)"

# --- round 6c, still standing: NOTHING in rc.d draws through fbink ------------
#
# Checked here, on the assembled staging tree, because that is the only place
# both overlays and the tar meet - the tree alone cannot show a stale rootfs.tar
# putting the old splash back.
#
# Round 7c did NOT repeal this rule, it removed the last exception to it.
# fbink draws in the framebuffer's NATIVE orientation, landscape 1680x1264,
# while the UI is portrait, so an fbink draw is sideways whoever asks for it;
# and on this driver fbink's post-string MXCFB ioctl now succeeds and latches
# explicit-update mode away from deferred-io (patch 0012), which is a stuck
# panel rather than a cosmetic one. The splash goes on through libra2-splash,
# which turns the picture to match the launcher and issues no ioctl at all.
#
# So the allowance S46libra2-powerkey used to have is gone, and this loop now
# has no exceptions.
for s in "${staging}"/etc/init.d/S*; do
	[ -f "${s}" ] || continue
	name="$(basename "${s}")"
	# Comments stripped first: a script may explain this rule without
	# breaking it, and several do.
	if sed 's/#.*//' "${s}" | grep -qE '(^|[^[:alnum:]_])fbink[[:space:]]+-'; then
		die "${name} calls fbink. An fbink draw is landscape on this panel while
the launcher is portrait, and on this driver it also latches the explicit-update
mode that stops deferred-io ever driving the glass again. Draw with
libra2-splash, or explain the exception here."
	fi
done
say "no init script in the image draws through fbink"

# --- round 6c: SSH that survives the next flash -------------------------------
#
# The bench lost SSH entirely: password auth hung forever with no reply, and
# the image carried no key to fall back to. Three things enter here so that
# the next flash restores access without another field session.
#
# 1. THE KEY. /root/.ssh/authorized_keys is baked from the overlay copy at
#    usr/share/libra2-linux/authorized_keys. It is NOT left to `cp -a` to
#    place: git carries only the execute bit, so an overlay-placed key would
#    arrive 0644 inside a 0755 directory, and dropbear's checkfileperm()
#    (svr-authpubkey.c) refuses a key whose file, .ssh directory or home
#    directory is owned by anyone but the user or root, or is writable by
#    group or others. It says so only in its own log, never to the client,
#    so the client sees a refused key with no reason and the flash is
#    wasted. Modes are set explicitly below and then asserted.
#
#    dropbear's default authorized_keys_dir is "~/.ssh" (svr-runopts.c) and
#    root's home is /root (/etc/passwd), so /root/.ssh/authorized_keys is
#    exactly where it looks. That pairing is asserted too, because a changed
#    home directory would silently move the target.
#
# 2. THE HOST KEYS. Buildroot ships /etc/dropbear as a symlink to
#    /var/run/dropbear, and /var/run is a symlink to /run, which fstab
#    mounts as tmpfs. S50dropbear has a runtime dance that removes the
#    symlink and makes a real directory when the rootfs is writable, and
#    prints "New keys will be generated at each boot" to a console nobody
#    is reading when it is not. The image should not depend on that: the
#    directory is made real HERE, on p1, so the keys dropbear -R generates
#    on first use land on the rootfs and the client's known_hosts stops
#    going stale on every reboot. (A reflash still replaces p1 and so still
#    changes the host key. Nothing on p1 can fix that.)
#
# 3. -E. /etc/default/dropbear now carries it, and the reasoning is written
#    out in that file: dropbear logs through syslog() before it answers a
#    userauth request, musl's syslog() blocks with no timeout on a /dev/log
#    that nobody is draining, and that path is taken by a SUCCESSFUL key
#    login as well as by a password one. Baking the key in without this
#    would have bought nothing.

say "round 6c: baking key auth into the image"

authkeys_src="${staging}/usr/share/libra2-linux/authorized_keys"
ssh_access="development key"
if [ "${P1_RELEASE_BUILD:-0}" = 1 ]; then
	# A distributed image must grant access only to keys its owner supplies.
	: >"${authkeys_src}"
	ssh_access="owner keys only"
fi
if [ -n "${P1_BENCH_PUBLIC_KEY:-}" ]; then
	[ -s "${P1_BENCH_PUBLIC_KEY}" ] || die "missing explicit bench public key"
	awk 'NF { n++; if ($1 != "ssh-ed25519" || NF < 2) exit 1 } END { if (n != 1) exit 1 }' "${P1_BENCH_PUBLIC_KEY}" || die "bench access requires one Ed25519 public key"
	cp "${P1_BENCH_PUBLIC_KEY}" "${authkeys_src}"
	ssh_access="private bench key; not for distribution"
fi
[ -f "${authkeys_src}" ] ||
	die "the overlay did not deliver /usr/share/libra2-linux/authorized_keys.
That file is the device's key. Without it the image has no way in but the
password path, which is the thing that broke."

# Comments and blank lines are stripped so the installed file is exactly the
# key material, and is byte-identical to what S49libra2-authkeys rebuilds at
# boot. Nothing is sorted: the baked key stays first.
mkdir -p "${staging}/root/.ssh"
awk 'NF > 0 && substr($0, 1, 1) != "#"' "${authkeys_src}" \
	>"${staging}/root/.ssh/authorized_keys"

key_count="$(wc -l <"${staging}/root/.ssh/authorized_keys" | tr -d ' ')"
[ "${P1_RELEASE_BUILD:-0}" = 1 ] || [ "${key_count}" -ge 1 ] ||
	die "${authkeys_src} holds no key lines, only comments"
while read -r type rest; do
	[ -n "${rest}" ] || die "malformed authorized_keys line: '${type}'"
	case "${type}" in
	ssh-ed25519 | ssh-rsa | ecdsa-sha2-nistp* | sk-ssh-ed25519@* | sk-ecdsa-sha2-nistp*@*) ;;
	*) die "authorized_keys line 1 field is '${type}', not an SSH public key type" ;;
	esac
done <"${staging}/root/.ssh/authorized_keys"

chown 0:0 "${staging}/root" "${staging}/root/.ssh" \
	"${staging}/root/.ssh/authorized_keys"
chmod 0700 "${staging}/root"
chmod 0700 "${staging}/root/.ssh"
chmod 0600 "${staging}/root/.ssh/authorized_keys"

# Asserted, not assumed. These three modes are the whole difference between
# a key that works and a key refused in silence.
for pair in "root 700" "root/.ssh 700" "root/.ssh/authorized_keys 600"; do
	p="${pair%% *}"
	want="${pair##* }"
	got="$(stat -c%a "${staging}/${p}")"
	[ "${got}" = "${want}" ] ||
		die "/${p} is mode ${got}, must be ${want} or dropbear refuses the key"
	owner="$(stat -c%u:%g "${staging}/${p}")"
	[ "${owner}" = "0:0" ] ||
		die "/${p} is owned ${owner}, must be 0:0"
done

# dropbear looks under root's home. If the home moves, the key moves with it.
grep -q '^root:x:0:0:root:/root:' "${staging}/etc/passwd" ||
	die "root's home is not /root in /etc/passwd - dropbear's ~/.ssh no longer
resolves to the /root/.ssh this build just populated"

# The boot-time merge, which keeps the FAT drop-in working alongside the
# baked key (S00libra2-logs copies the card's file OVER this one at S00;
# S49 runs after it and merges instead of replacing).
[ -f "${staging}/etc/init.d/S49libra2-authkeys" ] ||
	die "mainline/rootfs is missing S49libra2-authkeys - without it the FAT
drop-in would delete the baked key on every boot"
grep -qF '/usr/share/libra2-linux/authorized_keys' \
	"${staging}/etc/init.d/S49libra2-authkeys" ||
	die "S49libra2-authkeys does not read the baked key"
grep -qF 'chmod 0600' "${staging}/etc/init.d/S49libra2-authkeys" ||
	die "S49libra2-authkeys does not fix the authorized_keys mode"
# The overlay copy does not always carry the execute bit; the chmod above
# covers S*libra2-*, and this says so out loud rather than trusting the glob.
[ -x "${staging}/etc/init.d/S49libra2-authkeys" ] ||
	die "S49libra2-authkeys is not executable - rcS would skip it in silence"

# Host keys on p1, not on the tmpfs the symlink points at.
if [ -L "${staging}/etc/dropbear" ]; then
	say "replacing the /etc/dropbear symlink ($(readlink "${staging}/etc/dropbear")) with a real directory on p1"
	rm -f "${staging}/etc/dropbear"
fi
mkdir -p "${staging}/etc/dropbear"
chown 0:0 "${staging}/etc/dropbear"
chmod 0700 "${staging}/etc/dropbear"
if [ -L "${staging}/etc/dropbear" ] || [ ! -d "${staging}/etc/dropbear" ]; then
	die "/etc/dropbear is not a real directory - host keys would land on tmpfs
and the client's known_hosts would go stale on every boot"
fi
# No private host key is generated here. Baking one would make every image
# built from this tree share an identity, and would put a private key in the
# repository. dropbear -R makes them on first use; this only decides where.
# No pipeline: `find | grep -q` reports 141 when grep exits first, the trap
# DEVIATIONS 208/210 is about, and here that would be a false alarm.
staged_hostkey="$(find "${staging}/etc/dropbear" -name 'dropbear_*_host_key' -print -quit)"
[ -z "${staged_hostkey}" ] ||
	die "a private host key is staged at ${staged_hostkey} - images must not ship one"

# The flag that keeps a stalled syslog from taking SSH with it.
[ -f "${staging}/etc/default/dropbear" ] ||
	die "the overlay did not deliver /etc/default/dropbear"
grep -qE '^DROPBEAR_ARGS="[^"]*-E' "${staging}/etc/default/dropbear" ||
	die "/etc/default/dropbear does not pass -E. Without it dropbear answers
userauth requests only after syslog() returns, and a syslogd that has
stopped draining /dev/log makes both password AND key logins hang forever."
grep -qE '^DROPBEAR_ARGS="[^"]*-w' "${staging}/etc/default/dropbear" &&
	die "/etc/default/dropbear passes -w, which refuses root logins including
by key. root is the only account on this system (DEVIATIONS item 21)."
if [ "${P1_RELEASE_BUILD:-0}" = 1 ]; then
	grep -qE '^DROPBEAR_ARGS="[^"]*-(g|s)( |")' "${staging}/etc/default/dropbear" ||
		die "release images must disable password login for root"
fi
say "key auth baked: ${key_count} key(s) in /root/.ssh/authorized_keys (0600), host keys persist on p1"

# --- round 5c-1: the version string, from the repo, at build time -------------

# Section 30's acceptance photo read "0.4.0-round2c": the release file is
# baked into out/rootfs.tar by the Buildroot post-build hook, so it carries
# whatever VERSION said when the rootfs was LAST rebuilt, not when the p1
# image was. The repo's VERSION file stays the single source of truth (it
# already feeds build.sh and mkrootfs.sh; the repo has no git tags for a
# describe to improve on) - this step just re-reads it on every p1 build,
# so the image and the checkout that built it can never disagree.
[ -f "${repo}/VERSION" ] || die "the repo has no VERSION file"
version="$(tr -d '\n' <"${repo}/VERSION")"
[ -n "${version}" ] || die "VERSION is empty"
[ -f "${staging}/etc/libra2-linux-release" ] ||
	die "the rootfs has no /etc/libra2-linux-release"
sed -i "s|^LIBRA2_LINUX_VERSION=.*|LIBRA2_LINUX_VERSION=\"${version}\"|" \
	"${staging}/etc/libra2-linux-release" ||
	die "could not rewrite the release version"
grep -q "^LIBRA2_LINUX_VERSION=\"${version}\"\$" \
	"${staging}/etc/libra2-linux-release" ||
	die "the release file does not carry VERSION (${version}) after the rewrite"
# Rewritten every build, not appended-if-absent: two images built from the
# same VERSION must still be tellable apart on the glass, which is the whole
# point of putting it on the home screen.
sed -i '/^LIBRA2_LINUX_P1_BUILD_DATE=/d' "${staging}/etc/libra2-linux-release"
printf 'LIBRA2_LINUX_P1_BUILD_DATE="%s"\n' \
	"$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
	>>"${staging}/etc/libra2-linux-release"
say "release version set to ${version} (from VERSION)"
# Round 7g: the build number and the commit, handed in by mkp1.sh from the
# host's git. Two images from the same VERSION on the same day are still
# tellable apart, and the number never goes down along one line of history.
case "${P1_BUILD_NUMBER:-}" in
'' | *[!0-9]*) die "P1_BUILD_NUMBER is missing or not a number (${P1_BUILD_NUMBER:-unset}); run this through mainline/mkp1.sh" ;;
esac
[ -n "${P1_COMMIT:-}" ] || die "P1_COMMIT is missing; run this through mainline/mkp1.sh"
sed -i '/^LIBRA2_LINUX_BUILD_NUMBER=/d; /^LIBRA2_LINUX_COMMIT=/d' "${staging}/etc/libra2-linux-release"
printf 'LIBRA2_LINUX_BUILD_NUMBER="%s"\nLIBRA2_LINUX_COMMIT="%s"\n' \
	"${P1_BUILD_NUMBER}" "${P1_COMMIT}" >>"${staging}/etc/libra2-linux-release"
say "release ${version} build ${P1_BUILD_NUMBER} (${P1_COMMIT})"

# --- round 9c: the update signing keys ----------------------------------------
#
# The PUBLIC halves only, and they are the whole of what makes an over-the-air
# update safe: /usr/sbin/libra2-update verifies the release manifest against
# one of these before it reads a single artefact byte. The private keys live on
# the release machine under ~/.config/inkhub and have never been on a device
# (tools/release.sh, docs/releasing.md).
#
# TWO of them, primary and reserve, both baked in from the first image onwards.
# That is the rotation story: the day the primary has to be retired, every
# device in the field already carries a second key that can sign the release
# which retires it. Shipping one key would make a rotation need a USB
# reinstall on every device.
#
# An image built before "tools/release.sh keygen" has been run carries neither,
# and this says so LOUDLY rather than quietly shipping a device that cannot
# take an update. It is not a build failure, because the keys are a release
# concern and a bench image is not a release; libra2-update refuses at run
# time, with a plain reason, which is where the refusal belongs.
update_keys_dir="${repo}/br2-external/configs/inkhub-keys"
mkdir -p "${staging}/etc/inkhub"
if [ -n "${P1_TEST_FEED_URL:-}" ]; then
	[ -n "${P1_BENCH_PUBLIC_KEY:-}" ] || die "a test update feed requires an explicit private bench image"
	case "${P1_TEST_FEED_URL}" in
	http://*|https://*) ;;
	*) die "test update feed must use HTTP or HTTPS" ;;
	esac
	case "${P1_TEST_FEED_URL}" in
	*[!a-zA-Z0-9:/._-]*|*/../*|*/..|*/) die "invalid test update feed" ;;
	esac
	printf '%s\n' "${P1_TEST_FEED_URL}" >"${staging}/etc/inkhub/test-feed-url"
fi
update_keys_state="absent"
update_keys_staged=""
for k in primary reserve; do
	src="${update_keys_dir}/${k}.pub"
	[ -f "${src}" ] || continue
	# A minisign public key is one comment line and one 56 character base64
	# line. Checked here rather than assumed: a truncated or empty key file
	# would be an image that silently refuses every release it is offered.
	lines="$(wc -l <"${src}" | tr -d ' ')"
	[ "${lines}" = "2" ] ||
		die "${src} has ${lines} lines; a minisign public key file has exactly 2"
	keyline="$(sed -n '2p' "${src}" | tr -d '\r\n')"
	[ "${#keyline}" = "56" ] ||
		die "${src} line 2 is ${#keyline} characters; a minisign Ed25519 public key is 56"
	install -m 0644 "${src}" "${staging}/etc/inkhub/${k}.pub" ||
		die "could not stage the ${k} update key"
	update_keys_staged="${update_keys_staged}${k} "
	update_keys_state="present"
done
if [ "${update_keys_state}" = "present" ]; then
	say "update keys baked into /etc/inkhub: ${update_keys_staged}"
else
	say "WARNING no update signing keys in ${update_keys_dir}"
	say "  This image CANNOT install an over-the-air release: it has no key to"
	say "  verify one with, and libra2-update will refuse rather than guess."
	say "  Run tools/release.sh keygen on the release machine, commit the two"
	say "  public keys, and rebuild."
fi

# Round 7i: and the OTHER identity file, the one every tool but ours reads.
# /usr/lib/os-release is Buildroot's, and out/rootfs.tar carries it saying
# NAME=Buildroot - so fastfetch, new this round, would introduce the device as
# the build system it was made with. Rewritten here rather than in the
# Buildroot overlay for the same reason the release file is: the build number
# arrives on this side, and the name comes from the tree's own os-name file so
# that a rename stays one edit. The LIBRA2_LINUX_* fields above are untouched;
# the launcher reads those and knows nothing about this one.
"${repo}/scripts/in-container/write-os-release.sh" \
	"${staging}" \
	"${repo}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name" \
	"${version}" "${P1_BUILD_NUMBER}" ||
	die "could not write /usr/lib/os-release"
grep -q "^PRETTY_NAME=.*build ${P1_BUILD_NUMBER}" "${staging}/usr/lib/os-release" ||
	die "/usr/lib/os-release does not carry build ${P1_BUILD_NUMBER} after the rewrite"

# And the fastfetch pair, regenerated from the tree for the same reason the
# splash asset is: out/rootfs.tar carries a copy from whenever Buildroot last
# ran, which may predate a change to the mark or to the module list.
[ -f "${repo}/br2-external/board/kobo/libra2/rootfs-overlay/etc/fastfetch/config.jsonc" ] ||
	die "the overlay is missing etc/fastfetch/config.jsonc"
install -d -m 0755 "${staging}/etc/fastfetch"
install -m 0644 \
	"${repo}/br2-external/board/kobo/libra2/rootfs-overlay/etc/fastfetch/config.jsonc" \
	"${staging}/etc/fastfetch/config.jsonc"
python3 "${repo}/tools/gen-fastfetch-logo.py" --repo "${repo}" \
	--out "${staging}/etc/fastfetch/logo.txt" ||
	die "the fastfetch logo would not generate"
chmod 0644 "${staging}/etc/fastfetch/logo.txt"
[ -x "${staging}/usr/bin/fastfetch" ] ||
	die "the rootfs has no /usr/bin/fastfetch - rebuild out/rootfs.tar (./build.sh rootfs)"
say "fastfetch: config and a $(wc -l <"${staging}/etc/fastfetch/logo.txt" | tr -d ' ')-line logo staged"

# --- round 5c-1: the input helper ---------------------------------------------

# One small C program carries the evdev layer for the launcher and every
# app (mainline/src/libra2-input/libra2-input.c - the shell side never
# parses binary structs). Static, hard-float, Cortex-A9-safe: the Debian
# arm-linux-gnueabihf baseline is ARMv7+VFPv3, the same floor as the
# Buildroot toolchain (kobo_libra2_defconfig: BR2_cortex_a9, EABIHF).
# tests/43-input-helper.sh builds and exercises the same source with the
# bench compiler; this is the target build of the code the bench proved.
helper_src="${repo}/mainline/src/libra2-input/libra2-input.c"
[ -f "${helper_src}" ] || die "missing ${helper_src}"
command -v arm-linux-gnueabihf-gcc >/dev/null 2>&1 ||
	die "no arm-linux-gnueabihf-gcc in the container - rebuild the docker image"
arm-linux-gnueabihf-gcc -std=gnu99 -Wall -Wextra -O2 -static \
	-o "${staging}/usr/bin/libra2-input" "${helper_src}" ||
	die "libra2-input would not cross-compile"
chmod 0755 "${staging}/usr/bin/libra2-input"
say "libra2-input cross-compiled ($(stat -c%s "${staging}/usr/bin/libra2-input") bytes, static)"
# Round 14f: it is now S45libra2-power's fifth dependency as well as the
# launcher's and S46's. Without it S45 falls back to layout.conf's node
# numbers, and those are the STOCK kernel's: under mainline they point at two
# HID interfaces of the touch controller and miss both the power key and the
# touchscreen, so the daemon would sleep the device in front of a reader
# (DEVIATIONS 376). The compile above dies on failure, so this only says what
# the file is for.
[ -x "${staging}/usr/bin/libra2-input" ] ||
	die "libra2-input is not executable in the image: S45libra2-power's capability
scan and S46libra2-powerkey's power-key find both go through it"

# --- round 5c-1: the apps -----------------------------------------------------

# System apps ride the image: mainline/apps/<name>/ becomes /apps/<name>/,
# and each one is held to the docs/apps.md minimum HERE, at build time,
# where a violation costs a rebuild instead of a field session.
#
# Round 5c-2 adds PAYLOAD apps: an app dir carrying a payload.conf names a
# cache directory under /out that git does not carry (KOReader's 42 MB
# release + its glibc runtime, assembled by scripts/fetch-koreader.sh).
# Cache present: the payload is merged into the app's image directory and
# its stamp must match the pin. Cache absent: the app is SKIPPED with the
# one action named, and the image still builds - a p1 build must never
# need the network (only the fetch script does).
apps_src="${repo}/mainline/apps"
[ -d "${apps_src}" ] || die "missing ${apps_src}"
mkdir -p "${staging}/apps" "${staging}/apps-user" "${staging}/var/lib/libra2"
app_count=0
card_app_count=0
koreader_bundled=0
reader_bundled=0
files_bundled=0
calculator_bundled=0
notes_bundled=0
# ROUND 41b, THE GAMES. One flag each, because each app is present or skipped
# on its own and the provenance below says which of them made it.
chess_bundled=0
sudoku_bundled=0
tiles_bundled=0
# ROUND 41d, THE FIRST TWO OF FOUR MORE GAMES. One flag each, for round 41b's
# reason: each app is present or skipped on its own and the provenance below
# says which of them made it.
blocks_bundled=0
five_bundled=0
# ROUND 63, THE READING STATS APP. One flag, for the same reason: it is present
# or skipped on its own and the provenance below says which.
stats_bundled=0

# WHERE THE WORDNET DATABASE IS, named HERE rather than in the dictionary
# section below, because two things read it now: reader round 6's converter,
# which makes the dictionary, and round 41d's tools/wordnet-five-letters.py,
# which makes the Five letters app's word list and runs inside the app loop.
# One definition, so an image whose dictionary came from one database and whose
# word list came from another is not a thing that can happen.
wn_src=/build/reader/src/wordnet

# Round 25 adds a THIRD shape, and it is the reason KOReader is not in the
# list above any more: a CARD app. A payload app whose payload.conf carries
# PAYLOAD_IMAGE is assembled exactly as it always was and then packed into an
# ext4 image of its own, out/<PAYLOAD_IMAGE>, BESIDE this image rather than
# inside it. It goes on the card, /usr/sbin/libra2-appmount loop-mounts it
# read-only at /apps-user/<name>/ at every launcher start, and the launcher's
# scan reads /apps-user already.
#
# The arithmetic is the whole reason. p1 is a fixed 256 MiB, the content
# budget below is 230 MiB, and the KOReader payload is 90 MiB of it: the image
# shipped with about 32 MB free. The card has about 24 GB. docs/apps.md, "The
# install-path decision", argued the two shapes for this in round 5c-1 and
# named the loop-mounted image as the one that keeps permissions, symlinks and
# execute bits without an unpack; the kernel has CONFIG_BLK_DEV_LOOP and
# CONFIG_EXT4_FS and no squashfs, so it is ext4 with no journal, mounted
# read-only.
card_stage=/build/p1-card-apps
rm -rf "${card_stage}"
mkdir -p "${card_stage}"
for app_dir in "${apps_src}"/*/; do
	[ -d "${app_dir}" ] || continue
	app="$(basename "${app_dir}")"
	conf="${app_dir}app.conf"
	[ -f "${conf}" ] || die "app ${app} has no app.conf"
	app_name="$(sed -n 's/^name=//p' "${conf}" | head -1)"
	app_exec="$(sed -n 's/^exec=//p' "${conf}" | head -1)"
	# Round 25b: two more of the manifest's optional keys are read here rather
	# than only by the launcher, because the release has to carry them. An app
	# on the card is chosen from the Add apps page before a single byte of it
	# is fetched, and what a reader chooses from is the blurb and the licence.
	app_blurb="$(sed -n 's/^blurb=//p' "${conf}" | head -1)"
	app_licence="$(sed -n 's/^licence=//p' "${conf}" | head -1)"
	# Round 41a: and the version, for a card app of ours that has no upstream
	# release to pin. See card_app_upstream below.
	app_version="$(sed -n 's/^version=//p' "${conf}" | head -1)"
	[ -n "${app_name}" ] || die "app ${app}: app.conf names no name="
	[ -n "${app_exec}" ] || die "app ${app}: app.conf names no exec="
	[ -f "${app_dir}${app_exec}" ] ||
		die "app ${app}: exec=${app_exec} does not exist"

	# ROUND 41a: A CARD APP NEED NOT HAVE A PAYLOAD CACHE.
	#
	# payload.conf used to mean one thing - "this app has a 42 MB release that
	# git does not carry" - and PAYLOAD_IMAGE arrived inside it in round 25 to
	# say where the assembled tree is packed. Those are two different facts and
	# the Calculator has the second without the first: everything in it is
	# ours, so there is no cache to point at, no upstream stamp to pin and no
	# first-start seed to plant. So PAYLOAD_DIR is what the other three keys
	# hang off, and a payload.conf that names only PAYLOAD_IMAGE is a card app
	# assembled entirely out of this repository.
	# Every one of these is cleared per app and not only per payload: shell
	# variables outlive a loop iteration, and an app with no payload.conf
	# sitting after one that has it would otherwise inherit the whole thing.
	payload_dir=""
	payload_rel=""
	payload_stamp=""
	payload_seed=""
	payload_image=""
	word_list=0
	if [ -f "${app_dir}payload.conf" ]; then
		payload_rel="$(sed -n 's/^PAYLOAD_DIR=//p' "${app_dir}payload.conf" | head -1)"
		payload_stamp="$(sed -n 's/^PAYLOAD_STAMP=//p' "${app_dir}payload.conf" | head -1)"
		payload_seed="$(sed -n 's/^PAYLOAD_SEED_DIR=//p' "${app_dir}payload.conf" | head -1)"
		payload_image="$(sed -n 's/^PAYLOAD_IMAGE=//p' "${app_dir}payload.conf" | head -1)"
		[ -n "${payload_rel}${payload_image}" ] ||
			die "app ${app}: payload.conf names neither PAYLOAD_DIR= nor PAYLOAD_IMAGE=, so it says nothing at all"
	fi
	if [ -n "${payload_rel}" ]; then
		[ -n "${payload_stamp}" ] || die "app ${app}: payload.conf names PAYLOAD_DIR= and no PAYLOAD_STAMP="
		[ -n "${payload_seed}" ] || die "app ${app}: payload.conf names PAYLOAD_DIR= and no PAYLOAD_SEED_DIR="
		payload_dir="/out/${payload_rel}"
		if [ ! -d "${payload_dir}" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no payload cache at out/${payload_rel}."
			say "  The image builds without it; to include ${app}, run"
			say "  scripts/fetch-koreader.sh (network) and rebuild with ./mainline/mkp1.sh."
			continue
		fi
		got_stamp="$(sed -n 's/^LIBRA2_KOREADER_VERSION=//p' "${payload_dir}/.libra2-payload" 2>/dev/null | head -1)"
		[ "${got_stamp}" = "${payload_stamp}" ] ||
			die "app ${app}: payload cache is '${got_stamp:-unstamped}', the pin is '${payload_stamp}' - re-run scripts/fetch-koreader.sh"
	fi

	# Reader round 3's app is a BINARY app, which is a third shape beside the
	# two above: its manifest and its wrapper ride in git, and the 5.4 MB
	# static binary they run is built outside this script by
	# ./mainline/build-reader.sh, exactly as the launcher's is.
	#
	# It is PRESENT OR SKIPPED, never half shipped, and that is the KOReader
	# payload's rule rather than the launcher's. The launcher is fatal
	# because an image without one has no user interface at all; an image
	# without this reader still boots into the launcher and still has
	# KOReader on it, so a missing binary must cost the app and not the
	# image. What must never happen is an app directory whose tile is there
	# and whose exec cannot run.
	reader_bin=""
	if [ "${app}" = "reader" ]; then
		reader_bin="/out/reader/libra2-reader"
		if [ ! -f "${reader_bin}" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no reader binary at out/reader/libra2-reader."
			say "  The image builds without it; to include ${app}, run"
			say "  ./mainline/build-crengine.sh (the engine) then ./mainline/build-reader.sh,"
			say "  and rebuild with ./mainline/mkp1.sh."
			continue
		fi
	fi

	# AND THE FILES APP, round 26, on exactly the same rule and in a block of
	# its own so the two cannot be confused for one mechanism. It is a third
	# [[bin]] in the launcher's crate behind the `files` cargo feature, built
	# outside this script by ./mainline/build-files.sh.
	#
	# PRESENT OR SKIPPED, never half shipped. An image without it still boots
	# into the launcher, still has My Library and still has Manage books; what
	# must never happen is an app directory whose tile is there and whose exec
	# cannot run.
	files_bin=""
	if [ "${app}" = "files" ]; then
		files_bin="/out/files/libra2-files"
		if [ ! -f "${files_bin}" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no files binary at out/files/libra2-files."
			say "  The image builds without it; to include ${app}, run"
			say "  ./mainline/build-files.sh, and rebuild with ./mainline/mkp1.sh."
			continue
		fi
	fi

	# AND THE CALCULATOR, round 41a, on exactly the same rule and in a block of
	# its own so the three cannot be confused for one mechanism. It is a fifth
	# [[bin]] in the launcher's crate behind the `calculator` cargo feature,
	# built outside this script by ./mainline/build-calculator.sh.
	#
	# PRESENT OR SKIPPED, never half shipped. Unlike the reader's and the Files
	# app's, this binary goes into an image on the CARD rather than onto p1
	# (mainline/apps/calculator/payload.conf), so what a missing binary costs is
	# one file in out/ and a release with nothing to offer under that name.
	calculator_bin=""
	if [ "${app}" = "calculator" ]; then
		calculator_bin="/out/calculator/libra2-calculator"
		if [ ! -f "${calculator_bin}" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no calculator binary at out/calculator/libra2-calculator."
			say "  The image builds without it; to include ${app}, run"
			say "  ./mainline/build-calculator.sh, and rebuild with ./mainline/mkp1.sh."
			continue
		fi
	fi

	# AND NOTES, round 41c, on exactly the same rule and in a block of its own
	# so the shapes cannot be confused for one mechanism. It is a ninth [[bin]]
	# in the launcher's crate behind the `notes` cargo feature, built outside
	# this script by ./mainline/build-notes.sh.
	#
	# PRESENT OR SKIPPED, never half shipped. This binary goes into an image on
	# the CARD rather than onto p1 (mainline/apps/notes/payload.conf), so what a
	# missing binary costs is one file in out/ and a release with nothing to
	# offer under that name.
	notes_bin=""
	if [ "${app}" = "notes" ]; then
		notes_bin="/out/notes/libra2-notes"
		if [ ! -f "${notes_bin}" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no notes binary at out/notes/libra2-notes."
			say "  The image builds without it; to include ${app}, run"
			say "  ./mainline/build-notes.sh, and rebuild with ./mainline/mkp1.sh."
			continue
		fi
	fi

	# AND THE READING STATS APP, round 63, on exactly the same rule and in a
	# block of its own so the shapes cannot be confused for one mechanism. It
	# is its own workspace member, built outside this script by
	# ./mainline/build-stats.sh.
	#
	# PRESENT OR SKIPPED, never half shipped. This binary goes into an image on
	# the CARD rather than onto p1 (mainline/apps/stats/payload.conf), so what
	# a missing binary costs is one file in out/ and a release with nothing to
	# offer under that name - and the Reading stats CARD at the foot of Home
	# still draws either way, because it is the launcher's own.
	stats_bin=""
	if [ "${app}" = "stats" ]; then
		stats_bin="/out/stats/libra2-stats"
		if [ ! -f "${stats_bin}" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no stats binary at out/stats/libra2-stats."
			say "  The image builds without it; to include ${app}, run"
			say "  ./mainline/build-stats.sh, and rebuild with ./mainline/mkp1.sh."
			continue
		fi
	fi

	# AND ROUND 41b'S THREE GAMES, on exactly the same rule and in one block
	# because they are one mechanism: each is a [[bin]] in the launcher's crate
	# behind its own cargo feature, built outside this script by
	# ./mainline/build-<name>.sh into out/<name>/libra2-<name>.
	#
	# PRESENT OR SKIPPED, never half shipped. All three go into images on the
	# CARD rather than onto p1, so what a missing binary costs is one file in
	# out/ and a release with nothing to offer under that name.
	cloud_bin=""
	if [ "${app}" = "cloud" ]; then
		cloud_bin="/out/cloud/rclone"
		if [ ! -x "${cloud_bin}" ] || [ ! -f /out/cloud/COPYING ]; then
			say "app SKIPPED: Cloud folder - run ./mainline/build-cloud.sh first"
			continue
		fi
	fi
	localsend_bin=""
	if [ "${app}" = "localsend" ]; then
		localsend_bin="/out/localsend/libra2-localsend"
		if [ ! -f "${localsend_bin}" ]; then
			say "app SKIPPED: LocalSend - run ./mainline/build-localsend.sh first"
			continue
		fi
	fi
	pomodoro_bin=""
	if [ "${app}" = "pomodoro" ]; then
		pomodoro_bin="/out/pomodoro/libra2-pomodoro"
		if [ ! -f "${pomodoro_bin}" ]; then
			say "app SKIPPED: Pomodoro - run ./mainline/build-pomodoro.sh first"
			continue
		fi
	fi
	listen_bin=""
	if [ "${app}" = "listen" ]; then
		listen_bin="/out/listen/libra2-listen"
		if [ ! -f "${listen_bin}" ] || [ ! -x /out/listen/audio/ffmpeg ] || [ ! -x /out/listen/audio/ffprobe ]; then
			say "app SKIPPED: Listen - run ./mainline/build-listen.sh first"
			continue
		fi
	fi
	game_bin=""
	case "${app}" in
	chess | sudoku | minesweeper | solitaire | 2048 | blocks | fiveletters)
		game_bin="/out/${app}/libra2-${app}"
		if [ ! -f "${game_bin}" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no ${app} binary at out/${app}/libra2-${app}."
			say "  The image builds without it; to include ${app}, run"
			say "  ./mainline/build-${app}.sh, and rebuild with ./mainline/mkp1.sh."
			continue
		fi
		;;
	esac

	# AND THE ENGINE THE CHESS APP PLAYS AGAINST, which is the one app in this
	# tree with a second binary in it. GNU Chess 6.2.9, GPL-3.0-or-later,
	# pinned in mainline/gnuchess.lock and built by
	# ./mainline/build-gnuchess.sh, which needs the network and is therefore a
	# script of its own. A chess app with no engine has nothing to play
	# against, so a missing engine skips the app exactly as a missing binary
	# of ours does.
	# AND THE WORD LIST THE FIVE LETTERS APP PLAYS WITH, which is round 41d's
	# equivalent of the engine below and follows the same rule for the same
	# reason. The list is DERIVED from WordNet 3.1 at this moment, by
	# tools/wordnet-five-letters.py, out of the same database reader round 6
	# converts into the dictionary a few hundred lines further down; it is not
	# fetched already made and it is not read at run time, because a word game
	# that waited on a twenty megabyte index between a finger and a guess is
	# not a word game.
	#
	# PRESENT OR SKIPPED. The database is a 16 MB download that only a network
	# fetch can produce and a p1 build from a clean tree must not need one, so
	# an image built without it ships no Five letters app at all rather than a
	# word game with nothing to guess. The one action is named.
	if [ "${app}" = "fiveletters" ]; then
		if [ ! -f "${wn_src}/index.noun" ] || [ ! -f "${wn_src}/data.noun" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no WordNet database at ${wn_src}."
			say "  The image builds without it; to include ${app}, run"
			say "  ./mainline/reader/fetch.sh (network), and rebuild with ./mainline/mkp1.sh."
			continue
		fi
		word_list=1
	fi

	engine_dir=""
	if [ "${app}" = "chess" ]; then
		engine_dir="/out/gnuchess"
		if [ ! -f "${engine_dir}/gnuchess" ]; then
			say "app SKIPPED: ${app} (${app_name}) - no engine at out/gnuchess/gnuchess."
			say "  The image builds without it; to include ${app}, run"
			say "  ./mainline/build-gnuchess.sh (network), and rebuild with ./mainline/mkp1.sh."
			continue
		fi
	fi

	# WHERE THE ASSEMBLED APP GOES, and it is the one line round 25 changed.
	# A card app is assembled into its own scratch directory and packed into
	# an image below; everything else is assembled straight into the p1
	# staging tree, exactly as before. Every check between here and the pack
	# is asked of the assembled tree either way, so a card app is held to the
	# same contract at the same moment.
	if [ -n "${payload_image}" ]; then
		app_root="${card_stage}/${app}"
	else
		app_root="${staging}/apps/${app}"
	fi
	cp -a "${app_dir}" "${app_root}"
	if [ -n "${reader_bin}" ]; then
		cp -f "${reader_bin}" "${app_root}/libra2-reader"
		chmod 0755 "${app_root}/libra2-reader"
		reader_bundled=1
		say "app binary installed: ${app}/libra2-reader ($(stat -c%s "${app_root}/libra2-reader") bytes, from out/reader/)"
	fi
	if [ -n "${files_bin}" ]; then
		cp -f "${files_bin}" "${app_root}/libra2-files"
		chmod 0755 "${app_root}/libra2-files"
		files_bundled=1
		say "app binary installed: ${app}/libra2-files ($(stat -c%s "${app_root}/libra2-files") bytes, from out/files/)"
	fi
	if [ -n "${calculator_bin}" ]; then
		cp -f "${calculator_bin}" "${app_root}/libra2-calculator"
		chmod 0755 "${app_root}/libra2-calculator"
		calculator_bundled=1
		say "app binary installed: ${app}/libra2-calculator ($(stat -c%s "${app_root}/libra2-calculator") bytes, from out/calculator/)"
	fi
	if [ -n "${notes_bin}" ]; then
		cp -f "${notes_bin}" "${app_root}/libra2-notes"
		chmod 0755 "${app_root}/libra2-notes"
		notes_bundled=1
		say "app binary installed: ${app}/libra2-notes ($(stat -c%s "${app_root}/libra2-notes") bytes, from out/notes/)"
	fi
	if [ -n "${stats_bin}" ]; then
		cp -f "${stats_bin}" "${app_root}/libra2-stats"
		chmod 0755 "${app_root}/libra2-stats"
		stats_bundled=1
		say "app binary installed: ${app}/libra2-stats ($(stat -c%s "${app_root}/libra2-stats") bytes, from out/stats/)"
	fi
	if [ -n "${cloud_bin}" ]; then
		cp -f "${cloud_bin}" "${app_root}/rclone"
		cp -f /out/cloud/COPYING "${app_root}/COPYING"
	fi
	if [ -n "${localsend_bin}" ]; then
		cp -f "${localsend_bin}" "${app_root}/libra2-localsend"
		chmod 0755 "${app_root}/libra2-localsend"
	fi
	if [ -n "${pomodoro_bin}" ]; then
		cp -f "${pomodoro_bin}" "${app_root}/libra2-pomodoro"
		chmod 0755 "${app_root}/libra2-pomodoro"
	fi
	if [ -n "${listen_bin}" ]; then
		cp -f "${listen_bin}" "${app_root}/libra2-listen"
		mkdir -p "${app_root}/audio"
		cp /out/listen/audio/ffmpeg /out/listen/audio/ffprobe /out/listen/audio/COPYING.LGPLv2.1 /out/listen/audio/LICENSE.md /out/listen/audio/ZLIB-LICENSE "${app_root}/audio/"
		chmod 0755 "${app_root}/libra2-listen" "${app_root}/audio/ffmpeg" "${app_root}/audio/ffprobe"
	fi
	if [ -n "${game_bin}" ]; then
		cp -f "${game_bin}" "${app_root}/libra2-${app}"
		chmod 0755 "${app_root}/libra2-${app}"
		case "${app}" in
		chess) chess_bundled=1 ;;
		sudoku) sudoku_bundled=1 ;;
		2048) tiles_bundled=1 ;;
		blocks) blocks_bundled=1 ;;
		fiveletters) five_bundled=1 ;;
		esac
		say "app binary installed: ${app}/libra2-${app} ($(stat -c%s "${app_root}/libra2-${app}") bytes, from out/${app}/)"
	fi
	if [ "${word_list}" = "1" ]; then
		# The list goes at the ROOT of the assembled tree, so the app finds it
		# beside its own binary at /apps-user/fiveletters/words.txt: the mount
		# is read-only and the app's LIBRA2_APP_DIR is that directory, which is
		# where libra2-fiveletters/src/lib.rs looks and nowhere else.
		python3 "${repo}/tools/wordnet-five-letters.py" \
			--wordnet "${wn_src}" --out "${app_root}/words.txt" --quiet ||
			die "tools/wordnet-five-letters.py could not derive a word list from
${wn_src}. The database is at that path; re-run ./mainline/reader/fetch.sh --force
if it is damaged."
		chmod 0644 "${app_root}/words.txt"
		# The count is read back off the file that ships rather than off the
		# tool's own report, because the thing that ships is the file.
		five_words="$(sed -n 's/^# words=//p' "${app_root}/words.txt")"
		[ -n "${five_words}" ] ||
			die "tools/wordnet-five-letters.py wrote no word count into words.txt"
		say "app word list derived: ${app}/words.txt (${five_words} five-letter words out of WordNet 3.1, $(stat -c%s "${app_root}/words.txt") bytes)"
	fi
	if [ -n "${engine_dir}" ]; then
		# The engine, its opening book, its own defaults and its licence. The
		# prefix it was built with is /apps-user/chess, so the book and the
		# .ini go where the engine already looks for them:
		# /apps-user/chess/share/gnuchess.
		cp -f "${engine_dir}/gnuchess" "${app_root}/gnuchess"
		chmod 0755 "${app_root}/gnuchess"
		mkdir -p "${app_root}/share/gnuchess"
		cp -f "${engine_dir}/smallbook.bin" "${app_root}/share/gnuchess/smallbook.bin"
		cp -f "${engine_dir}/gnuchess.ini" "${app_root}/share/gnuchess/gnuchess.ini"
		say "app engine installed: ${app}/gnuchess ($(stat -c%s "${app_root}/gnuchess") bytes, GPL-3.0-or-later, from out/gnuchess/)"
	fi
	if [ -n "${payload_dir}" ]; then
		cp -a "${payload_dir}/." "${app_root}/" ||
			die "app ${app}: payload merge failed"
		say "app payload merged: ${app} (from out/${payload_rel}, stamp ${payload_stamp})"
		# Round 12c: the first-start seed has to be in the payload, or the
		# image ships a KOReader whose first start on every fresh device
		# costs the 17 seconds DEVIATIONS 350 measured. A payload cache
		# assembled before that round has no seed in it, and the only
		# symptom would be a slow first start months later on somebody
		# else's device, so it is a build failure here with the one action
		# named.
		seed_home="${app_root}/${payload_seed}/home"
		[ -f "${seed_home}/settings.reader.lua" ] ||
			die "app ${app}: the payload has no first-start seed at
out/${payload_rel}/${payload_seed}/home. Re-run scripts/fetch-koreader.sh,
which does KOReader's first start once and keeps it (DEVIATIONS 357)."
		say "app first-start seed: ${app} ($(find "${seed_home}" -type f | wc -l | tr -d ' ') files, $(sed -n 's/^LIBRA2_SEED_FIRST_START_FLUSHES=//p' "${app_root}/${payload_seed}/.libra2-seed" 2>/dev/null | head -1) settings flushes on the first start it replaces)"
		[ "${app}" = "koreader" ] && koreader_bundled=1
	fi
	chmod 0755 "${app_root}/${app_exec}"

	if [ -n "${payload_image}" ]; then
		# The image name is the mount point, so it is held to being a plain
		# file name ending .img whose stem is the app's own directory name.
		# libra2-appmount derives /apps-user/<stem> from it, and a stem that
		# did not match would put the app under a name the manifest, the
		# wrapper's LIBRA2_APP_DIR and My Library's routing all disagree
		# about.
		case "${payload_image}" in
		*/* | .*) die "app ${app}: PAYLOAD_IMAGE is not a plain file name: ${payload_image}" ;;
		"${app}.img") : ;;
		*) die "app ${app}: PAYLOAD_IMAGE is ${payload_image} and libra2-appmount would mount it at /apps-user/${payload_image%.img}, not /apps-user/${app}" ;;
		esac
		# THE VERSION FILE, round 25b, and it is written before the tree is
		# measured because it goes inside the image.
		#
		# An app image on a card has to be able to say what it is. Nothing
		# else can: the file is an ext4 filesystem the updater does not mount,
		# the card carries no record of where an image came from, and a
		# release's manifest can only say what it OFFERS. So the image carries
		# its own version at its root, libra2-appmount mounts it read-only at
		# every launcher start, and `libra2-update apps` reads it out of the
		# mount and compares it with the manifest's.
		#
		# APP_VERSION IS COMPOSED ONCE, HERE. It is what this manifest records,
		# what tools/release.sh copies into the release manifest and what the
		# device reads back off the card, and two of those three comparing
		# strings that were composed in two places is how a device comes to
		# think it is out of date for ever. The upstream pin and this build's
		# own number are both in it, because both change what is in the image:
		# a new KOReader release, and a new patch series or wrapper of ours.
		[ -n "${app_licence}" ] ||
			die "app ${app}: this app goes on the card, and app.conf names no licence=.
The Add apps page names the licence in the row before a reader downloads
90 MB of somebody else's software, so an app image without one cannot ship."
		card_app_licence="${app_licence}"
		# WHAT THE UPSTREAM IS, for an app that has one and for an app that is
		# ours. KOReader's is the release this build pinned; the Calculator has
		# no upstream at all, so its own manifest's version= is the number, and
		# app.conf is the one place it is written. An app with neither is a card
		# app nothing can say a version for, and `libra2-update apps` would
		# offer an update it cannot justify, so it is a build failure with the
		# one line that fixes it named.
		card_app_upstream="${payload_stamp:-${app_version}}"
		[ -n "${card_app_upstream}" ] ||
			die "app ${app}: this app goes on the card and names neither PAYLOAD_STAMP= in
payload.conf nor version= in app.conf, so nothing can say what version its image is.
The Add apps page compares that number with the one inside the image already on
the card, and a card app without one would offer an update for ever."
		card_app_version="${card_app_upstream} (build ${P1_BUILD_NUMBER})"
		{
			echo "# What this app image is, written by scripts/in-container/build-p1-image.sh."
			echo "# /usr/sbin/libra2-update reads APP_VERSION out of the mounted image and"
			echo "# compares it with the version the signed release manifest offers."
			echo "APP_NAME=${app}"
			echo "APP_TITLE=${app_name}"
			echo "APP_UPSTREAM=${card_app_upstream}"
			echo "APP_STAMP=${P1_BUILD_NUMBER}"
			echo "APP_LICENCE=${app_licence}"
			echo "APP_VERSION=${card_app_version}"
		} >"${app_root}/app-version"
		say "app version: ${app} is ${card_app_version}, ${app_licence} (app-version at the image root)"

		card_img="/out/${payload_image}"
		card_kib="$(du -sk "${app_root}" | cut -f1)"
		# Sized to the tree, plus room for the filesystem's own metadata.
		# 12 percent and 512 KiB, and both halves are needed: the percentage
		# covers the inode table and the bitmaps of a tree this size, and the
		# floor keeps a tiny app from being handed an image with no room for
		# a superblock. mke2fs -d refuses rather than truncating when it does
		# not fit, so a bad number here is a build failure and never a short
		# image on a card.
		card_blocks=$(( card_kib + card_kib / 8 + 512 ))
		card_inodes="$(find "${app_root}" | wc -l | tr -d ' ')"
		say "app image: ${app} -> out/${payload_image} (${card_kib} KiB of content, ${card_inodes} inodes)"
		if python3 /repo/tools/reuse-app-image.py "${app_root}" "${card_img}"; then
			card_app_version=$(sed -n 's/^APP_VERSION=//p' "${app_root}/app-version")
			say "app image unchanged: keeping ${app} (${card_app_version})"
		else
		rm -f "${card_img}"
		# -O ^has_journal: this filesystem is written once by this build and
		# mounted read-only for ever after, so a journal would be megabytes
		# of a card for a thing that is never replayed. Everything else is
		# the p1 recipe's own, so the tree keeps one set of ext4 rules.
		mke2fs -q -t ext4 \
			-b 1024 \
			-N $((card_inodes + 128)) \
			-m 0 \
			-L "${app}" \
			-O "^has_journal" \
			-E lazy_itable_init=0 \
			-d "${app_root}" \
			-F "${card_img}" "${card_blocks}" ||
			die "app ${app}: mke2fs could not build ${card_img} at ${card_blocks} KiB"
		fi
		say "app image built: out/${payload_image} ($(stat -c%s "${card_img}") bytes, ext4, no journal, read-only in use)"
		say "  it belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/${payload_image} on the card;"
		say "  libra2-update and the finisher put it there, and libra2-appmount mounts it"
		card_app_count=$((card_app_count + 1))
		# ONE MACHINE-READABLE LINE PER CARD APP, for tools/release.sh.
		#
		# The release has to describe an image it cannot open: an ext4 image
		# cannot be read on a Mac without a container, and the pipeline runs on
		# the host. So everything the release manifest needs about this image is
		# written down HERE, in the same run that built it, and the pipeline
		# copies it rather than deriving it a second time.
		#
		# Tab separated because a blurb is a sentence with spaces and commas in
		# it, and eight fields because that is what the Add apps page draws.
		printf 'app\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
			"${app}" "${payload_image}" "$(stat -c%s "${card_img}")" \
			"${app_name}" "${card_app_version}" "${card_app_licence}" \
			"${app_blurb}" >>"${card_stage}/.card-apps"
		say "app on the card: ${app} (${app_name}, exec=${app_exec})"
		continue
	fi

	say "app bundled: ${app} (${app_name}, exec=${app_exec})"
	app_count=$((app_count + 1))
done
# WHAT THIS GUARD MEANS AFTER ROUND 25, because it changed meaning twice.
#
# It used to be unreachable padding. Then the txt reader went and KOReader was
# the only system app, and it became the one thing standing between a missing
# payload cache and an image whose home screen had no tiles on it. Now KOReader
# is not on p1 at all, so an image with no /apps is a normal image with a card
# app on the card, and refusing to build one would refuse every build that
# happens to have no reader binary in out/.
#
# What it still refuses is an image with NOTHING for the launcher to run: no
# app on p1, and no app image built for the card either. That is a device whose
# My Apps holds the built-in Terminal and nothing else, and it is worth a
# refusal with the two commands that fix it.
[ $((app_count + card_app_count)) -gt 0 ] || die "no apps bundled from ${apps_src}
and no app image built for the card, so this image would boot to a My Apps with
only the built-in Terminal on it. The two payloads that make apps:
  scripts/fetch-koreader.sh                       (network) KOReader
  ./mainline/build-crengine.sh && ./mainline/build-reader.sh   the reader
  ./mainline/build-files.sh                       the Files app
  ./mainline/build-calculator.sh                  the Calculator
  ./mainline/build-notes.sh                       Notes
  ./mainline/build-stats.sh                       Reading stats
  ./mainline/build-gnuchess.sh && ./mainline/build-chess.sh    Chess
  ./mainline/build-sudoku.sh                      Sudoku
  ./mainline/build-2048.sh                        2048
  ./mainline/build-blocks.sh                      Blocks
  ./mainline/build-fiveletters.sh                 Five letters
then rebuild with ./mainline/mkp1.sh."

# --- reader round 3: the engine's own runtime data ----------------------------
#
# crengine reads two things off disk at run time: a stylesheet per document
# format, and the hyphenation patterns. Round 1 installed both into
# out/crengine/share/crengine-ng/ under the name the engine itself bakes into
# CRE_NG_DATADIR, and this puts them where the reader looks.
#
# THE SIZE DECISION ROUND 1 LEFT OPEN. The full pattern set is 28 files and
# 4,970,418 bytes, which is the largest single thing the reader would carry and
# more than twice the binary. It is also almost entirely for languages this
# image cannot be set to: the launcher's Language page offers exactly one
# option, "English (UK)" (ui/screens.slint, LanguageScreen), and there is no
# mechanism by which a book gets hyphenated in Hungarian on a device whose only
# language is English. So this ships the two English pattern files and no
# others, which is 376,258 bytes, and the list below is the one line to add a
# language to on the day the Language page offers a second one.
#
# The stylesheets all ship. There are twelve of them, 64,399 bytes in total,
# one per document format, and which one is used is decided by the file
# extension at open (crengine_shim.cpp): dropping any of them would be
# dropping a format rather than saving a size.
READER_HYPH_LANGS="en-gb en-us"
if [ "${reader_bundled}" = "1" ]; then
	cre_share=/out/crengine/share/crengine-ng
	[ -d "${cre_share}/hyph" ] ||
		die "the reader is bundled but there is no engine data at
out/crengine/share/crengine-ng. Run ./mainline/build-crengine.sh, which builds
the engine and installs its stylesheets and hyphenation patterns, then rebuild."
	mkdir -p "${staging}/usr/share/crengine-ng/hyph"
	cp -f "${cre_share}"/*.css "${staging}/usr/share/crengine-ng/" ||
		die "no stylesheets in ${cre_share}"
	for lang in ${READER_HYPH_LANGS}; do
		pattern="${cre_share}/hyph/hyph-${lang}.pattern"
		[ -f "${pattern}" ] ||
			die "no hyphenation patterns for ${lang} at ${pattern}: READER_HYPH_LANGS
names a language the engine does not ship a pattern file for."
		cp -f "${pattern}" "${staging}/usr/share/crengine-ng/hyph/"
	done
	# The list the engine reads at startup is the DIRECTORY, so a pattern
	# file that is not here is a language the reader cannot be set to, and
	# the count is worth saying out loud rather than counting later.
	cre_css="$(find "${staging}/usr/share/crengine-ng" -maxdepth 1 -name '*.css' | wc -l | tr -d ' ')"
	cre_bytes="$(du -sk "${staging}/usr/share/crengine-ng" | cut -f1)"
	say "engine data: ${cre_css} stylesheets and the ${READER_HYPH_LANGS} hyphenation patterns in /usr/share/crengine-ng (${cre_bytes} KiB, of 4.9 MB available)"
else
	say "no reader bundled: /usr/share/crengine-ng not installed"
fi

# --- reader round 6: the dictionary ------------------------------------------
#
# The one thing the parity survey found stock doing better than us outright:
# press a word, get its senses. The data is WordNet 3.1, Princeton's own, and
# it is a database rather than a library, so nothing links it and nothing
# builds it. mainline/reader/sources.lock pins the tarball by SHA-256 and
# mainline/reader/fetch.sh unpacks it into the build volume beside the
# engine's sources, which is where this reads it from.
#
# It is converted HERE, at image build time, rather than fetched already
# converted, because a converted dictionary is a generated asset and this
# repository keeps those in the script that makes them: the splash above is
# the same shape, one tool and one input, and a diff of a generated file that
# anyone can regenerate is a diff anybody can read. The converter is
# tools/wordnet-to-stardict.py, standard library only, and the same input
# gives the same bytes every time, so two images built from the same lock
# carry the same dictionary to the byte.
#
# PRESENT OR SKIPPED, the KOReader payload's rule and not the launcher's.
# The source is 16 MB that only a network fetch can produce, so a p1 build
# from a clean tree must not need it: an image with no dictionary still boots,
# still opens books, and answers a long press with nothing rather than with a
# half written index. The one action is named.
#
# THE SIZE. 21 MB is the second largest thing on the image after KOReader,
# and it is the whole of English rather than a subset, so the budget check at
# the end of this script is what stands between it and an image that will not
# fit. The numbers are in docs/reader/round-6-dictionary.md.
dict_dir="${staging}/usr/share/dict/wordnet"
if [ -f "${wn_src}/index.noun" ] && [ -f "${wn_src}/data.noun" ]; then
	mkdir -p "${dict_dir}"
	python3 "${repo}/tools/wordnet-to-stardict.py" \
		--wordnet "${wn_src}" --out "${dict_dir}" --quiet ||
		die "the WordNet conversion failed. The database is at ${wn_src};
re-run ./mainline/reader/fetch.sh --force if it is damaged."
	for wn_file in wordnet.ifo wordnet.idx wordnet.dict LICENSE; do
		[ -s "${dict_dir}/${wn_file}" ] ||
			die "tools/wordnet-to-stardict.py wrote no ${wn_file}"
		chmod 0644 "${dict_dir}/${wn_file}"
	done
	# The .ifo says how many words are in the .idx and how big the .idx is,
	# and a reader that binary-searches trusts both. They are read back off
	# the staged files rather than off the converter's own report, because
	# the thing that ships is the file.
	wn_words="$(sed -n 's/^wordcount=//p' "${dict_dir}/wordnet.ifo")"
	wn_idx_said="$(sed -n 's/^idxfilesize=//p' "${dict_dir}/wordnet.ifo")"
	wn_idx_is="$(stat -c%s "${dict_dir}/wordnet.idx")"
	[ "${wn_idx_said}" = "${wn_idx_is}" ] ||
		die "the dictionary's .ifo says idxfilesize=${wn_idx_said} and the .idx is ${wn_idx_is} bytes"
	wn_kib="$(du -sk "${dict_dir}" | cut -f1)"
	say "dictionary: WordNet 3.1, ${wn_words} headwords in /usr/share/dict/wordnet (${wn_kib} KiB, .dict $(stat -c%s "${dict_dir}/wordnet.dict") bytes, .idx ${wn_idx_is})"
	say "  and Princeton's licence beside it at /usr/share/dict/wordnet/LICENSE, as its terms require"
else
	say "dictionary SKIPPED: no WordNet database at ${wn_src}."
	say "  The image builds without it; to include it, run"
	say "  ./mainline/reader/fetch.sh (network), and rebuild with ./mainline/mkp1.sh."
fi

# --- reader round 10: the six reading faces -----------------------------------
#
# Stock offers Georgia, Gill Sans, Avenir Next, Caecilia, Amasis and Malabar in
# its Aa panel and none of the six may be redistributed. What ships instead are
# six open faces chosen for kinship and licence, four static faces each and the
# family's own licence beside them: docs/reader/round-10-fonts.md says which
# stands in for which and why.
#
# NOTHING IS DECIDED HERE. The list is mainline/reader/sources.lock, read again
# below, so the files this installs are exactly the files that were pinned and
# fetched, and adding a family is one block of records in the lock and no edit
# to this script. mainline/reader/fetch.sh has already verified every SHA-256;
# what is checked here is that each pinned file arrived and none is empty.
#
# PRESENT OR SKIPPED, the dictionary's rule and for the dictionary's reason:
# 4.7 MB that only a network fetch can produce, and a p1 build from a clean
# tree must not need the network. An image with no reading faces still boots
# and still opens books; it falls back on the launcher's own Noto, which is
# what every round before this one did. What must never happen is a family with
# three faces in it, so an incomplete fetch is fatal and names the one action.
#
# ONE DIRECTORY PER FAMILY is what the brief asked for and it is worth saying
# what it costs: crengine's cre_set_font_dir does not recurse
# (mainline/src/crengine-shim/crengine_shim.cpp), so a reader handed
# /usr/share/fonts/reader alone would register nothing at all. Round 10's crate
# half has to call it once per family directory, or make the shim walk them.
# DEVIATIONS 416.
fonts_src=/build/reader/fonts
fonts_dst="${staging}/usr/share/fonts/reader"
reader_lock="${repo}/mainline/reader/sources.lock"
[ -f "${reader_lock}" ] || die "no ${reader_lock}: the reader's own lock is
missing from the checkout, and it is the list of faces this installs."
if [ -d "${fonts_src}" ]; then
	font_files=0
	font_faces=0
	font_licences=0
	font_families=""
	# The digest field is read and not used: fetch.sh verified every one
	# before these files existed, and a second check here would be a second
	# opinion about bytes this script did not fetch.
	# shellcheck disable=SC2034
	while read -r f_kind f_name f_version f_digest f_url; do
		case "${f_kind}" in font) ;; *) continue ;; esac
		f_base="$(basename "${f_url}")"
		f_from="${fonts_src}/${f_name}/${f_base}"
		[ -s "${f_from}" ] ||
			die "the lock pins ${f_name} ${f_version} ${f_base} and
${f_from} is missing or empty. Re-run ./mainline/reader/fetch.sh (network),
then rebuild with ./mainline/mkp1.sh. A family with a face missing from it is
a reader that silently sets its italics in something else."
		mkdir -p "${fonts_dst}/${f_name}"
		cp -f "${f_from}" "${fonts_dst}/${f_name}/${f_base}"
		chmod 0644 "${fonts_dst}/${f_name}/${f_base}"
		font_files=$((font_files + 1))
		case "${f_base}" in
		*.ttf | *.otf) font_faces=$((font_faces + 1)) ;;
		*) font_licences=$((font_licences + 1)) ;;
		esac
		case " ${font_families} " in
		*" ${f_name} "*) : ;;
		*) font_families="${font_families} ${f_name}" ;;
		esac
	done <"${reader_lock}"
	# Math's OFL has a different copyright notice from the script set's
	# OFL.txt. Keep its original text under a distinct name beside the face.
	install -m 0644 "${repo}/mainline/reader/NotoSansMath-OFL.txt" \
		"${fonts_dst}/fallback/NotoSansMath-OFL.txt"
	install -m 0644 "${repo}/mainline/reader/NotoSansSymbols2-OFL.txt" \
		"${fonts_dst}/fallback/NotoSansSymbols2-OFL.txt"
	font_licences=$((font_licences + 2))
	# The broad text fallback has its own Latin/Greek/Cyrillic copyright.
	install -m 0644 "${repo}/mainline/reader/NotoSerif-OFL.txt" \
		"${fonts_dst}/fallback/NotoSerif-OFL.txt"
	font_licences=$((font_licences + 1))

	if [ "${font_files}" -eq 0 ]; then
		die "${reader_lock} pins no font records at all, and
${fonts_src} exists. One of the two is wrong, and this build will not guess
which."
	fi
	fonts_kib="$(du -sk "${fonts_dst}" | cut -f1)"
	say "reading faces:${font_families} in /usr/share/fonts/reader (${font_faces} faces, ${font_licences} licences, ${fonts_kib} KiB)"
	for f_dir in "${fonts_dst}"/*; do
		[ -d "${f_dir}" ] || continue
		say "  $(basename "${f_dir}"): $(find "${f_dir}" -type f -name '*.tt[fc]' -o -type f -name '*.otf' | wc -l | tr -d ' ') faces and its licence, $(du -sk "${f_dir}" | cut -f1) KiB"
	done
else
	say "reading faces SKIPPED: no families at ${fonts_src}."
	say "  The image builds without them and the reader falls back on Noto;"
	say "  to include them, run ./mainline/reader/fetch.sh (network), and"
	say "  rebuild with ./mainline/mkp1.sh."
fi

# --- round 28: the file server behind Connect over Wi-Fi ----------------------
#
# dufs, pinned in mainline/tools/sources.lock and fetched into the build volume
# by mainline/tools/fetch.sh. What is installed here is the file that was
# pinned: the fetch has already verified its SHA-256, and a second check would
# be a second opinion about bytes this script did not fetch. What IS checked is
# that the file the lock names arrived, that it is not empty, and that it is an
# ARM binary - a wrong architecture is an image that builds and a program the
# device cannot run.
#
# PRESENT OR SKIPPED, the dictionary's rule and the reading faces' rule, for
# the same reason: it is four megabytes that only a network fetch can produce,
# and a p1 build from a clean tree must not need the network. An image without
# it still boots, still opens books and still takes books over the cable;
# /usr/sbin/libra2-share-wifi says so in a sentence and the Connect over Wi-Fi
# page draws that sentence. The one action is named.
tools_bin=/build/tools/bin
tools_lock="${repo}/mainline/tools/sources.lock"
[ -f "${tools_lock}" ] || die "no ${tools_lock}: the tools lock is missing from
the checkout, and it is the list of programs this installs."
tools_installed=0
while read -r t_kind t_name t_version t_digest t_url t_member; do
	case "${t_kind}" in tgz) ;; *) continue ;; esac
	# The digest and the url are read and not used here, for the reason the
	# font loop above gives.
	: "${t_digest}" "${t_url}"
	t_from="${tools_bin}/${t_member}"
	if [ ! -s "${t_from}" ]; then
		say "${t_name} SKIPPED: nothing at ${t_from}."
		say "  The image builds without it, and books still arrive over the cable;"
		say "  to include it, run ./mainline/tools/fetch.sh (network), and"
		say "  rebuild with ./mainline/mkp1.sh."
		continue
	fi
	case "$(file -b "${t_from}")" in
	*"ELF 32-bit"*ARM*) : ;;
	*) die "${t_from} is not a 32 bit ARM binary: $(file -b "${t_from}").
Re-run ./mainline/tools/fetch.sh --force." ;;
	esac
	cp -f "${t_from}" "${staging}/usr/bin/${t_member}"
	chmod 0755 "${staging}/usr/bin/${t_member}"
	tools_installed=$((tools_installed + 1))
	say "${t_name} ${t_version} installed as /usr/bin/${t_member} ($(stat -c%s "${staging}/usr/bin/${t_member}") bytes)"
	say "  MIT or Apache-2.0, github.com/sigoden/dufs; NOTICE and docs/wifi-share.md carry it"
done <"${tools_lock}"

# The wrapper is ours and rides in the overlay, so it is here whether or not
# the server is. It is the thing that decides the server may listen on the
# Wi-Fi address and on nothing else (docs/wifi-share.md), and an image that
# carried a file server with no wrapper would be an image with a way to serve
# the reader's books and no rule about where.
[ -f "${staging}/usr/sbin/libra2-share-wifi" ] ||
	die "mainline/rootfs is missing usr/sbin/libra2-share-wifi: the launcher's
only verb for sharing books over Wi-Fi, and the one place the bind rule lives"
chmod 0755 "${staging}/usr/sbin/libra2-share-wifi"
if [ "${tools_installed}" -eq 0 ]; then
	say "no file server on this image, so Connect over Wi-Fi will say so and offer nothing"
fi

# --- round 29: the catalogue fetcher -----------------------------------------
#
# /usr/sbin/libra2-opds is the only thing on this image that fetches a
# catalogue or downloads a book out of one, and the launcher's Get books page
# has no other way to reach a network (docs/opds.md). It is ours and it rides
# in the overlay, so unlike the file server above it is never absent from an
# image that was built at all: an image with the page and no fetcher would be a
# page of catalogues nothing could open.
[ -f "${staging}/usr/sbin/libra2-opds" ] ||
	die "mainline/rootfs is missing usr/sbin/libra2-opds: the launcher's only way to
fetch a catalogue or download a book out of one (docs/opds.md)"
chmod 0755 "${staging}/usr/sbin/libra2-opds"

# --- round 30: the sync client and the calibre wrapper ------------------------
#
# Both are ours and both ride in the overlay, so like the fetcher above they
# are never absent from an image that was built at all. /usr/sbin/libra2-sync
# is the launcher's and the reader's only way to reach the reading progress
# sync server (docs/sync.md); /usr/sbin/libra2-calibre is the wrapper the
# Connect over Wi-Fi page's second switch drives (docs/calibre.md).
for round30 in usr/sbin/libra2-sync usr/sbin/libra2-calibre; do
	[ -f "${staging}/${round30}" ] ||
		die "mainline/rootfs is missing ${round30}, which round 30's page drives
(docs/sync.md and docs/calibre.md)"
	chmod 0755 "${staging}/${round30}"
done

# And the daemon behind the wrapper, PRESENT OR SKIPPED, which is the file
# server's rule and the reading faces' and the dictionary's, for their reason:
# it is built by mainline/build-calibre.sh outside this script, because this
# one has to run offline from a clean tree and cargo wants a registry. An image
# without it still boots, still opens books and still takes books over the
# cable and over Wi-Fi, and the wrapper's `status` answers `absent` so the page
# says so in a sentence of its own.
calibred_bin="/out/calibre/libra2-calibred"
if [ -f "${calibred_bin}" ]; then
	cp -f "${calibred_bin}" "${staging}/usr/bin/libra2-calibred"
	chmod 0755 "${staging}/usr/bin/libra2-calibred"
	say "calibre wireless daemon installed ($(stat -c%s "${staging}/usr/bin/libra2-calibred") bytes, from out/calibre/)"
else
	say "no calibre wireless daemon on this image, so Calibre wireless will say so and offer nothing"
fi

# The shared policy backs a visible Settings control, so a new image must not
# silently omit it while promising users that idle Bluetooth will power down.
radio_bin="/out/radio/libra2-radiod"
[ -f "${radio_bin}" ] ||
	die "no ${radio_bin}: run mainline/build-radio.sh first"
cp "${radio_bin}" "${staging}/usr/bin/libra2-radiod"
chmod 0755 "${staging}/usr/bin/libra2-radiod"

# --- round 6b: the Slint launcher IS the launcher -----------------------------
#
# v2 replaces v1 as the inittab respawn. v1 rendered LANDSCAPE on a platform
# whose canonical orientation is portrait-with-the-keys-right, drew through
# fbink one exec per redraw, and forked libra2-input per event; it is retired
# rather than kept as a fallback, because a fallback that renders sideways is
# not one. Recovery if v2 will not draw is `fastboot flash rootfs`, which is
# proven and takes 25 seconds.
#
# The binary is built by mainline/build-launcher2.sh into out/launcher2/,
# outside this script, because this one has to run offline from a clean tree
# and cargo wants a registry. Absent, the build FAILS rather than quietly
# producing an image with no user interface at all.
l2_bin="/out/launcher2/libra2-launcher2"
[ -f "${l2_bin}" ] ||
	die "no ${l2_bin}: run mainline/build-launcher2.sh first. Refusing to
build an image whose only launcher is missing."
cp -f "${l2_bin}" "${staging}/usr/bin/libra2-launcher2"
chmod 0755 "${staging}/usr/bin/libra2-launcher2"
say "launcher2 installed as the system launcher ($(stat -c%s "${staging}/usr/bin/libra2-launcher2") bytes)"

# v1 goes with it. Round 7f deleted the script from the tree outright, so the
# overlay no longer delivers one; this stays because the staging tree also
# comes from out/rootfs.tar, which Buildroot bakes separately and much more
# slowly, and a tar made before the deletion would still carry a copy. Leaving
# the old script on the image invites someone - or some init script - to start
# it again, and it draws through fbink from end to end.
rm -f "${staging}/usr/bin/libra2-launcher"

# Round 5c-2: when KOReader rides, every binary in its payload asks the
# kernel for interp /lib/ld-linux-armhf.so.3 (the glibc dynamic loader the
# static-musl rootfs does not have). The app ships the loader; this symlink
# puts it at the interp path so KOReader's OWN child processes (sdcv, its
# bundled fbink) can exec without wrapper help. p1 is ext4 - symlinks are
# legal there - and the wrapper still invokes the loader explicitly for
# luajit, so the main program does not even need this to exist.
#
# ROUND 25 MOVED WHAT IT POINTS AT AND MADE IT UNCONDITIONAL, and both halves
# want a sentence. It points into /apps-user/koreader/, which is where
# libra2-appmount mounts the app image, because that is where the loader is
# now. And it is written whether or not this build had a payload cache,
# because the target is no longer part of this image: p1 cannot know whether
# a card has the app image on it, and a build with no cache would otherwise
# ship an image on which a perfectly good card app could not exec a child
# process. A symlink whose target is not mounted is a dangling symlink and
# nothing more; the wrapper's own explicit loader invocation is unaffected
# either way, and it is what starts KOReader.
[ -f "${staging}/lib/ld-linux-armhf.so.3" ] &&
	die "the rootfs already carries /lib/ld-linux-armhf.so.3, which is a glibc
loader on a static-musl image and is not this build's to overwrite"
ln -sf /apps-user/koreader/glibc/ld-linux-armhf.so.3 \
	"${staging}/lib/ld-linux-armhf.so.3"
say "loader symlink: /lib/ld-linux-armhf.so.3 -> /apps-user/koreader/glibc/ (the card image's own)"

# The launcher's two app helpers arrive with the overlay; make their bits
# stick (the same post-build.sh lesson as the init scripts). appsync unpacks
# the .tar.gz artifacts a reader drops on the card; appmount, round 25's,
# loop-mounts the .img ones, and KOReader is the first app to arrive that way.
[ -f "${staging}/usr/bin/libra2-appsync" ] ||
	die "the overlay did not deliver /usr/bin/libra2-appsync"
chmod 0755 "${staging}/usr/bin/libra2-appsync"
[ -f "${staging}/usr/sbin/libra2-appmount" ] ||
	die "the overlay did not deliver /usr/sbin/libra2-appmount, so nothing on this
image would mount the app images on the card and My Apps would be empty"
chmod 0755 "${staging}/usr/sbin/libra2-appmount"

# Boot ends in the launcher: a respawn entry makes busybox init the
# supervisor (crash = fresh menu; app exit is handled by the launcher's
# own loop, not by init). Respawn entries start only after rcS completes,
# so the launcher's first frame is the first thing drawn on the panel -
# rcS itself draws nothing at all since round 6c.
#
# ROUND 22: THE ENTRY IS THE SESSION WRAPPER AND NOT THE LAUNCHER ITSELF.
# busybox init gives a respawn entry the console for stdout and stderr, and
# this device has no console, so every line the launcher wrote went nowhere.
# /usr/sbin/libra2-session works the log directory out of layout.conf, checks
# the card is really mounted, sets a megabyte-long launcher.log aside and then
# execs the launcher with both streams appended to it. With no card it execs
# the launcher exactly as this entry used to.
[ -f "${staging}/etc/inittab" ] || die "the rootfs has no /etc/inittab"
[ -x "${staging}/usr/sbin/libra2-session" ] ||
	die "the overlay did not deliver an executable /usr/sbin/libra2-session:
inittab would respawn a wrapper that is not there and the device would boot to
a panel with nothing on it"
sed -i '\|::respawn:/usr/bin/libra2-launcher$|d' "${staging}/etc/inittab"
sed -i '\|::respawn:/usr/bin/libra2-launcher2$|d' "${staging}/etc/inittab"
if ! grep -q '/usr/sbin/libra2-session' "${staging}/etc/inittab"; then
	printf '\n# round 22: boot ends in the Slint launcher, with its log on the card (docs/apps.md)\n::respawn:/usr/sbin/libra2-session\n' \
		>>"${staging}/etc/inittab"
fi
grep -c '::respawn:/usr/sbin/libra2-session' "${staging}/etc/inittab" |
	grep -qx 1 || die "inittab carries a duplicate launcher entry"
grep -q '::respawn:/usr/bin/libra2-launcher$' "${staging}/etc/inittab" &&
	die "the retired v1 launcher is still in inittab"
grep -q '::respawn:/usr/bin/libra2-launcher2$' "${staging}/etc/inittab" &&
	die "inittab still respawns the launcher directly, so its log would go to a
console this device does not have"
say "inittab respawns libra2-session, which logs to the card and execs launcher2"

# --- provenance --------------------------------------------------------------

{
	echo "# Mainline p1 rootfs (round 5a', the a' standalone-boot route)."
	echo "# Base: out/rootfs.tar (round-1 Buildroot rootfs)"
	echo "# Kernel modules: ${release} from out/mainline/modules (${kocount} .ko)"
	if [ "${rtl_bundled}" = "1" ]; then
		echo "# Radio drivers: BOTH. rtw88_8723ds (in-tree, loaded at boot by"
		echo "#   S40libra2-wifi) and extra/rtl8723ds.ko (out of tree, path (b),"
		echo "#   armbian/rtl8723ds pinned in mainline/rtl8723ds.lock, loaded by"
		echo "#   hand). They claim the same card; never load both at once."
	else
		echo "# Radio drivers: rtw88_8723ds only (no out/rtl8723ds cache at build time)"
	fi
	echo "# Firmware:"
	echo "#   rtw88/rtw8723d_fw.bin        per mainline/phase2/firmware.lock"
	echo "#   regulatory.db(.p7s)          sha256 ${REGDB_SHA256}"
	echo "#   imx/epdc/epdc.fw             NOT SHIPPED. usr/sbin/libra2-waveform"
	echo "#     reads this panel's own waveform off the device's raw slot at"
	echo "#     sector 14336 at boot, in front of the EPDC module load"
	echo "#     (DEVIATIONS 321; the length rule is in waveform.conf)."
	echo "#   rtl_bt/rtl8723ds_*.bin       ${bt_firmware_state}"
	if [ "${bt_firmware_state}" = "absent" ]; then
		echo "#     Bluetooth will not come up on this image until the two"
		echo "#     Realtek blobs are harvested onto the card from a stock"
		echo "#     Kobo rootfs (installer/harvest-bt-firmware.sh)."
	fi
	echo "# Overlay: mainline/rootfs (S05libra2-usbgadget, the USB gadget;"
	echo "#          S20libra2-display, display + frontlight;"
	echo "#   S21libra2-splash, the splash at boot and on every halt;"
	echo "#   S46libra2-powerkey; libra2-launcher + libra2-appsync)"
	echo "# Power: S45libra2-power is the REAL script (round 14f, DEVIATIONS 376),"
	echo "#   re-staged from br2-external/.../rootfs-overlay rather than taken"
	echo "#   from out/rootfs.tar. It starts libra2-powerd ${powerd_version}, which"
	echo "#   sleeps the device after ${POWER_SLEEP_AFTER_MINUTES} idle minutes and"
	echo "#   switches it off after ${POWER_POWEROFF_AFTER_MINUTES}, and sleeps it on"
	echo "#   a short power press or the sleep cover. A press held 2 s is still"
	echo "#   S46's clean power off. Input nodes are found by capability."
	echo "# Version: ${version} (from the repo VERSION file at p1 build time)"
	# Round 9c: the release identity, in the manifest as well as in the
	# image. tools/release.sh reads these three lines to prove that what is
	# sitting in out/ really is the commit it is about to publish: an ext4
	# image cannot be opened on the Mac without a container, so the manifest
	# is the only place that answer can come from.
	echo "# Build number: ${P1_BUILD_NUMBER}"
	echo "# Commit: ${P1_COMMIT}"
	echo "# SSH access: ${ssh_access}"
	echo "# Update keys: ${update_keys_state}${update_keys_staged:+ (${update_keys_staged% })}"
	if [ "${update_keys_state}" != "present" ]; then
		echo "#   This image cannot install an over-the-air release: it has"
		echo "#   no public key to verify one with. tools/release.sh keygen."
	fi
	echo "# Apps: ${app_count} system app(s) from mainline/apps, ${card_app_count} card app(s)"
	# The card apps, one tab separated line each, in the form tools/release.sh
	# reads: app, stem, image name, bytes, title, version, licence, blurb.
	if [ -s "${card_stage}/.card-apps" ]; then
		sed 's/^/# Card /' "${card_stage}/.card-apps"
	fi
	if [ "${koreader_bundled}" = "1" ]; then
		echo "# KOReader: ON THE CARD, $(sed -n 's/^LIBRA2_KOREADER_VERSION=//p' "${card_stage}/koreader/.libra2-payload" | head -1) (the pin is scripts/fetch-koreader.sh)"
		echo "#   out/koreader.img, $(stat -c%s /out/koreader.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/koreader.img on the card;"
		echo "#   libra2-update and the finisher write it, libra2-appmount mounts it at"
		echo "#   /apps-user/koreader (round 25, docs/apps.md section 2)."
		echo "#   first-start seed: $(sed -n 's/^LIBRA2_SEED_FILES=//p' "${card_stage}/koreader/koreader-seed/.libra2-seed" | head -1) files, migrations through $(sed -n 's/^LIBRA2_SEED_LAST_MIGRATION_DATE=//p' "${card_stage}/koreader/koreader-seed/.libra2-seed" | head -1) already done (DEVIATIONS 357)"
	else
		echo "# KOReader: NOT built (no out/dl/koreader/app-tree cache at build time)"
	fi
	if [ "${reader_bundled}" = "1" ]; then
		echo "# Reader: BUNDLED, $(stat -c%s "${staging}/apps/reader/libra2-reader") bytes"
		echo "#   (reader round 3: crengine-ng 0.9.13 behind our own C shim and Rust"
		echo "#   binding, built by ./mainline/build-reader.sh into out/reader/)"
		echo "#   engine data: /usr/share/crengine-ng, ${READER_HYPH_LANGS} hyphenation only"
	else
		echo "# Reader: NOT bundled (no out/reader/libra2-reader at build time)"
	fi
	if [ "${files_bundled}" = "1" ]; then
		echo "# Files: BUNDLED, $(stat -c%s "${staging}/apps/files/libra2-files") bytes"
		echo "#   (round 26: the folder browser, out of the launcher and into an app"
		echo "#   of its own, built by ./mainline/build-files.sh into out/files/)"
	else
		echo "# Files: NOT bundled (no out/files/libra2-files at build time)"
	fi
	if [ "${calculator_bundled}" = "1" ]; then
		echo "# Calculator: ON THE CARD, $(stat -c%s "${card_stage}/calculator/libra2-calculator") bytes of binary"
		echo "#   (round 41a: the first app of ours that is not about books, built by"
		echo "#   ./mainline/build-calculator.sh into out/calculator/)"
		echo "#   out/calculator.img, $(stat -c%s /out/calculator.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/calculator.img on the card;"
		echo "#   libra2-update and Add apps put it there, and libra2-appmount mounts it at"
		echo "#   /apps-user/calculator (round 25b, docs/apps.md section 2)."
	else
		echo "# Calculator: NOT built (no out/calculator/libra2-calculator at build time)"
	fi
	# ROUND 41b, THE GAMES. All three go on the card, so all three are recorded
	# the way the Calculator is: what was built, how big it is, and where the
	# image belongs.
	if [ "${chess_bundled}" = "1" ]; then
		echo "# Chess: ON THE CARD, $(stat -c%s "${card_stage}/chess/libra2-chess") bytes of binary"
		echo "#   plus GNU Chess $(stat -c%s "${card_stage}/chess/gnuchess") bytes, GPL-3.0-or-later,"
		echo "#   a separate program spoken to over a pipe (mainline/gnuchess.lock)"
		echo "#   (round 41b, built by ./mainline/build-chess.sh and ./mainline/build-gnuchess.sh)"
		echo "#   out/chess.img, $(stat -c%s /out/chess.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/chess.img on the card."
	else
		echo "# Chess: NOT built (no out/chess/libra2-chess or no out/gnuchess/gnuchess)"
	fi
	if [ "${sudoku_bundled}" = "1" ]; then
		echo "# Sudoku: ON THE CARD, $(stat -c%s "${card_stage}/sudoku/libra2-sudoku") bytes of binary"
		echo "#   (round 41b, built by ./mainline/build-sudoku.sh into out/sudoku/)"
		echo "#   out/sudoku.img, $(stat -c%s /out/sudoku.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/sudoku.img on the card."
	else
		echo "# Sudoku: NOT built (no out/sudoku/libra2-sudoku at build time)"
	fi
	if [ "${tiles_bundled}" = "1" ]; then
		echo "# 2048: ON THE CARD, $(stat -c%s "${card_stage}/2048/libra2-2048") bytes of binary"
		echo "#   (round 41b, built by ./mainline/build-2048.sh into out/2048/)"
		echo "#   out/2048.img, $(stat -c%s /out/2048.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/2048.img on the card."
	else
		echo "# 2048: NOT built (no out/2048/libra2-2048 at build time)"
	fi
	# ROUND 41d, THE FIRST TWO OF FOUR MORE GAMES. On the card for round 41b's
	# reason, and recorded the same way. Five letters records its WORD LIST as
	# well, because the list is derived at this build and is the one thing in
	# any of these images that is not either a binary of ours or a program
	# somebody else wrote.
	if [ "${blocks_bundled}" = "1" ]; then
		echo "# Blocks: ON THE CARD, $(stat -c%s "${card_stage}/blocks/libra2-blocks") bytes of binary"
		echo "#   (round 41d, built by ./mainline/build-blocks.sh into out/blocks/)"
		echo "#   out/blocks.img, $(stat -c%s /out/blocks.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/blocks.img on the card."
	else
		echo "# Blocks: NOT built (no out/blocks/libra2-blocks at build time)"
	fi
	if [ "${five_bundled}" = "1" ]; then
		echo "# Five letters: ON THE CARD, $(stat -c%s "${card_stage}/fiveletters/libra2-fiveletters") bytes of binary"
		echo "#   (round 41d, built by ./mainline/build-fiveletters.sh into out/fiveletters/)"
		echo "#   plus words.txt, $(stat -c%s "${card_stage}/fiveletters/words.txt") bytes,"
		echo "#   $(sed -n 's/^# words=//p' "${card_stage}/fiveletters/words.txt") five-letter words derived from WordNet 3.1 by"
		echo "#   tools/wordnet-five-letters.py at this build"
		echo "#   out/fiveletters.img, $(stat -c%s /out/fiveletters.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/fiveletters.img on the card."
	else
		echo "# Five letters: NOT built (no out/fiveletters/libra2-fiveletters, or no WordNet database)"
	fi
	# ROUND 41c, NOTES. On the card for the Calculator's own reason, and
	# recorded the same way.
	if [ "${notes_bundled}" = "1" ]; then
		echo "# Notes: ON THE CARD, $(stat -c%s "${card_stage}/notes/libra2-notes") bytes of binary"
		echo "#   (round 41c: somewhere to write things down, Markdown on the card"
		echo "#   under libra2-linux/notes/, built by ./mainline/build-notes.sh into out/notes/)"
		echo "#   out/notes.img, $(stat -c%s /out/notes.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/notes.img on the card;"
		echo "#   libra2-update and Add apps put it there, and libra2-appmount mounts it at"
		echo "#   /apps-user/notes (round 25b, docs/apps.md section 2)."
	else
		echo "# Notes: NOT built (no out/notes/libra2-notes at build time)"
	fi
	# ROUND 63, READING STATS. On the card for the Calculator's own reason, and
	# recorded the same way.
	if [ "${stats_bundled}" = "1" ]; then
		echo "# Reading stats: ON THE CARD, $(stat -c%s "${card_stage}/stats/libra2-stats") bytes of binary"
		echo "#   (round 63: the reader's own record on two pages, READ ONLY,"
		echo "#   built by ./mainline/build-stats.sh into out/stats/)"
		echo "#   out/stats.img, $(stat -c%s /out/stats.img) bytes of ext4, NOT in this image."
		echo "#   It belongs at ${LOG_MOUNTPOINT}/${LOG_SUBDIR}/apps/stats.img on the card;"
		echo "#   libra2-update and Add apps put it there, and libra2-appmount mounts it at"
		echo "#   /apps-user/stats (round 25b, docs/apps.md section 2)."
	else
		echo "# Reading stats: NOT built (no out/stats/libra2-stats at build time)"
	fi
	echo "# Input helper: libra2-input (static, arm-linux-gnueabihf)"
	echo "# Splash: libra2-splash (static, arm-linux-gnueabihf); candidate ${splash_candidate}"
	echo "#   name \"${os_name}\" from usr/share/libra2-linux/os-name"
	echo "#   asset $(stat -c%s "${staging}/usr/share/libra2-linux/splash.pgm") bytes, generated by tools/gen-splash.py"
	echo "#   three faces: splash.pgm (boot), splash-off.pgm (Powered off),"
	echo "#     splash-sleep.pgm (Sleeping); one picture, one caption apart"
	echo "# Built: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
} >"${staging}/etc/libra2-linux/modules-provenance"
chmod 0644 "${staging}/etc/libra2-linux/modules-provenance"

# --- the waveform is not in here, and this is where that is proved -----------
#
# Over the FINISHED tree, after every step that could have put a file in it.
# An image carrying E Ink's epdc.fw cannot be published (DEVIATIONS 316), and
# after round 11a it cannot drive a panel any better either: the device reads
# its own. tools/release.sh keeps the same gate on the manifest, so the two
# have to agree.
[ ! -e "${staging}/${EPDC_FW_PATH}" ] ||
	die "${staging}/${EPDC_FW_PATH} is in the staging tree. Nothing in this
build may put E Ink's waveform into the image: this panel's own is read off
the device's raw slot at boot (DEVIATIONS 321) and an image that ships one
cannot be released (316)."
say "checked: no ${EPDC_FW_PATH} anywhere in the staging tree"

# --- the budget --------------------------------------------------------------

# Round 5c-2: the image is a fixed ROOTFS_SIZE_MIB (256 MiB) and KOReader
# is the largest thing it has ever carried, so the fit is ASSERTED, not
# discovered as an opaque mke2fs failure. The cap leaves ~26 MiB for the
# filesystem's own overhead (inode tables for the 32768 inodes the
# bytes-per-inode recipe yields, bitmaps, journal) plus real headroom;
# host du (4 KiB blocks) over-estimates 1 KiB-block usage, so the check
# errs safe. Inodes are asserted for the same reason: KOReader adds ~1050
# files against the recipe's 32768.
P1_CONTENT_BUDGET_KIB=235520 # 230 MiB
content_kib="$(du -sk "${staging}" | cut -f1)"
content_inodes="$(find "${staging}" | wc -l | tr -d ' ')"
[ "${content_kib}" -le "${P1_CONTENT_BUDGET_KIB}" ] ||
	die "staging is ${content_kib} KiB, over the ${P1_CONTENT_BUDGET_KIB} KiB content budget for the ${ROOTFS_SIZE_MIB} MiB image"
[ "${content_inodes}" -le 30000 ] ||
	die "staging holds ${content_inodes} inodes, too close to the recipe's 32768"
say "content: ${content_kib} KiB of ${P1_CONTENT_BUDGET_KIB} KiB budget, ${content_inodes} inodes of 32768"

# --- the image ---------------------------------------------------------------

block_size="${ROOTFS_BLOCK_SIZE}"
size_bytes=$((ROOTFS_SIZE_MIB * 1024 * 1024))
blocks=$((size_bytes / block_size))

say "building ${img_out}: ${ROOTFS_SIZE_MIB} MiB, ${block_size} byte blocks, label ${ROOTFS_LABEL}"
rm -f "${img_out}"
# The 4.1.15 feature pinning is kept: harmless under 7.1.x
# (docs/standalone-boot.md section 3.2) and it means one filesystem recipe
# in the repo, not two.
mke2fs -q -t ext4 \
	-b "${block_size}" \
	-i "${ROOTFS_BYTES_PER_INODE}" \
	-m "${ROOTFS_RESERVED_PERCENT}" \
	-L "${ROOTFS_LABEL}" \
	-O "${ROOTFS_EXT4_FEATURES}" \
	-E lazy_itable_init=0,lazy_journal_init=0 \
	-d "${staging}" \
	-F "${img_out}" "${blocks}" || die "mke2fs failed"

actual="$(stat -c%s "${img_out}")"
[ "${actual}" = "${size_bytes}" ] ||
	die "image is ${actual} bytes, expected ${size_bytes}"

sha="$(sha256sum "${img_out}" | cut -d' ' -f1)"
printf '%s  p1-mainline.ext4\n' "${sha}" >"${img_out}.sha256"

{
	echo "# out/p1-mainline.ext4: content manifest + provenance"
	echo "# sha256 ${sha}"
	cat "${staging}/etc/libra2-linux/modules-provenance"
	echo
	(cd "${staging}" && find . | sort)
} >"${manifest_out}"

say "${img_out} ready (${ROOTFS_SIZE_MIB} MiB, sha256 ${sha})"
say "manifest in ${manifest_out}"
say "NOT FLASHED. The write set and its restore pairings are"
say "docs/standalone-boot.md section 5; Gate 0 gates every one of them."

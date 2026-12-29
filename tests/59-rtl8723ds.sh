#!/usr/bin/env bash
#
# The out-of-tree Realtek rtl8723ds driver - path (b) for the radio.
#
# This is the vendor-lineage driver round 2a proved on this board and which
# the move to mainline took away, rebuilt from source against our own 7.1.10
# kernel. It ships ALONGSIDE rtw88_8723ds so a field session can put the two
# against each other, so most of what is checked here is that "alongside"
# stayed true: rtw88 is still the boot driver, both are still in modules.dep,
# and neither one shadows the other.
#
# The pins and the one defect fix are checked with no build at all. The
# artefact assertions SKIP when ./mainline/build-rtl8723ds.sh has not been
# run; ./test.sh --strict turns those skips into failures.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

strict="${LIBRA2_STRICT:-0}"

missing() {
	if [ "${strict}" -eq 1 ]; then
		fail "$1 (--strict)"
	else
		skip "$1"
	fi
}

# --- the pin ------------------------------------------------------------------

heading "mainline/rtl8723ds.lock pins one tree at one commit"

lock="${REPO}/mainline/rtl8723ds.lock"
assert_file "the lock exists" "${lock}"

records="$(grep -cv '^[[:space:]]*\(#\|$\)' "${lock}" 2>/dev/null || echo 0)"
assert_eq "exactly one record" "1" "${records}"

read -r lk_name lk_commit lk_url <<EOF
$(grep -v '^[[:space:]]*\(#\|$\)' "${lock}" 2>/dev/null | head -1)
EOF

assert_eq "the record names rtl8723ds" "rtl8723ds" "${lk_name:-}"
assert_eq "the commit is a full 40 character sha1" "40" "${#lk_commit}"
case "${lk_commit}" in
*[!0-9a-f]*) fail "the commit is lowercase hex: got '${lk_commit}'" ;;
*) pass "the commit is lowercase hex" ;;
esac

# The tree, not a mirror of it. armbian/rtl8723ds is the only public fork with
# Linux 7.1 support; lwfinger's is dead at 6.7 and Buildroot's Benetti pin
# stops at 6.18. If this line ever changes, the reasons in the lock's header
# have to change with it.
assert_eq "the tree is armbian/rtl8723ds" \
	"https://github.com/armbian/rtl8723ds.git" "${lk_url:-}"

# Not vendored. 13 MB of third-party source in git, unpinned, is exactly what
# sources.lock and firmware.lock exist to prevent.
if [ -d "${REPO}/mainline/src/rtl8723ds" ] || [ -d "${REPO}/vendor/rtl8723ds" ]; then
	fail "the driver source is vendored into the tree - it must be fetched against the lock"
else
	pass "no vendored copy of the driver source in the repository"
fi

# --- the defect fix -----------------------------------------------------------

heading "the strscpy byte-count defect is fixed, not inherited"

patches="${REPO}/mainline/patches-rtl8723ds"
series="${patches}/series"
assert_file "the patch series exists" "${series}"

fix="${patches}/0001-strscpy-byte-count-sites-back-to-a-byte-copy.patch"
assert_file "patch 0001 exists" "${fix}"

if [ -f "${series}" ]; then
	assert_contains "the series names patch 0001" "$(cat "${series}")" \
		"0001-strscpy-byte-count-sites-back-to-a-byte-copy.patch"
	while read -r p; do
		case "${p}" in '' | \#*) continue ;; esac
		assert_file "the series entry ${p} is a real file" "${patches}/${p}"
	done <"${series}"
fi

if [ -f "${fix}" ]; then
	diff_body="$(sed -n '/^diff --git /,$p' "${fix}")"

	# Twelve sites had a byte count where strscpy wants a size. Every one of
	# them becomes a memcpy, and the version gate that used to select between
	# strncpy and strscpy goes away entirely, because memcpy is right on
	# every kernel.
	added_memcpy="$(printf '%s\n' "${diff_body}" | grep -c '^+.*memcpy(' || true)"
	assert_eq "twelve memcpy calls added" "12" "${added_memcpy:-0}"

	removed_strscpy="$(printf '%s\n' "${diff_body}" | grep -c '^-.*strscpy(' || true)"
	assert_eq "twelve strscpy calls removed" "12" "${removed_strscpy:-0}"

	# Ten gates, not twelve: the three TX-power-limit selectors in
	# hal_com_phycfg.c sit inside one #if together.
	removed_gates="$(printf '%s\n' "${diff_body}" |
		grep -c '^-.*KERNEL_VERSION(7, 2, 0)' || true)"
	assert_eq "ten 7.2 version gates removed" "10" "${removed_gates:-0}"

	added_gates="$(printf '%s\n' "${diff_body}" |
		grep -c '^+.*KERNEL_VERSION(7, 2, 0)' || true)"
	assert_eq "and none added back" "0" "${added_gates:-0}"

	# The five files the twelve sites live in, and no others. A patch that
	# reached further than this would be touching the six sites upstream got
	# right, where strscpy is correct.
	touched="$(printf '%s\n' "${diff_body}" | sed -n 's|^diff --git a/\([^ ]*\) .*|\1|p' | sort)"
	assert_eq "five files touched, the five with byte-count copies" \
		"core/rtw_wlan_util.c
hal/hal_com.c
hal/hal_com_phycfg.c
hal/hal_hci/hal_sdio.c
hal/phydm/phydm_debug.c" "${touched}"

	for f in os_dep/linux/ioctl_cfg80211.c os_dep/linux/ioctl_linux.c \
		os_dep/linux/os_intfs.c; do
		assert_not_contains "the patch leaves ${f} alone (strscpy is correct there)" \
			"${diff_body}" "diff --git a/${f}"
	done

	# The named corruption from PR #10, spelled out so a future reader knows
	# what this patch is for without going to GitHub for it.
	assert_contains "the header names the TX-power-limit corruption" \
		"$(cat "${fix}")" '"50" arrives as "5"'
fi

# --- the build wiring ---------------------------------------------------------

heading "the build is reproducible and offline-safe"

builder="${REPO}/mainline/build-rtl8723ds.sh"
incontainer="${REPO}/scripts/in-container/build-rtl8723ds.sh"
assert_file "the host entry point exists" "${builder}"
assert_file "the container build script exists" "${incontainer}"
if [ -x "${builder}" ]; then
	pass "the host entry point is executable"
else
	fail "the host entry point is not executable"
fi
if [ -x "${incontainer}" ]; then
	pass "the container build script is executable"
else
	fail "the container build script is not executable"
fi

if [ -f "${incontainer}" ]; then
	body="$(cat "${incontainer}")"

	# The arm32 knobs, from Buildroot's recipe. Turning off the i386 platform
	# block is what makes this a cross build at all, and it is also the only
	# block that defines the three cfg80211 defines, so they have to come
	# back in by hand.
	assert_contains "the i386 platform default is turned off" "${body}" \
		"CONFIG_PLATFORM_I386_PC=n"
	assert_contains "the driver is asked for as a module" "${body}" "CONFIG_RTL8723DS=m"
	for flag in -DCONFIG_LITTLE_ENDIAN -DCONFIG_IOCTL_CFG80211 \
		-DRTW_USE_CFG80211_STA_EVENT -Wno-error; do
		assert_contains "extra cflags carry ${flag}" "${body}" "${flag}"
	done
	assert_contains "KSRC points at the built kernel object tree" "${body}" "KSRC="
	assert_contains "the module is renamed away from bare 8723ds" "${body}" \
		"module_name=rtl8723ds"

	# The compiler question this repository has to get right: a module built
	# by a different compiler than its kernel is a gamble. The default tracks
	# build-mainline.sh's rather than being chosen on its own.
	assert_contains "the cross prefix tracks the kernel build's" "${body}" \
		"LIBRA2_MAINLINE_CROSS_COMPILE"

	# Fail loud, every one of them.
	assert_contains "it refuses a kernel tree with no Module.symvers" "${body}" \
		"Module.symvers is missing"
	assert_contains "it refuses a config without CONFIG_MODVERSIONS" "${body}" \
		"CONFIG_MODVERSIONS"
	assert_contains "it refuses MODULE_SIG_FORCE" "${body}" "CONFIG_MODULE_SIG_FORCE"
	assert_contains "it refuses TRIM_UNUSED_KSYMS" "${body}" "CONFIG_TRIM_UNUSED_KSYMS"
	assert_contains "it verifies vermagic against rtw88_8723ds" "${body}" \
		"rtw88_8723ds.ko"
	assert_contains "it verifies symbol CRCs against Module.symvers" "${body}" \
		"dump-modversions"
	assert_contains "it verifies the SDIO alias for this radio" "${body}" \
		'sdio:c\*v024CdD723\*'
	assert_contains "it verifies the patch landed" "${body}" \
		"patch 0001 did not take"

	# CONFIG_MAC80211 is not this driver's business. Asserting the absence
	# stops a future reader from "fixing" the requirement list by adding it.
	assert_not_contains "it does not require CONFIG_MAC80211" "${body}" \
		'grep -q "^CONFIG_MAC80211'
fi

# --- alongside, never instead of ----------------------------------------------

heading "rtw88 is still the boot driver and rtl8723ds is still optional"

# shellcheck disable=SC1091
. "${REPO}/layout.conf"
assert_eq "layout.conf still names rtw88_8723ds and only that" \
	"rtw88_8723ds" "${WIFI_MODULES_MAINLINE}"
assert_not_contains "and nothing added rtl8723ds to the boot set" \
	"${WIFI_MODULES_MAINLINE}" "rtl8723ds"

p1="${REPO}/scripts/in-container/build-p1-image.sh"
p1body="$(cat "${p1}" 2>/dev/null || true)"
assert_contains "the p1 build grafts it into extra/" "${p1body}" \
	"extra/rtl8723ds.ko"
assert_contains "the p1 build refuses a vermagic mismatch" "${p1body}" \
	"would never load"
assert_contains "the p1 build asserts BOTH end up in modules.dep" "${p1body}" \
	"depmod lost rtw88_8723ds.ko"
assert_contains "an absent module is a loud skip, not a silent one" "${p1body}" \
	"rtl8723ds: NOT bundled"

mk="$(cat "${REPO}/mainline/mkp1.sh" 2>/dev/null || true)"
assert_contains "mkp1.sh says which way the image will come out" "${mk}" \
	"out/rtl8723ds/rtl8723ds.ko"

# --- the built module ---------------------------------------------------------

heading "the built module, if ./mainline/build-rtl8723ds.sh has been run"

ko="${OUT}/rtl8723ds/rtl8723ds.ko"
prov="${OUT}/rtl8723ds/PROVENANCE.txt"

if [ ! -f "${ko}" ]; then
	missing "no ${ko} - run ./mainline/build-rtl8723ds.sh"
	missing "  (its vermagic, name, alias and provenance go unchecked)"
elif ! command -v modinfo >/dev/null 2>&1; then
	skip "no modinfo here to read the module"
else
	assert_file "PROVENANCE.txt was written beside it" "${prov}"

	vermagic="$(modinfo -F vermagic "${ko}" 2>/dev/null)"
	assert_contains "vermagic names the 7.1.10 kernel" "${vermagic}" "7.1.10"
	assert_contains "vermagic says modversions" "${vermagic}" "modversions"

	# The comparison that decides whether it loads at all.
	ref="$(find "${OUT}/mainline/modules" -name 'rtw88_8723ds.ko*' -print -quit 2>/dev/null)"
	if [ -n "${ref}" ]; then
		assert_eq "vermagic is byte-identical to the kernel's own rtw88_8723ds.ko" \
			"$(modinfo -F vermagic "${ref}" 2>/dev/null)" "${vermagic}"
	else
		missing "no rtw88_8723ds.ko to compare vermagic against - run ./mainline/build.sh"
	fi

	assert_eq "the module calls itself rtl8723ds" "rtl8723ds" \
		"$(modinfo -F name "${ko}" 2>/dev/null)"
	assert_eq "it is GPL, like the tree it came from" "GPL" \
		"$(modinfo -F license "${ko}" 2>/dev/null)"

	aliases="$(modinfo -F alias "${ko}" 2>/dev/null)"
	assert_contains "it claims the Libra 2's SDIO radio (024C:D723)" "${aliases}" \
		"sdio:c*v024CdD723*"

	# An ARM module, not whatever the build host is.
	if command -v file >/dev/null 2>&1; then
		assert_contains "it is an ARM ELF object" "$(file -b "${ko}")" "ARM"
	fi

	# Real code, not an empty shell. The round 2a blob was about this size.
	size="$(stat -c%s "${ko}" 2>/dev/null || echo 0)"
	if [ "${size}" -gt 500000 ] && [ "${size}" -lt 4000000 ]; then
		pass "the module is ${size} bytes, in the range a full 8723DS driver occupies"
	else
		fail "the module is ${size} bytes, which is not a full 8723DS driver"
	fi

	# It is cfg80211-native. If it ever starts importing mac80211 symbols,
	# something has gone very wrong with the build flags.
	if command -v modprobe >/dev/null 2>&1; then
		syms="$(modprobe --dump-modversions "${ko}" 2>/dev/null)"
		assert_contains "it imports cfg80211 symbols" "${syms}" "cfg80211_"
		assert_contains "it imports sdio symbols" "${syms}" "sdio_"
		assert_not_contains "it imports nothing from mac80211" "${syms}" "ieee80211_rx"
	fi

	if [ -f "${prov}" ]; then
		p="$(cat "${prov}")"
		assert_contains "provenance names the pinned commit" "${p}" "${lk_commit}"
		assert_contains "provenance names the tree" "${p}" "${lk_url}"
		assert_contains "provenance records the vermagic" "${p}" "${vermagic}"
		assert_contains "provenance says it does not replace rtw88" "${p}" \
			"ALONGSIDE rtw88_8723ds"
		assert_contains "provenance says nothing is flashed" "${p}" "NOT FLASHED"
	fi
fi

# --- the patched working copy -------------------------------------------------

heading "the patched working copy carries no strscpy byte-count site"

src=/build/rtl8723ds
if [ ! -d "${src}" ]; then
	missing "no ${src} - run ./mainline/build-rtl8723ds.sh"
else
	left=0
	for f in core/rtw_wlan_util.c hal/hal_com.c hal/hal_com_phycfg.c \
		hal/hal_hci/hal_sdio.c hal/phydm/phydm_debug.c; do
		if [ ! -f "${src}/${f}" ]; then
			fail "the working copy has no ${f}"
			continue
		fi
		n="$(grep -c 'KERNEL_VERSION(7, 2, 0)' "${src}/${f}" || true)"
		left=$((left + ${n:-0}))
	done
	assert_eq "no 7.2 strscpy gate survives in the five patched files" "0" "${left}"

	# And the six correct ones are untouched, so the fix stayed narrow.
	kept="$(grep -c 'strscpy(' "${src}/os_dep/linux/ioctl_cfg80211.c" \
		"${src}/os_dep/linux/ioctl_linux.c" "${src}/os_dep/linux/os_intfs.c" 2>/dev/null |
		awk -F: '{ s += $2 } END { print s + 0 }')"
	assert_eq "the six destination-size strscpy sites are left alone" "6" "${kept}"
fi

# --- the image ----------------------------------------------------------------

heading "the p1 image, if one has been built"

img="${OUT}/p1-mainline.ext4"
if [ ! -f "${img}" ]; then
	missing "no ${img} - run ./mainline/mkp1.sh"
elif ! command -v debugfs >/dev/null 2>&1; then
	skip "no debugfs here to inspect the image contents"
else
	# debugfs exits 0 even when it prints "File not found" (42-p1-image.sh
	# records the measurement), so the positive signal is what is demanded.
	# Captured rather than piped into `grep -q`: under pipefail that
	# pipeline can report 141 with debugfs still writing, and a 141 here
	# reads as "not in the image" (tests/lib.sh, DEVIATIONS 208/210).
	img_has() {
		case "$(debugfs -R "stat $1" "${img}" 2>/dev/null)" in
		*"Inode:"*) return 0 ;;
		*) return 1 ;;
		esac
	}
	release="$(debugfs -R "ls -p /lib/modules" "${img}" 2>/dev/null |
		awk -F/ '$6 != "" && $6 != "." && $6 != ".." { print $6; exit }')"
	if [ -z "${release}" ]; then
		fail "the image has no /lib/modules/<release>"
	elif [ ! -f "${ko}" ]; then
		missing "the image predates a built rtl8723ds - rebuild once it exists"
	else
		if img_has "/lib/modules/${release}/extra/rtl8723ds.ko"; then
			pass "image contains /lib/modules/${release}/extra/rtl8723ds.ko"
		else
			fail "image does not contain extra/rtl8723ds.ko - rebuild with ./mainline/mkp1.sh"
		fi
		dep="$(debugfs -R "cat /lib/modules/${release}/modules.dep" "${img}" 2>/dev/null)"
		assert_contains "modules.dep indexes rtl8723ds" "${dep}" "extra/rtl8723ds.ko"
		assert_contains "and still indexes rtw88_8723ds" "${dep}" "rtw88_8723ds.ko"
		prv="$(debugfs -R "cat /etc/libra2-linux/modules-provenance" "${img}" 2>/dev/null)"
		assert_contains "the on-image provenance says both drivers are there" \
			"${prv}" "Radio drivers: BOTH"
	fi
fi

finish

#!/usr/bin/env bash
#
# Round 7i: fastfetch, its logo, its config, and the file that says what this
# system is called.
#
# Nothing here runs the ARM binary - that is tools/fastfetch-capture.sh's job,
# which needs qemu and a built rootfs. What is checked here is everything that
# can be checked from the tree and from whatever build products are lying
# about:
#
#   the package     pinned, patched, every optional back end off, static
#   the logo        the right size, drawable by the terminal, and still the
#                   mark it was generated from
#   the config      parses, says what round 7i said it would say, and cannot
#                   quietly stop saying it
#   os-release      the script that writes it, driven for real against a
#                   throwaway root, including everything it should refuse
#
# The product name is never written here. It lives in one file
# (tests/36-splash.sh enforces that) and this file reads it from there, so a
# rename does not leave a test asserting the old one.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

PKG="${REPO}/br2-external/package/fastfetch"
OVERLAY="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay"
CONFIG="${OVERLAY}/etc/fastfetch/config.jsonc"
LOGO="${OVERLAY}/etc/fastfetch/logo.txt"
NAME_FILE="${OVERLAY}/usr/share/libra2-linux/os-name"
DEFCONFIG="${REPO}/br2-external/configs/kobo_libra2_defconfig"
GEN="${REPO}/tools/gen-fastfetch-logo.py"
WRITE_OS_RELEASE="${REPO}/scripts/in-container/write-os-release.sh"
WORK=/tmp/libra2-fastfetch-test

# The block round 7i asks for. Thirty columns leaves the module list 36 of the
# terminal's 68 once the two-column gap is paid for; sixteen rows is one less
# than the terminal has since round 7h took a row for the key strip.
LOGO_COLS=30
LOGO_ROWS=16

rm -rf "${WORK}"
mkdir -p "${WORK}"

# ---------------------------------------------------------------------------
heading "the package: pinned, patched, and nothing optional"

assert_file "br2-external/package/fastfetch/Config.in exists" "${PKG}/Config.in"
assert_file "and the .mk" "${PKG}/fastfetch.mk"
assert_file "and the hash file" "${PKG}/fastfetch.hash"

mk="$(cat "${PKG}/fastfetch.mk" 2>/dev/null || true)"
hashes="$(cat "${PKG}/fastfetch.hash" 2>/dev/null || true)"

version="$(printf '%s\n' "${mk}" | sed -n 's/^FASTFETCH_VERSION = \(.*\)$/\1/p' | head -1)"
if [ -n "${version}" ]; then
	pass "the .mk pins a version (${version})"
else
	fail "the .mk pins no FASTFETCH_VERSION, so the build would track upstream"
fi

# A version with no hash beside it is a download nobody checked.
if [ -n "${version}" ]; then
	assert_contains "the hash file covers that version's tarball" \
		"${hashes}" "fastfetch-${version}.tar.gz"
fi
sha_line="$(printf '%s\n' "${hashes}" | sed -n 's/^sha256  \([0-9a-f]\{64\}\)  fastfetch-.*$/\1/p' | head -1)"
if [ -n "${sha_line}" ]; then
	pass "and pins it by a full sha256"
else
	fail "the tarball has no sha256 line in fastfetch.hash"
fi
assert_contains "the licence file is pinned too" "${hashes}" "  LICENSE"
assert_contains "the licence is named" "${mk}" "FASTFETCH_LICENSE = MIT"

# The whole point of the option list: the shipped feature set is a property of
# this file, not of what happened to be installed in the container. Round 7i's
# brief names X11, Wayland, OpenCL, Vulkan, DBus and the image back ends; the
# rest are here because they are equally optional and equally absent.
for opt in ENABLE_VULKAN ENABLE_WAYLAND ENABLE_XCB_RANDR ENABLE_XRANDR \
	ENABLE_DRM ENABLE_GIO ENABLE_DCONF ENABLE_DBUS ENABLE_SQLITE3 \
	ENABLE_RPM ENABLE_IMAGEMAGICK7 ENABLE_IMAGEMAGICK6 ENABLE_CHAFA \
	ENABLE_EGL ENABLE_GLX ENABLE_OPENCL ENABLE_FREETYPE ENABLE_PULSE \
	ENABLE_DDCUTIL ENABLE_ELF ENABLE_ZLIB ENABLE_LUA ENABLE_QUICKJS \
	ENABLE_LIBZFS; do
	assert_contains "${opt} is off" "${mk}" "-D${opt}=OFF"
done
assert_contains "the link type is static, not dlopen" "${mk}" "-DBINARY_LINK_TYPE=static"
assert_contains "and the build is told it is musl" "${mk}" "-DIS_MUSL=ON"
assert_contains "the install hook checks the binary really is static" \
	"${mk}" "FASTFETCH_INSTALL_STATIC_CHECK"

patches="$(find "${PKG}" -maxdepth 1 -name '[0-9][0-9][0-9][0-9]-*.patch' 2>/dev/null | sort)"
if [ -n "${patches}" ]; then
	pass "the package carries its patch(es): $(basename "${patches}")"
else
	fail "no patch in ${PKG} - it does not build against 4.1 kernel headers without one"
fi
for p in ${patches}; do
	body="$(cat "${p}")"
	assert_contains "$(basename "${p}") says why it exists" "${body}" "Subject:"
	# The one thing the patch must NOT do: turn off the sysfs display reader,
	# which is where the panel's mode comes from.
	assert_not_contains "$(basename "${p}") leaves drmParseSysfs alone" \
		"${body}" "-static const char* drmParseSysfs"
done

heading "the package is switched on, and reachable from the menu"

defconfig="$(cat "${DEFCONFIG}" 2>/dev/null || true)"
assert_contains "the defconfig selects it" "${defconfig}" "BR2_PACKAGE_FASTFETCH=y"
ext_config="$(cat "${REPO}/br2-external/Config.in" 2>/dev/null || true)"
assert_contains "br2-external/Config.in sources the package" \
	"${ext_config}" "package/fastfetch/Config.in"

# ---------------------------------------------------------------------------
heading "the logo: the size the terminal has room for"

assert_file "the logo is in the overlay" "${LOGO}"
if [ -f "${LOGO}" ]; then
	rows="$(wc -l <"${LOGO}" | tr -d ' ')"
	assert_eq "it is ${LOGO_ROWS} rows" "${LOGO_ROWS}" "${rows}"

	widths="$(awk '{ print length($0) }' "${LOGO}" | sort -u | tr '\n' ' ')"
	assert_eq "every row is exactly ${LOGO_COLS} columns" "${LOGO_COLS} " "${widths}"

	# A character the terminal cannot draw is a hole in the picture. The
	# atlas is printable ASCII plus Latin-1 (build.rs), and the ramp is
	# ASCII because the face has no shade or block glyphs at all - so
	# anything outside 0x20..0x7e here is a bug, not a style.
	strange="$(LC_ALL=C tr -d ' -~\n' <"${LOGO}" | wc -c | tr -d ' ')"
	assert_eq "every character is printable ASCII, which the atlas covers" \
		"0" "${strange}"

	# Ink, not an empty box: a generator that silently produced spaces would
	# pass every assertion above.
	ink="$(LC_ALL=C tr -d ' \n' <"${LOGO}" | wc -c | tr -d ' ')"
	if [ "${ink}" -gt 100 ]; then
		pass "and there is a mark in it (${ink} inked cells)"
	else
		fail "only ${ink} inked cells - that is not a mark"
	fi
fi

heading "the logo still follows the mark it was generated from"

assert_file "the generator is beside gen-splash.py" "${GEN}"
if ! command -v python3 >/dev/null 2>&1; then
	skip "no python3 here, so the generator cannot be re-run"
elif [ -f "${GEN}" ] && [ -f "${LOGO}" ]; then
	if python3 "${GEN}" --repo "${REPO}" --out "${WORK}/logo.txt" >"${WORK}/gen.log" 2>&1; then
		pass "the generator runs"
		if cmp -s "${LOGO}" "${WORK}/logo.txt"; then
			pass "and the shipped logo regenerates byte for byte"
		else
			fail "the shipped logo has drifted from the mark - re-run tools/gen-fastfetch-logo.py --write"
		fi
	else
		fail "the generator failed"
		sed 's/^/          /' "${WORK}/gen.log"
	fi

	# The face check is the finding the ASCII ramp rests on, so it is taken
	# again here rather than believed: if a future face DID carry the shade
	# blocks, this line is where somebody would find out.
	if faces="$(python3 "${GEN}" --repo "${REPO}" --check-face 2>&1)"; then
		pass "the generator can read the terminal's face"
		assert_contains "and reports on the shade blocks it cannot use" \
			"${faces}" "U+2591"
		assert_contains "the ramp is measured, lightest first" "${faces}" "' ' inks 0.0000"
	else
		fail "--check-face failed: $(printf '%s' "${faces}" | head -c 200)"
	fi
fi

heading "the logo fits the terminal the launcher actually has"

# Read, not written down: round 7h moved the row count from 21 to 17 and
# anything that hardcodes a number here would be measuring the old screen.
if grid="$(python3 "${REPO}/tools/term-geometry.py" --repo "${REPO}" 2>&1)"; then
	pass "the terminal's grid can be read from the launcher's source (${grid})"
	term_cols="${grid% *}"
	term_rows="${grid#* }"
	if [ "${LOGO_COLS}" -lt "${term_cols}" ] 2>/dev/null; then
		pass "the logo's ${LOGO_COLS} columns leave $((term_cols - LOGO_COLS)) for the module list"
	else
		fail "the logo is ${LOGO_COLS} columns wide and the terminal has ${term_cols}"
	fi
	if [ "${LOGO_ROWS}" -le "${term_rows}" ] 2>/dev/null; then
		pass "and its ${LOGO_ROWS} rows fit the terminal's ${term_rows}"
	else
		fail "the logo is ${LOGO_ROWS} rows tall and the terminal has ${term_rows}"
	fi
else
	fail "tools/term-geometry.py could not read the grid: $(printf '%s' "${grid}" | head -c 200)"
fi

# ---------------------------------------------------------------------------
heading "the config: it parses, and it says what it was asked to say"

assert_file "the config is in the overlay" "${CONFIG}"
if [ -f "${CONFIG}" ] && command -v python3 >/dev/null 2>&1; then
	# jsonc: line comments, and nothing else json cannot read. Parsed the
	# same way fastfetch's yyjson reads it (comments allowed, trailing
	# commas allowed), so a config that fails here would fail on the device.
	python3 - "${CONFIG}" "${WORK}/modules.txt" "${WORK}/stripped.json" <<'PY'
import json
import re
import sys

with open(sys.argv[1], "r", encoding="utf-8") as f:
    text = f.read()

# Comments only ever start a line in this file, which is asserted below, so
# stripping whole comment lines is the whole of the jsonc this has to speak.
stripped = re.sub(r"^\s*//.*$", "", text, flags=re.M)
doc = json.loads(stripped)
with open(sys.argv[3], "w", encoding="utf-8") as f:
    f.write(json.dumps(doc, indent=1))
with open(sys.argv[2], "w", encoding="utf-8") as f:
    for module in doc["modules"]:
        f.write("%s\t%s\n" % (module["type"], module.get("key", "")))
PY
	if [ -s "${WORK}/modules.txt" ]; then
		modules="$(cat "${WORK}/modules.txt")"
		pass "it parses as JSON once the comment lines are stripped"
	else
		fail "the config does not parse as JSON once the comment lines are stripped"
		modules=""
	fi

	body="$(cat "${CONFIG}")"

	# A comment that starts mid-line would be json the parser above cannot
	# read and yyjson can, which would make this test lie in the safe
	# direction. Keeping them at the start of a line keeps the two agreeing.
	inline="$(grep -n '[^ ] //' "${CONFIG}" | grep -v 'https\?://' || true)"
	if [ -z "${inline}" ]; then
		pass "every comment is on its own line"
	else
		fail "a comment starts mid-line, which this test's parser cannot read:"
		printf '          %s\n' "${inline}"
	fi

	# The module list round 7i asked for, in order.
	got="$(printf '%s\n' "${modules}" | cut -f1 | tr '\n' ' ')"
	assert_eq "the module list is the one round 7i asked for" \
		"os host kernel uptime shell display custom command memory disk disk command command " \
		"${got}"

	keys="$(printf '%s\n' "${modules}" | cut -f2 | tr '\n' ' ')"
	assert_eq "and their keys" \
		"OS Host Kernel Uptime Shell Display Panel CPU Memory Card Root Battery Build " \
		"${keys}"

	assert_contains "the logo comes from the generated file" "${body}" \
		'"source": "/etc/fastfetch/logo.txt"'
	assert_contains "and is printed raw" "${body}" '"type": "file-raw"'
	assert_contains "colour is off: the panel has none" "${body}" '"pipe": true'
	# The one that keeps "no module reports unknown" honest: a module that
	# cannot answer has to say so rather than vanish.
	assert_contains "a module that fails says so" "${body}" '"showErrors": true'
	assert_not_contains "no colour blocks at the end" "${body}" '"type": "colors"'
	# Against the JSON rather than the file: the comments explain the rule and
	# would trip an assertion made against the whole text.
	settings="$(cat "${WORK}/stripped.json" 2>/dev/null || true)"
	assert_not_contains "and nothing in the settings says unknown" "${settings}" "unknown"

	assert_contains "the display line is turned to portrait" "${body}" \
		'"format": "{height}x{width}, 300 ppi"'
	assert_contains "the panel is named" "${body}" "E Ink Carta 1200"
	assert_contains "the card is one of the two disks" "${body}" \
		'"folders": "/mnt/onboard"'
	assert_contains "and the root is the other" "${body}" '"folders": "/"'
	assert_contains "the battery reads the power supply node" "${body}" \
		"/sys/class/power_supply/"
	assert_contains "the build line reads the release file" "${body}" \
		"/etc/libra2-linux-release"

	# The product name may not be in here: it comes from os-release at run
	# time, and a copy in this file is a copy to go stale.
	name="$(tr -d '\r\n' <"${NAME_FILE}" 2>/dev/null || true)"
	if [ -n "${name}" ]; then
		assert_not_contains "the config does not name the product itself" "${body}" "${name}"
	fi
fi

# ---------------------------------------------------------------------------
heading "os-release: the script that writes it, driven for real"

assert_file "the writer exists" "${WRITE_OS_RELEASE}"
if [ -x "${WRITE_OS_RELEASE}" ]; then
	pass "and is executable"
else
	fail "it is not executable, so the p1 build cannot run it"
fi

if [ -x "${WRITE_OS_RELEASE}" ] && [ -f "${NAME_FILE}" ]; then
	name="$(tr -d '\r\n' <"${NAME_FILE}")"
	root="${WORK}/root"
	mkdir -p "${root}/usr/lib" "${root}/etc"

	if "${WRITE_OS_RELEASE}" "${root}" "${NAME_FILE}" 9.9.9 156 >"${WORK}/w.log" 2>&1; then
		pass "it writes an os-release with a build number"
	else
		fail "it failed: $(head -c 200 "${WORK}/w.log")"
	fi

	rel="$(cat "${root}/usr/lib/os-release" 2>/dev/null || true)"
	assert_contains "NAME is the product's" "${rel}" "NAME=\"${name}\""
	assert_contains "ID is the lower case of it" "${rel}" \
		"ID=$(printf '%s' "${name}" | tr '[:upper:]' '[:lower:]')"
	assert_contains "VERSION carries the version and the build" "${rel}" \
		'VERSION="9.9.9 (build 156)"'
	assert_contains "VERSION_ID is the bare version" "${rel}" 'VERSION_ID="9.9.9"'
	assert_contains "BUILD_ID is the build number" "${rel}" 'BUILD_ID="156"'
	assert_contains "PRETTY_NAME is what a terminal shows" "${rel}" \
		"PRETTY_NAME=\"${name} 9.9.9 (build 156)\""
	assert_contains "HOME_URL is the project's" "${rel}" 'HOME_URL="https://einkhub.com"'
	assert_not_contains "and nothing says Buildroot any more" "${rel}" "Buildroot"

	if [ -L "${root}/etc/os-release" ]; then
		pass "/etc/os-release is a symlink into /usr/lib, where every reader looks"
	else
		fail "/etc/os-release is not a symlink"
	fi

	# Without a build number - the Buildroot side, where there is not one yet.
	rm -rf "${root}"
	mkdir -p "${root}/usr/lib" "${root}/etc"
	if "${WRITE_OS_RELEASE}" "${root}" "${NAME_FILE}" 9.9.9 >/dev/null 2>&1; then
		pass "it also writes one without a build number"
	else
		fail "it refused to write without a build number, and Buildroot has none"
	fi
	rel="$(cat "${root}/usr/lib/os-release" 2>/dev/null || true)"
	assert_contains "which says the version alone" "${rel}" 'PRETTY_NAME="'"${name}"' 9.9.9"'
	assert_not_contains "and carries no BUILD_ID at all" "${rel}" "BUILD_ID"

	heading "os-release: everything it has to refuse"

	assert_refuses "no arguments" "${WRITE_OS_RELEASE}"
	assert_refuses "a root that does not exist" \
		"${WRITE_OS_RELEASE}" "${WORK}/nowhere" "${NAME_FILE}" 9.9.9
	assert_refuses "a name file that does not exist" \
		"${WRITE_OS_RELEASE}" "${root}" "${WORK}/nowhere" 9.9.9
	assert_refuses "an empty version" \
		"${WRITE_OS_RELEASE}" "${root}" "${NAME_FILE}" ""

	printf '\n' >"${WORK}/empty-name"
	assert_refuses "an empty name file" \
		"${WRITE_OS_RELEASE}" "${root}" "${WORK}/empty-name" 9.9.9

	# The one that would run as code in every shell that sources the file.
	# shellcheck disable=SC2016  # not expanding it is the whole point
	printf 'Ink$(reboot)\n' >"${WORK}/evil-name"
	assert_refuses "a name that would run as code when the file is sourced" \
		"${WRITE_OS_RELEASE}" "${root}" "${WORK}/evil-name" 9.9.9

	assert_refuses "a build number that is not a number" \
		"${WRITE_OS_RELEASE}" "${root}" "${NAME_FILE}" 9.9.9 "seventeen"
fi

# ---------------------------------------------------------------------------
heading "the built rootfs, when there is one"

tar_in="${OUT}/rootfs.tar"
if [ ! -f "${tar_in}" ]; then
	skip "out/rootfs.tar is not on this machine (./build.sh rootfs builds it)"
else
	listing="$(tar --list --file "${tar_in}" 2>/dev/null)"
	assert_contains "the rootfs carries the binary" "${listing}" "./usr/bin/fastfetch"
	assert_contains "and the config" "${listing}" "./etc/fastfetch/config.jsonc"
	assert_contains "and the logo" "${listing}" "./etc/fastfetch/logo.txt"

	# The 204 KB of preset configs and the three shells' completions that
	# upstream's install target would otherwise leave in a 256 MiB image.
	assert_not_contains "and none of upstream's preset configs" \
		"${listing}" "./usr/share/fastfetch/presets"
	assert_not_contains "nor the bash completion" \
		"${listing}" "./usr/share/bash-completion/completions/fastfetch"

	mkdir -p "${WORK}/tar"
	if tar --extract --file "${tar_in}" --directory "${WORK}/tar" \
		./usr/bin/fastfetch ./usr/lib/os-release ./etc/fastfetch/config.jsonc \
		./etc/fastfetch/logo.txt 2>/dev/null; then
		bin="${WORK}/tar/usr/bin/fastfetch"
		size="$(stat -c%s "${bin}" 2>/dev/null || echo 0)"
		if [ "${size}" -gt 0 ]; then
			pass "the binary is ${size} bytes"
		else
			fail "the binary is empty"
		fi

		# Static or it cannot run: this rootfs has no dynamic loader at all.
		if command -v readelf >/dev/null 2>&1; then
			dyn="$(readelf -d "${bin}" 2>/dev/null | grep -c NEEDED || true)"
			assert_eq "it needs no shared library" "0" "${dyn}"
			hdr="$(readelf -h "${bin}" 2>/dev/null)"
			assert_contains "and it is an ARM binary" "${hdr}" "ARM"
		else
			skip "no readelf here to check the linkage"
		fi

		# The config and logo in the tar are the overlay's, not an older copy.
		if cmp -s "${CONFIG}" "${WORK}/tar/etc/fastfetch/config.jsonc"; then
			pass "the config in the image is the tree's"
		else
			fail "the config in the image has drifted from the overlay - rebuild the rootfs"
		fi
		if cmp -s "${LOGO}" "${WORK}/tar/etc/fastfetch/logo.txt"; then
			pass "and so is the logo"
		else
			fail "the logo in the image has drifted from the overlay - rebuild the rootfs"
		fi

		# Buildroot's own os-release says NAME=Buildroot; the post-build hook
		# replaces it, so the round-1 image is not mislabelled either.
		rel="$(cat "${WORK}/tar/usr/lib/os-release" 2>/dev/null || true)"
		name="$(tr -d '\r\n' <"${NAME_FILE}" 2>/dev/null || true)"
		if [ -n "${name}" ]; then
			assert_contains "the rootfs os-release carries the product name" \
				"${rel}" "NAME=\"${name}\""
		fi
		assert_not_contains "and no longer says Buildroot" "${rel}" "NAME=Buildroot"
	else
		fail "could not extract the fastfetch files from out/rootfs.tar"
	fi
fi

# ---------------------------------------------------------------------------
heading "the capture harness"

CAPTURE="${REPO}/scripts/in-container/capture-fastfetch.sh"
WRAPPER="${REPO}/tools/fastfetch-capture.sh"
assert_file "the in-container capture exists" "${CAPTURE}"
assert_file "and the host wrapper" "${WRAPPER}"
cap="$(cat "${CAPTURE}" 2>/dev/null || true)"
assert_contains "it measures against the launcher's own grid" "${cap}" "term-geometry.py"
assert_contains "it runs the binary under qemu" "${cap}" "qemu-arm-static"
assert_contains "and it fails when a line is too wide" "${cap}" "OVER %d COLUMNS"
wrap="$(cat "${WRAPPER}" 2>/dev/null || true)"
assert_contains "the wrapper only ever reads from the device" "${wrap}" "base64"
assert_not_contains "and never writes to it" "${wrap}" "scp "

docker="$(cat "${REPO}/docker/Dockerfile" 2>/dev/null || true)"
assert_contains "the build image carries qemu-user-static" "${docker}" "qemu-user-static"

finish

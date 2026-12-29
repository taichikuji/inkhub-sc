#!/usr/bin/env bash
#
# Round 8d: the libra2-orientd classifier, on the build host.
#
# This is where most of the auto-rotate test value is. The daemon's interesting
# half - the mount matrix, the dead band, the hysteresis, the hold, and the
# byte layout of the events KOReader reads - has no I/O in it, so all of it
# runs here against gravity vectors and a /sys/bus/iio tree built in a
# temporary directory. No device, no accelerometer, no /dev/uinput.
#
# The number this file cannot check is the MOUNTING: whether the matrix in the
# device tree matches how the chip is actually soldered to this board. That is
# a six-position probe on glass with "libra2-orientd --probe"
# (docs/orientation-survey.md section 5.2) and it is the round's acceptance.
# What is checked here is that, given that matrix, the chip's own definition of
# each of the six positions comes out as the launcher's word for it.
#
# 61 rather than a number in the forties beside powerd's 46 and 48: the only
# free slot down there is 41, and a pair wants two. A test number is a name.
#
# The C test prints one "ok NAME" or "not ok NAME" per assertion; this turns
# each into a line of the suite's own so a failure names itself.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

WORK=/tmp/libra2-orientd-test
PKG="${REPO}/br2-external/package/libra2-orientd"

heading "what is tested here is what goes in the image"

# The whole argument of this file rests on the host build being the same source
# as the ARM one. If build.sh ever pointed somewhere else, every assertion
# below would be about a copy.
build_sh="$(cat "${REPO}/tests/orientd/build.sh")"
# Matching literal script text, so the single quotes are the point.
# shellcheck disable=SC2016
assert_contains "the host build compiles the package's own source" "${build_sh}" \
	'src="${repo}/br2-external/package/libra2-orientd/src"'
for f in orientd_core.c orientd_sysfs.c; do
	assert_contains "and specifically ${f}" "${build_sh}" "\${src}/${f}"
done

heading "the core compiles clean"

buildlog="$(mktemp)"
if bin="$(bash "${REPO}/tests/orientd/build.sh" "${REPO}" "${WORK}" 2>"${buildlog}")"; then
	pass "orientd_core.c and orientd_sysfs.c build with -Wall -Wextra -Werror"
	if [ -s "${buildlog}" ]; then
		fail "the build printed something, and -Werror means it should not have"
		sed 's/^/          /' "${buildlog}"
	else
		pass "and printed nothing at all"
	fi
else
	fail "the orientd core would not compile"
	sed 's/^/          /' "${buildlog}"
	rm -f "${buildlog}"
	finish
	exit
fi
rm -f "${buildlog}"

heading "the unit tests"

out="$("${bin}" 2>&1)"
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

# A binary that died halfway through would otherwise look like a short but
# clean run.
summary="$(grep -oE '^# [0-9]+ assertions' <<<"${out}" | head -1)"
claimed="$(sed -E 's/^# ([0-9]+) assertions/\1/' <<<"${summary:-# 0 assertions}")"
assert_eq "every assertion the binary claims to have run was reported" \
	"${claimed}" "${seen}"

if [ "${status}" -ne 0 ] && [ "${not_ok}" -eq 0 ]; then
	fail "the unit test binary exited ${status} without failing an assertion, so it died partway"
elif [ "${status}" -eq 0 ]; then
	pass "the unit test binary exited 0"
fi

heading "the daemon's own source says what it assumes"

core_h="$(cat "${PKG}/src/orientd_core.h")"
core_c="$(cat "${PKG}/src/orientd_core.c")"

# The 16-byte input_event is the one assumption here that hardware can
# contradict, so it is measured, stated, and never taken from a header: the
# host that runs these tests has a 24-byte one, and an event packed to the
# host's layout would be silently unreadable on the device.
assert_contains "the wire size is a named constant" "${core_h}" \
	"#define OD_EVENT_WIRE_SIZE 16"
assert_contains "and it says it was measured" "${core_h}" "MEASURED"
if grep -qE '^[[:space:]]*#[[:space:]]*include[[:space:]]*<linux/(input|uinput)' \
	"${PKG}/src/orientd_core.h" "${PKG}/src/orientd_core.c"; then
	fail "the core includes a kernel input header, so the host tests would be testing a 24-byte struct"
else
	pass "the core never includes a kernel input header"
fi

# The six NTX codes are the whole interface to KOReader. They are the vendor
# kernel's numbers and they are not ours to choose, so they are named here as
# well as in the source.
assert_contains "MSC_RAW 0x18 is portrait with the page keys right" "${core_h}" \
	"#define OD_MSC_RAW_PORTRAIT_UP 0x18"
assert_contains "0x17 is portrait with them left" "${core_h}" \
	"#define OD_MSC_RAW_PORTRAIT_DOWN 0x17"
assert_contains "0x19 is landscape with them at the bottom" "${core_h}" \
	"#define OD_MSC_RAW_LANDSCAPE_RIGHT 0x19"
assert_contains "0x1a is landscape with them at the top" "${core_h}" \
	"#define OD_MSC_RAW_LANDSCAPE_LEFT 0x1a"
assert_contains "0x1b is face down" "${core_h}" "#define OD_MSC_RAW_BACK 0x1b"
assert_contains "0x1c is face up" "${core_h}" "#define OD_MSC_RAW_FRONT 0x1c"

# The thresholds are stock's, and the source has to say where each came from
# rather than presenting them as choices.
assert_contains "the dead band names the vendor's TILT_ANGLE_LL write" "${core_h}" \
	"TILT_ANGLE_LL = 0x11"
assert_contains "the hysteresis names the chip's own default" "${core_h}" "HYST_SET"

# The core is pure. If any of these ever appear in it, the host tests stop
# proving what they claim to prove.
for forbidden in "open(" "fopen(" "read(" "clock_gettime" "fork(" "system(" "ioctl("; do
	if grep -qF "${forbidden}" <<<"${core_c}"; then
		fail "orientd_core.c calls ${forbidden} - the core is supposed to have no I/O in it"
	else
		pass "orientd_core.c does not call ${forbidden}"
	fi
done

heading "the package is built the way every other one in this tree is"

assert_file "the package has a Config.in" "${PKG}/Config.in"
assert_file "the package has a .mk" "${PKG}/libra2-orientd.mk"
assert_contains "and br2-external/Config.in sources it, or nothing would ever build it" \
	"$(cat "${REPO}/br2-external/Config.in")" "package/libra2-orientd/Config.in"
assert_contains "and the defconfig asks for it" \
	"$(cat "${REPO}/br2-external/configs/kobo_libra2_defconfig")" \
	"BR2_PACKAGE_LIBRA2_ORIENTD=y"

mk="$(cat "${PKG}/libra2-orientd.mk")"
assert_contains "it is built from source in this repository" "${mk}" \
	"LIBRA2_ORIENTD_SITE_METHOD = local"
# The rootfs has no dynamic loader at all, so a dynamically linked daemon would
# not run on the device even though it built.
assert_contains "and linked static, explicitly" "${mk}" "-static"
assert_contains "and installed where the init script looks for it" "${mk}" \
	"usr/sbin/libra2-orientd"

finish

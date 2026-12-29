#!/usr/bin/env bash
#
# Round 8c, the firmware harvest: installer/harvest-bt-firmware.sh, driven
# against the dev unit's own stock p1 backups.
#
# The two Realtek blobs are proprietary, absent from linux-firmware and not
# ours to redistribute, so the device's own copy is the only honest source.
# What this file holds is that taking it works, that an unexamined version is
# REFUSED rather than installed with a warning, and that a refusal leaves
# nothing behind.
#
# backups/ is gitignored, so the runs against a real image skip when it is not
# there. The refusal cases are synthetic and always run: a checkout with no
# backups still proves that an unknown hash is turned away.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

HARVEST="${REPO}/installer/harvest-bt-firmware.sh"
LAYOUT="${REPO}/layout.conf"

# shellcheck source=/dev/null
. "${LAYOUT}"

# The two versions this project has examined, recorded from the dev unit's own
# backups on 2026-09-02. Repeated here rather than read out of the script,
# because a test that reads the value it is checking checks nothing: an edit
# to the list has to fail here and be a deliberate act.
FW_FRESH_SHA=9d0d51c19b39c35542b5d88727cd7e7f3f5de607d545badb29cea7dfd0d7d20c
FW_FRESH_SIZE=58808
FW_RESTORED_SHA=35b04a889d03ca9de9d51425bf4466e9f5577821f0f167d74dbe0c73925746a1
FW_RESTORED_SIZE=54980
CONFIG_SHA=6150ee03b15c79b8297aef225f793226855dbc703af5fb5638b7c5295a8e6a04
CONFIG_SIZE=33

heading "the script is where both callers look for it"

assert_file "installer/harvest-bt-firmware.sh exists" "${HARVEST}"
if [ -x "${HARVEST}" ]; then
	pass "it is executable"
else
	fail "it is not executable (mode $(stat -c%a "${HARVEST}" 2>/dev/null))"
fi

body="$(cat "${HARVEST}" 2>/dev/null)"
assert_contains "the known-good list has the shipped firmware" "${body}" "${FW_FRESH_SHA}"
assert_contains "the known-good list has the factory-restore firmware" "${body}" "${FW_RESTORED_SHA}"
assert_contains "the known-good list has the config blob" "${body}" "${CONFIG_SHA}"

payload="$(cat "${REPO}/scripts/in-container/make-rootfs-image.sh")"
assert_contains "the installer payload carries it" "${payload}" \
	"installer/harvest-bt-firmware.sh"
assert_contains "and carries it executable, because stage 1 runs it" "${payload}" \
	'install -m 0755 /repo/installer/harvest-bt-firmware.sh'

installer="$(cat "${REPO}/installer/flash-rootfs.sh")"
assert_contains "the installer has a harvest step" "${installer}" "harvest_bt_firmware"
assert_contains "it can be skipped" "${installer}" "--no-bt-firmware"
assert_contains "it writes to the card, not to the partition being replaced" \
	"${installer}" "BT_FIRMWARE_SUBDIR"

# Stage 2 runs with PATH pointing at one tmpfs directory because everything
# else is on the partition being overwritten. The harvest has no business
# there, and tests/25 would have to grow an applet list if it were.
stage2="$(sed -n '/^stage2_main() {/,/^}/p' <<<"${installer}")"
assert_not_contains "stage 2 does not run the harvest" "${stage2}" "harvest_bt_firmware"

heading "against a real stock p1, if there is one here"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

# Newest layout first, and only one is needed. Both are whole-p1 filesystem
# images of the dev unit N4182B7077836.
image=""
for cand in "${REPO}"/backups/*/p1-stock.img "${REPO}/backups/libra2-dev-p1-fresh.img.gz"; do
	if [ -f "${cand}" ]; then
		image="${cand}"
		break
	fi
done

if [ -z "${image}" ]; then
	skip "no stock p1 image under ${REPO}/backups (gitignored; the bench has them)"
else
	out="${work}/real"
	if harvest_out="$("${HARVEST}" --layout "${LAYOUT}" --from-image "${image}" --to "${out}" 2>&1)"; then
		pass "the harvest succeeded against $(basename "${image}")"
	else
		fail "the harvest failed against $(basename "${image}"): ${harvest_out}"
	fi

	assert_file "it wrote ${BT_FIRMWARE_FW}" "${out}/${BT_FIRMWARE_FW}"
	assert_file "it wrote ${BT_FIRMWARE_CONFIG}" "${out}/${BT_FIRMWARE_CONFIG}"

	if [ -f "${out}/${BT_FIRMWARE_FW}" ]; then
		got="$(sha256sum "${out}/${BT_FIRMWARE_FW}" | cut -d' ' -f1)"
		case "${got}" in
		"${FW_FRESH_SHA}" | "${FW_RESTORED_SHA}")
			pass "the firmware is one of the two recorded versions (${got})"
			;;
		*)
			fail "the firmware hashed ${got}, which is neither recorded version"
			;;
		esac
		size="$(stat -c%s "${out}/${BT_FIRMWARE_FW}")"
		case "${size}" in
		"${FW_FRESH_SIZE}" | "${FW_RESTORED_SIZE}") pass "and is ${size} bytes" ;;
		*) fail "and is ${size} bytes, which is neither recorded size" ;;
		esac
	fi

	if [ -f "${out}/${BT_FIRMWARE_CONFIG}" ]; then
		got="$(sha256sum "${out}/${BT_FIRMWARE_CONFIG}" | cut -d' ' -f1)"
		assert_eq "the config blob is the recorded one" "${CONFIG_SHA}" "${got}"
		assert_eq "and is ${CONFIG_SIZE} bytes" "${CONFIG_SIZE}" \
			"$(stat -c%s "${out}/${BT_FIRMWARE_CONFIG}")"

		# The config is not a formality: it is the only source of the
		# UART baud rate and the flow-control flag, and hci_h5 setup
		# fails with "no config loaded" without it (btrtl.c:1457-1523).
		# Decoded here rather than taken on trust, byte for byte
		# against btrtl.c:1488-1501.
		hex="$(hex_at "${out}/${BT_FIRMWARE_CONFIG}" 0 8)"
		assert_eq "it starts with Realtek's config magic and length" \
			"55ab23871b000c00" "${hex}"
		# Bytes 8..11 are entry 0x000c's length byte then the little
		# endian device baud rate: 10, then 02 80 92 04 = 0x04928002.
		assert_eq "entry 0x000c is 16 bytes long" "10" \
			"$(hex_at "${out}/${BT_FIRMWARE_CONFIG}" 8 1)"
		assert_eq "the device baud rate word is 1,500,000" "02809204" \
			"$(hex_at "${out}/${BT_FIRMWARE_CONFIG}" 9 4)"
		# data[12] of that entry, bit 2 clear = hardware flow control
		# off. 0x5b has bit 2 clear; the wsyco blob's 0x5f does not.
		assert_eq "hardware flow control is off in this blob" "5b" \
			"$(hex_at "${out}/${BT_FIRMWARE_CONFIG}" 21 1)"
	fi
fi

heading "a directory that looks like a stock rootfs"

root="${work}/root"
mkdir -p "${root}${BT_STOCK_FIRMWARE_DIR}"

if [ -n "${image}" ] && [ -f "${work}/real/${BT_FIRMWARE_FW}" ]; then
	cp "${work}/real/${BT_FIRMWARE_FW}" "${root}${BT_STOCK_FIRMWARE_DIR}/${BT_STOCK_FIRMWARE_FW}"
	cp "${work}/real/${BT_FIRMWARE_CONFIG}" "${root}${BT_STOCK_FIRMWARE_DIR}/${BT_STOCK_FIRMWARE_CONFIG}"

	if "${HARVEST}" --layout "${LAYOUT}" --from-root "${root}" \
		--to "${work}/fromroot" >/dev/null 2>&1; then
		pass "--from-root takes the same pair"
	else
		fail "--from-root refused a pair that --from-image accepted"
	fi
	if cmp -s "${work}/real/${BT_FIRMWARE_FW}" "${work}/fromroot/${BT_FIRMWARE_FW}"; then
		pass "and the bytes are identical either way"
	else
		fail "--from-root and --from-image disagree about the bytes"
	fi
else
	skip "--from-root round trip needs the real pair, which is not here"
fi

heading "an unexamined version is refused, and nothing is installed"

bad="${work}/bad"
mkdir -p "${bad}${BT_STOCK_FIRMWARE_DIR}"
printf 'Realtech not really\n' >"${bad}${BT_STOCK_FIRMWARE_DIR}/${BT_STOCK_FIRMWARE_FW}"
printf '\125\253\043\207' >"${bad}${BT_STOCK_FIRMWARE_DIR}/${BT_STOCK_FIRMWARE_CONFIG}"

out="$("${HARVEST}" --layout "${LAYOUT}" --from-root "${bad}" --to "${work}/refused" 2>&1)"
status=$?
assert_ne "the harvest exits non-zero" "0" "${status}"
assert_contains "and says which hash it did not recognise" "${out}" \
	"not on the known-good list"
if [ -e "${work}/refused" ]; then
	fail "it created ${work}/refused despite refusing"
else
	pass "it wrote nothing"
fi

# The config half gets its own refusal, because it is the half that decides
# whether the controller answers at all. Proven by giving it a firmware blob it
# does know.
if [ -n "${image}" ] && [ -f "${work}/real/${BT_FIRMWARE_FW}" ]; then
	half="${work}/half"
	mkdir -p "${half}${BT_STOCK_FIRMWARE_DIR}"
	cp "${work}/real/${BT_FIRMWARE_FW}" "${half}${BT_STOCK_FIRMWARE_DIR}/${BT_STOCK_FIRMWARE_FW}"
	printf 'nonsense' >"${half}${BT_STOCK_FIRMWARE_DIR}/${BT_STOCK_FIRMWARE_CONFIG}"
	out="$("${HARVEST}" --layout "${LAYOUT}" --from-root "${half}" --to "${work}/halfout" 2>&1)"
	status=$?
	assert_ne "a good firmware with an unknown config is refused too" "0" "${status}"
	assert_contains "and says the config is the problem" "${out}" \
		"${BT_STOCK_FIRMWARE_CONFIG} has sha256"
else
	skip "the config-only refusal needs the real firmware blob"
fi

heading "it refuses what it cannot read, plainly"

assert_refuses "no --to" "${HARVEST}" --layout "${LAYOUT}" --from-root "${root}"
assert_refuses "no source" "${HARVEST}" --layout "${LAYOUT}" --to "${work}/x1"
assert_refuses "both sources at once" "${HARVEST}" --layout "${LAYOUT}" \
	--from-root "${root}" --from-image "${LAYOUT}" --to "${work}/x2"
assert_refuses "a directory with no rtlbt in it" "${HARVEST}" --layout "${LAYOUT}" \
	--from-root "${work}" --to "${work}/x3"
assert_refuses "an image that is not a stock p1" "${HARVEST}" --layout "${LAYOUT}" \
	--from-image "${LAYOUT}" --to "${work}/x4"

out="$("${HARVEST}" --layout "${LAYOUT}" --from-root "${work}" --to "${work}/x5" 2>&1)"
assert_contains "and names the directory it wanted" "${out}" "${BT_STOCK_FIRMWARE_DIR}"

finish

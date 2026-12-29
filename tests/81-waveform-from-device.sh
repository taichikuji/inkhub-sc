#!/usr/bin/env bash
#
# Round 11a: the panel's waveform comes off the device, not out of the image.
#
# What this file is for. p1 no longer carries E Ink's epdc.fw - it is E Ink's,
# it is per panel batch, and shipping it blocked every public release
# (DEVIATIONS 316). /usr/sbin/libra2-waveform reads it out of the raw slot at
# sector 14336 at boot instead, in front of the EPDC module load, and the one
# thing it MUST get right is how long the blob is. The waveform's own header
# says 380369 and the real answer is 2126905, so a guess here writes a
# truncated waveform and a truncated waveform drives glass that cannot be
# replaced.
#
# So the rule is proved rather than asserted: the committed fixture in
# tests/waveform/ is the record sector off the dev unit's own eMMC, and the
# extraction is driven end to end against a synthetic card built from it. The
# refusals are exercised too, because a refusal that has never fired is a
# refusal nobody has read.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

heading "the waveform comes off the device"

helper="${REPO}/mainline/rootfs/usr/sbin/libra2-waveform"
conf="${REPO}/mainline/rootfs/etc/libra2-linux/waveform.conf"
disp="${REPO}/mainline/rootfs/etc/init.d/S20libra2-display"
fixtures="${REPO}/tests/waveform"
record="${fixtures}/dev-unit-slot-record.bin"
wbf_head="${fixtures}/dev-unit-wbf-header.bin"

# The one number this whole file is about, and the one the dev unit's own
# U-Boot puts on the kernel command line as waveform_sz=
# (docs/boot-chain.md section 7).
DEV_UNIT_BYTES=2126905
DEV_UNIT_MD5=ebbff69a1f1f2b665ccfea23b3347572

assert_file "libra2-waveform exists" "${helper}"
assert_file "waveform.conf exists" "${conf}"
assert_file "the dev unit's slot record is committed" "${record}"
assert_file "and the 48 byte waveform header with it" "${wbf_head}"
if [ -x "${helper}" ]; then
	pass "libra2-waveform is executable"
else
	fail "libra2-waveform is not executable - a helper without its execute bit is a display that never comes up"
fi

if [ ! -f "${helper}" ] || [ ! -f "${conf}" ] || [ ! -f "${record}" ]; then
	finish
	exit
fi

tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

# --- the fixtures are the bytes this file claims they are --------------------

heading "the fixture, byte for byte"

assert_eq "the record sector is one sector" \
	"512" "$(wc -c <"${record}" | tr -d ' ')"
assert_eq "the waveform header fixture is sizeof(struct waveform_data_header)" \
	"48" "$(wc -c <"${wbf_head}" | tr -d ' ')"
assert_eq "NTX magic ff f5 af ff at offset 496" \
	"fff5afff" "$(hex_at "${record}" 496 4)"
assert_eq "the swap pattern at offset 500" \
	"78563412" "$(hex_at "${record}" 500 4)"
assert_eq "and everything before the record is zero" \
	"0" "$(hex_at "${record}" 0 496 | tr -d '0' | wc -c | tr -d ' ')"

# --- THE RULE ----------------------------------------------------------------
#
# The length is a whole little endian u32 in the NTX bin record that sits in
# the last 16 bytes of the sector BEFORE the slot, at offset 0x1F8 of that
# sector, magic+8. It is _load_ntx_bin_header (ntx_comm.c:578-598), called from
# NtxHiddenMem_load_ntxbin at :806, stored as the slot's dwMemSize at :848 and
# printed as waveform_sz= at :686-690. Not a 3 byte field, not masked, and not
# in the waveform at all.

heading "the length rule, against the dev unit's own header bytes"

assert_eq "the record's size word at 0x1F8 decodes to ${DEV_UNIT_BYTES}" \
	"${DEV_UNIT_BYTES}" "$(le32_at "${record}" 504)"

# And the field that is NOT the length, pinned so nobody reaches for it again.
# The waveform's own header carries a filesize at offset 4 and it disagrees
# with the blob by more than five to one.
wbf_filesize="$(le32_at "${wbf_head}" 4)"
assert_eq "the waveform header's own filesize field reads 380369" \
	"380369" "${wbf_filesize}"
assert_ne "which is not the length, and that is the point" \
	"${DEV_UNIT_BYTES}" "${wbf_filesize}"

# The two counts the driver reads out of that header, so the floor the helper
# checks against is a real number and not a guess: trt_entries = trc + 1
# (mxc_epdc_fb.c:4311) and wv_data_offs = sizeof(wdh) + trt_entries + 1
# (:4324-4326), which on this blob is 48 + 14 + 1 = 63.
trc=$((0x$(hex_at "${wbf_head}" 38 1)))
assert_eq "the header's trc byte reads 13, so 14 temperature ranges" "13" "${trc}"
assert_eq "so the driver would start the waveform data at byte 63" \
	"63" "$((48 + trc + 1 + 1))"

# --- the conf carries the same numbers ---------------------------------------

heading "waveform.conf agrees with the fixture"

# shellcheck source=/dev/null
. "${conf}"
assert_eq "the slot is sector 14336" "14336" "${WAVEFORM_SECTOR:-}"
assert_eq "the slot is 10 MiB" "20480" "${WAVEFORM_SLOT_SECTORS:-}"
assert_eq "the magic is the NTX one" "fff5afff" "${WAVEFORM_HEADER_MAGIC:-}"
assert_eq "the size word is at 0x1F8" "504" "${WAVEFORM_HEADER_SIZE_OFFSET:-}"
assert_eq "the header struct is 48 bytes" "48" "${WAVEFORM_HEADER_BYTES:-}"
assert_eq "trc is at offset 38" "38" "${WAVEFORM_TRC_OFFSET:-}"
assert_eq "the driver's path is where the file lands" \
	"/lib/firmware/imx/epdc/epdc.fw" "${WAVEFORM_DEST:-}"
assert_eq "the recorded dev-unit length is the fixture's" \
	"${DEV_UNIT_BYTES}" "${WAVEFORM_BYTES_DEV_UNIT:-}"
assert_eq "and the recorded dev-unit md5 is item 100's" \
	"${DEV_UNIT_MD5}" "${WAVEFORM_MD5_DEV_UNIT:-}"

# --- a synthetic card built from the committed record ------------------------
#
# Sectors 0 to 14334 zero, sector 14335 the committed record, and from 14336 a
# blob whose first 48 bytes are the committed waveform header and whose tail is
# filler. The filler is not zero on purpose: a zero tail would pass the helper's
# "the head is all zero" refusal by accident and prove nothing about the length.

heading "extraction, end to end, from those bytes"

card="${tmp}/card.img"
blob="${tmp}/blob.bin"
dest="${tmp}/epdc.fw"

cp "${wbf_head}" "${blob}"
dd if=/dev/zero bs=$((DEV_UNIT_BYTES - 48)) count=1 2>/dev/null |
	tr '\000' 'a' >>"${blob}"
assert_eq "the synthetic blob is ${DEV_UNIT_BYTES} bytes" \
	"${DEV_UNIT_BYTES}" "$(wc -c <"${blob}" | tr -d ' ')"
blob_md5="$(md5sum "${blob}" | cut -d' ' -f1)"

dd if=/dev/zero of="${card}" bs=512 count=14335 2>/dev/null
{
	cat "${record}"
	cat "${blob}"
	# The slot's last sector is partial, so round the card out: a real eMMC
	# has no short sectors and the helper must not depend on one.
	dd if=/dev/zero bs=512 count=1 2>/dev/null
} >>"${card}"

# run_helper DEST - drive the helper against the synthetic card. Status and
# output are taken separately: the helper's contract is the pair of them, and
# flattening both into one pipeline would lose the status.
helper_status=0
helper_log=""
run_helper() {
	"${helper}" --conf "${conf}" --file "${card}" --dest "$1" 2>"${tmp}/log"
	helper_status=$?
	helper_log="$(cat "${tmp}/log")"
	return 0
}

run_helper "${dest}"
assert_eq "the extraction succeeds" "0" "${helper_status}"
assert_contains "and says the size word it read" "${helper_log}" \
	"size word 39742000 LE = ${DEV_UNIT_BYTES} bytes"
assert_contains "and says where it read from" "${helper_log}" \
	"at the device's own offsets"
assert_eq "the file it wrote is exactly ${DEV_UNIT_BYTES} bytes" \
	"${DEV_UNIT_BYTES}" "$(wc -c <"${dest}" 2>/dev/null | tr -d ' ')"
assert_eq "and it is the slot's bytes, not one more and not one less" \
	"${blob_md5}" "$(md5sum "${dest}" 2>/dev/null | cut -d' ' -f1)"
assert_contains "and it logged the length and the md5" "${helper_log}" \
	"${DEV_UNIT_BYTES} bytes, md5 ${blob_md5}"
if [ -z "$(find "${tmp}" -name 'epdc.fw.new.*' 2>/dev/null)" ]; then
	pass "no temporary file left behind"
else
	fail "a .new temporary survived the run: a power cut here leaves litter"
fi

# --- the no-churn path -------------------------------------------------------
#
# A device that has already been through this must not rewrite 2 MiB of flash
# on every boot. The inode is the evidence: the write path renames a new file
# into place, so an unchanged inode means nothing was written.

heading "the second boot writes nothing"

# The inode number, and ls is the only tool in this container that prints it
# for one named file. The name is ours and has no spaces in it, so SC2012's
# concern does not arise here.
# shellcheck disable=SC2012
inode_before="$(ls -i "${dest}" | awk '{print $1}')"
run_helper "${dest}"
assert_eq "the second run succeeds too" "0" "${helper_status}"
assert_contains "and says the file already holds this panel's waveform" \
	"${helper_log}" "already holds this panel's waveform"
assert_contains "and says nothing was written" "${helper_log}" "Nothing written."
# shellcheck disable=SC2012  # same reason as above
inode_after="$(ls -i "${dest}" | awk '{print $1}')"
assert_eq "the file was not replaced (same inode)" \
	"${inode_before}" "${inode_after}"

# A file of the right length with the wrong bytes IS replaced: a length match
# on its own is not evidence, and an image updated over the air brings its own
# stale copy (round 9c replaces p1 wholesale).
dd if=/dev/zero bs="${DEV_UNIT_BYTES}" count=1 2>/dev/null |
	tr '\000' 'b' >"${dest}"
run_helper "${dest}"
assert_eq "a same-length wrong file is replaced" "0" "${helper_status}"
assert_contains "and the reason is named" "${helper_log}" "reads md5"
assert_eq "with the slot's bytes" \
	"${blob_md5}" "$(md5sum "${dest}" | cut -d' ' -f1)"

# --- the refusals ------------------------------------------------------------
#
# Every one of these must leave the destination untouched. A helper that
# refuses and writes anyway is worse than one that never refuses.

heading "what it refuses, and what it leaves behind when it does"

refusal_dest="${tmp}/never-written.fw"

check_refusal() {
	# check_refusal NAME CARD EXPECTED_STATUS NEEDLE
	rm -f "${refusal_dest}"
	"${helper}" --conf "${conf}" --file "$2" --dest "${refusal_dest}" \
		2>"${tmp}/log"
	local status=$?
	local out
	out="$(cat "${tmp}/log")"
	assert_eq "$1: exit ${3}" "$3" "${status}"
	assert_contains "$1: says why" "${out}" "$4"
	if [ -e "${refusal_dest}" ]; then
		fail "$1: it wrote ${refusal_dest} anyway"
	else
		pass "$1: nothing was written"
	fi
}

# A zeroed header sector: the record is gone, so nothing says how long the
# blob is and the slot must not be touched.
zeroed="${tmp}/zeroed.img"
dd if=/dev/zero of="${zeroed}" bs=512 count=14400 2>/dev/null
check_refusal "a zeroed header" "${zeroed}" 1 "no NTX record in front of the waveform slot"

# The magic intact and the swap pattern damaged: a corrupted record, not a
# missing one, and the message has to say which.
badswap="${tmp}/badswap.img"
cp "${zeroed}" "${badswap}"
printf '\377\365\257\377' |
	dd of="${badswap}" bs=1 seek=$((14335 * 512 + 496)) conv=notrunc 2>/dev/null
check_refusal "a damaged swap pattern" "${badswap}" 1 "damaged rather than absent"

# A record that claims more than the 10 MiB slot holds.
toobig="${tmp}/toobig.img"
cp "${zeroed}" "${toobig}"
dd if="${record}" of="${toobig}" bs=512 seek=14335 count=1 conv=notrunc 2>/dev/null
printf '\000\000\000\001' |
	dd of="${toobig}" bs=1 seek=$((14335 * 512 + 504)) conv=notrunc 2>/dev/null
check_refusal "a length past the end of the slot" "${toobig}" 1 "cannot be longer than the region"

# A valid record over an empty slot: the length is credible and there is no
# waveform behind it.
zeroblob="${tmp}/zeroblob.img"
cp "${zeroed}" "${zeroblob}"
dd if="${record}" of="${zeroblob}" bs=512 seek=14335 count=1 conv=notrunc 2>/dev/null
check_refusal "a valid record over an empty slot" "${zeroblob}" 1 "the slot holds no waveform"

# A device that is not there at all is a different answer from a device that
# is there and wrong: exit 2, so the caller can tell them apart in the log.
rm -f "${refusal_dest}"
"${helper}" --conf "${conf}" --file "${tmp}/no-such-card.img" \
	--dest "${refusal_dest}" 2>"${tmp}/log"
assert_eq "an unreadable source is exit 2, not a refusal" "2" "$?"
assert_contains "and says so" "$(cat "${tmp}/log")" "no such file"

# --- --check writes nothing, ever -------------------------------------------

heading "--check reports and never writes"

rm -f "${refusal_dest}"
"${helper}" --conf "${conf}" --file "${card}" --dest "${refusal_dest}" --check \
	2>"${tmp}/log"
check_status=$?
assert_eq "--check on a missing destination is exit 1" "1" "${check_status}"
assert_contains "and says what the slot holds" "$(cat "${tmp}/log")" \
	"does not hold the slot's ${DEV_UNIT_BYTES} bytes"
if [ -e "${refusal_dest}" ]; then
	fail "--check wrote a file"
else
	pass "--check wrote nothing"
fi

# --- the bench proof, where the dev unit's own bytes live --------------------
#
# The synthetic card proves the rule; this proves the whole path against the
# real slot, and it is the assertion that would catch a rule that is
# self-consistently wrong. Runs where a whole-card backup is on the machine,
# skips everywhere else, because backups do not travel (DEVIATIONS item 100).

heading "against the dev unit's own card (bench only)"

real_card=""
for cand in "${REPO}/backups/libra2-dev-system-regions.img" \
	"${REPO}/backups/partial-prefix.img"; do
	if [ -f "${cand}" ]; then
		real_card="${cand}"
		break
	fi
done
if [ -z "${real_card}" ]; then
	real_card="$(find "${REPO}/backups" -maxdepth 2 -name raw-front.img 2>/dev/null |
		sort | tail -1)"
fi

if [ -n "${real_card}" ] && [ -f "${real_card}" ]; then
	# By hand rather than through run_helper, which is bound to the synthetic
	# card: the source of these bytes is the whole point of the block.
	real_dest="${tmp}/real-epdc.fw"
	"${helper}" --conf "${conf}" --file "${real_card}" --dest "${real_dest}" \
		2>"${tmp}/log"
	real_status=$?
	assert_eq "the extraction from ${real_card##*/} succeeds" "0" "${real_status}"
	assert_eq "it is ${DEV_UNIT_BYTES} bytes" \
		"${DEV_UNIT_BYTES}" "$(wc -c <"${real_dest}" 2>/dev/null | tr -d ' ')"
	assert_eq "and its md5 is the flown file's, item 100's" \
		"${DEV_UNIT_MD5}" "$(md5sum "${real_dest}" 2>/dev/null | cut -d' ' -f1)"
	# The record on the real card has to be the committed fixture, or the
	# fixture has drifted from the device it was taken off.
	dd if="${real_card}" of="${tmp}/real-record.bin" bs=512 skip=14335 count=1 \
		2>/dev/null
	if cmp -s "${tmp}/real-record.bin" "${record}"; then
		pass "the committed fixture is that card's own sector 14335, byte for byte"
	else
		fail "tests/waveform/dev-unit-slot-record.bin is not sector 14335 of ${real_card##*/}"
	fi
else
	skip "no whole-card backup on this machine (bench-only; DEVIATIONS item 100)"
fi

# The staged copy of the blob, if the bench still has it. It is kept for the
# bench and the build must not want it.
staged_blob="${REPO}/backups/build-inputs/fw/epdc.fw"
if [ -f "${staged_blob}" ]; then
	assert_eq "backups/build-inputs/fw/epdc.fw is still item 100's file" \
		"${DEV_UNIT_MD5}" "$(md5sum "${staged_blob}" | cut -d' ' -f1)"
else
	skip "no backups/build-inputs/fw/epdc.fw on this machine (bench-only)"
fi

# --- nothing ships it any more -----------------------------------------------

heading "no image carries a waveform"

overlay_blob="$(find "${REPO}/mainline/rootfs" -name 'epdc.fw' 2>/dev/null)"
if [ -z "${overlay_blob}" ]; then
	pass "the rootfs overlay carries no epdc.fw"
else
	fail "the rootfs overlay carries ${overlay_blob}"
fi

builder="${REPO}/scripts/in-container/build-p1-image.sh"
b="$(cat "${builder}" 2>/dev/null || true)"
assert_not_contains "the p1 build has no waveform md5 pin left to satisfy" \
	"${b}" "EPDC_FW_MD5="
assert_contains "and it asserts the absence over the finished staging tree" \
	"${b}" 'is in the staging tree'

live_builder="${REPO}/scripts/in-container/build-live-image.sh"
lb="$(cat "${live_builder}" 2>/dev/null || true)"
assert_contains "the Live build refuses a staging tree that still carries one" \
	"${lb}" "lib/firmware/imx/epdc/epdc.fw"
assert_contains "and requires the helper that replaces it" \
	"${lb}" "usr/sbin/libra2-waveform"

# --- the boot path runs it, in front of the module ---------------------------

heading "S20libra2-display runs it before the EPDC loads"

d="$(cat "${disp}" 2>/dev/null || true)"
assert_contains "S20 runs libra2-waveform" "${d}" "libra2-waveform 2>"
assert_contains "and refuses to load the EPDC when it fails" "${d}" \
	"the display stays down rather than drive the glass with another panel's waveform"
order="$(grep -n 'libra2-waveform 2>\|modprobe mxc_epdc_drm' "${disp}" |
	head -1)"
case "${order}" in
*libra2-waveform*) pass "and it runs BEFORE modprobe mxc_epdc_drm" ;;
*) fail "S20 loads mxc_epdc_drm before it reads the waveform: ${order}" ;;
esac

# --- shellcheck --------------------------------------------------------------
#
# tests/10 lints every script in the tree, this one included. It is repeated
# here because this file is the one a person opens when the waveform path
# breaks, and a lint failure named next to the behaviour is worth more than the
# same failure two hundred lines up a different log.

heading "shellcheck"

if command -v shellcheck >/dev/null 2>&1; then
	for s in "${helper}" "${disp}"; do
		if sc_out="$(shellcheck --exclude=SC1091 "${s}" 2>&1)"; then
			pass "shellcheck ${s#"${REPO}"/}"
		else
			fail "shellcheck ${s#"${REPO}"/}"
			printf '%s\n' "${sc_out}" | sed 's/^/          /'
		fi
	done
else
	skip "shellcheck is not on this machine"
fi

finish

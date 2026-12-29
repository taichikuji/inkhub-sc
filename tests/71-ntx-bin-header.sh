#!/usr/bin/env bash
#
# tools/ntx-bin-header.py: the NTX raw-slot header sector, byte for byte.
#
# The format is _load_ntx_bin_header's (ntx_comm.c:578-598): magic
# ff f5 af ff at offset 496 of the sector BEFORE the slot, u32 payload
# size 8 bytes past the magic. The two header sectors captured off the
# device (out/recon/wf-hdr.bin, hwcfg-hdr.bin) are the ground truth; the
# selftest assertions skip when they are absent, because the recon blobs
# are bench-only artifacts that do not travel (DEVIATIONS item 100).
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

heading "ntx-bin-header"

tool="${REPO}/tools/ntx-bin-header.py"
recon="${OUT}/recon"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

# --- the tool itself ---------------------------------------------------------

if python3 -m py_compile "${tool}" 2>"${tmp}/pyc.err"; then
	pass "py_compile"
else
	fail "py_compile: $(cat "${tmp}/pyc.err")"
fi

# --- wrap: synthetic payload, every byte position asserted -------------------

# 1000 bytes: not sector aligned on purpose, the size word is bytes not
# sectors (ntx_comm.c:591 reads it raw; :833 rounds sectors up at load).
head -c 1000 /dev/urandom > "${tmp}/payload"
if python3 "${tool}" wrap "${tmp}/payload" "${tmp}/hdr" >/dev/null; then
	pass "wrap runs"
else
	fail "wrap runs"
fi

assert_eq "header is exactly one sector" \
	"512" "$(wc -c < "${tmp}/hdr" | tr -d ' ')"
assert_eq "magic ff f5 af ff at offset 496" \
	"fff5afff" "$(od -An -tx1 -j496 -N4 "${tmp}/hdr" | tr -d ' \n')"
assert_eq "captured-example marker at offset 500" \
	"78563412" "$(od -An -tx1 -j500 -N4 "${tmp}/hdr" | tr -d ' \n')"
# 1000 = 0x3e8, little endian
assert_eq "size word 1000 LE at offset 504" \
	"e8030000" "$(od -An -tx1 -j504 -N4 "${tmp}/hdr" | tr -d ' \n')"
assert_eq "bytes 0..495 are zero" \
	"0" "$(od -v -An -tx1 -N496 "${tmp}/hdr" | tr -d ' 0\n' | wc -c | tr -d ' ')"
assert_eq "bytes 508..511 are zero" \
	"0" "$(od -An -tx1 -j508 -N4 "${tmp}/hdr" | tr -d ' 0\n' | wc -c | tr -d ' ')"

# --- verify: accepts its own work, rejects the broken ------------------------

if python3 "${tool}" verify "${tmp}/hdr" "${tmp}/payload" >/dev/null; then
	pass "verify accepts wrap's output against the payload"
else
	fail "verify accepts wrap's output against the payload"
fi

head -c 999 /dev/urandom > "${tmp}/short"
if python3 "${tool}" verify "${tmp}/hdr" "${tmp}/short" >/dev/null 2>&1; then
	fail "verify rejects a size-word mismatch"
else
	pass "verify rejects a size-word mismatch"
fi

cp "${tmp}/hdr" "${tmp}/bad"
printf '\0\0\0\0' | dd of="${tmp}/bad" bs=1 seek=496 conv=notrunc 2>/dev/null
if python3 "${tool}" verify "${tmp}/bad" >/dev/null 2>&1; then
	fail "verify rejects a missing magic"
else
	pass "verify rejects a missing magic"
fi

# an empty payload must be refused: a zero size word loads nothing
: > "${tmp}/empty"
if python3 "${tool}" wrap "${tmp}/empty" "${tmp}/ehdr" >/dev/null 2>&1; then
	fail "wrap refuses an empty payload"
else
	pass "wrap refuses an empty payload"
fi

# --- selftest against the captured sectors (bench only) ----------------------

if [ -f "${recon}/wf-hdr.bin" ] && [ -f "${recon}/hwcfg-hdr.bin" ]; then
	if python3 "${tool}" selftest "${recon}" >/dev/null; then
		pass "selftest: both captured headers rebuilt byte-for-byte"
	else
		fail "selftest: both captured headers rebuilt byte-for-byte"
	fi
	assert_eq "wf-hdr size word reads 2126905" \
		"2126905" "$(python3 "${tool}" verify "${recon}/wf-hdr.bin" |
			sed -n 's/.*size word \([0-9]*\).*/\1/p')"
	assert_eq "hwcfg-hdr size word reads 110" \
		"110" "$(python3 "${tool}" verify "${recon}/hwcfg-hdr.bin" |
			sed -n 's/.*size word \([0-9]*\).*/\1/p')"
else
	skip "captured header sectors not on this machine (out/recon; bench-only)"
fi

# --- the DTB slot's own header, from the Gate 0 backup (bench only) ----------
#
# The round 5a' runbook (docs/standalone-boot.md section 5) has the field
# session wrap OUR DTB with this tool and write it to the one slot whose
# header is load-bearing on every stock boot (ntx_comm.c:1566-1589). The
# validation the spec demands: the tool must reproduce the STOCK DTB header
# sector - raw-front.img sector 1285, size word 36826 (section 29) - from
# the stock DTB body alone, byte for byte. Runs where the Gate 0 backup
# lives; skips elsewhere.

raw_front="$(find "${REPO}/backups" -maxdepth 2 -name raw-front.img 2>/dev/null | sort | tail -1)"
if [ -n "${raw_front}" ] && [ -f "${raw_front}" ]; then
	dd if="${raw_front}" of="${tmp}/stock-dtb-hdr" bs=512 skip=1285 count=1 2>/dev/null
	dtb_size="$(python3 "${tool}" verify "${tmp}/stock-dtb-hdr" 2>/dev/null |
		sed -n 's/.*size word \([0-9]*\).*/\1/p')"
	assert_eq "the stock DTB header at sector 1285 reads 36826 bytes" \
		"36826" "${dtb_size}"
	if [ "${dtb_size}" = "36826" ]; then
		dd if="${raw_front}" of="${tmp}/stock-dtb-body" bs=512 skip=1286 count=72 2>/dev/null
		truncate -s "${dtb_size}" "${tmp}/stock-dtb-body"
		assert_eq "and the body it sizes is a flattened device tree (FDT magic)" \
			"d00dfeed" "$(hex_at "${tmp}/stock-dtb-body" 0 4)"
		if python3 "${tool}" wrap "${tmp}/stock-dtb-body" "${tmp}/rebuilt-dtb-hdr" >/dev/null &&
			cmp -s "${tmp}/stock-dtb-hdr" "${tmp}/rebuilt-dtb-hdr"; then
			pass "wrap reproduces the stock DTB header sector byte for byte"
		else
			fail "wrap does not reproduce the stock DTB header sector: the 5a' DTB write must not proceed on this tool"
		fi
	fi
else
	skip "no Gate 0 raw-front.img under backups/ (bench-only; the reproduction ran there, DEVIATIONS item 173)"
fi

finish

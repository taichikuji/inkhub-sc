#!/bin/sh
#
# ubootenv.sh - read and write a Kobo/NTX U-Boot environment block.
#
# The Libra 2's saved environment is a single 8 KiB block at byte 0xC0000 of
# /dev/mmcblk0 (sector 1536). There is no redundant copy. Its format, read out
# of Kobo's own U-Boot sources and confirmed byte for byte against the dump in
# backups/recon/uboot-env.bin:
#
#   bytes 0..3     CRC-32 of everything that follows, little endian
#                  (include/environment.h:156-162, common/env_common.c:247)
#   bytes 4..8191  "key=value" records, each terminated by one NUL, the list
#                  terminated by an empty record, padded with NUL to the end
#                  (common/env_common.c:236, hexport_r with separator '\0')
#
#   CONFIG_ENV_OFFSET (12 * SZ_64K) = 0xC0000   include/configs/mx6sll_ntx.h:204
#   CONFIG_ENV_SIZE   SZ_8K         = 0x2000    include/configs/mx6sll_ntx.h:191
#   CONFIG_ENV_OFFSET_REDUND        undefined   so ENV_HEADER_SIZE is 4, not 5
#                                               (include/environment.h:137-143)
#
# U-Boot exports the records sorted by key, so this tool sorts too and a round
# trip is byte identical to what "saveenv" would have written.
#
# A CRC mismatch is not a soft error on this device: U-Boot calls
# set_default_env("!bad CRC") (common/env_common.c:201-202) and boots from the
# compiled-in default environment instead. Every command here verifies the CRC
# and refuses on a mismatch unless --ignore-crc is given.
#
# ROUND 2c PHASE 1 WRITES NOTHING TO THE DEVICE. This tool only ever writes
# plain files, and refuses to write to a block or character device at all. The
# step that puts a block on a card is a phase 2 decision and is not here.
#
# Usage:
#   ubootenv.sh dump   [--from SRC] [--offset N] [--size N] [--ignore-crc]
#   ubootenv.sh get    KEY [--from SRC] ...
#   ubootenv.sh verify [--from SRC] ...
#   ubootenv.sh set    KEY=VALUE... --from SRC --to DST
#   ubootenv.sh unset  KEY...       --from SRC --to DST
#   ubootenv.sh build  KEY=VALUE... --to DST
#
#   --from SRC     image or device to read from. A whole card image works,
#                  with --offset. Default: /dev/mmcblk0
#   --to DST       plain file to write the 8 KiB block to. Never a device.
#   --offset N     byte offset of the block inside SRC. Default 786432.
#   --size N       block size including the CRC. Default 8192.
#   --ignore-crc   read a block whose CRC does not match, loudly.
#
# POSIX sh: runs under bash on the Mac, under Kobo's busybox 1.31 and under
# ours. CRC-32 needs one of two backends: an awk with bitwise operators (gawk,
# busybox awk; macOS's BSD awk has none) or python3. Both are exercised by
# tests/65-ubootenv.sh and must agree byte for byte. LIBRA2_CRC32=awk or
# =python3 forces one.
set -eu

me="ubootenv.sh"

# Defaults. tests/65-ubootenv.sh asserts these equal layout.conf's
# UBOOT_ENV_OFFSET and UBOOT_ENV_LENGTH, so the two cannot drift apart. They
# are literals here rather than sourced because this script has to be able to
# run on the device, where layout.conf is not guaranteed to sit next to it.
DEFAULT_OFFSET=786432
DEFAULT_SIZE=8192
DEFAULT_SRC=/dev/mmcblk0

die() {
	printf '%s: error: %s\n' "${me}" "$*" >&2
	exit 1
}

warn() {
	printf '%s: warning: %s\n' "${me}" "$*" >&2
}

usage() {
	sed -n '3,52p' "$0" | sed 's/^#\{1,\} \{0,1\}//'
}

# ---------------------------------------------------------------------------
# CRC-32 backends
# ---------------------------------------------------------------------------

crc32_backend=""
AWK=""

# awk_has_bitops AWKCMD - true when this awk provides xor/and/rshift.
awk_has_bitops() {
	# shellcheck disable=SC2086
	$1 'BEGIN { if (xor(5, 3) == 6 && and(6, 3) == 2 && rshift(8, 2) == 2)
		print "yes" }' 2>/dev/null | grep -q yes
}

_pick_awk() {
	for candidate in "${LIBRA2_AWK:-}" awk gawk "busybox awk"; do
		[ -n "${candidate}" ] || continue
		command -v "${candidate%% *}" >/dev/null 2>&1 || continue
		if awk_has_bitops "${candidate}"; then
			AWK="${candidate}"
			return 0
		fi
	done
	return 1
}

pick_crc32_backend() {
	[ -z "${crc32_backend}" ] || return 0

	case "${LIBRA2_CRC32:-}" in
	awk)
		_pick_awk ||
			die "LIBRA2_CRC32=awk, but no awk here has bitwise operators (need gawk or busybox awk)"
		crc32_backend="awk"
		return 0
		;;
	python3)
		command -v python3 >/dev/null 2>&1 ||
			die "LIBRA2_CRC32=python3, but python3 is not on PATH"
		crc32_backend=python3
		return 0
		;;
	"") : ;;
	*) die "LIBRA2_CRC32 must be 'awk' or 'python3', not '${LIBRA2_CRC32}'" ;;
	esac

	if _pick_awk; then
		crc32_backend="awk"
	elif command -v python3 >/dev/null 2>&1; then
		crc32_backend=python3
	else
		die "no CRC-32 backend: need an awk with bitwise operators (gawk or busybox awk; macOS's BSD awk has none) or python3 on PATH"
	fi
}

# crc32_of FILE - print the zlib/U-Boot CRC-32 of FILE as 8 lowercase hex
# digits. This is crc32(0, data, len), exactly what common/env_common.c:247
# stores in the block header.
crc32_of() {
	pick_crc32_backend
	case "${crc32_backend}" in
	awk) _crc32_awk "$1" ;;
	python3) _crc32_python "$1" ;;
	esac
}

_crc32_awk() {
	# od -An -tu1 -v: one unsigned byte per field, no address column and no
	# "*" run compression, which matters because the block is mostly NUL.
	#
	# SC2086: AWK may be "busybox awk", two words, and must split.
	# SC2016: the $i and $0 below are awk's fields, not shell variables, so
	# the program stays in single quotes.
	# shellcheck disable=SC2086,SC2016
	od -An -tu1 -v <"$1" | ${AWK} '
	function build_table(  i, j, c) {
		for (i = 0; i < 256; i++) {
			c = i
			for (j = 0; j < 8; j++) {
				if (and(c, 1))
					c = xor(rshift(c, 1), 3988292384)
				else
					c = rshift(c, 1)
			}
			tbl[i] = c
		}
	}
	BEGIN { build_table(); crc = 4294967295 }
	{
		for (i = 1; i <= NF; i++)
			crc = xor(rshift(crc, 8), tbl[and(xor(crc, $i), 255)])
	}
	END { printf "%08x\n", xor(crc, 4294967295) }
	'
}

_crc32_python() {
	python3 -c '
import binascii, sys
with open(sys.argv[1], "rb") as f:
    print("%08x" % (binascii.crc32(f.read()) & 0xffffffff))
' "$1"
}

# ---------------------------------------------------------------------------
# byte helpers
# ---------------------------------------------------------------------------

# refuse_device PATH - the phase 1 guard. This tool writes files, never nodes.
refuse_device() {
	if [ -b "$1" ] || [ -c "$1" ]; then
		die "$1 is a device node, and this tool never writes to a device.
Writing an environment onto the card is a phase 2 step, gated on a Fable
decision. See docs/kernel-boot-experiments.md."
	fi
}

# read_block SRC OFFSET SIZE DST - copy the raw environment block out. Uses
# 512 byte blocks when both numbers are sector aligned, because a bs=1 dd over
# a 700 MB card image takes minutes.
read_block() {
	_src="$1"
	_off="$2"
	_len="$3"
	_dst="$4"
	[ -e "${_src}" ] || die "no such file: ${_src}"

	if [ $((_off % 512)) -eq 0 ] && [ $((_len % 512)) -eq 0 ]; then
		dd if="${_src}" of="${_dst}" bs=512 \
			skip=$((_off / 512)) count=$((_len / 512)) 2>/dev/null ||
			die "could not read ${_len} bytes at offset ${_off} from ${_src}"
	else
		dd if="${_src}" of="${_dst}" bs=1 skip="${_off}" count="${_len}" 2>/dev/null ||
			die "could not read ${_len} bytes at offset ${_off} from ${_src}"
	fi

	_got="$(wc -c <"${_dst}" | tr -d ' ')"
	[ "${_got}" = "${_len}" ] ||
		die "${_src} is too short: wanted ${_len} bytes at offset ${_off}, got ${_got}"
}

# le32_hex FILE - read the first four bytes as a little endian u32 and print
# them as 8 hex digits in the natural order, ready to compare with crc32_of.
le32_hex() {
	_h="$(dd if="$1" bs=1 count=4 2>/dev/null | od -An -tx1 -v | tr -d ' \n')"
	printf '%s%s%s%s\n' \
		"$(echo "${_h}" | cut -c7-8)" "$(echo "${_h}" | cut -c5-6)" \
		"$(echo "${_h}" | cut -c3-4)" "$(echo "${_h}" | cut -c1-2)"
}

# put_le32 HEX8 FILE - append a 32 bit little endian value. Octal escapes,
# because busybox printf has no \xNN.
put_le32() {
	_hex="$1"
	_o0="$(printf '%03o' "$(printf '%d' "0x$(echo "${_hex}" | cut -c7-8)")")"
	_o1="$(printf '%03o' "$(printf '%d' "0x$(echo "${_hex}" | cut -c5-6)")")"
	_o2="$(printf '%03o' "$(printf '%d' "0x$(echo "${_hex}" | cut -c3-4)")")"
	_o3="$(printf '%03o' "$(printf '%d' "0x$(echo "${_hex}" | cut -c1-2)")")"
	# shellcheck disable=SC2059
	printf "\\${_o0}\\${_o1}\\${_o2}\\${_o3}" >>"$2"
}

# ---------------------------------------------------------------------------
# the environment payload
# ---------------------------------------------------------------------------

# decode BLOCKFILE LISTFILE - split the payload into one "key=value" per line.
# Records are NUL separated and the list ends at the first empty record; the
# NUL padding after it turns into blank lines that sed stops at.
decode() {
	dd if="$1" bs=1 skip=4 2>/dev/null | tr '\000' '\n' |
		sed -n -e '/./p' -e '/./!q' >"$2"
}

# encode LISTFILE OUTFILE DATASIZE - one "key=value" per line becomes the NUL
# separated, NUL padded payload, sorted the way U-Boot's hexport_r sorts it.
encode() {
	_list="$1"
	_out="$2"
	_datasize="$3"

	LC_ALL=C sort "${_list}" | tr '\n' '\000' >"${_out}"

	_used="$(wc -c <"${_out}" | tr -d ' ')"
	if [ "${_used}" -ge "${_datasize}" ]; then
		die "the environment needs ${_used} bytes but only ${_datasize} are available"
	fi
	dd if=/dev/zero bs=1 count=$((_datasize - _used)) 2>/dev/null >>"${_out}"
}

# check_value KEY=VALUE - refuse anything the NUL separated format cannot hold.
check_value() {
	case "$1" in
	*=*) : ;;
	*) die "expected KEY=VALUE, got '$1'" ;;
	esac
	[ -n "${1%%=*}" ] || die "empty key in '$1'"
	if [ "$(printf '%s' "$1" | wc -l | tr -d ' ')" != "0" ]; then
		die "'${1%%=*}' has a newline in its value, which a U-Boot environment record cannot hold"
	fi
}

# ---------------------------------------------------------------------------
# arguments
# ---------------------------------------------------------------------------

cmd="${1:-}"
[ -n "${cmd}" ] || {
	usage
	exit 1
}
shift

case "${cmd}" in
-h | --help | help)
	usage
	exit 0
	;;
dump | get | verify | set | unset | build) : ;;
*) die "unknown command: ${cmd} (try --help)" ;;
esac

src="${DEFAULT_SRC}"
dst=""
offset="${DEFAULT_OFFSET}"
size="${DEFAULT_SIZE}"
ignore_crc=0
have_src=0

# Options are pulled out and the positional arguments are pushed back onto
# "$@" in order, so a value containing spaces (bootcmd, mmcargs) survives.
argc=$#
while [ "${argc}" -gt 0 ]; do
	arg="$1"
	shift
	argc=$((argc - 1))
	case "${arg}" in
	--from)
		[ "${argc}" -gt 0 ] || die "--from needs a path"
		src="$1"
		shift
		argc=$((argc - 1))
		have_src=1
		;;
	--to)
		[ "${argc}" -gt 0 ] || die "--to needs a path"
		dst="$1"
		shift
		argc=$((argc - 1))
		;;
	--offset)
		[ "${argc}" -gt 0 ] || die "--offset needs a number"
		offset="$1"
		shift
		argc=$((argc - 1))
		;;
	--size)
		[ "${argc}" -gt 0 ] || die "--size needs a number"
		size="$1"
		shift
		argc=$((argc - 1))
		;;
	--ignore-crc) ignore_crc=1 ;;
	-h | --help)
		usage
		exit 0
		;;
	--*) die "unknown option: ${arg}" ;;
	*) set -- "$@" "${arg}" ;;
	esac
done

case "${offset}" in *[!0-9]* | '') die "--offset must be a decimal byte count, got '${offset}'" ;; esac
case "${size}" in *[!0-9]* | '') die "--size must be a decimal byte count, got '${size}'" ;; esac
[ "${size}" -gt 4 ] || die "--size must be larger than the 4 byte CRC header"

datasize=$((size - 4))

tmp="$(mktemp -d "${TMPDIR:-/tmp}/ubootenv.XXXXXX")" ||
	die "could not make a temporary directory"
# shellcheck disable=SC2064
trap "rm -rf '${tmp}'" EXIT INT TERM

# load_env - read SRC into ${tmp}/list, verifying the CRC first.
load_env() {
	read_block "${src}" "${offset}" "${size}" "${tmp}/block"

	stored="$(le32_hex "${tmp}/block")"
	dd if="${tmp}/block" bs=1 skip=4 2>/dev/null >"${tmp}/data"
	actual="$(crc32_of "${tmp}/data")"

	if [ "${stored}" != "${actual}" ]; then
		if [ "${ignore_crc}" -eq 1 ]; then
			warn "CRC mismatch: stored ${stored}, computed ${actual} (--ignore-crc)"
		else
			die "CRC mismatch in ${src} at offset ${offset}:
  stored   ${stored}
  computed ${actual}
U-Boot would discard this block and boot the compiled-in default environment.
Pass --ignore-crc to read it anyway."
		fi
	fi
	decode "${tmp}/block" "${tmp}/list"
}

# save_env LISTFILE - encode, checksum and write the block to ${dst}.
save_env() {
	[ -n "${dst}" ] || die "${cmd} needs --to FILE"
	refuse_device "${dst}"
	encode "$1" "${tmp}/newdata" "${datasize}"
	crc="$(crc32_of "${tmp}/newdata")"
	: >"${tmp}/newblock"
	put_le32 "${crc}" "${tmp}/newblock"
	cat "${tmp}/newdata" >>"${tmp}/newblock"
	written="$(wc -c <"${tmp}/newblock" | tr -d ' ')"
	[ "${written}" = "${size}" ] ||
		die "internal error: built a ${written} byte block, wanted ${size}"
	cat "${tmp}/newblock" >"${dst}"
	printf '%s: wrote %s bytes to %s (crc32 %s, %s variables)\n' \
		"${me}" "${size}" "${dst}" "${crc}" "$(wc -l <"$1" | tr -d ' ')" >&2
}

case "${cmd}" in
dump)
	load_env
	cat "${tmp}/list"
	;;
verify)
	load_env
	printf 'ok: %s bytes at offset %s in %s, %s variables\n' \
		"${size}" "${offset}" "${src}" "$(wc -l <"${tmp}/list" | tr -d ' ')"
	;;
get)
	[ $# -eq 1 ] || die "get takes exactly one KEY"
	load_env
	line="$(grep "^$1=" "${tmp}/list" || true)"
	[ -n "${line}" ] || die "no such variable: $1"
	printf '%s\n' "${line#*=}"
	;;
set)
	[ $# -gt 0 ] || die "set needs at least one KEY=VALUE"
	[ "${have_src}" -eq 1 ] || die "set needs --from SRC (the block to change)"
	load_env
	cp "${tmp}/list" "${tmp}/new"
	for kv in "$@"; do
		check_value "${kv}"
		k="${kv%%=*}"
		grep -v "^${k}=" "${tmp}/new" >"${tmp}/next" || true
		mv "${tmp}/next" "${tmp}/new"
		printf '%s\n' "${kv}" >>"${tmp}/new"
	done
	save_env "${tmp}/new"
	;;
unset)
	[ $# -gt 0 ] || die "unset needs at least one KEY"
	[ "${have_src}" -eq 1 ] || die "unset needs --from SRC (the block to change)"
	load_env
	cp "${tmp}/list" "${tmp}/new"
	for k in "$@"; do
		grep -q "^${k}=" "${tmp}/new" || die "no such variable: ${k}"
		grep -v "^${k}=" "${tmp}/new" >"${tmp}/next" || true
		mv "${tmp}/next" "${tmp}/new"
	done
	save_env "${tmp}/new"
	;;
build)
	[ $# -gt 0 ] || die "build needs at least one KEY=VALUE"
	: >"${tmp}/new"
	for kv in "$@"; do
		check_value "${kv}"
		printf '%s\n' "${kv}" >>"${tmp}/new"
	done
	save_env "${tmp}/new"
	;;
esac

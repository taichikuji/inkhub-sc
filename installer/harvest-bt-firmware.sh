#!/bin/sh
#
# harvest-bt-firmware.sh - take the RTL8723DS Bluetooth firmware pair off a
# stock Kobo rootfs and install it under the names the mainline btrtl driver
# asks for.
#
# WHY THIS EXISTS. btrtl's table entry for the UART 8723D asks
# request_firmware() for rtl_bt/rtl8723ds_fw.bin and rtl_bt/rtl8723ds_config.bin,
# and both are mandatory: the config blob is where the UART baud rate and the
# flow-control flag live, and without it setup fails with "no config loaded"
# (btrtl.c:175-181, :1457-1523). Neither file is in linux-firmware. Both are
# Realtek's, proprietary, with no licence text anywhere, so libra2-linux does
# not ship them and will not.
#
# What every Libra 2 does have is its own copy, under Kobo's own names, at
# /lib/firmware/rtlbt/rtl8723d_fw and rtl8723d_config. This script takes that
# copy, checks it against a list of versions that have been examined by hand,
# and writes it out under btrtl's names. Nothing is redistributed: every device
# gets the blob it was sold with.
#
# TWO CALLERS, ONE SCRIPT:
#   installer/flash-rootfs.sh   on the device, before the rootfs is
#                               overwritten, with --from-root pointed at the
#                               mounted stock partition.
#   scripts/in-container/build-p1-image.sh
#                               on the build host, with --from-image pointed
#                               at a stock p1 backup. Optional there: an image
#                               built without it simply has no Bluetooth
#                               firmware, and the manifest says so.
#
# UNKNOWN HASHES ARE REFUSED, not installed with a warning. A blob that is not
# on the list below is one nobody has looked at; pushing an unexamined image
# into a radio's firmware loader is not something to do quietly. The refusal
# prints the hash it found, which is exactly what a report needs.
#
# POSIX sh: this runs under the stock Kobo busybox during an install.
set -eu

self="$0"
case "${self}" in
*/*) here="${self%/*}" ;;
*) here="." ;;
esac
[ -n "${here}" ] || here="/"
here="$(cd "${here}" && pwd)"

FROM_ROOT=""
FROM_IMAGE=""
TO_DIR=""
LAYOUT="${here}/layout.conf"

say() {
	printf 'harvest-bt-firmware: %s\n' "$*"
}

die() {
	printf 'harvest-bt-firmware: ERROR: %s\n' "$*" >&2
	exit 1
}

usage() {
	cat <<'EOF'
usage: harvest-bt-firmware.sh --to DIR (--from-root DIR | --from-image IMG)

  --from-root DIR   a mounted stock Kobo rootfs, or any directory laid out
                    like one. The two files are read from
                    DIR/lib/firmware/rtlbt/.
  --from-image IMG  a stock p1 filesystem image, raw or gzipped. Read with
                    debugfs, which the device does not have; this form is for
                    the build host.
  --to DIR          where to write rtl8723ds_fw.bin and rtl8723ds_config.bin.
                    Created if it does not exist.
  --layout FILE     layout.conf to read the names from. Defaults to the copy
                    next to this script.
  -h, --help        this text.

Exit status is 0 only when both files were installed.
EOF
}

while [ $# -gt 0 ]; do
	case "$1" in
	--from-root)
		shift
		[ $# -gt 0 ] || die "--from-root needs a directory"
		FROM_ROOT="$1"
		;;
	--from-image)
		shift
		[ $# -gt 0 ] || die "--from-image needs a path"
		FROM_IMAGE="$1"
		;;
	--to)
		shift
		[ $# -gt 0 ] || die "--to needs a directory"
		TO_DIR="$1"
		;;
	--layout)
		shift
		[ $# -gt 0 ] || die "--layout needs a path"
		LAYOUT="$1"
		;;
	-h | --help)
		usage
		exit 0
		;;
	*) die "unknown argument: $1 (try --help)" ;;
	esac
	shift
done

[ -n "${TO_DIR}" ] || die "--to is required"
[ -n "${FROM_ROOT}" ] || [ -n "${FROM_IMAGE}" ] ||
	die "one of --from-root or --from-image is required"
[ -z "${FROM_ROOT}" ] || [ -z "${FROM_IMAGE}" ] ||
	die "--from-root and --from-image are alternatives, not a pair"

[ -f "${LAYOUT}" ] || die "no layout.conf at ${LAYOUT} (pass --layout)"
# shellcheck source=/dev/null
. "${LAYOUT}"

# Named one at a time rather than looped over with eval: five lines of plain
# shell beat a construct nobody can lint.
[ -n "${BT_STOCK_FIRMWARE_DIR:-}" ] || die "${LAYOUT} does not define BT_STOCK_FIRMWARE_DIR"
[ -n "${BT_STOCK_FIRMWARE_FW:-}" ] || die "${LAYOUT} does not define BT_STOCK_FIRMWARE_FW"
[ -n "${BT_STOCK_FIRMWARE_CONFIG:-}" ] || die "${LAYOUT} does not define BT_STOCK_FIRMWARE_CONFIG"
[ -n "${BT_FIRMWARE_FW:-}" ] || die "${LAYOUT} does not define BT_FIRMWARE_FW"
[ -n "${BT_FIRMWARE_CONFIG:-}" ] || die "${LAYOUT} does not define BT_FIRMWARE_CONFIG"

# ---------------------------------------------------------------------------
# The known-good list
# ---------------------------------------------------------------------------
#
# One record per line: <sha256> <bytes> <what it is>. Recorded on 2026-09-02
# from two whole-partition backups of the dev unit N4182B7077836, both taken
# with the device's own dd and both kept under backups/:
#
#   backups/libra2-dev-p1-fresh.img.gz   the partition as it shipped and
#                                        updated, /lib/firmware/rtlbt/
#                                        rtl8723d_fw dated 13-Mar-2026
#   backups/5a-20260831/p1-stock.img     the same partition after a Kobo
#                                        factory restore, which puts back the
#                                        older blob dated 24-Aug-2021
#
# Both carry the "Realtech" header btrtl checks (btrtl.c:658-670) and both are
# 8723D UART firmware. Two entries rather than one because one device produced
# two different versions in four days, which is the whole argument for a list.
#
# The config blob is byte identical in both, and decodes (btrtl.c:1488-1501)
# to entry 0x000c: device baud 0x04928002 = 1,500,000, data[12] = 0x5b with
# bit 2 clear, so hardware flow control OFF. That is the pair of numbers the
# H5 setup path cannot start without.
#
# ADDING TO THIS LIST is a deliberate act: dump the two files, read the config
# with a hex editor against btrtl.c, check the firmware header, and record what
# device and what stock version they came from. Do not add a hash because a
# refusal was inconvenient.
BT_FW_KNOWN_GOOD="
9d0d51c19b39c35542b5d88727cd7e7f3f5de607d545badb29cea7dfd0d7d20c 58808 rtl8723d_fw dated 13-Mar-2026, dev unit p1 as shipped
35b04a889d03ca9de9d51425bf4466e9f5577821f0f167d74dbe0c73925746a1 54980 rtl8723d_fw dated 24-Aug-2021, dev unit p1 after a factory restore
"

BT_CONFIG_KNOWN_GOOD="
6150ee03b15c79b8297aef225f793226855dbc703af5fb5638b7c5295a8e6a04 33 rtl8723d_config 1,500,000 baud, hardware flow control off, both backups
"

# ---------------------------------------------------------------------------

sha256_of() {
	sha256sum "$1" | cut -d' ' -f1
}

# known_good LIST SHA - print the description when SHA is on the list, and
# print nothing when it is not.
#
# The trailing "return 0" is load bearing. The while loop ends on a read that
# returns 1, so without it the function's status is 1 whenever the hash is not
# found, and under "set -e" the caller's
#     desc="$(known_good ...)"
# would end the script there rather than reaching the refusal message that
# names the unknown hash. Emptiness is the answer here, not failure.
known_good() {
	_list="$1"
	_sha="$2"
	printf '%s\n' "${_list}" | while read -r want bytes desc; do
		[ -n "${want}" ] || continue
		if [ "${want}" = "${_sha}" ]; then
			printf '%s (%s bytes)\n' "${desc}" "${bytes}"
			break
		fi
	done
	return 0
}

# Made before the trap is set, so the trap never has to reason about an empty
# variable, and inline rather than through a cleanup function, which shellcheck
# reads as unreachable.
work="$(mktemp -d)" || die "could not make a temporary directory"
trap 'rm -rf "${work}"' EXIT INT TERM

# --- get the two files out of wherever they are -----------------------------

stock_dir="${BT_STOCK_FIRMWARE_DIR#/}"

if [ -n "${FROM_ROOT}" ]; then
	[ -d "${FROM_ROOT}" ] || die "--from-root is not a directory: ${FROM_ROOT}"
	src="${FROM_ROOT}/${stock_dir}"
	[ -d "${src}" ] || die "no ${BT_STOCK_FIRMWARE_DIR} under ${FROM_ROOT}.
That directory is where a stock Kobo keeps the Realtek blobs. Without it there
is nothing to harvest and Bluetooth will not work on this device until the two
files are put in place by hand."
	for f in "${BT_STOCK_FIRMWARE_FW}" "${BT_STOCK_FIRMWARE_CONFIG}"; do
		[ -f "${src}/${f}" ] || die "${src}/${f} is missing"
		cp "${src}/${f}" "${work}/${f}" || die "could not read ${src}/${f}"
	done
	source_desc="${FROM_ROOT}${BT_STOCK_FIRMWARE_DIR}"
else
	[ -f "${FROM_IMAGE}" ] || die "--from-image is not a file: ${FROM_IMAGE}"
	command -v debugfs >/dev/null 2>&1 || [ -x /sbin/debugfs ] ||
		die "--from-image needs debugfs (e2fsprogs) and this system has none.
On the device use --from-root against the mounted stock partition instead."
	if command -v debugfs >/dev/null 2>&1; then
		DEBUGFS=debugfs
	else
		DEBUGFS=/sbin/debugfs
	fi

	img="${FROM_IMAGE}"
	case "${img}" in
	*.gz)
		say "decompressing ${img}"
		gzip -dc "${img}" >"${work}/p1.img" ||
			die "could not decompress ${img}"
		img="${work}/p1.img"
		;;
	esac

	for f in "${BT_STOCK_FIRMWARE_FW}" "${BT_STOCK_FIRMWARE_CONFIG}"; do
		# debugfs exits 0 whatever it thinks of the request, so the
		# only honest test is whether a non-empty file appeared.
		"${DEBUGFS}" -R "dump ${BT_STOCK_FIRMWARE_DIR}/${f} ${work}/${f}" \
			"${img}" >/dev/null 2>&1 || true
		[ -s "${work}/${f}" ] ||
			die "could not read ${BT_STOCK_FIRMWARE_DIR}/${f} out of ${FROM_IMAGE}.
That image does not carry the Realtek blobs where a stock Kobo rootfs keeps
them, so it is either not a stock p1 or not a p1 at all."
	done
	source_desc="${FROM_IMAGE}:${BT_STOCK_FIRMWARE_DIR}"
fi

# --- check them -------------------------------------------------------------

fw_sha="$(sha256_of "${work}/${BT_STOCK_FIRMWARE_FW}")"
cfg_sha="$(sha256_of "${work}/${BT_STOCK_FIRMWARE_CONFIG}")"

fw_desc="$(known_good "${BT_FW_KNOWN_GOOD}" "${fw_sha}")"
[ -n "${fw_desc}" ] || die "${BT_STOCK_FIRMWARE_FW} has sha256 ${fw_sha}, which is not on the known-good list.
Size: $(wc -c <"${work}/${BT_STOCK_FIRMWARE_FW}" | tr -d ' ') bytes.
Nothing has been installed. This is a firmware version nobody here has looked
at; report those two numbers rather than editing the list to make it pass."

cfg_desc="$(known_good "${BT_CONFIG_KNOWN_GOOD}" "${cfg_sha}")"
[ -n "${cfg_desc}" ] || die "${BT_STOCK_FIRMWARE_CONFIG} has sha256 ${cfg_sha}, which is not on the known-good list.
Size: $(wc -c <"${work}/${BT_STOCK_FIRMWARE_CONFIG}" | tr -d ' ') bytes.
Nothing has been installed. The config blob carries the UART baud rate and the
flow-control flag, so an unexamined one is the half that decides whether the
controller answers at all."

# --- install them -----------------------------------------------------------

mkdir -p "${TO_DIR}" || die "could not create ${TO_DIR}"

cp "${work}/${BT_STOCK_FIRMWARE_FW}" "${TO_DIR}/${BT_FIRMWARE_FW}" ||
	die "could not write ${TO_DIR}/${BT_FIRMWARE_FW}"
cp "${work}/${BT_STOCK_FIRMWARE_CONFIG}" "${TO_DIR}/${BT_FIRMWARE_CONFIG}" ||
	die "could not write ${TO_DIR}/${BT_FIRMWARE_CONFIG}"

# 0644 where the filesystem has modes at all. The card is vfat and has none,
# so this is allowed to fail without taking the harvest with it.
chmod 0644 "${TO_DIR}/${BT_FIRMWARE_FW}" \
	"${TO_DIR}/${BT_FIRMWARE_CONFIG}" 2>/dev/null || true

say "from ${source_desc}"
say "  ${BT_FIRMWARE_FW}      ${fw_sha}"
say "    ${fw_desc}"
say "  ${BT_FIRMWARE_CONFIG}  ${cfg_sha}"
say "    ${cfg_desc}"
say "installed both into ${TO_DIR}"
exit 0

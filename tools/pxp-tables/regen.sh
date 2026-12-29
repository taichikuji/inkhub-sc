#!/usr/bin/env bash
#
# regen.sh - regenerate mainline/src/pxp-tables/ from the vendor GPL sources.
#
# The vendor kernel tree lives in the libra2-linux-build docker volume, and the
# extractor needs a C compiler to evaluate the vendor's register macros, so the
# work happens inside the build container. Nothing here touches a device and
# nothing writes to the volume.
#
#   ./tools/pxp-tables/regen.sh
#       rewrite mainline/src/pxp-tables/pxp_wfe_v3p_tables.{h,json}
#
#   ./tools/pxp-tables/regen.sh --out-dir DIR
#       write somewhere else instead, for a diff
#
# The output is deterministic: same sources in, same bytes out. tests/88 is the
# assertion that it stayed that way.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

# Where the extractor and its inputs sit once the repo and the build volume are
# mounted. /build/kernel-src is the unpacked vendor GPL drop.
PXP_DIR=/build/kernel-src/drivers/dma/pxp
out_dir=/repo/mainline/src/pxp-tables

while [ $# -gt 0 ]; do
	case "$1" in
	--out-dir)
		shift
		[ $# -gt 0 ] || die "--out-dir needs a directory"
		out_dir="$1"
		;;
	-h | --help)
		sed -n '2,20p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

# The script body is single-quoted on purpose: the paths reach it as positional
# arguments, so nothing has to survive two rounds of quoting.
# shellcheck disable=SC2016
in_container -- bash -c '
	set -eu
	pxp_dir="$1"
	out_dir="$2"
	for f in pxp_dma_v3.c regs-pxp_v3.h; do
		[ -r "${pxp_dir}/${f}" ] ||
			{ printf "regen: missing %s/%s. Run ./fetch-sources.sh and ./build.sh kernel first.\n" "${pxp_dir}" "${f}" >&2; exit 1; }
	done
	exec python3 /repo/tools/pxp-tables/extract.py \
		--source "${pxp_dir}/pxp_dma_v3.c" \
		--header "${pxp_dir}/regs-pxp_v3.h" \
		--out-dir "${out_dir}"
' regen "${PXP_DIR}" "${out_dir}"

log "done: ${out_dir}/pxp_wfe_v3p_tables.h and .json"

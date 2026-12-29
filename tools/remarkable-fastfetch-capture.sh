#!/usr/bin/env bash
#
# remarkable-fastfetch-capture.sh - run the payload's fastfetch under qemu-arm
# and check that what it prints fits the Terminal's grid on this board.
#
# tools/fastfetch-capture.sh's shape, with the two differences the board makes.
# The Kobo's binary is static musl out of the image tar; this one is the
# upstream glibc release out of out/remarkable-fastfetch-assets, so the capture
# tree carries an ARM loader and libc for it. And the grid is not the Kobo's
# 68 by 17 constants: `termdraw::fit` does that arithmetic against a 1404 px
# panel at the 1264 scale, and tools/term-geometry.py resolves it from the
# launcher's own source rather than from a number typed in here.
#
#   ./tools/remarkable-fastfetch-capture.sh
#       capture with whatever /proc and /sys the container has
#
#   ./tools/remarkable-fastfetch-capture.sh --facts-from root@10.11.99.1
#       read the tablet's /proc and /sys first, and capture against those, so
#       the widths are the widths a reader will actually see
#
#   ./tools/remarkable-fastfetch-capture.sh --facts out/remarkable-fastfetch-facts
#       capture against a snapshot taken earlier
#
#   ./tools/remarkable-fastfetch-capture.sh --facts-from root@10.11.99.1 --facts-only
#       take the snapshot and stop
#
# THE TWO HALVES RUN ON DIFFERENT MACHINES, and --facts-only is why the flag
# exists. The tablet is on the laptop's USB network and the Max cannot see it;
# builds and captures run on the Max and the laptop cannot run them. So the
# snapshot is taken on the laptop, sent over, and the capture is run there:
#
#   ./tools/remarkable-fastfetch-capture.sh --facts-from root@10.11.99.1 --facts-only
#   rsync -a out/remarkable-fastfetch-facts/ max:build/libra2-linux/out/remarkable-fastfetch-facts/
#   tools/remote-build.sh -- bash tools/remarkable-fastfetch-capture.sh --facts out/remarkable-fastfetch-facts
#
# WHY THE SNAPSHOT EXISTS. The binary is ARM and the bench is not, so it runs
# under qemu-arm; that emulates the instruction set and nothing else. Every
# number fastfetch prints comes from a file, and the files in the container are
# the container's. So the files themselves are copied over, READ ONLY - a `cat`
# of each named path and nothing else - and the capture reads those. Nothing
# under the touch controller's own sysfs directory is named at all.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

facts_dir=""
facts_from=""
facts_only=no

while [ $# -gt 0 ]; do
	case "$1" in
	--facts-only)
		facts_only=yes
		;;
	--facts)
		shift
		[ $# -gt 0 ] || die "--facts needs a directory"
		facts_dir="$1"
		;;
	--facts-from)
		shift
		[ $# -gt 0 ] || die "--facts-from needs a [user@]host"
		facts_from="$1"
		;;
	-h | --help)
		sed -n '2,30p' "${BASH_SOURCE[0]}"
		exit 0
		;;
	*) die "unknown argument: $1" ;;
	esac
	shift
done

# The files the modules in tools/remarkable-fastfetch/config.jsonc actually
# read. Named one by one rather than swept: a glob over /sys is a good way to
# read a file that blocks, and this list is also the documentation of what the
# config depends on.
FACT_GLOBS='
/proc/cpuinfo
/proc/meminfo
/proc/uptime
/proc/mounts
/sys/firmware/devicetree/base/model
/sys/devices/soc0/soc_id
/sys/devices/soc0/family
/sys/devices/soc0/revision
/sys/devices/soc0/machine
/sys/class/power_supply/*/type
/sys/class/power_supply/*/status
/sys/class/power_supply/*/capacity
/sys/class/power_supply/*/present
/sys/class/power_supply/*/online
/sys/class/power_supply/*/voltage_now
/sys/devices/system/cpu/present
/sys/devices/system/cpu/cpufreq/policy*/cpuinfo_max_freq
/sys/devices/system/cpu/cpufreq/policy*/scaling_max_freq
/sys/devices/system/cpu/cpufreq/policy*/scaling_cur_freq
/sys/devices/system/cpu/cpufreq/policy*/affected_cpus
'

fetch_facts() {
	local target="$1" dest="$2" globs
	# One line, because a newline inside the word list of a `for` ends it.
	globs="$(printf '%s' "${FACT_GLOBS}" | tr '\n' ' ')"
	log "reading /proc and /sys from ${target} (read only, nothing is written)"
	rm -rf "${dest}"
	mkdir -p "${dest}"
	# OCTAL BYTES AND NOT base64, and the reason is this tablet. The Kobo's
	# own tools/fastfetch-capture.sh uses base64; the reMarkable's busybox has
	# no such applet at all - "base64: command not found", read on the unit on
	# 17 September 2026 - and the first run of this gate collected twenty-two
	# EMPTY files and measured the container instead. `od -v -b` is in that
	# busybox, it keeps the NUL the device tree model ends with, and it cannot
	# be confused with the #FILE markers.
	# shellcheck disable=SC2029,SC2086  # FACT_GLOBS expands on the device; the opts are a word list
	ssh -o BatchMode=yes ${LIBRA2_SSH_OPTS:-} "${target}" "
		for f in ${globs}; do
			[ -f \"\$f\" ] || continue
			printf '#FILE %s\n' \"\$f\"
			od -v -b \"\$f\" 2>/dev/null
		done
		printf '#UNAME %s\n' \"\$(uname -r)\"
	" >"${dest}/facts.od" || die "could not read the facts from ${target}"

	python3 "${here}/tools/remarkable-fastfetch-facts.py" "${dest}"
}

if [ -n "${facts_from}" ]; then
	[ -n "${facts_dir}" ] || facts_dir="${here}/out/remarkable-fastfetch-facts"
	fetch_facts "${facts_from}" "${facts_dir}"
fi
if [ "${facts_only}" = yes ]; then
	[ -n "${facts_dir}" ] || die "--facts-only with nothing to take: give --facts-from"
	log "snapshot in ${facts_dir}; send it to the build host and capture there"
	exit 0
fi

# The grid, from the launcher's own constants rather than from a number typed
# in here, and for THIS panel: 1404 px wide with the shared 1264 px UI scaled
# to fill it, which is what `termdraw::fit` is handed on both reMarkables.
grid="$(python3 "${here}/tools/term-geometry.py" --repo "${here}" --panel 1404 --scale-from 1264)" ||
	die "could not read the terminal's size out of the launcher's source"
cols="${grid% *}"
rows="${grid#* }"
[ -n "${cols}" ] && [ -n "${rows}" ] || die "term-geometry.py answered ${grid}, which is not a size"
log "the Terminal on this board is ${cols} columns by ${rows} rows"

args=(--root --privileged --env "FF_COLS=${cols}" --env "FF_ROWS=${rows}")
if [ -n "${facts_dir}" ]; then
	[ -d "${facts_dir}" ] || die "no such facts directory: ${facts_dir}"
	abs="$(cd -- "${facts_dir}" && pwd)"
	args+=(--mount "${abs}:/facts:ro" --env "FF_FACTS=/facts")
fi

# The build number and commit the staged build.txt would carry, computed the
# way tools/remarkable2-deploy.sh's stage() computes them: the container has no
# git, and a capture that said a different build from the payload built beside
# it would be worse than one that said none.
build_number="$(git -C "${here}" rev-list --count HEAD 2>/dev/null || echo 0)"
[ "${build_number}" -gt 0 ] 2>/dev/null ||
	die "could not count commits (git rev-list failed); the capture would be unlabelled"
commit="$(git -C "${here}" rev-parse --short HEAD 2>/dev/null || echo unknown)"
if [ -n "$(git -C "${here}" status --porcelain --untracked-files=no 2>/dev/null)" ]; then
	commit="${commit}-dirty"
fi
args+=(--env "FF_BUILD_NUMBER=${build_number}" --env "FF_COMMIT=${commit}")

in_container "${args[@]}" -- /repo/scripts/in-container/capture-fastfetch-remarkable.sh

log "done:"
log "  out/remarkable-fastfetch-capture/output.txt    what fastfetch printed"
log "  out/remarkable-fastfetch-capture/widths.txt    the line widths, against the grid"

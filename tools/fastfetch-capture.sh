#!/usr/bin/env bash
#
# fastfetch-capture.sh - run the built fastfetch under qemu-arm and check that
# what it prints fits the terminal.
#
# Runs on the Mac; the work happens in the build container
# (scripts/in-container/capture-fastfetch.sh). Nothing here touches a device
# except --facts-from, which reads a handful of /proc and /sys files over ssh
# and writes nothing at all.
#
#   ./tools/fastfetch-capture.sh
#       capture with whatever /proc and /sys the container has
#
#   ./tools/fastfetch-capture.sh --facts-from root@192.168.2.2
#       read the device's /proc and /sys first, and capture against those, so
#       the widths are the widths a reader will actually see
#
#   ./tools/fastfetch-capture.sh --facts out/fastfetch-facts
#       capture against a snapshot taken earlier
#
# WHY THE SNAPSHOT EXISTS. The binary is ARM and the bench is not, so it runs
# under qemu-arm; that emulates the instruction set and nothing else. Every
# number fastfetch prints comes from a file, and the files in the container are
# the container's - an aarch64 Linux VM with no panel, no battery and no
# device tree. Capturing that proves the binary runs and proves nothing about
# the shape of the output on the device, which is the whole question the
# terminal's grid asks. So the files themselves are copied over, read only,
# and the capture reads those.
#
# What is emulated and what is real is written into the capture's header, so
# nobody has to reconstruct it from this comment later.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${here}/lib/docker.sh"

facts_dir=""
facts_from=""

while [ $# -gt 0 ]; do
	case "$1" in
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

# The files the modules in etc/fastfetch/config.jsonc actually read. Named one
# by one rather than swept: a glob over /sys is a good way to read a file that
# blocks, and this list is also the documentation of what the config depends
# on.
FACT_GLOBS='
/proc/cpuinfo
/proc/meminfo
/proc/uptime
/proc/mounts
/sys/firmware/devicetree/base/model
/sys/devices/soc0/soc_id
/sys/devices/soc0/family
/sys/devices/soc0/revision
/sys/class/drm/*/enabled
/sys/class/drm/*/status
/sys/class/drm/*/modes
/sys/class/power_supply/*/type
/sys/class/power_supply/*/status
/sys/class/power_supply/*/present
/sys/class/power_supply/*/online
/sys/class/power_supply/*/technology
/sys/class/power_supply/*/voltage_now
/sys/class/power_supply/*/current_now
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
	# The remote side is busybox ash on the device. base64 keeps binary
	# attributes intact and cannot be confused with the #FILE markers.
	# LIBRA2_SSH_OPTS is for the session that has to name a key or a known
	# hosts file; the default is whatever the operator's ssh config says.
	# shellcheck disable=SC2029,SC2086  # FACT_GLOBS expands on the device; the opts are a word list
	ssh -o BatchMode=yes ${LIBRA2_SSH_OPTS:-} "${target}" "
		for f in ${globs}; do
			[ -f \"\$f\" ] || continue
			printf '#FILE %s\n' \"\$f\"
			base64 \"\$f\" 2>/dev/null
		done
		printf '#UNAME %s\n' \"\$(uname -r)\"
	" >"${dest}/facts.b64" || die "could not read the facts from ${target}"

	python3 - "${dest}" <<'PY'
import base64, os, sys

dest = sys.argv[1]
path = None
chunks = []
count = 0

def flush():
    global path, chunks, count
    if path is None:
        return
    out = os.path.join(dest, path.lstrip("/"))
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "wb") as f:
        f.write(base64.b64decode("".join(chunks)))
    count += 1
    path, chunks = None, []

with open(os.path.join(dest, "facts.b64"), "r", encoding="ascii") as f:
    for line in f:
        line = line.rstrip("\n")
        if line.startswith("#FILE "):
            flush()
            path = line[len("#FILE "):]
        elif line.startswith("#UNAME "):
            flush()
            with open(os.path.join(dest, "uname-release"), "w", encoding="ascii") as u:
                u.write(line[len("#UNAME "):] + "\n")
        elif path is not None:
            chunks.append(line)
flush()
print("==> %d files" % count)
PY
}

if [ -n "${facts_from}" ]; then
	[ -n "${facts_dir}" ] || facts_dir="${here}/out/fastfetch-facts"
	fetch_facts "${facts_from}" "${facts_dir}"
fi

args=(--root --privileged)
if [ -n "${facts_dir}" ]; then
	[ -d "${facts_dir}" ] || die "no such facts directory: ${facts_dir}"
	abs="$(cd -- "${facts_dir}" && pwd)"
	args+=(--mount "${abs}:/facts:ro" --env "FF_FACTS=/facts")
fi

# The build number, the way mainline/mkp1.sh computes it: the container has no
# git, and a capture that says a different build from the image built beside it
# would be worse than one that says none.
build_number="$(git -C "${here}" rev-list --count HEAD 2>/dev/null || echo 0)"
[ "${build_number}" -gt 0 ] 2>/dev/null ||
	die "could not count commits (git rev-list failed); the capture would be unlabelled"
commit="$(git -C "${here}" rev-parse --short HEAD 2>/dev/null || echo unknown)"
if [ -n "$(git -C "${here}" status --porcelain --untracked-files=no 2>/dev/null)" ]; then
	commit="${commit}-dirty"
fi
args+=(--env "FF_BUILD_NUMBER=${build_number}" --env "FF_COMMIT=${commit}")

in_container "${args[@]}" -- /repo/scripts/in-container/capture-fastfetch.sh

log "done:"
log "  out/fastfetch-capture/output.txt    what fastfetch printed"
log "  out/fastfetch-capture/widths.txt    the line widths, against the terminal's grid"

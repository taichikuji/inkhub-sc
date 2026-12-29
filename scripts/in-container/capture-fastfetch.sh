#!/usr/bin/env bash
#
# Runs INSIDE the build container, as root and privileged (it mounts), from
# tools/fastfetch-capture.sh.
#
# Unpacks out/rootfs.tar, brands it the way the p1 builder does, and runs its
# ARM fastfetch under qemu-arm against that tree - then measures what came
# back against the terminal's grid, which tools/term-geometry.py reads out of
# the launcher's own constants rather than taking on trust
# (docs/terminal-survey.md, mainline/src/libra2-launcher2/libra2-ui/src/term.rs).
#
# WHAT IS REAL HERE AND WHAT IS NOT
#
#   the binary        real: the one Buildroot built, out of out/rootfs.tar,
#                     ARM, static, run instruction by instruction by qemu-arm
#   the config        real: /etc/fastfetch/config.jsonc out of the same tar,
#                     with the logo regenerated from the tree
#   os-release        real: written by the same script the p1 build uses
#   /proc and /sys    the device's, when FF_FACTS names a snapshot taken by
#                     tools/fastfetch-capture.sh --facts-from; the container's
#                     otherwise, and the header of the capture says which
#   the process tree  always the container's, because a process has to be
#                     real to have a pid. This is the one thing a snapshot
#                     cannot supply, and it is what the Shell module reads.
#
# The mounts are per-file bind mounts over a real procfs rather than a
# directory of copies, because fastfetch reads /proc/<pid> as well as
# /proc/cpuinfo: a /proc with no process in it would break the Shell module
# for a reason that has nothing to do with the device.
set -euo pipefail

die() {
	printf 'capture-fastfetch: error: %s\n' "$*" >&2
	exit 1
}
say() {
	printf '==> %s\n' "$*"
}

repo=/repo
tar_in=/out/rootfs.tar
work=/build/fastfetch-capture
root="${work}/root"
out_dir=/out/fastfetch-capture
facts="${FF_FACTS:-}"

[ -f "${tar_in}" ] || die "${tar_in} is missing. Run ./build.sh rootfs first."
command -v qemu-arm-static >/dev/null 2>&1 ||
	die "qemu-arm-static is missing. Rebuild the build image: ./build.sh docker"

# Mounts made here must not outlive a failure, or the next run inherits them
# and the one after that unpacks a tar over a live procfs.
mounted=()
# shellcheck disable=SC2317  # it runs from the EXIT trap below, not from here
cleanup() {
	local i
	for ((i = ${#mounted[@]} - 1; i >= 0; i--)); do
		umount "${mounted[i]}" 2>/dev/null || true
	done
}
trap cleanup EXIT

rm -rf "${work}"
mkdir -p "${root}" "${out_dir}"
tar --extract --file "${tar_in}" --directory "${root}"

[ -x "${root}/usr/bin/fastfetch" ] ||
	die "the rootfs carries no /usr/bin/fastfetch. Rebuild it: ./build.sh rootfs"
[ -f "${root}/etc/fastfetch/config.jsonc" ] ||
	die "the rootfs carries no /etc/fastfetch/config.jsonc"

# The same two steps the p1 builder does, so the capture is of the image that
# would be flown rather than of the Buildroot tar.
version="$(tr -d '\n' <"${repo}/VERSION")"
"${repo}/scripts/in-container/write-os-release.sh" \
	"${root}" \
	"${repo}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name" \
	"${version}" "${FF_BUILD_NUMBER:-}" >/dev/null ||
	die "could not write os-release into the capture tree"
python3 "${repo}/tools/gen-fastfetch-logo.py" --repo "${repo}" \
	--out "${root}/etc/fastfetch/logo.txt" >/dev/null ||
	die "the logo would not generate"
install -m 0644 \
	"${repo}/br2-external/board/kobo/libra2/rootfs-overlay/etc/fastfetch/config.jsonc" \
	"${root}/etc/fastfetch/config.jsonc"

# /etc/libra2-linux-release carries the build number the Build module prints,
# and out/rootfs.tar's copy predates this build number the same way its
# os-release does.
if [ -n "${FF_BUILD_NUMBER:-}" ]; then
	sed -i '/^LIBRA2_LINUX_BUILD_NUMBER=/d; /^LIBRA2_LINUX_COMMIT=/d' \
		"${root}/etc/libra2-linux-release"
	printf 'LIBRA2_LINUX_BUILD_NUMBER="%s"\nLIBRA2_LINUX_COMMIT="%s"\n' \
		"${FF_BUILD_NUMBER}" "${FF_COMMIT:-unknown}" \
		>>"${root}/etc/libra2-linux-release"
fi

# The card's mountpoint has to exist for the Card module to have anything to
# stat. What it reports here is the CONTAINER's filesystem, not the device's -
# there is no p3 on this bench - so that line's numbers are the harness's and
# only its shape is the device's. The width, which is what this capture is
# for, is the same either way.
mkdir -p "${root}/mnt/onboard"

cp /usr/bin/qemu-arm-static "${root}/qemu-arm-static"

# --- /proc and /sys -----------------------------------------------------------

mkdir -p "${root}/proc" "${root}/sys"

facts_note="the container's own /proc and /sys"
if [ -n "${facts}" ]; then
	[ -d "${facts}" ] || die "FF_FACTS is set to ${facts}, which is not a directory"
	[ -d "${facts}/sys" ] || die "${facts} holds no sys/ - retake it with --facts-from"

	# /proc is a DIRECTORY OF COPIES here, not a mounted procfs, and the
	# trade is stated rather than hidden. Mounting the real one gives the
	# Shell module a process tree to walk and gives every other module the
	# container's numbers: a mount list with no /mnt/onboard in it, a
	# meminfo for 16 GB of build machine. Copies give the device's numbers
	# to Memory, Uptime, Card, Root and the Battery, and leave the Shell
	# module with nothing to read, which it says out loud. Nine device-shaped
	# lines against one, so: copies.
	cp -a "${facts}/proc/." "${root}/proc/" 2>/dev/null ||
		die "${facts} holds no proc/ - retake it with --facts-from"

	# /sys is a plain copy either way: nothing in it is a pid.
	mount --bind "${facts}/sys" "${root}/sys" ||
		die "could not bind the snapshot's /sys"
	mounted+=("${root}/sys")

	facts_note="the dev unit's /proc and /sys, snapshot in ${facts}; no process tree, so the Shell module has nothing to read"
	if [ -f "${facts}/uname-release" ]; then
		# qemu-arm answers uname(2) itself, so the kernel release is a
		# setting rather than a file. Without this the Kernel module would
		# report the container host's kernel, which is not even the same
		# architecture.
		QEMU_UNAME="$(tr -d '\n' <"${facts}/uname-release")"
		export QEMU_UNAME
	fi
else
	mount -t proc proc "${root}/proc" || die "could not mount /proc in the capture tree"
	mounted+=("${root}/proc")
	mount --bind /sys "${root}/sys" || die "could not bind /sys in the capture tree"
	mounted+=("${root}/sys")
fi
say "facts: ${facts_note}"

# --- the run ------------------------------------------------------------------

raw="${out_dir}/output.raw"
set +e
chroot "${root}" /qemu-arm-static /usr/bin/fastfetch >"${raw}" 2>"${out_dir}/stderr.txt"
rc=$?
set -e
[ "${rc}" -eq 0 ] || {
	sed 's/^/    /' "${out_dir}/stderr.txt" >&2
	die "fastfetch exited ${rc}"
}

# --- the measurement ----------------------------------------------------------

# The terminal, from the launcher's own constants rather than from a number
# typed in here. ROWS stopped being a literal in round 7h - the key strip took
# a row of the panel and the grid gave the height back, 21 to 17 - so
# tools/term-geometry.py resolves the arithmetic and fails loudly if it ever
# cannot.
grid="$(python3 "${repo}/tools/term-geometry.py" --repo "${repo}")" ||
	die "could not read the terminal's size out of the launcher's source"
cols="${grid% *}"
rows="${grid#* }"
if [ -z "${cols}" ] || [ -z "${rows}" ]; then
	die "term-geometry.py answered ${grid}, which is not a size"
fi

set +e
python3 - "${raw}" "${out_dir}/output.txt" "${out_dir}/widths.txt" "${cols}" "${rows}" \
	"${facts_note}" <<'PY'
import re
import sys

raw_path, text_path, widths_path, cols, rows, note = sys.argv[1:7]
cols, rows = int(cols), int(rows)

with open(raw_path, "rb") as f:
    raw = f.read().decode("utf-8", "replace")

# Escape sequences are not characters on the panel. The terminal parses them
# and drops the colour ones (term.rs), so the width a reader sees is the width
# with them removed.
csi = re.compile(r"\x1b\[[0-9;?]*[a-zA-Z]|\x1b[()][A-Za-z0-9]|\x1b[=>]")
lines = [csi.sub("", line).rstrip() for line in raw.split("\n")]
while lines and not lines[-1]:
    lines.pop()

with open(text_path, "w", encoding="utf-8") as f:
    f.write("".join(line + "\n" for line in lines))

widest = max((len(line) for line in lines), default=0)
over = [(i + 1, len(line)) for i, line in enumerate(lines) if len(line) > cols]

with open(widths_path, "w", encoding="utf-8") as f:
    f.write("terminal: %d columns by %d rows (term.rs)\n" % (cols, rows))
    f.write("facts:    %s\n" % note)
    f.write("output:   %d lines, widest %d columns\n" % (len(lines), widest))
    f.write("\n")
    for i, line in enumerate(lines):
        f.write("%2d %3d %s\n" % (i + 1, len(line), line))
    f.write("\n")
    if over:
        f.write("OVER %d COLUMNS: %s\n" % (cols, ", ".join(
            "line %d at %d" % (n, w) for n, w in over)))
    else:
        f.write("every line fits %d columns\n" % cols)
    if len(lines) > rows:
        f.write("OVER %d ROWS: %d lines\n" % (rows, len(lines)))
    else:
        f.write("the whole of it fits %d rows\n" % rows)

print("==> %d lines, widest %d columns, against %dx%d" % (len(lines), widest, cols, rows))
if over or len(lines) > rows:
    sys.exit(1)
PY
capture_rc=$?
set -e

rm -f "${raw}"
say "capture: ${out_dir}/output.txt"
say "widths:  ${out_dir}/widths.txt"
exit "${capture_rc}"

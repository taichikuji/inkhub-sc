#!/usr/bin/env bash
#
# Runs INSIDE the build container, as root and privileged (it mounts), from
# tools/remarkable-fastfetch-capture.sh.
#
# Lays the payload's fastfetch, its config, its logo and its build.txt out at
# the tree the deploy installs, runs the ARM binary under qemu-arm against the
# tablet's own /proc and /sys, and measures what came back against the
# Terminal's grid on this board, which the caller reads out of the launcher's
# source and passes in as FF_COLS and FF_ROWS.
#
# IT DOES NOT CHROOT, and that is the difference from the Kobo's
# scripts/in-container/capture-fastfetch.sh. The Kobo's binary is static musl,
# so a chroot with nothing in it runs it; this one is the upstream glibc
# release, and the five command modules fork /bin/sh, so a chroot would need an
# ARM shell in it and there is none in this image. Instead qemu-arm is pointed
# at the cross toolchain's armhf runtime with QEMU_LD_PREFIX, the container's
# own native /bin/sh serves the command modules, and the device's facts are
# bind-mounted over the container's - per file for /proc, so the process tree
# the Shell module walks is still a real one, and whole for /sys.
#
# WHAT IS REAL HERE AND WHAT IS NOT
#
#   the binary        real: the upstream linux-armv7l release the payload
#                     carries, ARM, run instruction by instruction by qemu-arm
#   the config        real: the same tools/remarkable-fastfetch/config.jsonc
#                     the payload stages, with the root substituted the way
#                     stage() substitutes it, and FOUND THE WAY THE TERMINAL
#                     FINDS IT - through XDG_CONFIG_HOME, with no --config
#   the logo          real: generated from the splash mark by the assets script
#   build.txt         written here the way stage() writes it, from FF_*
#   /proc and /sys    the tablet's, when FF_FACTS names a snapshot taken by
#                     --facts-from; the container's otherwise, and the header
#                     of the capture says which
#   the loader        the CONTAINER's armhf glibc, not the tablet's 2.39. The
#                     binary's highest requirement is GLIBC_2.34, so an older
#                     loader fails loudly here rather than silently; what it
#                     cannot prove is anything about 2.39 in particular, and
#                     mainline/fastfetch.lock carries that argument.
#   the Home line     the CONTAINER's filesystem. statvfs is a syscall and not
#                     a file, so a snapshot cannot supply it; the line's SHAPE
#                     is the device's and its numbers are the harness's, which
#                     is what this capture is for.
set -euo pipefail

die() {
	printf 'capture-fastfetch-remarkable: error: %s\n' "$*" >&2
	exit 1
}
say() {
	printf '==> %s\n' "$*"
}

repo=/repo
assets=/out/remarkable-fastfetch-assets
out_dir=/out/remarkable-fastfetch-capture
facts="${FF_FACTS:-}"
# NO APOSTROPHE IN EITHER MESSAGE, and it is not a style rule. Bash reads the
# word of a ${var:?word} expansion with its own quoting rules even inside
# double quotes, so a lone apostrophe opens a quote that runs on to the next
# one: "the Terminal's columns" on the first line paired with the apostrophe
# on the second and swallowed the whole of the second assignment, which then
# read as an unbound variable forty lines further down.
cols="${FF_COLS:?FF_COLS is the number of columns the Terminal has, and this capture will not guess}"
rows="${FF_ROWS:?FF_ROWS is the number of rows the Terminal has, and this capture will not guess}"

# The tree the payload installs into, which is the root the staged config names.
tree=/home/root/inkhub-dev

mounted=()
# shellcheck disable=SC2317  # it runs from the EXIT trap below, not from here
cleanup() {
	local i
	for ((i = ${#mounted[@]} - 1; i >= 0; i--)); do
		umount "${mounted[i]}" 2>/dev/null || true
	done
}
trap cleanup EXIT

[ -x "${assets}/fastfetch" ] ||
	die "${assets}/fastfetch is missing. Run tools/remarkable-fastfetch-assets.sh first."
[ -f "${assets}/logo.txt" ] || die "${assets}/logo.txt is missing."
command -v qemu-arm-static >/dev/null 2>&1 ||
	die "qemu-arm-static is missing. Rebuild the build image: ./build.sh docker"
[ -f /usr/arm-linux-gnueabihf/lib/ld-linux-armhf.so.3 ] ||
	die "this image has no armhf runtime, so a dynamic ARM binary cannot be run here"

# A FILESYSTEM AT /home, so the Home line has something to measure. On the
# tablet /home is /dev/mmcblk2p4 and the whole InkHub tree is on it; in this
# container it is an ordinary directory of the image, and fastfetch's disk
# module reports what is MOUNTED. A tmpfs gives the line a mount to find. Its
# numbers are the harness's - statvfs is a syscall and no snapshot can supply
# one - and only the line's shape is the device's, which is what this capture
# is for.
mkdir -p /home
if ! mountpoint -q /home 2>/dev/null; then
	mount -t tmpfs tmpfs /home || die "could not mount a tmpfs at /home"
	mounted+=(/home)
fi

rm -rf "${tree}"
mkdir -p "${tree}/bin" "${tree}/share/fastfetch" "${out_dir}"
install -m755 "${assets}/fastfetch" "${tree}/bin/fastfetch"
install -m644 "${assets}/logo.txt" "${tree}/share/fastfetch/logo.txt"
# The config, with the install root written into its logo path exactly as
# tools/remarkable2-deploy.sh's stage() writes it.
sed "s|@INKHUB_ROOT@|${tree}|g" "${repo}/tools/remarkable-fastfetch/config.jsonc" \
	>"${tree}/share/fastfetch/config.jsonc"
# And build.txt, the same two lines stage() writes.
printf 'INKHUB_OS="%s %s"\nINKHUB_BUILD="%s (%s)"\n' \
	"$(cat "${repo}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name")" \
	"$(tr -d '\n' <"${repo}/VERSION")" \
	"${FF_BUILD_NUMBER:-0}" "${FF_COMMIT:-unknown}" \
	>"${tree}/share/fastfetch/build.txt"

facts_note="the container's own /proc and /sys"
if [ -n "${facts}" ]; then
	[ -d "${facts}" ] || die "FF_FACTS is set to ${facts}, which is not a directory"
	[ -d "${facts}/sys" ] || die "${facts} holds no sys/ - retake it with --facts-from"
	[ -d "${facts}/proc" ] || die "${facts} holds no proc/ - retake it with --facts-from"
	# THE SNAPSHOT IS COPIED OFF THE SHARED MOUNT FIRST. /facts is the
	# laptop directory shared into this container, and a bind mount whose
	# SOURCE is on that share reads back empty inside the container: the
	# first run of this gate got "MemTotal not found in /proc/meminfo" and a
	# CPU line of " @ 0 MHz" from files that are 1 KB on the disk outside. A
	# copy onto the container's own filesystem binds correctly.
	local_facts=/build/remarkable-fastfetch-facts
	rm -rf "${local_facts}"
	mkdir -p "${local_facts}"
	cp -a "${facts}/." "${local_facts}/"
	# PER FILE FOR /proc, so the process tree stays a real one: the Shell
	# module walks /proc/<pid> and a directory of copies has no pid in it.
	for f in "${local_facts}"/proc/*; do
		[ -f "${f}" ] || continue
		name="$(basename "${f}")"
		# NOT /proc/mounts, AND IT WOULD HAVE FAILED IN SILENCE. It is a
		# symlink to /proc/self/mounts, so a bind over it lands on this
		# shell's own per-process file and every other process still sees
		# the container's table. The mount table is collected because it
		# documents the tablet, and nothing here reads it: the Home line
		# below is a statvfs, which is a syscall and not a file.
		[ "${name}" = mounts ] && continue
		target="/proc/${name}"
		[ -f "${target}" ] || continue
		mount --bind "${f}" "${target}" || die "could not bind ${target}"
		mounted+=("${target}")
	done
	# And whole for /sys: nothing in it is a pid.
	mount --bind "${local_facts}/sys" /sys || die "could not bind the snapshot's /sys"
	mounted+=(/sys)
	facts_note="the tablet's /proc and /sys, snapshot in ${facts}"
	if [ -f "${facts}/uname-release" ]; then
		# qemu-arm answers uname(2) itself, so the kernel release is a
		# setting rather than a file. Without this the Kernel module would
		# report the container host's kernel, which is not even the same
		# architecture.
		QEMU_UNAME="$(tr -d '\n' <"${facts}/uname-release")"
		export QEMU_UNAME
	fi
fi
say "facts: ${facts_note}"

# THE ENVIRONMENT THE TERMINAL GIVES A SHELL, from
# inkhub_platform::shell_env: the tree's bin first on the PATH, the root
# nameable, and XDG_CONFIG_HOME pointing at share so fastfetch finds its own
# config with nothing on the command line. No --config below, deliberately:
# the discovery is half of what this capture proves.
export QEMU_LD_PREFIX=/usr/arm-linux-gnueabihf
export INKHUB_REMARKABLE_ROOT="${tree}"
export XDG_CONFIG_HOME="${tree}/share"
export PATH="${tree}/bin:${PATH}"
export HOME=/home/root
export TERM=xterm

raw="${out_dir}/output.raw"
set +e
qemu-arm-static "${tree}/bin/fastfetch" >"${raw}" 2>"${out_dir}/stderr.txt"
rc=$?
set -e
[ "${rc}" -eq 0 ] || {
	sed 's/^/    /' "${out_dir}/stderr.txt" >&2
	die "fastfetch exited ${rc}"
}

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
# A module that could not answer says so on its own line, and a capture with
# one of those in it has not proved the thing it was run for.
# A module that could not answer says one of these, and every one of them has
# been seen on this page while it was being built: "unknown" is fastfetch's own
# word, "No result generated" is what a command module that exited non-zero
# leaves, "No disks found" is the disk module with nothing mounted under the
# folder it was given, and "not found" is a reader that could not find its
# field. Any of them and the capture has not proved the thing it was run for.
MISSES = ("unknown", "error", "no result generated", "no disks found", "not found")
unknown = [(i + 1, line) for i, line in enumerate(lines)
           if any(miss in line.lower() for miss in MISSES)]

with open(widths_path, "w", encoding="utf-8") as f:
    f.write("terminal: %d columns by %d rows (termdraw::fit on a 1404 px panel)\n" % (cols, rows))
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
    if unknown:
        f.write("A MODULE COULD NOT ANSWER: %s\n" % ", ".join(
            "line %d" % n for n, _ in unknown))
    else:
        f.write("every module answered\n")

print("==> %d lines, widest %d columns, against %dx%d" % (len(lines), widest, cols, rows))
if over or len(lines) > rows or unknown:
    sys.exit(1)
PY
capture_rc=$?
set -e

rm -f "${raw}"
say "capture: ${out_dir}/output.txt"
say "widths:  ${out_dir}/widths.txt"
exit "${capture_rc}"

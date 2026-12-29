#!/usr/bin/env bash
#
# scripts/fetch-koreader.sh - download and assemble the KOReader app payload.
#
# Round 5c-2 (docs/koreader-port.md). KOReader is ~42 MB compressed and the
# repository never carries it: git holds only this script (the pins), the
# app wrapper, and the patches (mainline/apps/koreader/). This script puts
# a ready-to-bundle payload into the gitignored download cache
#
#     out/dl/koreader/app-tree/
#         koreader/   the unpacked, patched koreader-kobo release
#         glibc/      the nine-file glibc runtime the loader needs
#         koreader-seed/home/   KOReader's first start, done here once so a
#                     fresh device does not have to do it (round 12c;
#                     scripts/in-container/build-koreader-seed.sh)
#         .libra2-payload   the stamp build-p1-image.sh verifies
#
# and scripts/in-container/build-p1-image.sh packs it into out/koreader.img,
# an ext4 image for the CARD, when the cache is present (and SKIPS the app,
# loudly, when it is not - the p1 image stays buildable without network; only
# this script needs it). Round 25 moved it off p1: the app was 90 MiB of a
# 256 MiB partition, docs/apps.md section 2 has the argument.
#
# Every input is pinned by sha256. The glibc runtime exists because the p1
# rootfs is static musl with no dynamic loader, while the KOReader Kobo
# release is a glibc-dynamic tree (interp /lib/ld-linux-armhf.so.3); the
# runtime rides INSIDE the app directory and the wrapper invokes the loader
# explicitly (DEVIATIONS round 5c-2 has the argument).
#
# Usage: scripts/fetch-koreader.sh          (from anywhere; cache in REPO/out)
#        OUT=/elsewhere scripts/fetch-koreader.sh
set -euo pipefail

repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"

# Sourced BEFORE this file's own die/say, not after, so those two stay this
# script's. What is wanted from the two is DOCKER_IMAGE and the container
# checks, for the first-start seed step at the bottom: the name of the build
# container is decided in one place for the whole tree.
# shellcheck source=lib/common.sh
. "${repo}/lib/common.sh"
# shellcheck source=lib/docker.sh
. "${repo}/lib/docker.sh"

die() {
	printf 'fetch-koreader: error: %s\n' "$*" >&2
	exit 1
}
say() {
	printf '==> %s\n' "$*"
}

out="${OUT:-${repo}/out}"
cache="${out}/dl/koreader"
appsrc="${repo}/mainline/apps/koreader"

# --- the pins ----------------------------------------------------------------

# The KOReader release. The koreader-kobo zip (NOT kobov5: that one targets
# Kobo's 5.x loader environment) is the glibc/armhf build for the NXP-era
# devices, the Libra 2 among them. Size and hash measured from the GitHub
# release asset on this bench, 2026-08-31.
KOREADER_VERSION=v2026.07.1
KOREADER_ZIP="koreader-kobo-${KOREADER_VERSION}.zip"
KOREADER_URL="https://github.com/koreader/koreader/releases/download/${KOREADER_VERSION}/${KOREADER_ZIP}"
KOREADER_SHA256=0f36a62ce73b12516f969e4ad7862cc06920afb03c7bd4db29a0d990bdd84b2f
KOREADER_SIZE=42370936

# The glibc runtime, Debian bookworm armhf (ARMv7+VFPv3 baseline, the same
# floor as this project's Cortex-A9 toolchains). The shipped binaries were
# built against a far older glibc (max versioned symbol GLIBC_2.12, measured
# with readelf -V across luajit + libs/), so 2.36 satisfies them with room.
DEB_BASE="https://deb.debian.org/debian"
DEBS="\
libc6_2.36-9+deb12u14_armhf.deb pool/main/g/glibc 758c68b92654747025b48476a45c315bf16df1321224abdd9be672bfd120be45
libgcc-s1_12.2.0-14+deb12u1_armhf.deb pool/main/g/gcc-12 f58562bf01efd6112b914182147ee149e0d4c90869046e31844da8803669eeb3
libcrypt1_4.4.33-2_armhf.deb pool/main/libx/libxcrypt 6bb061a2279a27ff61791cda6edc8925455e5423e475e5e6c41ad7e04d8efc3c"

# The complete external NEEDED closure of every ELF in the release tree
# (computed with readelf -d over all 1044 files; everything else resolves
# inside the release's own libs/). Nine sonames, all from the three debs.
GLIBC_FILES="ld-linux-armhf.so.3 libc.so.6 libm.so.6 libdl.so.2 \
libpthread.so.0 librt.so.1 libutil.so.1 libcrypt.so.1 libgcc_s.so.1"

# THE SIMPLEUI PLUGIN IS GONE, AND ROUND 25 IS WHY THIS PARAGRAPH IS HERE.
#
# From round 7j until round 25 this script staged simpleui.koplugin 2.7.0 into
# the payload, pinned by sha256 in mainline/apps/koreader/payload.conf, with
# its MIT LICENSE fetched separately so the notice travelled with the copies.
# It was KOReader's home screen on this device, and our own Home and My
# Library do that job now (the owner's ruling, 2026-09-04). It was also 7 MB
# of a 90 MB payload on a 256 MiB partition, and 1.7 s of a 5.9 s warm launch
# (DEVIATIONS 350's middle row).
#
# What did NOT leave with it: three seeded settings that were written from
# inside the plugin because that was the one function in the payload that ran
# once per start. Every one of them is KOReader's own key - the flashing
# menus, the plugins that cannot do anything here, and the sleep screen - so
# patches 0016, 0017 and 0019 kept them and moved them into a file of ours,
# frontend/libra2seed.lua, called from reader.lua. docs/koreader-port.md
# section 8 is the record of the removal.
#
# payload.conf is still read, for the seed directory the p1 build and the
# wrapper both need to agree on, and now for the card image name as well.
pinconf="${appsrc}/payload.conf"
[ -f "${pinconf}" ] || die "no ${pinconf} - the payload's own keys live there"
#
# pin_of never dies: a `die` inside a command substitution exits the SUBSHELL
# and leaves the parent running with an empty variable, which is the silent
# fallback this project does not allow. So it prints whatever it found and the
# emptiness is checked out here, where exit 1 means exit.
pin_of() { # pin_of KEY  - read one KEY=value out of payload.conf
	sed -n "s/^$1=//p" "${pinconf}" | head -1
}

# --- tools -------------------------------------------------------------------

command -v curl >/dev/null 2>&1 || die "no curl on this machine"
command -v patch >/dev/null 2>&1 || die "no patch on this machine"
extract_zip() { # extract_zip ZIP DESTDIR
	if command -v bsdtar >/dev/null 2>&1; then
		bsdtar -xf "$1" -C "$2"
	elif command -v unzip >/dev/null 2>&1; then
		unzip -q "$1" -d "$2"
	else
		die "need bsdtar or unzip to unpack $(basename "$1")"
	fi
}
command -v bsdtar >/dev/null 2>&1 ||
	die "no bsdtar on this machine (needed to unpack the .deb payloads)"

sha_of() {
	if command -v sha256sum >/dev/null 2>&1; then
		sha256sum "$1" | cut -d' ' -f1
	else
		shasum -a 256 "$1" | cut -d' ' -f1 # the Mac spelling
	fi
}

fetch_pinned() { # fetch_pinned URL DEST SHA256
	if [ ! -f "$2" ]; then
		say "fetching $(basename "$2")"
		curl --fail --location --silent --show-error --retry 3 \
			--output "$2.part" "$1" || {
			rm -f "$2.part"
			die "download failed: $1"
		}
		mv "$2.part" "$2"
	fi
	got="$(sha_of "$2")"
	[ "${got}" = "$3" ] || {
		rm -f "$2"
		die "sha256 mismatch for $(basename "$2"): expected $3, got ${got} (bad download removed; re-run)"
	}
	say "sha256 ok: $(basename "$2")"
}

# --- download ----------------------------------------------------------------

mkdir -p "${cache}/debs"
fetch_pinned "${KOREADER_URL}" "${cache}/${KOREADER_ZIP}" "${KOREADER_SHA256}"
zip_bytes="$(wc -c <"${cache}/${KOREADER_ZIP}" | tr -d ' ')"
[ "${zip_bytes}" = "${KOREADER_SIZE}" ] ||
	die "${KOREADER_ZIP} is ${zip_bytes} bytes, the pin says ${KOREADER_SIZE}"

while read -r name pool sha; do
	[ -n "${name}" ] || continue
	fetch_pinned "${DEB_BASE}/${pool}/${name}" "${cache}/debs/${name}" "${sha}"
done <<<"${DEBS}"

# --- assemble ----------------------------------------------------------------

# Always assembled fresh from the verified archives: the tree is a cache,
# never an editing surface, so a re-run heals any local damage.
tree="${cache}/app-tree"
say "assembling ${tree} (fresh)"
rm -rf "${tree}" "${tree}.tmp"
mkdir -p "${tree}.tmp"

extract_zip "${cache}/${KOREADER_ZIP}" "${tree}.tmp"
[ -f "${tree}.tmp/koreader/reader.lua" ] ||
	die "the zip did not yield koreader/reader.lua"
[ -f "${tree}.tmp/koreader/luajit" ] || die "the zip did not yield koreader/luajit"

# NOTHING IS STAGED INTO plugins/ ANY MORE, AND THAT IS ROUND 25.
#
# From round 7j until round 25 the SimpleUI plugin was unpacked here, before
# the patch loop rather than after it, because patches in the series changed
# its files and -p1 needs the target on disk. Every one of those patches has
# either gone with the plugin (0011's update check, 0013's first start) or
# been re-aimed at KOReader itself (0016, 0017, 0019), so the loop below runs
# against the release tree alone and nothing is laid into plugins/ at all.
#
# What that leaves in the payload is 37 plugins, all of them upstream's:
# koreader-kobo v2026.07.1 ships 37 and this script prunes none of them
# (see the paragraph below autosuspend). 26 are seeded off by patch 0017 and
# 11 are on.
plugin_dir="${tree}.tmp/koreader/plugins"
[ -d "${plugin_dir}" ] || die "the release tree has no koreader/plugins directory"
[ ! -d "${plugin_dir}/simpleui.koplugin" ] ||
	die "the release tree carries a simpleui.koplugin, which round 25 took out
of this payload (docs/koreader-port.md section 8). Nothing here stages one, so
this is a stale cache: rm -rf ${cache}/app-tree and run this again."

# The patches, in order, -p1 against the koreader/ tree. Shipping them as
# files in the app dir and applying at assembly is the round's rule: git
# carries the change and its argument, never the patched blob.
for p in "${appsrc}/patches/"*.patch; do
	[ -f "${p}" ] || die "no patches found under ${appsrc}/patches"
	say "applying $(basename "${p}")"
	patch --silent -p1 -d "${tree}.tmp/koreader" <"${p}" ||
		die "$(basename "${p}") did not apply - the release moved under the pin?"
done

# What patch leaves behind. A REJECTED hunk is a failure and patch has
# already exited non-zero for it above; a .rej would only survive that if
# some future patch call stopped checking, so it is checked once here. A
# .orig backup is NOT a failure: patch writes one whenever a hunk lands at
# an offset, which is ordinary in a series where our own earlier patches
# move the line numbers under the later ones. It is dead weight all the
# same, and the tree it sits in is the tree that gets bundled onto the
# device, so it is swept rather than shipped.
#
# Neither check is a pipeline on purpose: `find ... | grep -q` reports 141
# through pipefail on the very run that FOUND something, which is the
# silent false pass of DEVIATIONS 208/210.
rejects="$(find "${tree}.tmp/koreader" -name '*.rej')"
[ -z "${rejects}" ] || die "hunks were rejected: ${rejects}"
find "${tree}.tmp/koreader" -name '*.orig' -delete

# NOTHING IS PRUNED, AND ROUND 17a IS WHY THIS PARAGRAPH IS STILL HERE.
#
# From round 5c-2 until round 17a this script deleted
# plugins/autosuspend.koplugin from the assembled tree. The reason was the one
# patch 0010 gave for canSuspend = no: suspend on the mainline kernel was
# unvalidated, power management was an explicitly parked round (DEVIATIONS
# 172), and an idle timer inside the reader would have been the one thing
# capable of experimenting on the field unit without anybody asking it to.
#
# That premise is answered. Since build 284 the device suspends to RAM and the
# power key wakes it (DEVIATIONS 376), and round 17a hands sleep inside a book
# to KOReader, where every other Kobo already keeps it (DEVIATIONS 377, patch
# 0018). autosuspend.koplugin is that timer, so it ships, on, and
# koreader-launch.sh writes its two timeouts from power.conf before every
# start - the reader sets "Sleep after" and "Power off after" once, on the
# launcher's Energy saving rows, and the book obeys the same two numbers.
#
# The plugin gates itself on Device:canSuspend() at the top of its main.lua and
# returns { disabled = true } when that is false, so the OLD behaviour needed
# no prune either: 0010's line alone would have kept it inert. The prune was
# belt and braces on a round that could not afford a mistake, and it is worth
# recording that it is gone deliberately and not by accident, because an empty
# plugins directory is a hard thing to notice.
say "no plugin is pruned: autosuspend.koplugin ships and is on (round 17a)"
[ -d "${tree}.tmp/koreader/plugins/autosuspend.koplugin" ] ||
	die "the release tree has no plugins/autosuspend.koplugin - the idle timers inside a book have nothing to configure"

# The glibc runtime: unpack each deb's data member and keep exactly the
# closure files, symlinks dereferenced (p1 could carry symlinks, but nine
# real files survive any future cp/tar step without a -a to remember).
say "staging the glibc runtime"
mkdir -p "${tree}.tmp/glibc" "${tree}.tmp/.debx"
for d in "${cache}/debs/"*.deb; do
	member="$(bsdtar -tf "${d}" | grep '^data\.tar' | head -1)"
	[ -n "${member}" ] || die "no data member in ${d}"
	bsdtar -xf "${d}" -O "${member}" | bsdtar -xf - -C "${tree}.tmp/.debx" ||
		die "could not unpack ${d}"
done
for f in ${GLIBC_FILES}; do
	src="${tree}.tmp/.debx/lib/arm-linux-gnueabihf/${f}"
	[ -e "${src}" ] || die "closure file ${f} is not in the debs"
	cp -L "${src}" "${tree}.tmp/glibc/${f}" || die "copy failed: ${f}"
	chmod 0755 "${tree}.tmp/glibc/${f}"
done
rm -rf "${tree}.tmp/.debx"

# The loader must agree with the interp every shipped binary asks for.
interp_probe="$(head -c 4096 "${tree}.tmp/koreader/luajit" | strings | grep -m1 'ld-linux' || true)"
[ "${interp_probe}" = "/lib/ld-linux-armhf.so.3" ] ||
	die "luajit's interp is '${interp_probe}', not /lib/ld-linux-armhf.so.3 - the runtime recipe no longer fits"

{
	echo "LIBRA2_KOREADER_VERSION=${KOREADER_VERSION}"
	echo "LIBRA2_KOREADER_ZIP_SHA256=${KOREADER_SHA256}"
	echo "LIBRA2_KOREADER_PLUGINS=$(find "${tree}.tmp/koreader/plugins" -maxdepth 1 -name '*.koplugin' | wc -l | tr -d ' ')"
	echo "LIBRA2_KOREADER_ASSEMBLED=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
} >"${tree}.tmp/.libra2-payload"

mv "${tree}.tmp" "${tree}"

# --- the first-start seed (round 12c) ----------------------------------------
#
# The payload is not finished until KOReader's first start has been done in it.
# DEVIATIONS 350 measured 23 seconds for the first start after a card wipe
# against 5.9 warm; this round counted 104 settings flushes on that first start
# against 5 with the seed in place. scripts/in-container/build-koreader-seed.sh
# runs that first start here, once, and keeps what it produced.
#
# IT RUNS IN THE BUILD CONTAINER AND THIS SCRIPT IS THE ONLY THING THAT NEEDS
# TO KNOW IT. The step runs the payload's own ARM luajit, so it needs
# qemu-arm-static, which lives in docker/Dockerfile and not on a Mac.
#
# `docker run` written out here rather than lib/docker.sh's in_container:
# in_container mounts the repository's own out/ at /out and this script
# documents OUT=/elsewhere, so the one mount that has to follow the variable is
# exactly the one in_container fixes. The image name and the two checks come
# from lib/, so there is still one place that decides what the container is
# called.
#
# No fallback if docker is missing. A payload without a seed is a payload that
# quietly costs the reader 17 seconds on a device nobody would think to blame
# the download script for.
require_docker
require_container_image "${DOCKER_IMAGE}"
say "doing KOReader's first start once, in the build container"
docker run --rm \
	--volume "${repo}:/repo" \
	--volume "${out}:/out" \
	--workdir /repo \
	"${DOCKER_IMAGE}" \
	/repo/scripts/in-container/build-koreader-seed.sh "/out/dl/koreader/app-tree" ||
	die "the first-start seed step failed; the payload is not usable without it"

seed_rel="$(pin_of PAYLOAD_SEED_DIR)"
[ -n "${seed_rel}" ] || die "${pinconf} names no PAYLOAD_SEED_DIR="
[ -f "${tree}/${seed_rel}/home/settings.reader.lua" ] ||
	die "the seed step reported success but ${tree}/${seed_rel}/home has no settings.reader.lua"

kib="$(du -sk "${tree}" | cut -f1)"
say "payload ready: ${tree} (${kib} KiB)"
say "next: ./mainline/mkp1.sh packs it into out/koreader.img for the card"
say "  (round 25: the app is not on p1 any more, docs/apps.md section 2);"
say "  without this cache the build makes no image and still succeeds."

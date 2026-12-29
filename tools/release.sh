#!/usr/bin/env bash
#
# tools/release.sh - build, sign and publish a release.
#
# One script from a clean checkout to a DRAFT GitHub release. It never
# publishes: gh is called with --draft and nothing here can flip that. A
# person opens the draft, reads it, and presses the button, and only then does
# any device see it - GitHub's releases/latest/download URL, which is what
# /usr/sbin/libra2-update asks, resolves to the newest NON-draft release.
#
#   tools/release.sh keygen              make the signing keys, once, ever
#   tools/release.sh stage               bundle, manifest and signature
#   tools/release.sh publish             the draft, from a staged release
#   tools/release.sh release             stage then publish (the usual one)
#   tools/release.sh release --dry-run   everything except gh
#
# The runbook, including what to do the first time and how key rotation
# works, is docs/releasing.md.
#
# WHAT A RELEASE IS. Five payloads and a description of them:
#
#   p1.ext4.xz       the rootfs image, xz -6. 256 MiB becomes about 49 MB
#   kernel-slot.img  the NTX header sector plus the zImage, as one blob, so
#                    the device writes it with one seek
#   dtb.bin          the device tree body
#   dtb-hdr.bin      its header sector, which is the gate U-Boot checks on
#                    every boot and therefore the LAST thing written
#   koreader.img.xz  the reader, as an ext4 image for the CARD rather than for
#                    a partition (round 25, docs/apps.md section 2). It is the
#                    one payload that is not written to the device's own
#                    storage layout at all: libra2-update unpacks it into
#                    /mnt/onboard/libra2-linux/apps/ after p1 and before the
#                    restart, and libra2-appmount loop-mounts it read-only at
#                    /apps-user/koreader on every launcher start. It is also
#                    the one payload a release can be WITHOUT: a build with no
#                    app payload cache stages a whole release with no reader in
#                    it, and the device installs and boots and says so.
#   SHA256SUMS       the five of them, for a person with the tar in hand
#
# tarred together as one asset, because one download that either arrives or
# does not is easier to reason about than four that can half arrive.
#
#   manifest.json    version, build, commit, min_build, notes, and the sha256
#                    and size of every one of those files
#   manifest.json.minisig    a minisign signature over the manifest
#
# THE MANIFEST IS THE ONLY THING SIGNED, and that is enough: every hash is in
# it, so nothing else needs to be. The device checks the signature before it
# reads a single artefact byte, and every artefact against the manifest before
# it writes one.
#
# EVERY KEY IN THE MANIFEST IS UNIQUE ACROSS THE WHOLE DOCUMENT. That is not
# tidiness: there is no jq on the device, and libra2-update's reader refuses
# unless a key appears exactly once, which is what lets fifteen lines of sed
# be trusted with a partition table.
#
# THE PRIVATE KEY IS NOT IN THIS REPOSITORY AND NEVER WILL BE. It lives under
# ~/.config/inkhub/keys on the machine that makes releases. What is committed
# is the two PUBLIC keys, which the p1 build bakes into /etc/inkhub.
set -euo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=lib/common.sh
. "${here}/lib/common.sh"

# ---------------------------------------------------------------------------
# Where things are
# ---------------------------------------------------------------------------

# The key store, off the repository and off any build output. XDG's directory
# because that is where a Mac's dotfile-shaped state belongs, and one place is
# easier to back up than two.
INKHUB_HOME="${INKHUB_HOME:-${XDG_CONFIG_HOME:-${HOME}/.config}/inkhub}"
KEY_STORE="${INKHUB_HOME}/keys"
PRIMARY_KEY="${KEY_STORE}/primary.key"
RESERVE_KEY="${KEY_STORE}/reserve.key"

# The public halves, committed, and baked into every image by
# scripts/in-container/build-p1-image.sh. Overridable for the same reason the
# device script's roots are: tests/79-libra2-update.sh drives a whole release
# against a tree it built itself, and it must not write keys into the checkout.
PUB_DIR="${INKHUB_PUB_DIR:-${here}/br2-external/configs/inkhub-keys}"

MINISIGN="${MINISIGN:-minisign}"
GH="${GH:-gh}"
XZ="${XZ:-xz}"

# The compression level. -6 is xz's default and it is where the measurement in
# docs/ota-survey.md section 1 was taken: 48.7 MB against 77.2 MB gzip for the
# same image. -9 buys a percent or two for a lot of memory on the builder and
# nothing at all on the device, which decompresses at whatever level it is
# given.
XZ_LEVEL="${XZ_LEVEL:--6}"

# ROUND 25 TOOK THE SCHEMA FROM 1 TO 2, and libra2-update's own SCHEMA has the
# argument: a release now carries a payload for the card, and an installer that
# did not know to write it would put down a p1 with no reader on it. Devices on
# an older build refuse this release and are told to install over USB, which is
# the true answer rather than a quiet half install. The two numbers have to
# move together.
#
# ROUND 25b TOOK IT FROM 2 TO 3. The app payloads did not change shape; what
# changed is what an install does with them. An app image is OPTIONAL now: an
# install writes one only when the reader already has it, and the Add apps page
# is where a reader chooses one. A schema 2 updater writes every image every
# time, so it would put an app on a card nobody asked for, and it has no
# version key to decide whether the one on the card is even old. The keys moved
# with the meaning - `apps_offered` names the images and every fact about one
# lives under its own stem - and a device that predates all of it refuses.
SCHEMA=3

# The product identifier in the manifest, which the device compares against
# its own. Lowercase and deliberately NOT the display name: it is a wire
# identifier that every deployed device already carries, so a rename of the
# product must not change it. The display name comes from the one file that
# holds it, below, the same way build-p1-image.sh takes it.
PRODUCT=inkhub
OS_NAME_FILE="${here}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name"
DEFAULT_REPO="juicecultus/inkhub-releases"

# ---------------------------------------------------------------------------
# Arguments
# ---------------------------------------------------------------------------

usage() {
	sed -n '3,20p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
	cat <<'EOF'

options:
  --commit REF      the commit this release is of (default HEAD)
  --out DIR         where the build artefacts are (default out/)
  --work DIR        where the release is assembled (default out/release)
  --notes FILE      the release notes (default docs/release-notes/<tag>.md)
  --min-build N     the oldest installed build that may take this release
                    directly (default 0, meaning any)
  --tag TAG         the git tag and release name (default v<version>-b<build>)
  --repo OWNER/NAME the GitHub repository (default juicecultus/inkhub-releases)
  --key PATH        the minisign secret key (default the primary)
  --keychain-service NAME
                    unlock signing via inkhub-release-primary or -reserve
  --build           run ./mainline/mkp1.sh first, rather than checking that
                    what is in out/ already matches the commit, and build the
                    finisher afterwards from this release's own artefacts
  --allow-dirty     stage from a working tree with uncommitted changes. The
                    commit is stamped -dirty and publishing is REFUSED.
  --development     allow the bench SSH key and create a prerelease draft
  --bench-build N   stage only: explicit iteration number for a dirty private
                    development candidate; cannot be published
  --waveform-included
                    stage a p1 image that carries E Ink's epdc.fw. Without
                    this the pipeline refuses, because that blob is the dev
                    unit's own panel waveform and NOTICE says it is not ours
                    to redistribute.
  --force           keygen only: generate over keys that already exist
  --dry-run         stop before gh, and print the command it would have run
  -h, --help        this text
EOF
}

cmd="${1:-release}"
if [ $# -gt 0 ]; then
	shift
fi

commit_ref="HEAD"
out_dir="${here}/out"
work_dir=""
notes_file=""
min_build=0
tag=""
repo="${DEFAULT_REPO}"
key_file=""
keychain_service=""
do_build=0
allow_dirty=0
waveform_included=0
dry_run=0
force=0
development=0
bench_build=""

while [ $# -gt 0 ]; do
	case "$1" in
	--commit)
		shift
		[ $# -gt 0 ] || die "--commit needs a ref"
		commit_ref="$1"
		;;
	--out)
		shift
		[ $# -gt 0 ] || die "--out needs a directory"
		out_dir="$1"
		;;
	--work)
		shift
		[ $# -gt 0 ] || die "--work needs a directory"
		work_dir="$1"
		;;
	--notes)
		shift
		[ $# -gt 0 ] || die "--notes needs a file"
		notes_file="$1"
		;;
	--min-build)
		shift
		[ $# -gt 0 ] || die "--min-build needs a number"
		min_build="$1"
		;;
	--tag)
		shift
		[ $# -gt 0 ] || die "--tag needs a tag"
		tag="$1"
		;;
	--repo)
		shift
		[ $# -gt 0 ] || die "--repo needs OWNER/NAME"
		repo="$1"
		;;
	--key)
		shift
		[ $# -gt 0 ] || die "--key needs a path"
		key_file="$1"
		;;
	--build) do_build=1 ;;
	--keychain-service)
		shift
		[ $# -gt 0 ] || die "--keychain-service needs a service name"
		case "$1" in inkhub-release-primary | inkhub-release-reserve) ;; *) die "unsupported signing service" ;; esac
		keychain_service="$1"
		;;
	--allow-dirty) allow_dirty=1 ;;
	--development) development=1 ;;
	--bench-build)
		shift
		[ $# -gt 0 ] || die "--bench-build needs a number"
		bench_build="$1"
		;;
	--waveform-included) waveform_included=1 ;;
	--dry-run) dry_run=1 ;;
	--force) force=1 ;;
	-h | --help)
		usage
		exit 0
		;;
	*) die "unknown argument: $1 (try --help)" ;;
	esac
	shift
done

if [ -n "${bench_build}" ]; then
	case "${bench_build}" in *[!0-9]*|0) die "--bench-build must be a positive number" ;; esac
	[ "${cmd}" = stage ] && [ "${development}" = 1 ] && [ "${allow_dirty}" = 1 ] && [ "${do_build}" = 0 ] ||
		die "--bench-build is only for stage --development --allow-dirty without --build"
fi

case "${min_build}" in
'' | *[!0-9]*) die "--min-build must be a number, not '${min_build}'" ;;
esac

# The display name, from the one file that holds it, so a rename is one edit.
[ -f "${OS_NAME_FILE}" ] || die "no product name file at ${OS_NAME_FILE}"
product_name="$(tr -d '\r\n' <"${OS_NAME_FILE}")"
[ -n "${product_name}" ] || die "${OS_NAME_FILE} is empty"

# ---------------------------------------------------------------------------
# keygen
# ---------------------------------------------------------------------------
#
# Two keys, generated together, once. The reserve is not a spare copy of the
# primary: it is a SECOND key with its own public half, baked into every image
# from the first release onwards, so that the day the primary has to be
# retired there is already a key on every device in the field that can sign
# the release which retires it. A rotation with only one key in the image is a
# rotation that needs a USB reinstall.
require_minisign() {
	command -v "${MINISIGN}" >/dev/null 2>&1 ||
		die "no minisign on PATH. It is what signs the manifest and it is not
optional: without it a release cannot be verified by any device.
  brew install minisign
Then run this again."
}

do_keygen() {
	require_minisign
	mkdir -p "${KEY_STORE}"
	chmod 0700 "${INKHUB_HOME}" "${KEY_STORE}"
	mkdir -p "${PUB_DIR}"

	for pair in "primary ${PRIMARY_KEY}" "reserve ${RESERVE_KEY}"; do
		name="${pair%% *}"
		secret="${pair#* }"
		pub="${PUB_DIR}/${name}.pub"
		if [ -e "${secret}" ] || [ -e "${pub}" ]; then
			[ "${force}" = "1" ] ||
				die "the ${name} key already exists (${secret} or ${pub}).
Generating over it would orphan every device carrying the old public key.
If you really mean to start again, move both aside by hand first."
		fi
		log "generating the ${name} key"
		"${MINISIGN}" -G -p "${pub}" -s "${secret}" \
			-c "${product_name} ${name} update key" ||
			die "minisign could not generate the ${name} key"
		chmod 0600 "${secret}"
		chmod 0644 "${pub}"
	done

	cat <<EOF

Done. What now exists, and where:

  ${PRIMARY_KEY}
  ${RESERVE_KEY}
      The secret keys. They are passphrase protected and they have never
      been on a device and must never be in this repository. BACK THEM UP
      somewhere that is not this machine, today: losing both means no
      device in the field can ever be updated again, and the only cure is
      a reinstall over USB.

  ${PUB_DIR}/primary.pub
  ${PUB_DIR}/reserve.pub
      The public keys. COMMIT THESE. Every p1 image built from now on bakes
      both into /etc/inkhub, and a release signed by either is accepted.

An image built before this commit carries no key and will refuse to install
anything, which is the correct behaviour and is said out loud at build time.
EOF
}

# ---------------------------------------------------------------------------
# The identity of the thing being released
# ---------------------------------------------------------------------------

resolve_identity() {
	git -C "${here}" rev-parse --git-dir >/dev/null 2>&1 ||
		die "${here} is not a git checkout, so there is no commit to release"

	commit_full="$(git -C "${here}" rev-parse "${commit_ref}")" ||
		die "no such commit: ${commit_ref}"
	commit_short="$(git -C "${here}" rev-parse --short "${commit_ref}")"
	head_full="$(git -C "${here}" rev-parse HEAD)"

	[ "${commit_full}" = "${head_full}" ] ||
		die "the checkout is at ${head_full} and you asked to release ${commit_full}.
A release is built from the tree, not from a commit id, so check that commit
out first:
  git -C ${here} checkout ${commit_ref}"

	dirty=0
	if [ -n "$(git -C "${here}" status --porcelain --untracked-files=no)" ]; then
		dirty=1
	fi
	if [ "${dirty}" = "1" ]; then
		[ "${allow_dirty}" = "1" ] ||
			die "the working tree has uncommitted changes.
A release has to be reproducible from a commit, and this one would not be.
Commit or stash first. For a rehearsal, --allow-dirty --dry-run stages one
anyway and refuses to publish it."
		warn "the working tree is dirty: this release is a rehearsal and cannot be published"
		commit_short="${commit_short}-dirty"
	fi

	build_number="$(git -C "${here}" rev-list --count "${commit_ref}")"
	if [ -n "${bench_build}" ]; then
		[ "${dirty}" = 1 ] || die "--bench-build requires a dirty rehearsal, never a publishable release"
		[ "${bench_build}" -ge "${build_number}" ] || die "--bench-build cannot go backwards from the source build"
		build_number="${bench_build}"
	fi
	[ "${build_number}" -gt 0 ] 2>/dev/null ||
		die "could not count commits, so this release would have no build number"

	[ -f "${here}/VERSION" ] || die "the repo has no VERSION file"
	version="$(tr -d '\n' <"${here}/VERSION")"
	[ -n "${version}" ] || die "VERSION is empty"

	[ -n "${tag}" ] || tag="v${version}-b${build_number}"
	bundle_name="inkhub-${version}-b${build_number}.tar"
	[ -n "${work_dir}" ] || work_dir="${out_dir}/release/${tag}"
	[ -n "${notes_file}" ] || notes_file="${here}/docs/release-notes/${tag}.md"
	[ -n "${key_file}" ] || key_file="${PRIMARY_KEY}"

	log "release ${version} build ${build_number} (${commit_short}), tag ${tag}"
}

# ---------------------------------------------------------------------------
# The artefacts, and proving they are this commit's
# ---------------------------------------------------------------------------
#
# The rule the plan asks for: reuse the build, or refuse if what is in out/
# does not match the commit. Two of the four artefacts are DERIVED here rather
# than checked, because deriving them is a second of work and removes a whole
# class of staleness: the kernel slot is a header sector concatenated with the
# zImage, and the DTB header is a header sector for the DTB. Only the p1 image
# and the kernel build are expensive enough to be checked rather than redone.
check_artefacts() {
	p1="${out_dir}/p1-mainline.ext4"
	p1_manifest="${out_dir}/p1-manifest.txt"
	zimage="${out_dir}/mainline/zImage"
	dtb="${out_dir}/mainline/imx6sll-kobo-libra2.dtb"

	if [ "${do_build}" = "1" ]; then
		[ -f "${zimage}" ] ||
			die "no ${zimage}. The kernel is a separate, long build and this
script will not start one: run ./mainline/build.sh first."
		log "rebuilding the p1 image for this commit"
		if [ "${development}" = 1 ]; then
			"${here}/mainline/mkp1.sh"
		else
			"${here}/mainline/mkp1.sh" --release
		fi
	fi

	for f in "${p1}" "${p1_manifest}" "${zimage}" "${dtb}"; do
		[ -f "${f}" ] ||
			die "no ${f}.
A release is the p1 image, the kernel and the device tree from ONE build.
  ./mainline/build.sh     the kernel and its modules
  ./build.sh rootfs       the Buildroot rootfs
  ./mainline/mkp1.sh      the p1 image
Then run this again, or pass --build to do the last of those here."
	done

	# The p1 manifest is written by scripts/in-container/build-p1-image.sh and
	# carries the build number, the commit and the image's own sha256. It is
	# the only thing that can say WHICH commit the image in out/ is of: an
	# ext4 image cannot be read on a Mac without a container.
	man_build="$(sed -n 's/^# Build number: \([0-9][0-9]*\)$/\1/p' "${p1_manifest}" | head -1)"
	if [ "${development}" != 1 ]; then
		grep -qx '# SSH access: owner keys only' "${p1_manifest}" ||
			die "this image has not been built with owner-only SSH access; run mainline/mkp1.sh --release"
	else
		warn "development build: the bench SSH key may be included; this must remain a prerelease"
	fi
	man_commit="$(sed -n 's/^# Commit: \(.*\)$/\1/p' "${p1_manifest}" | head -1)"
	man_sha="$(sed -n 's/^# sha256 \([0-9a-f]*\)$/\1/p' "${p1_manifest}" | head -1)"

	[ -n "${man_build}" ] ||
		die "${p1_manifest} carries no build number. It was written by a
build-p1-image.sh from before round 9c; rebuild the image."
	[ "${man_build}" = "${build_number}" ] ||
		die "the image in out/ is build ${man_build} and this commit is build ${build_number}.
Rebuild it: ./mainline/mkp1.sh (or pass --build)."
	# Git may choose different abbreviation lengths in two clones. Compare
	# the resolved commit too, while keeping dirty identities exact.
	if [ "${man_commit}" != "${commit_short}" ]; then
		man_full="$(git -C "${here}" rev-parse --verify "${man_commit}^{commit}" 2>/dev/null || true)"
		want_full="$(git -C "${here}" rev-parse --verify "${commit_ref}^{commit}")"
		if [ "${dirty}" != 0 ] || [ "${man_full}" != "${want_full}" ]; then
			die "the image in out/ is commit ${man_commit} and this checkout is ${commit_short}.
Rebuild it: ./mainline/mkp1.sh (or pass --build)."
		fi
	fi

	p1_actual="$(sha256_of "${p1}")"
	[ "${man_sha}" = "${p1_actual}" ] ||
		die "${p1} does not match the sha256 its own manifest records.
Something wrote to the image after it was built. Rebuild it."

	# The kernel has to fit the window the stock loader actually reads. This
	# is tests/56's assert, repeated here because a release that fails it is a
	# device that boots a truncated kernel and says nothing about why.
	# shellcheck source=/dev/null
	. "${here}/layout.conf"
	zimage_size="$(stat_size "${zimage}")"
	window=$(( $((KERNEL_LOADER_WINDOW)) - $((KERNEL_LOADER_MARGIN)) ))
	[ "${zimage_size}" -le "${window}" ] ||
		die "the zImage is ${zimage_size} bytes and the loader reads ${window}.
A release with this kernel in it would brick every device that took it."

	dtb_size="$(stat_size "${dtb}")"
	dtb_capacity=$(( $((UBOOT_ENV_OFFSET)) - $((DTB_OFFSET)) ))
	[ "${dtb_size}" -le "${dtb_capacity}" ] ||
		die "the device tree is ${dtb_size} bytes and its slot holds ${dtb_capacity}"

	# THE REDISTRIBUTION GUARD.
	#
	# out/p1-mainline.ext4 bakes /lib/firmware/imx/epdc/epdc.fw, which is
	# E Ink's per-panel waveform container copied off the development unit's
	# own card (DEVIATIONS 100). NOTICE says this project does not
	# redistribute it, and a public GitHub release of p1 as built today
	# would do exactly that.
	#
	# The clean fix is a device-side one and is not this round's: p1 ships
	# without the file and an early init step extracts it from the device's
	# own raw waveform slot at sector 14336 before the EPDC module loads,
	# so every device gets ITS OWN panel's waveform rather than the dev
	# unit's. Until that exists, this refuses, and the flag is there so a
	# private bench release can still be staged on purpose.
	#
	# The image's own manifest carries its file list, which is the only way
	# to read the contents of an ext4 image on a Mac without a container.
	if grep -q '^\./lib/firmware/imx/epdc/epdc\.fw$' "${p1_manifest}"; then
		[ "${waveform_included}" = "1" ] ||
			die "the p1 image carries /lib/firmware/imx/epdc/epdc.fw, which is E Ink's
per-panel waveform taken off the development unit's card. NOTICE says this
project does not redistribute it, so it must not go into a public release.

Until p1 extracts the waveform from the device's own slot at sector 14336 at
boot, a release is either private or wrong. If this one is deliberately
private, pass --waveform-included and do not publish it anywhere public."
		warn "this release carries E Ink's epdc.fw and must NOT be published publicly"
	fi

	# THE CARD PAYLOADS AND THE p1 THEY WERE BUILT BESIDE.
	#
	# The p1 manifest records every app image that build made, one tab
	# separated line each, and that is the one thing that can say whether the
	# files in out/ belong to this release: an image left over from an earlier
	# build would carry an older app and nothing downstream would notice,
	# because it is not part of p1 and nothing in p1 hashes it. Those lines are
	# written by scripts/in-container/build-p1-image.sh in the same run, and
	# they carry what the release manifest needs and this host cannot work out
	# for itself - the title, the version, the licence and the blurb are inside
	# an ext4 image a Mac cannot open.
	#
	# ROUND 25b: A RELEASE WITH NO APP IMAGE IS A WHOLE RELEASE, and so is one
	# with three. What is refused is a mismatch in either direction.
	card_apps=()
	while IFS="$(printf '\t')" read -r stem image bytes title appver licence blurb; do
		[ -n "${stem}" ] || continue
		case "${stem}" in
		*[!a-z0-9-]* | '' | -*)
			die "the p1 manifest names an app image called '${stem}'. The device
puts that name into a manifest key and a mount point, so it has to be lower case
letters, digits and hyphens. Rename the directory under mainline/apps/."
			;;
		esac
		[ "${image}" = "${stem}.img" ] ||
			die "the p1 manifest says the ${stem} app's image is ${image}, and the
device would mount that at /apps-user/${image%.img}. The image's stem is the
mount point: rebuild with ./mainline/mkp1.sh."
		img_path="${out_dir}/${image}"
		[ -f "${img_path}" ] ||
			die "the p1 manifest says this build made ${image} for the card and
there is no ${img_path}. It is built beside p1 by the same run, so something
removed it: rebuild with ./mainline/mkp1.sh (or pass --build)."
		[ "${bytes}" = "$(stat_size "${img_path}")" ] ||
			die "${img_path} is $(stat_size "${img_path}") bytes and the p1 manifest of
this build records ${bytes}. The image in out/ is not the one this p1 was built
with. Rebuild: ./mainline/mkp1.sh"
		for field in "title:${title}" "version:${appver}" "licence:${licence}" \
			"blurb:${blurb}"; do
			[ -n "${field#*:}" ] ||
				die "the p1 manifest says nothing about the ${stem} app's ${field%%:*}.
The Add apps page draws it before a reader downloads the app, so a release
cannot carry an image without one. Rebuild: ./mainline/mkp1.sh"
		done
		card_apps+=("${stem}"$'\t'"${image}"$'\t'"${title}"$'\t'"${appver}"$'\t'"${licence}"$'\t'"${blurb}")
	done < <(sed -n "s/^# Card app$(printf '\t')//p" "${p1_manifest}")

	# And the other direction: an image in out/ that this build did not make.
	while IFS= read -r stray; do
		[ -n "${stray}" ] || continue
		stray_stem="$(basename "${stray}" .img)"
		for known in ${card_apps[@]+"${card_apps[@]}"}; do
			[ "${known%%$'\t'*}" != "${stray_stem}" ] || continue 2
		done
		die "there is a ${stray} and the p1 manifest of this build does not account
for it, so that file is left over from an earlier build and would ship an older
app beside a newer system. Remove it, or rebuild with the payload cache in
place: scripts/fetch-koreader.sh then ./mainline/mkp1.sh."
	done < <(find "${out_dir}" -maxdepth 1 -name '*.img' -not -name 'p1*' -not -name 'kernel-slot.img' | sort)

	apps_wanted="${#card_apps[@]}"
	if [ "${apps_wanted}" = "0" ]; then
		warn "this release carries no app images for the card"
		warn "  the device installs and boots, and Add apps has nothing to offer"
		warn "  to include KOReader: scripts/fetch-koreader.sh (network), then ./mainline/mkp1.sh"
	fi

	log "artefacts match build ${build_number} (${commit_short})"
	log "  p1      $(stat_size "${p1}") bytes"
	log "  zImage  ${zimage_size} bytes, ${window} allowed"
	log "  dtb     ${dtb_size} bytes, ${dtb_capacity} allowed"
	for row in ${card_apps[@]+"${card_apps[@]}"}; do
		IFS="$(printf '\t')" read -r stem image title appver licence _ <<<"${row}"
		log "  app     ${stem}: $(stat_size "${out_dir}/${image}") bytes, ${image}, ${title} ${appver}, ${licence}"
	done
}

# ---------------------------------------------------------------------------
# stage
# ---------------------------------------------------------------------------

do_stage() {
	resolve_identity
	require_minisign
	check_artefacts

	[ -f "${notes_file}" ] ||
		die "no release notes at ${notes_file}.
Every release says what changed, in the reader's words, because the Settings
page puts it in front of them. Write that file and run this again, or point
--notes somewhere else."

	[ -r "${key_file}" ] ||
		die "no signing key at ${key_file}. Run: tools/release.sh keygen"
	if [ ! -f "${PUB_DIR}/primary.pub" ]; then
		die "no public keys in ${PUB_DIR}. Run: tools/release.sh keygen"
	fi

	rm -rf "${work_dir}"
	mkdir -p "${work_dir}/bundle"
	b="${work_dir}/bundle"

	log "compressing the p1 image with xz ${XZ_LEVEL}"
	"${XZ}" "${XZ_LEVEL}" --threads=0 --stdout "${p1}" >"${b}/p1.ext4.xz" ||
		die "xz failed"

	log "wrapping the kernel and the device tree in their NTX header sectors"
	python3 "${here}/tools/ntx-bin-header.py" wrap "${zimage}" "${work_dir}/kernel-hdr.bin" >/dev/null ||
		die "could not build the kernel header sector"
	cat "${work_dir}/kernel-hdr.bin" "${zimage}" >"${b}/kernel-slot.img"
	cp "${dtb}" "${b}/dtb.bin"
	python3 "${here}/tools/ntx-bin-header.py" wrap "${dtb}" "${b}/dtb-hdr.bin" >/dev/null ||
		die "could not build the device tree header sector"
	# The tool checks itself against the header sectors captured off a real
	# device (tests/71), and this checks the two it has just written.
	python3 "${here}/tools/ntx-bin-header.py" verify "${b}/dtb-hdr.bin" "${dtb}" >/dev/null ||
		die "the device tree header sector does not describe the device tree"

	# The card payloads, compressed into the bundle beside the other four. xz
	# and not gzip for p1's own reason: the device has xzcat and unpacks one
	# straight onto the card, and 90 MiB of ext4 carrying an already
	# compressed KOReader release still comes down a long way.
	#
	# THEY ARE IN THE BUNDLE EVEN THOUGH AN INSTALL MAY WRITE NONE OF THEM
	# (round 25b). An install writes an app image only when the reader already
	# has that app, and the Add apps page installs one out of the unpacked
	# bundle when it is there rather than fetching it twice. A reader who
	# downloaded an update and then adds KOReader pays for it once.
	bundle_members="p1.ext4.xz kernel-slot.img dtb.bin dtb-hdr.bin"
	for row in ${card_apps[@]+"${card_apps[@]}"}; do
		IFS="$(printf '\t')" read -r stem image _ _ _ _ <<<"${row}"
		log "compressing the ${stem} card image with xz ${XZ_LEVEL}"
		"${XZ}" "${XZ_LEVEL}" --threads=0 --stdout "${out_dir}/${image}" \
			>"${b}/${image}.xz" || die "xz failed on ${out_dir}/${image}"
		bundle_members="${bundle_members} ${image}.xz"
	done

	(
		cd "${b}"
		: >SHA256SUMS
		# A deliberate word split of names this script just built.
		# shellcheck disable=SC2086
		for f in ${bundle_members}; do
			printf '%s  %s\n' "$(sha256_of "${f}")" "${f}" >>SHA256SUMS
		done
	)

	log "tarring the bundle"
	# Python's USTAR writer works on macOS and Linux. BSD tar does not accept
	# GNU tar's --owner/--group flags. Normalize metadata for repeatable bundles.
	# A deliberate word split of validated names this script just built.
	# shellcheck disable=SC2086
	python3 - "${b}" "${work_dir}/${bundle_name}" ${bundle_members} SHA256SUMS <<'PYTAR' || die "could not build the bundle"
import os
import sys
import tarfile

root, destination, *names = sys.argv[1:]
with tarfile.open(destination, "w", format=tarfile.USTAR_FORMAT) as archive:
    for name in sorted(names):
        path = os.path.join(root, name)
        info = archive.gettarinfo(path, arcname=name)
        if not info.isfile():
            raise ValueError("release payload must be a regular file: " + name)
        info.uid = info.gid = info.mtime = 0
        info.uname = info.gname = ""
        info.mode = 0o644
        with open(path, "rb") as payload:
            archive.addfile(info, payload)
PYTAR

	stage_web_assets
	write_manifest

	log "signing the manifest"
	rm -f "${work_dir}/manifest.json.minisig"
	if [ -n "${keychain_service}" ]; then
		/usr/bin/expect "${here}/tools/minisign-keychain.exp" "${keychain_service}" \
			"${key_file}" "${work_dir}/manifest.json" "${work_dir}/manifest.json.minisig" ||
			die "Keychain signing failed"
	else
	"${MINISIGN}" -Sm "${work_dir}/manifest.json" -s "${key_file}" \
		-x "${work_dir}/manifest.json.minisig" \
		-c "${product_name} ${version} build ${build_number}" \
		-t "${product_name} ${version} build ${build_number} commit ${commit_short}" ||
		die "minisign could not sign the manifest"
	fi

	# Verified here, against the committed public keys, so a mismatched key
	# pair is found on the builder rather than on a reader's device.
	verified=""
	for pub in "${PUB_DIR}"/primary.pub "${PUB_DIR}"/reserve.pub; do
		[ -f "${pub}" ] || continue
		if "${MINISIGN}" -q -Vm "${work_dir}/manifest.json" -p "${pub}" \
			-x "${work_dir}/manifest.json.minisig" >/dev/null 2>&1; then
			verified="$(basename "${pub}")"
			break
		fi
	done
	[ -n "${verified}" ] ||
		die "the signature this just made does not verify against any public key in
${PUB_DIR}. The key you signed with is not one this image would trust, so no
device could install this release. Check --key."
	log "the manifest verifies against ${verified}"

	log "staged in ${work_dir}"
	ls -l "${work_dir}" >&2
}

# ---------------------------------------------------------------------------
# The six assets the web installer needs (docs/web-installer.md section 4.1)
# ---------------------------------------------------------------------------
#
# The device downloads one tar bundle and unpacks it with busybox. A browser
# has no tar, and the partition image inside the bundle is xz, which no
# browser has either. So a release publishes both: the bundle for the device,
# and these as their own assets with their own keys, which leaves the device's
# p1_*, kernel_*, dtb_* and dtb_hdr_* keys untouched and keeps every key in
# the manifest unique.
#
#   live       out/phase2/live/fastboot-live.img, RAM booted, writes nothing
#   webp1      the p1 image, GZIPPED, because DecompressionStream('gzip') is
#              in every browser that has WebUSB and xz is in none
#   webkernel  the BARE zImage. Not kernel-slot.img: that carries the header
#              sector at 2047 in front of the body, and the fastboot kernel
#              target starts at 2048, so sending the slot image would shift
#              the whole kernel by 512 bytes
#   webdtb     the device tree body, no header sector
#   finisher   out/phase2/finish/fastboot-finish.img, the RAM-booted payload
#              that reads the three slots back and writes the one sector no
#              fastboot target covers (DEVIATIONS 308 and 335)
#   backup     out/phase2/backup/fastboot-backup.img, the RAM-booted payload
#              the page sends BEFORE it writes anything: the device copies its
#              own boot region, its stock system and its recovery partition
#              onto its own books partition and takes the two Bluetooth blobs
#              off the stock system while they are still there (DEVIATIONS 378)
#
# THE BACKUP PASS IS NOT BUILT PER RELEASE and carries no hash of anything, so
# it is staged the way Live is: present or absent, checked against nothing. It
# is the finisher that has to match, because it is the one that would tell a
# reader their correctly written device did not match.
#
# THE FINISHER IS BUILT LAST, and that is not tidiness. It carries the sha256
# and the exact length of the three payloads above, so it can only be built
# once they are final. With --build this runs that build here; without it, the
# image already in out/ is CHECKED against these artefacts and a stale one is
# refused rather than published. A finisher carrying a previous release's
# hashes would tell a reader their correctly written device did not match.
#
# A release missing one of them is not a broken release: the page plans each
# action against what the manifest actually carries and names what is absent.
# So each is staged if its source is there, and what is absent is said out
# loud rather than left to be discovered in a browser.
#
# Their URLs are SAME-ORIGIN PATHS, not GitHub URLs, and that is not a style
# choice: GitHub sends no CORS headers on release asset downloads, so the page
# fetches them through a proxy route on its own origin. The device's bundle_url
# stays an absolute GitHub URL, because curl does not care about CORS.
# --build only. The finisher is the last thing built because it is the only
# artefact whose contents depend on the others' hashes.
build_finisher() {
	finish_img="${out_dir}/phase2/finish/fastboot-finish.img"
	finish_conf="${out_dir}/phase2/finish/finish-payload.conf"
	[ "${do_build}" = "1" ] || return 0
	[ "${out_dir}" = "${here}/out" ] ||
		die "--build cannot build the finisher from --out ${out_dir}: the build
container sees the repository's own out/ and nothing else. Either build it by
hand with ./mainline/phase2.sh finish, or stage without --build."
	log "building the finisher, last, from this release's own artefacts"
	"${here}/mainline/phase2.sh" finish ||
		die "the finisher build failed. Nothing is staged: an install that
cannot be finished is worse than one the page refuses to start."
}

# THE CHECK THAT MAKES THE FINISHER SAFE TO PUBLISH.
#
# scripts/in-container/build-finish-image.sh writes finish-payload.conf beside
# the image, holding the sha256 and the length of the three payloads the image
# checks the card against. Those have to be THIS release's, byte for byte: a
# finisher built against yesterday's p1 would read a correctly written device
# back, find a hash it does not know, and tell the reader not to power-cycle.
# So the file is compared with the artefacts being staged, and a disagreement
# is a refusal with the command that fixes it.
check_finisher() {
	[ -f "${finish_conf}" ] ||
		die "there is a finisher image at ${finish_img} and no
${finish_conf} beside it, so there is no way to tell which release's hashes it
carries. Rebuild it: ./mainline/phase2.sh finish"

	for triple in "FINISH_ROOTFS ${p1}" \
		"FINISH_KERNEL ${zimage}" \
		"FINISH_DTB ${dtb}"; do
		key="${triple%% *}"
		file="${triple#* }"
		want_sha="$(sha256_of "${file}")"
		want_size="$(stat_size "${file}")"
		got_sha="$(sed -n "s/^${key}_SHA256=\\(.*\\)$/\\1/p" "${finish_conf}" | head -1)"
		got_size="$(sed -n "s/^${key}_BYTES=\\(.*\\)$/\\1/p" "${finish_conf}" | head -1)"
		if [ -z "${got_sha}" ] || [ -z "${got_size}" ]; then
			die "${finish_conf} does not say what ${key} should be.
Rebuild the finisher: ./mainline/phase2.sh finish"
		fi
		if [ "${got_sha}" != "${want_sha}" ] || [ "${got_size}" != "${want_size}" ]; then
			die "the finisher in out/ was built against a different ${key}:
  it checks   ${got_size} bytes, ${got_sha}
  this stages ${want_size} bytes, ${want_sha}
It would tell a reader their correctly written device did not match. Rebuild
it, last, after everything else: ./mainline/phase2.sh finish"
		fi
	done

	# AND IT CARRIES NO APP IMAGE, which round 25 had it do and round 25c
	# undid: 32 MB of compressed filesystem inside a payload that is
	# downloaded whole into the bootloader's buffer overran the address the
	# kernel is copied to, so the image could not be built at all. A finisher
	# from before that change is refused here rather than published, because
	# it would write a file onto a reader's card that this release's own
	# manifest does not describe.
	got_apps="$(sed -n 's/^\(FINISH_APPS_[A-Z0-9_]*\)=.*$/\1/p' "${finish_conf}" | head -1)"
	[ -z "${got_apps}" ] ||
		die "the finisher in out/ names ${got_apps}, so it was built before the
app image came out of it and it carries one. The system installs on its own and
a reader chooses the apps. Rebuild it: ./mainline/phase2.sh finish"

	log "the finisher checks this release's own artefacts and carries no app image"
}

stage_web_assets() {
	web_list="${work_dir}/web-assets.tsv"
	: >"${web_list}"
	present=""
	absent=""

	if [ -f "${out_dir}/phase2/live/fastboot-live.img" ]; then
		cp "${out_dir}/phase2/live/fastboot-live.img" "${work_dir}/fastboot-live.img"
		printf 'live\tfastboot-live.img\traw\t\n' >>"${web_list}"
		present="${present} live"
	else
		absent="${absent} live"
	fi

	log "gzipping the p1 image for the browser"
	gzip -9 --stdout "${p1}" >"${work_dir}/p1.ext4.gz" || die "gzip failed"
	printf 'webp1\tp1.ext4.gz\tgzip\t%s\n' "${p1}" >>"${web_list}"
	present="${present} webp1"

	cp "${zimage}" "${work_dir}/zImage"
	printf 'webkernel\tzImage\traw\t\n' >>"${web_list}"
	present="${present} webkernel"

	cp "${dtb}" "${work_dir}/imx6sll-kobo-libra2.dtb"
	printf 'webdtb\timx6sll-kobo-libra2.dtb\traw\t\n' >>"${web_list}"
	present="${present} webdtb"

	# THE APP IMAGES, AND EACH IS ONE FILE WEARING TWO HATS.
	#
	# The same <stem>.img.xz that is inside the bundle is published as its own
	# asset, and the manifest keys the loop below writes for it - <stem>_file,
	# <stem>_size, <stem>_sha256, <stem>_plain_size, <stem>_plain_sha256 - are
	# EXACTLY the keys libra2-update reads to find and check the copy in the
	# bundle. Same name, same bytes, same hashes, so there is one description
	# of this payload in the document rather than two that can disagree.
	#
	# It is published separately for two readers. The device's Add apps page
	# fetches it on its own when there is no downloaded release on the card to
	# take it out of, which is the ordinary case: a reader who wants KOReader
	# has not necessarily just installed a system update (round 25b). And a
	# browser install writes the system and no app at all - fastboot has three
	# targets and none of them is the FAT partition, and round 25's answer to
	# that, a copy inside the finisher, did not fit under the address the
	# kernel is copied to (round 25c). So the page offers the same file as a
	# download: one copy into libra2-linux/apps/ over the cable, which is also
	# what a person with a deleted image or a second card does.
	for row in ${card_apps[@]+"${card_apps[@]}"}; do
		IFS="$(printf '\t')" read -r stem image _ _ _ _ <<<"${row}"
		cp "${b}/${image}.xz" "${work_dir}/${image}.xz"
		printf '%s\t%s.xz\txz\t%s\n' "${stem}" "${image}" "${out_dir}/${image}" \
			>>"${web_list}"
		present="${present} ${stem}"
	done
	if [ "${apps_wanted}" = "0" ]; then
		absent="${absent} apps"
	fi

	backup_img="${out_dir}/phase2/backup/fastboot-backup.img"
	if [ -f "${backup_img}" ]; then
		cp "${backup_img}" "${work_dir}/fastboot-backup.img"
		printf 'backup\tfastboot-backup.img\traw\t\n' >>"${web_list}"
		present="${present} backup"
	else
		absent="${absent} backup"
	fi

	build_finisher
	if [ -f "${finish_img}" ]; then
		check_finisher
		cp "${finish_img}" "${work_dir}/fastboot-finish.img"
		printf 'finisher\tfastboot-finish.img\traw\t\n' >>"${web_list}"
		present="${present} finisher"
	else
		absent="${absent} finisher"
	fi

	log "web installer assets:${present}"
	if [ -n "${absent}" ]; then
		warn "this release carries no:${absent}"
		warn "  the web installer will offer only the actions it has assets for"
		warn "  and will name the missing one rather than failing at it"
	fi
}

write_manifest() {
	bundle="${work_dir}/${bundle_name}"
	web_list="${work_dir}/web-assets.tsv"
	[ -f "${web_list}" ] || die "stage_web_assets did not run"
	notes_url="https://github.com/${repo}/releases/tag/${tag}"
	bundle_url="https://github.com/${repo}/releases/download/${tag}/${bundle_name}"

	# The card apps as one block of tab separated lines, for the heredoc below.
	# printf '%s\n' over the array rather than a loop, so an empty release
	# produces an empty string and not a blank line pretending to be an app.
	card_apps_tsv=""
	if [ "${#card_apps[@]}" -gt 0 ]; then
		card_apps_tsv="$(printf '%s\n' ${card_apps[@]+"${card_apps[@]}"})"
	fi

	# python3 writes the JSON, so the notes are escaped by something that
	# knows what a JSON string is rather than by sed. json.dumps with an
	# indent puts every scalar on its own line, which is what the device's
	# reader needs; the flat leaf names under "artefacts" are what makes
	# every key in the document unique.
	python3 - <<PYEOF >"${work_dir}/manifest.json"
import hashlib
import json
import os
import sys


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


b = "${b}"
bundle = "${bundle}"
p1_plain = "${p1}"

with open("${notes_file}", "r") as f:
    notes = f.read().strip()

manifest = {
    "schema": ${SCHEMA},
    "product": "${PRODUCT}",
    "version": "${version}",
    "release_channel": "development" if ${development} else "stable",
    "build": ${build_number},
    "commit": "${commit_short}",
    "date": "$(date -u '+%Y-%m-%dT%H:%M:%SZ')",
    "min_build": ${min_build},
    "notes": notes,
    "notes_url": "${notes_url}",
    "artefacts": {
        "bundle_name": "${bundle_name}",
        "bundle_url": "${bundle_url}",
        "bundle_size": os.path.getsize(bundle),
        "bundle_sha256": sha256(bundle),

        "p1_file": "p1.ext4.xz",
        "p1_size": os.path.getsize(os.path.join(b, "p1.ext4.xz")),
        "p1_sha256": sha256(os.path.join(b, "p1.ext4.xz")),
        "p1_plain_size": os.path.getsize(p1_plain),
        "p1_plain_sha256": sha256(p1_plain),

        "kernel_file": "kernel-slot.img",
        "kernel_size": os.path.getsize(os.path.join(b, "kernel-slot.img")),
        "kernel_sha256": sha256(os.path.join(b, "kernel-slot.img")),

        "dtb_file": "dtb.bin",
        "dtb_size": os.path.getsize(os.path.join(b, "dtb.bin")),
        "dtb_sha256": sha256(os.path.join(b, "dtb.bin")),

        "dtb_hdr_file": "dtb-hdr.bin",
        "dtb_hdr_size": os.path.getsize(os.path.join(b, "dtb-hdr.bin")),
        "dtb_hdr_sha256": sha256(os.path.join(b, "dtb-hdr.bin")),
    },
}

# THE APP IMAGES, round 25b. One key names them all and every fact about one
# lives under its own stem, which is also the name it mounts under on the
# device, so an app is spelled once in this whole document.
#
# What the asset loop below cannot say is written here: the name the file takes
# on the card, the title and the blurb a reader chooses from, the licence its
# own text ships under, the version the device compares with the one inside the
# image it already has, and the absolute URL a device fetches it from. That URL
# is the GitHub asset and not the /dl/ path the loop writes: the /dl/ path is
# same-origin for a browser that CORS would otherwise stop, and the device runs
# curl, which does not care and cannot reach this page's origin anyway.
apps = []
for row in """${card_apps_tsv}""".splitlines():
    if not row.strip():
        continue
    stem, image, title, appver, licence, blurb = row.split("\t")
    apps.append(stem)
    manifest["artefacts"].update({
        stem + "_name": image,
        stem + "_title": title,
        stem + "_version": appver,
        stem + "_licence": licence,
        stem + "_blurb": blurb,
        stem + "_asset_url":
            "https://github.com/${repo}/releases/download/${tag}/" + image + ".xz",
    })
manifest["artefacts"]["apps_offered"] = " ".join(apps)

# The web installer's own assets, read from the list stage_web_assets wrote.
# Same flat scalar shape, same unique keys, and a same-origin path for the URL
# because GitHub sends no CORS headers on a release asset.
with open("${web_list}") as f:
    for line in f:
        line = line.rstrip("\n")
        if not line:
            continue
        key, name, encoding, plain = line.split("\t")
        path = os.path.join("${work_dir}", name)
        entry = {
            key + "_file": name,
            key + "_url": "/dl/" + name,
            key + "_size": os.path.getsize(path),
            key + "_sha256": sha256(path),
        }
        if encoding != "raw":
            entry[key + "_encoding"] = encoding
        if plain:
            entry[key + "_plain_size"] = os.path.getsize(plain)
            entry[key + "_plain_sha256"] = sha256(plain)
        manifest["artefacts"].update(entry)

# Keys are unique PER OBJECT, which is what JSON promises and what the
# device's flat reader relies on: json_str counts a key only among the keys
# it reads (bundle_*, p1_*, kernel_*, dtb_*, the scalars, and <stem>_asset_*
# for an app), and none of those can recur. A global set across nesting
# levels was too strict: the card apps' web assets publish <stem>_url beside
# the top-level notes_url, and the Notes app's stem is "notes" (7 September
# 2026, the first release with Notes aboard refused itself over it).
def walk(node):
    seen = {}
    for key, value in node.items():
        if isinstance(value, dict):
            walk(value)
            continue
        if key in seen:
            print("release.sh: the manifest has two %r fields in one object, "
                  "and the device's reader refuses a manifest like that" % key,
                  file=sys.stderr)
            sys.exit(1)
        seen[key] = True
walk(manifest)

json.dump(manifest, sys.stdout, indent=2, sort_keys=False)
sys.stdout.write("\n")
PYEOF
	[ -s "${work_dir}/manifest.json" ] || die "the manifest came out empty"
	log "wrote the manifest ($(stat_size "${work_dir}/manifest.json") bytes)"
}

# ---------------------------------------------------------------------------
# publish
# ---------------------------------------------------------------------------
#
# --draft, always. There is no flag on this script that removes it, and that
# is the safety the whole design leans on: a draft has no
# releases/latest/download URL, so no device in the field can see a release
# until a person has looked at it and pressed publish.
do_publish() {
	resolve_identity

	assets=(
		"${work_dir}/${bundle_name}"
		"${work_dir}/manifest.json"
		"${work_dir}/manifest.json.minisig"
	)
	for a in "${assets[@]}"; do
		[ -f "${a}" ] ||
			die "no ${a}. Run: tools/release.sh stage"
	done
	# Take the channel from the staged manifest so omitting --development
	# at publish time cannot accidentally promote a bench image to stable.
	if grep -q '"release_channel": "development"' "${work_dir}/manifest.json"; then
		development=1
	fi

	# The web installer's assets, whichever of them this release has. Their
	# names must never change after a release is published: the page fetches
	# them by name through a same-origin proxy, and a rename is a dead link
	# in a page somebody is holding a device against.
	if [ -f "${work_dir}/web-assets.tsv" ]; then
		while IFS="$(printf '\t')" read -r _ name _ _; do
			[ -n "${name}" ] || continue
			[ -f "${work_dir}/${name}" ] ||
				die "the manifest names ${name} and it is not staged"
			assets+=("${work_dir}/${name}")
		done <"${work_dir}/web-assets.tsv"
	fi

	gh_cmd=("${GH}" release create "${tag}"
		--repo "${repo}"
		--draft
		--title "${product_name} ${version} (build ${build_number})"
		--notes-file "${notes_file}"
		"${assets[@]}")
	# The public release-only repository deliberately has no private source
	# commits. Its tag belongs to its own default branch; binary provenance is
	# recorded in the signed manifest and corresponding-source archive instead.
	if [ "${repo}" != "${DEFAULT_REPO}" ]; then
		gh_cmd+=(--target "${commit_full}")
	fi
	if [ "${development}" = 1 ]; then
		gh_cmd+=(--prerelease)
	fi

	if [ "${dry_run}" = "1" ]; then
		log "dry run: stopping before gh. The command it would run:"
		printf '\n  ' >&2
		printf '%q ' "${gh_cmd[@]}" >&2
		printf '\n\n' >&2
		[ "${dirty}" = "0" ] ||
			warn "and it would refuse: this was staged from a dirty tree"
		return 0
	fi

	# The dirty check sits AFTER the dry run on purpose. A rehearsal that
	# prints the command it would have run costs nothing and is the point of
	# --allow-dirty; a real publish from a tree nobody can reproduce is the
	# thing that must not happen.
	if [ "${dirty}" = "1" ]; then
		die "this release was staged from a working tree with uncommitted changes
and cannot be published. It exists for a rehearsal. Commit the tree, stage it
again, and publish that."
	fi

	command -v "${GH}" >/dev/null 2>&1 ||
		die "no gh on PATH. brew install gh, then gh auth login."
	"${GH}" auth status >/dev/null 2>&1 ||
		die "gh is not signed in. Run: gh auth login"

	log "creating the DRAFT release ${tag} on ${repo}"
	"${gh_cmd[@]}" || die "gh could not create the draft release"

	cat <<EOF

The draft is up. Nothing in the field can see it yet: GitHub's
releases/latest/download URL, which is the one every device asks, resolves to
the newest release that is NOT a draft.

Before you publish it, from docs/releasing.md:

  1. Install it on the second unit, from the draft, end to end.
  2. Read the notes as a reader would.
  3. Then, and only then, publish it in the GitHub web interface.

EOF
}

# ---------------------------------------------------------------------------

case "${cmd}" in
keygen) do_keygen ;;
stage) do_stage ;;
publish) do_publish ;;
release)
	do_stage
	do_publish
	;;
-h | --help | help)
	usage
	;;
*)
	usage >&2
	die "unknown subcommand: ${cmd}"
	;;
esac

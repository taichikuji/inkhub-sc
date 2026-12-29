#!/usr/bin/env bash
#
# /usr/sbin/libra2-update decides whether a stream of bytes off the internet
# gets written to the partition this device boots from. Every way that can go
# wrong is quiet: a manifest somebody else signed, a bundle that arrived with
# one byte different, a release older than what is installed, a download that
# stopped halfway, a card with no room on it. None of that can be asserted
# about as text, so the script is DRIVEN, against a fake release directory
# this file builds and a signing key it makes itself.
#
# THE SIGNATURES HERE ARE REAL. tests/minisign-shim.py implements minisign's
# published file formats with OpenSSL doing the Ed25519 and hashlib doing the
# BLAKE2b prehash, because the build container has no minisign package and
# docker/Dockerfile is not round 9c's to change. The device and the release
# machine both run the real thing. What that buys is the assertion that
# matters: "a tampered manifest is refused" is a cryptographic refusal here,
# not a stubbed one.
#
# The install path is NOT here, and not because of the writing: stage 1 pivots
# into a tmpfs it mounts itself, and an unprivileged container cannot mount one
# at all, even as uid 0. The one tmpfs it already has, /dev/shm, is mounted
# noexec, so the staged busybox could not be run out of it either. So stage 2
# is unreachable from here, against a block device or an image file alike, and
# both live in tests/92-update-install-loop.sh in the privileged stage.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

script="${REPO}/mainline/rootfs/usr/sbin/libra2-update"
shim="${REPO}/tests/minisign-shim.py"
release_sh="${REPO}/tools/release.sh"

work="${TMPDIR:-/tmp}/libra2-update-test"
rm -rf "${work}"
mkdir -p "${work}"
feed_pid=""
trap '[ -z "${feed_pid}" ] || kill "${feed_pid}" 2>/dev/null; rm -rf "${work}"' EXIT

heading "the updater is where the overlay puts it, and it is executable"

assert_file "the updater exists" "${script}"
if [ ! -f "${script}" ]; then
	finish
	exit
fi
if [ -x "${script}" ]; then
	pass "it is executable, so the p1 build carries the bit"
else
	fail "the updater is not executable - the launcher would find nothing to run"
fi
assert_file "the minisign shim exists" "${shim}"

heading "the image is configured to be able to check a signature at all"

defconfig="$(cat "${REPO}/br2-external/configs/kobo_libra2_defconfig" 2>/dev/null || true)"
assert_contains "minisign is in the image" "${defconfig}" "BR2_PACKAGE_MINISIGN=y"
# The static build is the packaged path (package/minisign/minisign.mk passes
# -DBUILD_STATIC_EXECUTABLES=1 under BR2_STATIC_LIBS) and this rootfs is
# static. If that ever stops being true the defconfig has to say why.
assert_contains "and this rootfs is still static, which is what makes that work" \
	"${defconfig}" "BR2_STATIC_LIBS=y"

keydir_readme="${REPO}/br2-external/configs/inkhub-keys/README.md"
assert_file "the key directory is documented" "${keydir_readme}"
gitignore="$(cat "${REPO}/br2-external/configs/inkhub-keys/.gitignore" 2>/dev/null || true)"
assert_contains "and a secret key cannot be committed into it by accident" \
	"${gitignore}" "*.key"

# The one thing this repository must never contain.
leaked="$(find "${REPO}/br2-external" "${REPO}/tools" "${REPO}/mainline" \
	-name '*.key' -o -name 'minisign.sec' 2>/dev/null || true)"
if [ -z "${leaked}" ]; then
	pass "no minisign secret key anywhere in the tree"
else
	fail "a secret key is in the checkout: ${leaked}"
fi

# ---------------------------------------------------------------------------
# The fixture: a signing key, a fake release directory, and a device tree of
# files standing in for /etc and the card.
# ---------------------------------------------------------------------------

bin="${work}/bin"
mkdir -p "${bin}"

# minisign, as the device would find it on PATH. The wrapper adds -W to key
# generation because the shim only writes unencrypted secret keys: a real
# release key is passphrase protected and a person types the passphrase, which
# is exactly why tools/release.sh keygen has no flag to skip it.
cat >"${bin}/minisign" <<EOF
#!/bin/sh
for a in "\$@"; do
	case "\${a}" in
	-*G*) exec python3 "${shim}" "\$@" -W ;;
	esac
done
exec python3 "${shim}" "\$@"
EOF
chmod 0755 "${bin}/minisign"
export PATH="${bin}:${PATH}"

keys="${work}/keys"
mkdir -p "${keys}"
etc_keys="${work}/etc-inkhub"
mkdir -p "${etc_keys}"

heading "a signing key, and a second one that is not ours"

if minisign -G -p "${etc_keys}/primary.pub" -s "${keys}/primary.key" \
	-c "test primary" >/dev/null 2>&1; then
	pass "generated a primary key pair"
else
	fail "could not generate a key pair - the rest of this file cannot run"
	finish
	exit
fi
minisign -G -p "${etc_keys}/reserve.pub" -s "${keys}/reserve.key" \
	-c "test reserve" >/dev/null 2>&1 ||
	fail "could not generate the reserve key pair"
minisign -G -p "${work}/attacker.pub" -s "${work}/attacker.key" \
	-c "not ours" >/dev/null 2>&1 ||
	fail "could not generate the attacker key pair"

publine="$(sed -n '2p' "${etc_keys}/primary.pub" | tr -d '\r\n')"
assert_eq "a public key is one 56 character line, as minisign documents" \
	"56" "${#publine}"

# --- the device side of the fixture ----------------------------------------

layout="${work}/layout.conf"
sed -e "s|^TARGET_DISK=.*|TARGET_DISK=${work}/disk.img|" \
	-e "s|^TARGET_ROOTFS_PART=.*|TARGET_ROOTFS_PART=${work}/p1.img|" \
	-e "s|^RECOVERY_PART=.*|RECOVERY_PART=${work}/p2.img|" \
	-e "s|^LOG_PART=.*|LOG_PART=${work}/p3.img|" \
	-e "s|^LOG_MOUNTPOINT=.*|LOG_MOUNTPOINT=${work}/card|" \
	"${REPO}/layout.conf" >"${layout}"

card="${work}/card/libra2-linux/update"
mkdir -p "${card}"

release_file="${work}/libra2-linux-release"
write_release_file() {
	cat >"${release_file}" <<EOF
LIBRA2_LINUX_VERSION="0.7.0"
LIBRA2_LINUX_BUILD_NUMBER="${1}"
LIBRA2_LINUX_COMMIT="deadbee"
EOF
}
write_release_file 200

export LIBRA2_UPDATE_LAYOUT="${layout}"
export LIBRA2_UPDATE_RELEASE_FILE="${release_file}"
export LIBRA2_UPDATE_KEY_DIR="${etc_keys}"
export LIBRA2_UPDATE_NOW=1750000000

update() {
	sh "${script}" "$@"
}

# --- the fake release -------------------------------------------------------

fake="${work}/fake-release"
mkdir -p "${fake}/bundle"

# Small stand-ins with the real shapes. The p1 image is a whole number of
# mebibytes because the updater refuses anything else: the read-back after the
# dd is one fast whole-MiB read, and a ragged image cannot be read back that
# way. The DTB header sector is exactly 512 bytes because that is what a
# header sector is.
dd if=/dev/urandom of="${fake}/bundle/p1.plain" bs=1048576 count=2 2>/dev/null
xz -6 --stdout "${fake}/bundle/p1.plain" >"${fake}/bundle/p1.ext4.xz"
dd if=/dev/urandom of="${fake}/bundle/kernel-slot.img" bs=1024 count=64 2>/dev/null
dd if=/dev/urandom of="${fake}/bundle/dtb.bin" bs=1024 count=28 2>/dev/null
python3 "${REPO}/tools/ntx-bin-header.py" wrap "${fake}/bundle/dtb.bin" \
	"${fake}/bundle/dtb-hdr.bin" >/dev/null

# ROUND 25: THE FIFTH PAYLOAD, AND IT IS THE ONE THAT DOES NOT GO ON A
# PARTITION. KOReader lives in an ext4 image on the FAT card now
# (docs/apps.md section 2), so the release carries it, the updater checks it
# against the signed manifest with everything else, and stage 2 unpacks it onto
# the card after p1 and before the restart. A stand-in of random bytes is
# enough here: nothing in the updater mounts it or reads inside it, and what
# has to be true is the size, the sha256 and the rename.
#
# ROUND 25b MADE IT OPTIONAL, and none of the above changed - what changed is
# that an install writes it only when the card has it already, and a reader
# asking for it is the other way one arrives. The manifest names it under its
# own stem now (`apps_offered`, then `koreader_*`), so a release can offer more
# than one.
dd if=/dev/urandom of="${fake}/bundle/koreader.img.plain" bs=1024 count=96 2>/dev/null
xz -6 --stdout "${fake}/bundle/koreader.img.plain" >"${fake}/bundle/koreader.img.xz"

# Where the card keeps app images and where libra2-appmount mounts them. Both
# are overrides this suite drives the real script against, exactly as the
# layout and the release file are.
apps_dir="${work}/card/libra2-linux/apps"
apps_mounts="${work}/apps-user"
mkdir -p "${apps_dir}" "${apps_mounts}"
export LIBRA2_UPDATE_APPS_DIR="${apps_dir}"
export LIBRA2_UPDATE_APPS_MOUNT_ROOT="${apps_mounts}"
# And nothing may mount anything: the helper asks libra2-appmount to put the
# images back after it has written one, and this container cannot loop-mount.
# So the stub stands in for the mount as well as recording the call, because
# the mount is where the version file lives: /usr/sbin/libra2-appmount puts the
# image up at ${DST}/<stem>/ read-only and `app-version` is at its root, which
# is the only place this device can read what version it has. A stub that only
# recorded the call would leave every install looking like an app whose version
# nothing could say.
cat >"${bin}/appmount-stub" <<EOF
#!/bin/sh
echo "appmount \$*" >>"${work}/appmount.log"
for img in "${apps_dir}"/*.img; do
	[ -f "\${img}" ] || continue
	stem="\$(basename "\${img}" .img)"
	mkdir -p "${apps_mounts}/\${stem}"
	[ -f "${apps_mounts}/\${stem}/app-version" ] ||
		printf 'APP_NAME=%s\nAPP_VERSION=%s\n' "\${stem}" "\${APPMOUNT_STUB_VERSION:-v2026.07.1 (build 300)}" \
			>"${apps_mounts}/\${stem}/app-version"
done
for d in "${apps_mounts}"/*/; do
	[ -d "\${d}" ] || continue
	stem="\$(basename "\${d}")"
	[ -f "${apps_dir}/\${stem}.img" ] || rm -rf "\${d}"
done
exit 0
EOF
chmod 0755 "${bin}/appmount-stub"
export LIBRA2_UPDATE_APPMOUNT="${bin}/appmount-stub"

# put_app_on_card [VERSION] - the image on the card, and the mount that says
# what version it is, exactly as libra2-appmount would leave them.
put_app_on_card() {
	mkdir -p "${apps_dir}" "${apps_mounts}/koreader"
	cp "${fake}/bundle/koreader.img.xz" "${apps_dir}/koreader.img.xz.tmp"
	xz -d --stdout "${apps_dir}/koreader.img.xz.tmp" >"${apps_dir}/koreader.img"
	rm -f "${apps_dir}/koreader.img.xz.tmp"
	printf 'APP_NAME=koreader\nAPP_VERSION=%s\n' "${1:-v2026.07.1 (build 300)}" \
		>"${apps_mounts}/koreader/app-version"
}

take_app_off_card() {
	rm -rf "${apps_dir}" "${apps_mounts}/koreader"
	mkdir -p "${apps_dir}"
}

(
	cd "${fake}/bundle" || exit 1
	: >SHA256SUMS
	for f in p1.ext4.xz kernel-slot.img dtb.bin dtb-hdr.bin koreader.img.xz; do
		printf '%s  %s\n' "$(sha256sum "${f}" | cut -d' ' -f1)" "${f}" >>SHA256SUMS
	done
	rm -f p1.plain koreader.img.plain
)

# build_manifest BUILD MIN_BUILD [BUNDLE_NAME] [KEY] [BUNDLE_URL] - write and
# sign one.
#
# BUNDLE_URL defaults to the bundle's own name, which the updater resolves
# inside the release folder. A test that has to drive the download rather than
# the copy passes a path outside the folder instead.
build_manifest() {
	local build="$1" minb="$2" name="${3:-inkhub-0.8.0-b${1}.tar}"
	local key="${4:-${keys}/primary.key}"
	local url="${5:-${name}}"
	rm -f "${fake}/${name}"
	tar --create --file "${fake}/${name}" --directory "${fake}/bundle" \
		p1.ext4.xz kernel-slot.img dtb.bin dtb-hdr.bin koreader.img.xz SHA256SUMS
	python3 - "${fake}" "${name}" "${build}" "${minb}" "${url}" <<'PYEOF' >"${fake}/manifest.json"
import hashlib
import json
import lzma
import os
import sys

root, name, build, minb = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
url = sys.argv[5]
b = os.path.join(root, "bundle")


def sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


plain = lzma.open(os.path.join(b, "p1.ext4.xz")).read()
apps_plain = lzma.open(os.path.join(b, "koreader.img.xz")).read()
manifest = {
    "schema": int(os.environ.get("LIBRA2_TEST_SCHEMA", "3")),
    "product": "inkhub",
    "version": "0.8.0",
    "build": build,
    "commit": "abc1234",
    "date": "2026-09-02T00:00:00Z",
    "min_build": minb,
    "notes": "The first line.\nAnd a second one.",
    "notes_url": "https://example.invalid/notes",
    "artefacts": {
        "bundle_name": name,
        "bundle_url": url,
        "bundle_size": os.path.getsize(os.path.join(root, name)),
        "bundle_sha256": sha(os.path.join(root, name)),
        "p1_file": "p1.ext4.xz",
        "p1_size": os.path.getsize(os.path.join(b, "p1.ext4.xz")),
        "p1_sha256": sha(os.path.join(b, "p1.ext4.xz")),
        "p1_plain_size": len(plain),
        "p1_plain_sha256": hashlib.sha256(plain).hexdigest(),
        "kernel_file": "kernel-slot.img",
        "kernel_size": os.path.getsize(os.path.join(b, "kernel-slot.img")),
        "kernel_sha256": sha(os.path.join(b, "kernel-slot.img")),
        "dtb_file": "dtb.bin",
        "dtb_size": os.path.getsize(os.path.join(b, "dtb.bin")),
        "dtb_sha256": sha(os.path.join(b, "dtb.bin")),
        "dtb_hdr_file": "dtb-hdr.bin",
        "dtb_hdr_size": os.path.getsize(os.path.join(b, "dtb-hdr.bin")),
        "dtb_hdr_sha256": sha(os.path.join(b, "dtb-hdr.bin")),
        "apps_offered": "koreader",
        "koreader_file": "koreader.img.xz",
        "koreader_name": "koreader.img",
        "koreader_title": "KOReader",
        "koreader_blurb": "Books, PDFs and comics",
        "koreader_licence": "AGPL-3.0",
        "koreader_version": os.environ.get("LIBRA2_TEST_APP_VERSION",
                                           "v2026.07.1 (build 300)"),
        "koreader_asset_url": os.environ.get("LIBRA2_TEST_APP_URL",
                                             "koreader.img.xz"),
        "koreader_size": os.path.getsize(os.path.join(b, "koreader.img.xz")),
        "koreader_sha256": sha(os.path.join(b, "koreader.img.xz")),
        "koreader_plain_size": len(apps_plain),
        "koreader_plain_sha256": hashlib.sha256(apps_plain).hexdigest(),
    },
}
if os.environ.get("LIBRA2_TEST_NO_APPS"):
    for k in list(manifest["artefacts"]):
        if k.startswith("apps_") or k.startswith("koreader_"):
            del manifest["artefacts"][k]
json.dump(manifest, sys.stdout, indent=2, sort_keys=False)
sys.stdout.write("\n")
PYEOF
	rm -f "${fake}/manifest.json.minisig"
	minisign -Sm "${fake}/manifest.json" -s "${key}" \
		-x "${fake}/manifest.json.minisig" -t "test build ${build}" >/dev/null 2>&1
}

build_manifest 300 0

heading "RAM-received files use the same signature and payload checks"
received="${work}/received"
mkdir -p "${received}"
cp "${fake}/manifest.json" "${fake}/manifest.json.minisig" "${received}/"
cp "${fake}/inkhub-0.8.0-b300.tar" "${received}/release.tar"
if update verify-received --fake-release "${received}" >"${work}/received.out" 2>"${work}/err"; then
	pass "a valid received release is verified without installing"
else
	fail "valid received release refused: $(cat "${work}/err")"
fi
assert_file "its payloads are unpacked for the next stage" "${received}/verified/p1.ext4.xz"
printf 'damaged' >>"${received}/release.tar"
if update verify-received --fake-release "${received}" >/dev/null 2>"${work}/err"; then
	fail "a damaged USB transfer was accepted"
else
	pass "a damaged USB transfer is refused"
fi
cp "${fake}/inkhub-0.8.0-b300.tar" "${received}/release.tar"
printf 'changed' >>"${received}/manifest.json"
if update verify-received --fake-release "${received}" >/dev/null 2>"${work}/err"; then
	fail "a changed received manifest was accepted"
else
	pass "a changed received manifest is refused"
fi

heading "a good manifest is accepted, and says what it found"

out="$(update check --fake-release "${fake}" 2>"${work}/err")"
status=$?
assert_eq "check succeeds" "0" "${status}"
assert_contains "it reports an update is available" "${out}" "$(printf 'available\tyes')"
assert_contains "with the release's version" "${out}" "$(printf 'version\t0.8.0')"
assert_contains "and its build number" "${out}" "$(printf 'build\t300')"
assert_contains "and the build this device is on" "${out}" "$(printf 'installed_build\t200')"
assert_contains "and it says which key verified it" "$(cat "${work}/err")" "primary.pub"

assert_file "the manifest is kept on the card" "${card}/manifest.json"
assert_file "and its signature beside it" "${card}/manifest.json.minisig"
assert_file "and the state file the page reads" "${card}/state"

notes="$(update notes 2>/dev/null)"
assert_contains "the notes come back as text, not as an escaped JSON string" \
	"${notes}" "The first line."
if [ "$(printf '%s\n' "${notes}" | wc -l | tr -d ' ')" = "2" ]; then
	pass "and the \\n in the manifest became a real newline"
else
	fail "the notes are one line: the escape was not undone"
fi

heading "the explicit Wi-Fi test feed retains signatures and version checks"
python3 "${REPO}/tests/ota-fixture-server.py" "${fake}" "${work}/feed-port" >"${work}/feed-http.log" 2>&1 &
feed_pid=$!
for attempt in $(seq 1 50); do
	[ ! -s "${work}/feed-port" ] || break
	sleep 0.1
done
feed="${work}/test-feed-url"
printf 'http://127.0.0.1:%s\n' "$(cat "${work}/feed-port")" >"${feed}"
export LIBRA2_UPDATE_TEST_FEED_FILE="${feed}"
if update check >"${work}/feed-check.out" 2>"${work}/feed-check.err"; then
	pass "the signed manifest is fetched from the selected local feed"
else
	fail "local feed check: $(cat "${work}/feed-check.err")"
fi
assert_ok "the bundle is downloaded from that feed, not its public URL" update download
assert_file "the downloaded bundle exists" "${card}/inkhub-0.8.0-b300.tar"
write_release_file 300
out="$(update check 2>"${work}/err")"
assert_contains "the same build is not offered as a newer OTA" "${out}" "$(printf 'available\tno')"
write_release_file 200
printf 'tampered' >>"${fake}/manifest.json"
if update check >/dev/null 2>"${work}/err"; then
	fail "the local feed accepted an altered signed manifest"
else
	pass "local HTTP does not waive signature verification"
fi
build_manifest 300 0
printf 'file:///tmp/release\n' >"${feed}"
if update check >/dev/null 2>"${work}/err"; then
	fail "a non-HTTP test feed was accepted"
else
	pass "a non-HTTP test feed is refused"
fi
unset LIBRA2_UPDATE_TEST_FEED_FILE
kill "${feed_pid}"
wait "${feed_pid}" 2>/dev/null || true
feed_pid=""

heading "a manifest signed by somebody else is refused, and nothing is kept"

rm -rf "${card:?}"/*
build_manifest 300 0 "inkhub-0.8.0-b300.tar" "${work}/attacker.key"
if update check --fake-release "${fake}" >"${work}/check.out" 2>"${work}/err"; then
	fail "a manifest signed by a key this image does not carry was ACCEPTED"
else
	pass "a manifest signed by a key this image does not carry is refused"
fi
assert_contains "and the refusal says so in a sentence a reader can act on" \
	"$(cat "${work}/err")" "This release is not genuine, so nothing has been kept."
if [ -f "${card}/manifest.json" ]; then
	fail "the refused manifest was kept on the card"
else
	pass "nothing was kept on the card"
fi

heading "a tampered manifest is refused even though it was once signed"

build_manifest 300 0
sed -i 's/"build": 300/"build": 999/' "${fake}/manifest.json"
if update check --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	fail "a manifest edited after signing was ACCEPTED"
else
	pass "a manifest edited after signing is refused"
fi

heading "a release that is not newer is reported, not offered"

build_manifest 200 0
out="$(update check --fake-release "${fake}" 2>"${work}/err")"
assert_contains "the same build is not available" "${out}" "$(printf 'available\tno')"
assert_contains "and the reason names both numbers, in the brackets after the sentence" \
	"${out}" "This device is up to date. (it is on build 200 and the release is build 200)"

build_manifest 150 0
out="$(update check --fake-release "${fake}" 2>"${work}/err")"
assert_contains "an older build is not available either" "${out}" "$(printf 'available\tno')"
# This is the whole of the replay defence: a host serving an old signed
# manifest can only ever say "already up to date".
assert_contains "which is what makes a replayed old manifest harmless" \
	"${out}" "the release is build 150"

heading "min_build is a floor, and a device under it is told why"

build_manifest 300 250
out="$(update check --fake-release "${fake}" 2>"${work}/err")"
assert_contains "a device below the floor is not offered the release" \
	"${out}" "$(printf 'available\tno')"
assert_contains "and the reason names the floor" \
	"${out}" "needs at least build 250 installed first"

heading "a download is verified, unpacked and verified again"

rm -rf "${card:?}"/*
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
out="$(update download --fake-release "${fake}" 2>"${work}/err")"
status=$?
assert_eq "download succeeds" "0" "${status}"
assert_contains "and the state says it is ready to install" "${out}" "$(printf 'phase\tready')"
assert_file "the bundle is on the card" "${card}/inkhub-0.8.0-b300.tar"
assert_file "unpacked beside it" "${card}/bundle/p1.ext4.xz"
assert_file "with the kernel slot" "${card}/bundle/kernel-slot.img"
assert_file "the device tree" "${card}/bundle/dtb.bin"
assert_file "and its header sector" "${card}/bundle/dtb-hdr.bin"

heading "a folder release is offline, and check does not ask for a route"

# Measured on the development unit and recorded in DEVIATIONS 346. A folder
# release has to go the whole way with no radio: that unit has none, and a
# release copied onto the card over USB is the bench path for every unit. So
# this drives check with a /proc/net/route carrying no default route, a trust
# store that is not there, and a curl on PATH that fails loudly the moment
# anything reaches for it.
rm -rf "${card:?}"/*
build_manifest 300 0
routes="${work}/route-none"
printf 'Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n' \
	>"${routes}"
no_trust="${work}/no-such-trust-store"
cat >"${bin}/curl" <<'EOF'
#!/bin/sh
echo "curl was called: $*" >&2
exit 7
EOF
chmod 0755 "${bin}/curl"

if out="$(LIBRA2_UPDATE_ROUTE="${routes}" LIBRA2_UPDATE_CA_BUNDLE="${no_trust}" \
	update check --fake-release "${fake}" 2>"${work}/err")"; then
	pass "check reads the folder on a device with no route at all"
else
	fail "check refused a folder release with no network: $(tail -n 2 "${work}/err")"
fi
err="$(cat "${work}/err")"
assert_contains "and it offers the release it found there" "${out}" "$(printf 'available\tyes')"
assert_not_contains "it did not ask the reader to connect to Wi-Fi" \
	"${err}" "There is no network"
assert_not_contains "and nothing reached for the network" "${err}" "curl was called"

heading "a folder release that carries its bundle is taken from the folder"

# The other half of the same measurement: with the bundle sitting in the
# folder under the name the signed manifest gives it, download takes it from
# there. A real release manifest names a URL on GitHub, which is exactly what
# a device with no radio cannot follow.
out="$(LIBRA2_UPDATE_ROUTE="${routes}" LIBRA2_UPDATE_CA_BUNDLE="${no_trust}" \
	update download --fake-release "${fake}" 2>"${work}/err")"
status=$?
err="$(cat "${work}/err")"
assert_eq "download succeeds with no network anywhere" "0" "${status}"
assert_contains "and it says it took the release out of the folder" \
	"${err}" "from ${fake}/inkhub-0.8.0-b300.tar"
assert_not_contains "and nothing reached for the network" "${err}" "curl was called"
assert_contains "and the state says it is ready to install" "${out}" "$(printf 'phase\tready')"
assert_contains "and the copy was checked against the signed manifest, as a download is" \
	"${err}" "Checked the copy."
got="$(sha256sum "${card}/inkhub-0.8.0-b300.tar" | cut -d' ' -f1)"
want="$(sha256sum "${fake}/inkhub-0.8.0-b300.tar" | cut -d' ' -f1)"
assert_eq "the bundle on the card is byte for byte the one in the folder" "${want}" "${got}"
assert_file "and it is unpacked and checked the same way too" "${card}/bundle/p1.ext4.xz"
rm -f "${bin}/curl"

heading "an install asks what the target IS, not what it is called"

# The refusal that blocked every install in the field (DEVIATIONS 346): this
# image carries no udev, so the kernel names the root mount out of its own
# root= line and every unit reports /dev/root, while the target's name comes
# from layout.conf. The two can never be the same string, and the question the
# refusal is asking is answered by the device numbers instead.
#
# install refuses a caller that is not root before it does anything else, and
# this container is uid 1000, so `id` is stubbed on PATH for these two cases
# and taken off again after. Nothing in the updater is stubbed: the run goes
# through the real manifest, the real bundle and the real unpack, and stops
# well past the check under test, where an unprivileged container cannot mount
# a staging filesystem.
rm -rf "${card:?}"/*
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
update download --fake-release "${fake}" >/dev/null 2>&1
cat >"${bin}/id" <<'EOF'
#!/bin/sh
echo 0
EOF
chmod 0755 "${bin}/id"

root_mounts="${work}/root-mounts"
printf '/dev/root / ext4 rw,relatime 0 0\n' >"${root_mounts}"
root_mountinfo="${work}/root-mountinfo"
printf '15 1 179:33 / / rw,relatime - ext4 /dev/root rw\n' >"${root_mountinfo}"
same="${work}/sys-block-same"
mkdir -p "${same}/p1.img"
printf '179:33\n' >"${same}/p1.img/dev"
other="${work}/sys-block-other"
mkdir -p "${other}/p1.img"
printf '179:34\n' >"${other}/p1.img/dev"

LIBRA2_UPDATE_MOUNTS="${root_mounts}" \
	LIBRA2_UPDATE_MOUNTINFO="${root_mountinfo}" \
	LIBRA2_UPDATE_SYS_BLOCK="${same}" \
	LIBRA2_UPDATE_STAGE_DIR="${work}/stage" \
	update install --dry-run --no-reboot >/dev/null 2>"${work}/err"
err="$(cat "${work}/err")"
assert_not_contains "a root mount called /dev/root that IS the target is not refused" \
	"${err}" "did not start from"
assert_contains "and the install says so in one line, with the numbers in the brackets" \
	"${err}" "The target is the partition this system started from, under another name."
assert_contains "and the reader was told nothing had been written yet" \
	"${err}" "Getting ready to install. Nothing has been written yet."
for piece in "the system" "the kernel" "the device tree" "the device tree header"; do
	assert_contains "and that ${piece} was checked before any of this" \
		"${err}" "Checked ${piece}."
done
# The order, not just the presence: every one of those checks is a reason to
# stop, and a reason to stop is worth nothing after the writing starts.
ready_at="$(printf '%s\n' "${err}" | awk '/Getting ready to install/ { print NR; exit }')"
same_at="$(printf '%s\n' "${err}" | awk '/under another name/ { print NR; exit }')"
if [ -n "${ready_at}" ] && [ -n "${same_at}" ] && [ "${ready_at}" -lt "${same_at}" ]; then
	pass "and all of it came before the partition was accepted as the right one"
else
	fail "the install accepted the target before it had checked the release"
fi

LIBRA2_UPDATE_MOUNTS="${root_mounts}" \
	LIBRA2_UPDATE_MOUNTINFO="${root_mountinfo}" \
	LIBRA2_UPDATE_SYS_BLOCK="${other}" \
	LIBRA2_UPDATE_STAGE_DIR="${work}/stage" \
	update install --dry-run --no-reboot >/dev/null 2>"${work}/err"
status=$?
err="$(cat "${work}/err")"
assert_ne "an install onto a partition that is not the root mount fails" "0" "${status}"
assert_contains "and the refusal is the one it always was" \
	"${err}" "This install would write to a part of the device this system did not start from, so nothing has been written."
assert_contains "with both sets of numbers in the brackets" "${err}" "which is 179:33"
assert_contains "and the target's beside them" "${err}" "is 179:34"
rm -f "${bin}/id"

# ---------------------------------------------------------------------------
# Round 9c-3: the pre-flight, which is the same two functions stage 2 uses
# ---------------------------------------------------------------------------
#
# The install of build 339 that failed on the bench wrote p1 with the rootfs
# still mounted read-write, because the mountpoint to remount was looked up by
# the partition's device NAME and this image's root mount answers /dev/root.
# The same run had already said "The target is the partition this system
# started from, under another name" and then "Nothing to close down first".
#
# Stage 2 is unreachable from an unprivileged container, so what is driven here
# is the pre-flight in `check`, which asks the question with the SAME two
# functions: find_quiesce_target for the mountpoint, scan_writers for who is
# holding it. The fixture is a /proc of its own, because a test cannot arrange
# the real one, and every case below is a shape that decides the answer.

heading "the pre-flight finds the root mount by its numbers, not by its name"

rootmp="${work}/rootmp"
mkdir -p "${rootmp}/mnt/onboard"

# The mountinfo of a device whose root is mounted from the target under
# another name, with the card mounted BELOW it. That second line is the whole
# reason fs_at takes the longest mountpoint rather than the first: every path
# on the device has the root mountpoint as a prefix.
live_mountinfo="${work}/live-mountinfo"
{
	printf '15 1 179:33 / %s rw,relatime - ext4 /dev/root rw\n' "${rootmp}"
	printf '16 15 0:16 / %s/proc rw - proc proc rw\n' "${rootmp}"
	printf '20 15 179:35 / %s/mnt/onboard rw - vfat /dev/mmcblk0p3 rw\n' "${rootmp}"
} >"${live_mountinfo}"

fake_proc="${work}/proc"

proc_reset() {
	rm -rf "${fake_proc}"
	mkdir -p "${fake_proc}"
	# A kernel thread, which has no descriptors at all, and a directory
	# that is not a process, so the walk is asked to skip both.
	mkdir -p "${fake_proc}/9"
	printf 'kworker/0:1\n' >"${fake_proc}/9/comm"
	mkdir -p "${fake_proc}/self"
}

# proc_holder PID NAME PATH FLAGS - one fake process holding PATH open.
#
# The flags are the octal an open descriptor reports in fdinfo, and only the
# last digit decides: 0 is read only, 1 is write only, 2 is read write. That is
# the whole of the filter, because a read only descriptor does not stop a
# remount and naming its process would refuse a safe install.
proc_holder() {
	mkdir -p "${fake_proc}/$1/fd" "${fake_proc}/$1/fdinfo"
	printf '%s\n' "$2" >"${fake_proc}/$1/comm"
	ln -sf "$3" "${fake_proc}/$1/fd/3"
	printf 'pos:\t0\nflags:\t%s\nmnt_id:\t26\n' "$4" >"${fake_proc}/$1/fdinfo/3"
}

# proc_mapper PID NAME PATH PERMS - one fake process with PATH mapped into it,
# a text mapping and a data one, the way a running program really looks.
#
# PERMS is the four character field, and its fourth character is the whole of
# round 14i-3: p is a PRIVATE mapping, copy on write, never written back and
# no obstacle at all to a read-only remount; s is a SHARED one, which holds
# the file it was made from and the mount's write count with it.
proc_mapper() {
	mkdir -p "${fake_proc}/$1"
	printf '%s\n' "$2" >"${fake_proc}/$1/comm"
	{
		printf '00400000-0040c000 r-xp 00000000 b3:01 4210 %s\n' "$3"
		printf '0060b000-0060c000 %s 0000b000 b3:01 4210 %s\n' "$4" "$3"
	} >"${fake_proc}/$1/maps"
}

# The pre-flight runs as root on the device, from cron and from the page, and
# reading another process's descriptors needs it. This container is uid 1000,
# so `id` is stubbed for these cases exactly as it is for the two above.
cat >"${bin}/id" <<'EOF'
#!/bin/sh
echo 0
EOF
chmod 0755 "${bin}/id"

# preflight [SYS_BLOCK] - run check against the fixture, and leave its output
# in ${out}, its stderr in ${err} and its exit status in ${status}.
preflight() {
	out="$(LIBRA2_UPDATE_MOUNTS="${root_mounts}" \
		LIBRA2_UPDATE_MOUNTINFO="${live_mountinfo}" \
		LIBRA2_UPDATE_SYS_BLOCK="${1:-${same}}" \
		LIBRA2_UPDATE_ROOT_MP="${rootmp}" \
		LIBRA2_UPDATE_PROC="${fake_proc}" \
		update check --fake-release "${fake}" 2>"${work}/err")"
	status=$?
	err="$(cat "${work}/err")"
}

# state_value KEY - one value out of the key<TAB>value lines check printed.
state_value() {
	printf '%s\n' "${out}" | awk -F'\t' -v k="$1" '$1 == k { print $2; exit }'
}

proc_reset
preflight
assert_eq "with nothing holding the root, the pre-flight says it can be quiesced" \
	"yes" "$(state_value quiesce)"
assert_eq "and names nobody" "" "$(state_value quiesce_holders)"
assert_eq "and the check succeeded, because a pre-flight is a report" "0" "${status}"
assert_not_contains "and says nothing to the reader about it" \
	"${err}" "An update cannot go on"
assert_contains "the state file on the card carries the same answer" \
	"$(cat "${card}/state")" "$(printf 'quiesce\tyes')"

heading "and it names what is holding that filesystem open for writing"

proc_reset
proc_holder 4242 "grumpy-writer" "${rootmp}/var/lib/grumpy/db" 0100002
preflight
assert_eq "a process with a read write descriptor on the root blocks it" \
	"no" "$(state_value quiesce)"
assert_eq "and it is named, with its process number" \
	"grumpy-writer:4242" "$(state_value quiesce_holders)"
assert_eq "and the check still succeeded, because a refusal here would be premature" \
	"0" "${status}"
assert_contains "and the reader is told in a sentence, not a code" \
	"${err}" "An update cannot go on while something else is writing to the system."
assert_contains "with the name in the brackets after it" \
	"${err}" "grumpy-writer:4242 would have to be closed first"

proc_reset
proc_holder 4242 "write-only" "${rootmp}/var/lib/thing" 0100001
proc_holder 4243 "unlinked" "${rootmp}/var/tmp/gone (deleted)" 0100002
preflight
assert_contains "a write only descriptor counts too" "$(state_value quiesce_holders)" "write-only:4242"
assert_contains "and so does one on a file that has been unlinked" \
	"$(state_value quiesce_holders)" "unlinked:4243"

heading "and it does not name a reader, a neighbour or one of our own"

proc_reset
proc_holder 4242 "just-reading" "${rootmp}/etc/libra2-linux/layout.conf" 0100000
preflight
assert_eq "a read only descriptor on the root does not block an install" \
	"yes" "$(state_value quiesce)"

proc_reset
proc_holder 4242 "syslogd" "${rootmp}/mnt/onboard/libra2-linux/log/messages" 0100002
proc_holder 4243 "reader" "${rootmp}/mnt/onboard/books/a.epub" 0100002
preflight
assert_eq "and neither does one on the card, which is mounted below the root" \
	"yes" "$(state_value quiesce)"
assert_eq "so the logger writing to the card is not named" "" "$(state_value quiesce_holders)"

# libra2-launcher is what /proc/PID/comm says about libra2-launcher2: the
# kernel gives fifteen characters and the name is sixteen. A scan that matched
# the list exactly would have called the launcher a stranger and refused every
# install on a running device.
proc_reset
proc_holder 4242 "libra2-launcher" "${rootmp}/var/lib/libra2-launcher2/prefs" 0100002
proc_holder 4243 "libra2-powerd" "${rootmp}/var/lib/powerd/state" 0100002
preflight
truncated="libra2-launcher"
assert_eq "the launcher's name really does arrive cut to fifteen characters" \
	"15" "${#truncated}"
assert_eq "and neither do ours, because the install stops those itself" \
	"yes" "$(state_value quiesce)"
assert_eq "so none of them is named" "" "$(state_value quiesce_holders)"

heading "and a private mapping is not a writer, which is what said no on the device"

# ROUND 14i-3. `check` on the bench reported quiesce "no" on a unit that had
# installed builds 349 to 361 through the install path, which quiesces the
# same root with the same functions and succeeds. The two disagreed because
# the holders scan counted any mapping with a w in it, and rw-p, the private
# data segment every running program has of its own binary and of every
# library it loaded off p1, has one. On a device that is every process there
# is, so the list was never empty and the answer was never yes.
#
# A private mapping is copy on write. It is never written back and it holds no
# write reference on the mount, which is why the install path's remount went
# through with a screenful of them open.
proc_reset
proc_mapper 4242 "dropbear" "${rootmp}/usr/sbin/dropbear" "rw-p"
proc_mapper 4243 "getty" "${rootmp}/sbin/getty" "rw-p"
preflight
assert_eq "a process with its data segment mapped off the root does not block an install" \
	"yes" "$(state_value quiesce)"
assert_eq "so nothing is named" "" "$(state_value quiesce_holders)"
assert_not_contains "and the reader is not told an update cannot run" \
	"${err}" "An update cannot go on"

# The other half of the same field: a SHARED writable mapping does hold the
# mount, exactly as an open descriptor does, and an install really would be
# refused. It says no here for the same reason stage 2 would say no there.
proc_reset
proc_mapper 4242 "shm-writer" "${rootmp}/var/lib/shared-thing" "rw-s"
preflight
assert_eq "a shared writable mapping on the root does block it" \
	"no" "$(state_value quiesce)"
assert_eq "and its process is named" "shm-writer:4242" "$(state_value quiesce_holders)"

# And the mountpoint still decides which filesystem a mapping is on: the card
# is mounted below the root, so a shared writable mapping there is nothing to
# do with the partition being overwritten.
proc_reset
proc_mapper 4242 "reader" "${rootmp}/mnt/onboard/books/a.epub" "rw-s"
preflight
assert_eq "a shared mapping on the card leaves the root alone" \
	"yes" "$(state_value quiesce)"

# Ours are ours whether they hold a descriptor or a mapping: the install stops
# them itself, and the check knows it will.
proc_reset
proc_mapper 4242 "libra2-powerd" "${rootmp}/var/lib/powerd/state" "rw-s"
preflight
assert_eq "and one of our own daemons is still not a reason to refuse" \
	"yes" "$(state_value quiesce)"

heading "a parked app is stopped, and one in front of a reader is not"

# ROUND 9c-5. The install of build 484 was refused on its first attempt with
# quiesce "no" and the holder libra2-reader, on a device whose reader was
# RESIDENT AND PARKED - the launcher's own design (docs/apps.md section 4a) -
# and the retry only ran after it had been killed by hand. A parked app has
# given the panel back and is waiting to be asked for it again; the launcher
# takes one down itself whenever it needs the memory, and so does an install.
#
# What tells the two apart is the app contract and nothing else. Only an app
# whose manifest says resident=yes is launched with LIBRA2_PANEL_FILE, that
# variable names the file the app writes when it lets the panel go, and the
# launcher clears it before every start and every resume. So the file's
# presence is the whole state: there, and the app is parked; gone, and the app
# is in front of somebody reading a book.

# proc_app PID NAME PATH FLAGS PANEL - a resident app holding PATH open for
# writing, launched with PANEL as its panel file.
#
# The environment is NUL separated in /proc, which is what the tr does: an
# environ with newlines in it would be read by anything and prove nothing.
proc_app() {
	proc_holder "$1" "$2" "$3" "$4"
	printf 'LIBRA2_STATE_DIR=%s\nLIBRA2_PANEL_FILE=%s\nHOME=/root\n' \
		"$(dirname "$5")" "$5" |
		tr '\n' '\0' >"${fake_proc}/$1/environ"
}

panel_state="${work}/panel-state/reader"
mkdir -p "${panel_state}"

proc_reset
: >"${panel_state}/panel"
proc_app 4242 "libra2-reader" "${rootmp}/var/lib/libra2/reader/doccache/a.dc" \
	0100002 "${panel_state}/panel"
preflight
assert_eq "a parked resident app does not stop an install" \
	"yes" "$(state_value quiesce)"
assert_eq "and it is not named as something in the way" \
	"" "$(state_value quiesce_holders)"
assert_not_contains "and the reader is not told an update cannot run" \
	"${err}" "An update cannot go on"

# The same process, the same descriptor, the same everything but the one file
# the contract says is the state.
proc_reset
rm -f "${panel_state}/panel"
proc_app 4242 "libra2-reader" "${rootmp}/var/lib/libra2/reader/doccache/a.dc" \
	0100002 "${panel_state}/panel"
preflight
assert_eq "the same app with the panel in its hands does stop one" \
	"no" "$(state_value quiesce)"
assert_eq "and it is named, exactly as it always was" \
	"libra2-reader:4242" "$(state_value quiesce_holders)"
assert_contains "with the sentence this refusal has always used" \
	"${err}" "An update cannot go on while something else is writing to the system."

# An app that is not resident is never parked: it has no panel file in its
# environment because the launcher never gave it one, and the launcher blocks
# on it from start to exit. So it is what it looks like, which is something in
# front of a reader.
proc_reset
proc_holder 4242 "libra2-chess" "${rootmp}/var/lib/libra2/chess/settings" 0100002
printf 'LIBRA2_STATE_DIR=/var/lib/libra2/chess\nHOME=/root\n' |
	tr '\n' '\0' >"${fake_proc}/4242/environ"
preflight
assert_eq "an app with no panel file in its environment is not a parked one" \
	"no" "$(state_value quiesce)"
assert_eq "and it is named" "libra2-chess:4242" "$(state_value quiesce_holders)"

# And a panel file that names a path nothing ever wrote is not a park either.
# The launcher clears a stale one before every start, so a file that is not
# there means the app has the panel, whatever it once meant.
proc_reset
proc_app 4242 "libra2-reader" "${rootmp}/var/lib/libra2/reader/doccache/a.dc" \
	0100002 "${work}/panel-state/reader/never-written"
preflight
assert_eq "a panel file that was never written is an app in front" \
	"no" "$(state_value quiesce)"

heading "and when the target is not this system's root it has nothing to quiesce"

proc_reset
proc_holder 4242 "grumpy-writer" "${rootmp}/var/lib/grumpy/db" 0100002
preflight "${other}"
assert_eq "a target whose numbers are not the root's leaves the root alone" \
	"yes" "$(state_value quiesce)"
assert_eq "so nothing is named" "" "$(state_value quiesce_holders)"

rm -f "${bin}/id"
rm -rf "${fake_proc}"

heading "a bundle whose bytes do not match the signed manifest is refused"

rm -rf "${card:?}"/*
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
# One byte, in the middle of the tar, after the manifest was signed.
python3 - "${fake}/inkhub-0.8.0-b300.tar" <<'PYEOF'
import sys
with open(sys.argv[1], "r+b") as f:
    f.seek(4096)
    b = f.read(1)
    f.seek(4096)
    f.write(bytes([b[0] ^ 0xFF]))
PYEOF
if update download --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	fail "a bundle that does not match its sha256 was ACCEPTED"
else
	pass "a bundle that does not match its sha256 is refused"
fi
assert_contains "and the refusal names the checksum" "$(cat "${work}/err")" "sha256"
if [ -f "${card}/inkhub-0.8.0-b300.tar" ]; then
	fail "the bad bundle was kept"
else
	pass "the bad bundle was not kept"
fi

heading "a folder with no bundle in it falls back to the URL, and resumes"

# The bundle is deliberately NOT in the release folder here, which is the
# other side of the rule the two headings above prove: the folder is used when
# it carries the bundle, and the manifest's URL when it does not. A resume
# only means anything on that second path.
rm -rf "${card:?}"/*
served="${work}/served"
mkdir -p "${served}"
build_manifest 300 0 "inkhub-0.8.0-b300.tar" "${keys}/primary.key" \
	"${served}/inkhub-0.8.0-b300.tar"
mv "${fake}/inkhub-0.8.0-b300.tar" "${served}/inkhub-0.8.0-b300.tar"
update check --fake-release "${fake}" >/dev/null 2>&1
full="$(wc -c <"${served}/inkhub-0.8.0-b300.tar" | tr -d ' ')"
mkdir -p "${card}"
head -c $((full / 3)) "${served}/inkhub-0.8.0-b300.tar" \
	>"${card}/inkhub-0.8.0-b300.tar.part"
partial="$(wc -c <"${card}/inkhub-0.8.0-b300.tar.part" | tr -d ' ')"
out="$(update download --fake-release "${fake}" 2>"${work}/err")"
status=$?
err="$(cat "${work}/err")"
assert_eq "the resumed download succeeds" "0" "${status}"
assert_contains "it went to the URL in the manifest, because the folder carries no bundle" \
	"${err}" "from file://${served}/inkhub-0.8.0-b300.tar"
assert_contains "and it said it was resuming, with the byte count" \
	"${err}" "resuming from ${partial} bytes"
got="$(sha256sum "${card}/inkhub-0.8.0-b300.tar" | cut -d' ' -f1)"
want="$(sha256sum "${served}/inkhub-0.8.0-b300.tar" | cut -d' ' -f1)"
assert_eq "the resumed bundle is byte for byte the whole one" "${want}" "${got}"

heading "a card with no room on it is refused before the first byte"

rm -rf "${card:?}"/*
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
# The refusal is a comparison against df, so a df that reports a small number
# is the honest way to drive it: a stub df on PATH, ahead of the real one.
cat >"${bin}/df" <<'EOF'
#!/bin/sh
echo "Filesystem           1K-blocks      Used Available Use% Mounted on"
echo "/dev/fake                10240     10200        16  99% /mnt/onboard"
EOF
chmod 0755 "${bin}/df"
if update download --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	fail "a download started on a card with no room on it"
else
	pass "a download on a full card is refused"
fi
err="$(cat "${work}/err")"
assert_contains "and the refusal states both numbers" "${err}" "and there is 16 kB"
rm -f "${bin}/df"

heading "round 25: the app images are payloads like the others"

# KOReader is 90 MiB and p1 is a fixed 256, so the app lives in an ext4 image
# on the FAT card and not on the system partition (docs/apps.md section 2,
# docs/round-25-koreader-card.md). The release carries it and this helper checks
# it against the signed manifest with everything else.

rm -rf "${card:?}"/*
take_app_off_card
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
out="$(update download --fake-release "${fake}" 2>"${work}/err")"
status=$?
assert_eq "a release carrying an app image downloads and verifies" "0" "${status}"
assert_contains "and the app image is checked before anything is written" \
	"$(cat "${work}/err")" "Checked KOReader."
assert_file "it is in the unpacked bundle on the card" \
	"${card}/bundle/koreader.img.xz"

heading "round 25b: an install writes an app image only when the card has it"

# THE OPTIONAL RULE, AND IT IS THE WHOLE ROUND. An install keeps the apps a
# reader has and adds none: a fresh card gets the system and nothing else, and
# what puts an app on a card that never had one is a reader asking for it.
#
# The decision is stage 1's, taken off the card and written into a list stage 2
# reads. That code is unreachable from this file - stage 1 pivots into a tmpfs
# it mounts itself, and an unprivileged container cannot mount one - so what is
# asserted here is the SHAPE of the rule, read out of the script, and
# tests/92-update-install-loop.sh drives it for real on a loop device in the
# privileged stage.
stage1="$(sed -n '/^write_apply_apps()/,/^}/p' "${script}")"
# shellcheck disable=SC2016  # the line of the script under test, quoted verbatim
assert_contains "the list stage 2 works from is written from the card as it is" \
	"${stage1}" 'if [ "${RAM_INSTALL:-0}" != 1 ] && ! app_on_card "${apply_stem}"; then'
assert_contains "an app the reader does not have is left alone, and said so" \
	"${stage1}" "because this device does not have it"
assert_contains "and the reader is told where an app comes from instead" \
	"${stage1}" "Add apps is where one is chosen"
assert_contains "an app the reader has is put back, and said so" \
	"${stage1}" "because it is on the card already"
apply_conf="$(sed -n '/^write_apply_conf()/,/^}/p' "${script}")"
# shellcheck disable=SC2016
assert_contains "and stage 2 is handed the list rather than a judgement" \
	"${apply_conf}" "APPLY_APPS_LIST"

dryrun="$(sed -n '/A dry run. Nothing has been stopped/,/apply_state ready/p' "${script}")"
# shellcheck disable=SC2016  # the line of the script under test, quoted verbatim
assert_contains "the dry run names each app image it would write" \
	"${dryrun}" '(the ${dry_stem} app:'
assert_contains "through a temp name and a rename" "${dryrun}" \
	"through a .new and a rename"
assert_contains "and says plainly when there is nothing to write" "${dryrun}" \
	"no app image in this list"
assert_contains "and why: an install adds none" "${dryrun}" \
	"keeps the apps a reader has and adds none"

# The free-space check counts only what will be written. On a fresh card that
# is nothing, so a download that the round 25 arithmetic would have refused for
# an app this install is not going to write now goes through.
space="$(sed -n '/# ROUND 25b COUNTS ONLY THE IMAGES/,/need_kb=/p' "${script}")"
assert_contains "the preflight counts only the images already on the card" \
	"${space}" "app_on_card"
assert_contains "and says why, in the reader's terms" "${space}" \
	"a refusal about"

# A release with no app image at all is a WHOLE release: a build with no
# payload cache stages one, the device installs and boots, and Add apps has
# nothing to offer until an update that has one goes on.
rm -rf "${card:?}"/*
take_app_off_card
LIBRA2_TEST_NO_APPS=1 build_manifest 300 0
if update check --fake-release "${fake}" >/dev/null 2>&1 &&
	update download --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	pass "a release with no app image is accepted and downloads"
else
	fail "a release with no app image was refused: $(cat "${work}/err")"
fi
assert_contains "and it says the card will be left alone" \
	"$(cat "${work}/err")" "This release carries no apps for the card."
out="$(update apps 2>/dev/null)"
assert_contains "and the page has nothing to offer, which is a state and not a fault" \
	"${out}" "$(printf 'apps_offered\t')"
build_manifest 300 0

# The schema moved with the meaning, twice. A build that predates either must
# refuse rather than install an app nobody asked for.
for old_schema in 1 2; do
	rm -rf "${card:?}"/*
	LIBRA2_TEST_SCHEMA="${old_schema}" build_manifest 300 0
	if update check --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
		fail "a schema ${old_schema} manifest was accepted by a schema 3 build"
	else
		pass "a manifest of schema ${old_schema} is refused"
	fi
	assert_contains "and the refusal names both numbers" "$(cat "${work}/err")" \
		"it says schema ${old_schema} and this build understands 3"
done
build_manifest 300 0

# The mounts come down before anything is written, and they come down from the
# staged busybox: /usr/sbin/libra2-appmount lives on the partition stage 2 is
# about to overwrite.
r25_applets="$(sed -n 's/^STAGE2_APPLETS="\(.*\)"$/\1/p' "${script}")"
assert_contains "umount is staged for stage 2" " ${r25_applets} " " umount "
assert_contains "and mkdir, because the drop point may not exist yet" \
	" ${r25_applets} " " mkdir "
unmount_fn="$(sed -n '/^apps_unmount()/,/^}/p' "${script}")"
# shellcheck disable=SC2016  # the line of the script under test, quoted verbatim
assert_contains "stage 2 takes the app mounts down itself" "${unmount_fn}" \
	'umount "${apps_mp}"'
# shellcheck disable=SC2016
assert_contains "and one that will not come down costs that one app and no other" \
	"${unmount_fn}" 'APPS_STUCK="${APPS_STUCK} ${apps_mp##*/}"'
main2="$(sed -n '/^stage2_main()/,/^}/p' "${script}")"
at_unmount="$(grep -Fn 'apps_unmount' <<<"${main2}" | head -1 | cut -d: -f1)"
at_write="$(grep -Fn 'apply_log "Writing the system.' <<<"${main2}" | head -1 | cut -d: -f1)"
if [ -n "${at_unmount}" ] && [ -n "${at_write}" ] && [ "${at_unmount}" -lt "${at_write}" ]; then
	pass "and it does it before the first byte of p1 goes down"
else
	fail "the app mounts are not taken down before p1 is written"
fi
# And the card write is after every partition and slot, and before the reboot.
at_apps="$(grep -Fn 'back on the card.' <<<"${main2}" | head -1 | cut -d: -f1)"
at_hdr2="$(grep -Fn '"Finishing"' <<<"${main2}" | head -1 | cut -d: -f1)"
at_reboot="$(grep -Fn 'apply_log "Restarting now."' <<<"${main2}" | head -1 | cut -d: -f1)"
if [ -n "${at_apps}" ] && [ -n "${at_hdr2}" ] && [ -n "${at_reboot}" ] &&
	[ "${at_hdr2}" -lt "${at_apps}" ] && [ "${at_apps}" -lt "${at_reboot}" ]; then
	pass "the app image is written after the boot gate and before the restart"
else
	fail "the app image write is not between the last slot and the restart"
fi

heading "round 25b: apps, install-app and remove-app, driven"

# The Add apps page's own half of the contract. One program does the work and
# does not draw: these three verbs are what the page runs, and every sentence
# they print is what a reader sees.

rm -rf "${card:?}"/*
take_app_off_card
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
update download --fake-release "${fake}" >/dev/null 2>&1

out="$(update apps 2>"${work}/err")"
status=$?
assert_eq "apps answers" "0" "${status}"
assert_contains "it names what the release offers" "${out}" "$(printf 'apps_offered\tkoreader')"
assert_contains "with the title the page draws" "${out}" "$(printf 'koreader_title\tKOReader')"
assert_contains "the blurb under it" "${out}" "$(printf 'koreader_blurb\tBooks, PDFs and comics')"
assert_contains "the licence its own text ships under" "${out}" \
	"$(printf 'koreader_licence\tAGPL-3.0')"
assert_contains "the version this release carries" "${out}" \
	"$(printf 'koreader_version\tv2026.07.1 (build 300)')"
assert_contains "and with no image on the card there is one thing to offer" \
	"${out}" "$(printf 'koreader_state\tinstall')"

# INSTALL, out of the bundle that is already on the card. Nothing is fetched
# twice: a reader who downloaded an update and then adds the app pays once.
: >"${work}/appmount.log"
if update install-app koreader --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	pass "install-app puts the image on the card"
else
	fail "install-app refused: $(tail -n 2 "${work}/err")"
fi
err="$(cat "${work}/err")"
assert_file "the image is there, under the name the manifest gave it" \
	"${apps_dir}/koreader.img"
xz -d --stdout "${fake}/bundle/koreader.img.xz" >"${work}/app.plain"
assert_eq "and it is the release's image, byte for byte" \
	"$(sha256sum "${work}/app.plain" | cut -d' ' -f1)" \
	"$(sha256sum "${apps_dir}/koreader.img" | cut -d' ' -f1)"
if [ -e "${apps_dir}/koreader.img.new" ]; then
	fail "the temp name is still on the card, so the rename did not happen"
else
	pass "and the temp name it was written under is gone"
fi
assert_contains "it was taken out of the bundle already on the card" "${err}" \
	"already on this device at ${card}/bundle/koreader.img.xz"
assert_contains "it was checked against the signed manifest first" "${err}" \
	"Checked KOReader."
assert_contains "and the reader is told what went on" "${err}" "Installed KOReader."
assert_contains "the mount was asked for, so the tile arrives with no restart" \
	"$(cat "${work}/appmount.log")" "appmount"

# And the state the page draws now.
out="$(update apps 2>/dev/null)"
assert_contains "the page now says the app is there and is this version" \
	"${out}" "$(printf 'koreader_state\tinstalled')"

# AN OLDER IMAGE ON THE CARD IS AN UPDATE, and the page says both numbers.
printf 'APP_NAME=koreader\nAPP_VERSION=v2026.07.1 (build 200)\n' \
	>"${apps_mounts}/koreader/app-version"
out="$(update apps 2>/dev/null)"
assert_contains "an older image on the card is an update" "${out}" \
	"$(printf 'koreader_state\tupdate')"
assert_contains "and the version on the device is reported with it" "${out}" \
	"$(printf 'koreader_installed\tv2026.07.1 (build 200)')"

# An image on the card that is not mounted cannot say what it is, and that is
# said rather than guessed at.
mv "${apps_mounts}/koreader/app-version" "${work}/app-version.away"
out="$(update apps 2>/dev/null)"
assert_contains "an image nothing has mounted is on the card and unknown" \
	"${out}" "$(printf 'koreader_state\tunknown')"
mv "${work}/app-version.away" "${apps_mounts}/koreader/app-version"

# check counts the stale ones, so the Software update page's own row can say so
# without running a second program.
printf 'APP_NAME=koreader\nAPP_VERSION=v2026.07.1 (build 200)\n' \
	>"${apps_mounts}/koreader/app-version"
out="$(update check --fake-release "${fake}" 2>/dev/null)"
assert_contains "check names the apps this release offers" "${out}" \
	"$(printf 'apps_offered\tkoreader')"
assert_contains "and counts the ones on this card that are out of date" "${out}" \
	"$(printf 'apps_updates\t1')"
printf 'APP_NAME=koreader\nAPP_VERSION=v2026.07.1 (build 300)\n' \
	>"${apps_mounts}/koreader/app-version"
out="$(update check --fake-release "${fake}" 2>/dev/null)"
assert_contains "and none when what is on the card is what is offered" "${out}" \
	"$(printf 'apps_updates\t0')"

# INSTALLING WHAT IS ALREADY THERE fetches nothing at all.
out="$(update install-app koreader --fake-release "${fake}" 2>&1)"
assert_contains "installing the version already on the card fetches nothing" \
	"${out}" "already the version this release carries, so nothing was fetched"

# REMOVE takes off one file and leaves everything else alone.
: >"${work}/appmount.log"
printf 'a book\n' >"${work}/card/libra2-linux/koreader-state-stand-in"
if update remove-app koreader >/dev/null 2>"${work}/err"; then
	pass "remove-app takes the app off the card"
else
	fail "remove-app refused: $(tail -n 2 "${work}/err")"
fi
if [ -e "${apps_dir}/koreader.img" ]; then
	fail "the image is still on the card"
else
	pass "and the image is gone"
fi
assert_file "and what the app saved is untouched" \
	"${work}/card/libra2-linux/koreader-state-stand-in"
assert_contains "and the reader is told that in the same line" \
	"$(cat "${work}/err")" "anything it saved is still on the card"
assert_contains "the mount was taken down through the one program that knows" \
	"$(cat "${work}/appmount.log")" "appmount"
out="$(update apps 2>/dev/null)"
assert_contains "and the page offers it again" "${out}" \
	"$(printf 'koreader_state\tinstall')"

# Removing what is not there is a refusal with the path in it, not a silence.
if update remove-app koreader >/dev/null 2>"${work}/err"; then
	fail "remove-app succeeded on an app that is not installed"
else
	pass "remove-app on an app that is not there is refused"
fi
assert_contains "and it names what it looked for" "$(cat "${work}/err")" \
	"${apps_dir}/koreader.img"

# AND THE OTHER WAY THE BYTES ARRIVE: over the network, when there is no
# downloaded release on the card to take them out of. That is the ordinary case
# for a reader who wants an app and has not just installed a system update, and
# it goes down the same signed path: the hash in the manifest is what the
# download is held to.
rm -rf "${card:?}"/*
take_app_off_card
LIBRA2_TEST_APP_URL="bundle/koreader.img.xz" build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
if update install-app koreader --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	pass "install-app fetches the image when there is no bundle to take it from"
else
	fail "install-app refused: $(tail -n 2 "${work}/err")"
fi
assert_contains "and it says where it is getting it from" "$(cat "${work}/err")" \
	"Getting KOReader"
assert_file "and the image is on the card" "${apps_dir}/koreader.img"
assert_eq "byte for byte" \
	"$(sha256sum "${work}/app.plain" | cut -d' ' -f1)" \
	"$(sha256sum "${apps_dir}/koreader.img" | cut -d' ' -f1)"
if [ -e "${card}/koreader.img.xz.part" ]; then
	fail "the download it worked from is still on the card"
else
	pass "and the download it worked from was taken off the card"
fi
build_manifest 300 0
take_app_off_card

# An app this release does not offer, and a name that is not a name. The stem
# goes into a sed expression, so it is checked before it is used.
if update install-app nosuchapp --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	fail "install-app accepted an app the release does not offer"
else
	pass "install-app refuses an app the release does not offer"
fi
assert_contains "and says what it does offer" "$(cat "${work}/err")" "it offers: koreader"
if update install-app 'ko.*' --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	fail "install-app accepted a name with a regular expression in it"
else
	pass "install-app refuses a name that is not a plain app name"
fi
assert_contains "and says what a name is" "$(cat "${work}/err")" \
	"lower case letters, digits and hyphens"

# A bundle that does not match the signed manifest is refused, and the card is
# left exactly as it was. The bytes are corrupted in the unpacked bundle, which
# is where install-app takes them from.
rm -rf "${card:?}"/*
take_app_off_card
update check --fake-release "${fake}" >/dev/null 2>&1
update download --fake-release "${fake}" >/dev/null 2>&1
dd if=/dev/urandom of="${card}/bundle/koreader.img.xz" bs=1024 count=8 2>/dev/null
if update install-app koreader --fake-release "${fake}" >/dev/null 2>"${work}/err"; then
	fail "install-app wrote an image that did not match the signed manifest"
else
	pass "install-app refuses an image that does not match the signed manifest"
fi
assert_contains "and says so in the reader's own terms" "$(cat "${work}/err")" \
	"did not match its signature, so nothing has been changed"
if [ -e "${apps_dir}/koreader.img" ] || [ -e "${apps_dir}/koreader.img.new" ]; then
	fail "and it left something on the card"
else
	pass "and nothing was left on the card"
fi

rm -rf "${card:?}"/*
take_app_off_card
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
update download --fake-release "${fake}" >/dev/null 2>&1

heading "an image with no public key refuses everything, and says why"

rm -rf "${card:?}"/*
build_manifest 300 0
empty_keys="${work}/no-keys"
mkdir -p "${empty_keys}"
if LIBRA2_UPDATE_KEY_DIR="${empty_keys}" update check --fake-release "${fake}" \
	>/dev/null 2>"${work}/err"; then
	fail "an image with no signing key accepted a release"
else
	pass "an image with no signing key refuses a release"
fi
assert_contains "and it names the directory it looked in" \
	"$(cat "${work}/err")" "${empty_keys}"

heading "clear takes a downloaded release off the card"

rm -rf "${card:?}"/*
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>&1
update download --fake-release "${fake}" >/dev/null 2>&1
assert_file "the bundle is there to begin with" "${card}/inkhub-0.8.0-b300.tar"
if update clear >/dev/null 2>"${work}/err"; then
	pass "clear succeeds"
else
	fail "clear refused: $(tail -n 2 "${work}/err")"
fi
if [ -f "${card}/inkhub-0.8.0-b300.tar" ] || [ -d "${card}/bundle" ]; then
	fail "clear left the downloaded release on the card"
else
	pass "and the bundle and its unpacked copy are gone"
fi
# The manifest stays: what was cleared is the download, not the knowledge that
# a release exists, and the page still has something to offer.
assert_file "the manifest is still there, so the page can offer it again" \
	"${card}/manifest.json"

heading "status always answers, and says whether this image can verify at all"

out="$(update status 2>/dev/null)"
assert_contains "status reports the installed build" "${out}" "$(printf 'installed_build\t200')"
assert_contains "and whether there is a key to verify with" "${out}" "$(printf 'can_verify\tyes')"

heading "a record left mid-install is settled by the build the device is running"

# ROUND 9c-4. Builds 394 and 397 both went onto the development unit
# correctly, both were called failures by a read-back that was reading a cache
# somebody kept refilling, and after the power button the device came up on
# the new build with a record still saying the install had failed: a page
# telling a reader to plug a working device into a computer. A device cannot
# be running a system that was never written, so the record is settled by the
# evidence, at boot and at every check.
rm -rf "${card:?}"/*

# write_state PHASE BUILD - a record of an install of BUILD that stopped in
# PHASE, exactly as stage 2 leaves one.
write_state() {
	printf 'phase\t%s\ninstalled_version\t0.7.0\ninstalled_build\t200\nversion\t0.8.0\nbuild\t%s\npercent\t20\nerror\tthe system did not read back correctly\n' \
		"$1" "$2" >"${card}/state"
}
state_field() {
	awk -F'\t' -v k="$1" '$1 == k { print $2; exit }' "${card}/state"
}

write_state failed 300
write_release_file 300
if update self-heal >/dev/null 2>"${work}/err"; then
	pass "self-heal runs on a device that restarted onto the new build"
else
	fail "self-heal refused: $(tail -n 2 "${work}/err")"
fi
assert_eq "a device running the build it was installing is not still failing to install it" \
	"installed" "$(state_field phase)"
assert_eq "the page is told all of it went on" "100" "$(state_field percent)"
assert_eq "and there is no reason left on the record" "" "$(state_field error)"
assert_eq "and the build it reports running is the one it is running" \
	"300" "$(state_field installed_build)"
assert_contains "and the reader is told in one line" "$(cat "${work}/err")" \
	"This device is running the build it was installing, so that update is finished after all."

write_state installing 300
update self-heal >/dev/null 2>&1
assert_eq "a record still saying an install is going is settled the same way" \
	"installed" "$(state_field phase)"

# The case it must never touch: an install that really did fail, on a device
# still running the build it had before.
write_state failed 300
write_release_file 200
update self-heal >/dev/null 2>"${work}/err"
assert_eq "an install that really did fail is left saying so" "failed" "$(state_field phase)"
assert_eq "with the reason the page shows" \
	"the system did not read back correctly" "$(state_field error)"
assert_not_contains "and nothing is said to the reader about it" \
	"$(cat "${work}/err")" "finished after all"

# And a phase that is not one of the two mid-install ones is never rewritten,
# whatever the numbers say.
printf 'phase\tready\nbuild\t200\n' >"${card}/state"
update self-heal >/dev/null 2>&1
assert_eq "a release downloaded and waiting to go on is left alone" \
	"ready" "$(state_field phase)"

# ROUND 25b: A RECORD THAT SAYS `installed` IS REFRESHED AGAINST THE RUNNING
# BUILD. Stage 2 writes that record on the device that is about to restart, so
# what it says this device is RUNNING is right by one restart and no more. A
# 413 device showed "installed 397" on its own page, which is the page telling
# a reader they are on a build they are not.
printf 'phase\tinstalled\ninstalled_version\t0.7.0\ninstalled_build\t397\nversion\t0.7.0\nbuild\t413\npercent\t100\nerror\t\n' \
	>"${card}/state"
write_release_file 413
update self-heal >/dev/null 2>"${work}/err"
assert_eq "the record says this device is running the build it is running" \
	"413" "$(state_field installed_build)"
assert_eq "and nothing else on it was touched" "installed" "$(state_field phase)"
assert_eq "including what it went on as" "413" "$(state_field build)"
# And it is idempotent: run again on a record that already agrees and nothing
# is written and nothing is said.
update self-heal >/dev/null 2>"${work}/err2"
assert_eq "a record that already agrees is left exactly as it is" \
	"413" "$(state_field installed_build)"
assert_eq "and nothing is said about it" "" "$(tr -d ' \n' <"${work}/err2")"
write_release_file 200

# check settles it too, because the page asks for a check far more often than
# a device restarts, and it must not report a failure the restart disproved.
write_state failed 300
write_release_file 300
build_manifest 300 0
update check --fake-release "${fake}" >/dev/null 2>"${work}/err"
assert_ne "a check does not report the failure the restart disproved" \
	"failed" "$(state_field phase)"
write_release_file 200

rm -f "${card}/state"
if update self-heal >/dev/null 2>&1; then
	pass "and with no record at all there is nothing to settle and nothing to say"
else
	fail "self-heal failed on a card with no record on it"
fi

# It runs at boot, from the wrapper init respawns, before the launcher opens
# the file it draws from (docs/apps.md section 13).
session_src="$(cat "${REPO}/mainline/rootfs/usr/sbin/libra2-session" 2>/dev/null || true)"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "the wrapper init respawns runs it at every start" \
	"${session_src}" '"${UPDATER}" self-heal'
sess_heal="$(grep -Fn 'self-heal' "${REPO}/mainline/rootfs/usr/sbin/libra2-session" |
	head -1 | cut -d: -f1)"
# shellcheck disable=SC2016
sess_exec="$(grep -Fn 'exec "${launcher}" >>' "${REPO}/mainline/rootfs/usr/sbin/libra2-session" |
	head -1 | cut -d: -f1)"
if [ -n "${sess_heal}" ] && [ -n "${sess_exec}" ] && [ "${sess_heal}" -lt "${sess_exec}" ]; then
	pass "and before it execs the launcher, so the page reads a settled record"
else
	fail "the wrapper settles the record after starting the launcher"
fi
assert_contains "and a wrapper with no updater beside it still starts a launcher" \
	"${session_src}" "so a record left mid-install is not settled here"

heading "the caches the install kept are put back at the first start after it"

# ROUND 9c-5. The install writes p1 whole and p1 carries /var/lib/libra2:
# every cover, every thumbnail plate, the sleeping face and the 48 MB document
# cache. After the 485 install Home drew the no-cover plate for every book and
# the first open of each one paid the whole parse again. So stage 2 copies that
# tree onto the card before it writes, and this is the other end of it: the
# self-heal the wrapper runs at every start, before the launcher opens
# anything, putting the copy back onto the new system.
#
# The install half is driven end to end in tests/92-update-install-loop.sh,
# which has a tmpfs and a loop device. What is driven here is the boot half,
# against a preserve directory of exactly the shape stage 2 leaves.

varlib="${work}/varlib"
preserve="${card}/preserve"

# make_preserve BUILD - a preserve directory as stage 2 writes one: a manifest
# with a header, one line per path, and a tree beside it.
make_preserve() {
	rm -rf "${preserve}"
	mkdir -p "${preserve}/tree/reader/doccache"
	printf 'this stands in for a rendered cover\n' \
		>"${preserve}/tree/reader/cover.pgm"
	dd if=/dev/urandom of="${preserve}/tree/reader/doccache/a.dc" \
		bs=1024 count=64 2>/dev/null
	cover_n="$(wc -c <"${preserve}/tree/reader/cover.pgm" | tr -d ' ')"
	dc_n="$(wc -c <"${preserve}/tree/reader/doccache/a.dc" | tr -d ' ')"
	# Taken now, because a copy that goes back is taken off the card.
	dc_sha="$(sha256sum "${preserve}/tree/reader/doccache/a.dc" | cut -d' ' -f1)"
	{
		printf 'preserve\t1\n'
		printf 'build\t%s\n' "$1"
		printf 'version\t0.8.0\n'
		printf 'root\t%s\n' "${varlib}"
		printf 'd\treader\t0755\n'
		printf 'd\treader/doccache\t0700\n'
		printf 'f\treader/cover.pgm\t%s\t0644\n' "${cover_n}"
		printf 'f\treader/doccache/a.dc\t%s\t0600\n' "${dc_n}"
		# vfat holds no symlink, so the target is written down and the
		# restore makes the link again.
		printf 'l\treader/face-off.pgm\tcover.pgm\n'
		printf 'end\t2\t%s\n' "$((cover_n + dc_n))"
	} >"${preserve}/manifest"
}

# The script itself rather than the update helper, so the state directory
# override reaches it: an assignment in front of a shell FUNCTION is the
# calling shell's variable, and this one has to be in the child's environment.
heal() {
	LIBRA2_UPDATE_STATE_ROOT="${varlib}" sh "${script}" self-heal \
		>/dev/null 2>"${work}/err"
	heal_status=$?
	heal_err="$(cat "${work}/err")"
}

rm -rf "${card:?}"/* "${varlib}"
write_release_file 300
write_state installed 300
make_preserve 300
# The new system comes up with the directory and nothing in it, which is what
# a freshly written p1 really carries.
mkdir -p "${varlib}"
heal
assert_eq "self-heal succeeds on the first start after an install" "0" "${heal_status}"
assert_file "the cover is back where the reader looks for it" \
	"${varlib}/reader/cover.pgm"
assert_file "and so is the document cache" "${varlib}/reader/doccache/a.dc"
assert_eq "byte for byte, not merely present" "${dc_sha}" \
	"$(sha256sum "${varlib}/reader/doccache/a.dc" | cut -d' ' -f1)"
if [ -L "${varlib}/reader/face-off.pgm" ]; then
	pass "the link the card could not hold was made again"
else
	fail "the preserved link was not restored"
fi
assert_eq "pointing where it pointed" "cover.pgm" \
	"$(readlink "${varlib}/reader/face-off.pgm" 2>/dev/null)"
# vfat drops the mode as well as the ownership, so the manifest carries it.
assert_eq "the mode the card could not hold was put back too" "600" \
	"$(stat -c '%a' "${varlib}/reader/doccache/a.dc" 2>/dev/null)"
assert_eq "on directories as well as files" "700" \
	"$(stat -c '%a' "${varlib}/reader/doccache" 2>/dev/null)"
assert_contains "and the reader is told how much came back, in one line" \
	"${heal_err}" "MB of caches back."
if [ -d "${preserve}" ]; then
	fail "the copy is still on the card after it was put back"
else
	pass "and the copy is off the card, because it has been used"
fi

# A second start has nothing to do and says nothing, which matters: this runs
# before every launcher on every boot.
heal
assert_eq "a start with no copy on the card succeeds" "0" "${heal_status}"
assert_not_contains "and says nothing about caches at all" \
	"${heal_err}" "caches"

heading "a copy that does not check is thrown away, in one line"

# A card can be pulled out halfway through a copy, and vfat can hand back a
# file shorter than the one that went on. What is in that directory is a
# cache in every case, so the rule is blunt: it checks, or it goes.
rm -rf "${varlib}"
mkdir -p "${varlib}"
write_release_file 300
write_state installed 300
make_preserve 300
printf 'short\n' >"${preserve}/tree/reader/doccache/a.dc"
heal
assert_eq "self-heal still succeeds, because a cache is not an install" \
	"0" "${heal_status}"
assert_contains "the reader is told the caches were not put back" \
	"${heal_err}" "The caches kept from the last update were not put back"
assert_contains "and what did not add up is in the brackets" \
	"${heal_err}" "reader/doccache/a.dc"
if [ -d "${preserve}" ]; then
	fail "a copy that did not check was left on the card"
else
	pass "and it is off the card rather than left for the next start"
fi
if [ -e "${varlib}/reader/cover.pgm" ]; then
	fail "half of a copy that did not check went back anyway"
else
	pass "and nothing out of it was written into the state directory"
fi

# The same rule for a manifest that names a file the card does not have.
rm -rf "${varlib}"
mkdir -p "${varlib}"
make_preserve 300
rm -f "${preserve}/tree/reader/cover.pgm"
heal
assert_contains "a file in the manifest and not on the card is the same answer" \
	"${heal_err}" "is in the manifest and not on the card"

# And for one this build cannot read at all.
make_preserve 300
sed -i 's/^preserve\t1$/preserve\t9/' "${preserve}/manifest"
heal
assert_contains "a copy written in a format this build does not read is thrown away" \
	"${heal_err}" "this build reads format 1"

heading "a copy kept for another build is thrown away too"

# The preserve names the build whose install made it, so the copy that matches
# is the one this device has just come back from. Anything else is a leftover:
# an install that never finished, or a card moved between two devices.
rm -rf "${varlib}"
mkdir -p "${varlib}"
write_release_file 300
write_state installed 300
make_preserve 299
heal
assert_contains "a copy from another build is not put back" \
	"${heal_err}" "it was kept for build 299 and this device is running 300"
if [ -d "${preserve}" ]; then
	fail "a copy from another build was left on the card"
else
	pass "and it is off the card"
fi

# The record on the card has to agree as well. A device running 300 whose
# record says the install was of 301 is a device whose story does not add up,
# and a cache is not the thing to resolve it with.
rm -rf "${varlib}"
mkdir -p "${varlib}"
write_release_file 300
write_state ready 301
make_preserve 300
heal
assert_contains "a record naming a different build is not put back either" \
	"${heal_err}" "the record on the card says build 301"

rm -rf "${card:?}"/* "${varlib}"
write_release_file 200

# ---------------------------------------------------------------------------
# The pipeline, dry run, and the manifest it produces
# ---------------------------------------------------------------------------

heading "tools/release.sh refuses the things a release must never do"

assert_file "the pipeline script exists" "${release_sh}"
src="$(cat "${release_sh}" 2>/dev/null || true)"
assert_contains "gh is called with --draft" "${src}" "--draft"
if grep -qE '^[^#]*--draft=false|^[^#]*--latest' "${release_sh}"; then
	fail "the pipeline has a way to publish something other than a draft"
else
	pass "and there is no flag anywhere in it that publishes"
fi
assert_contains "the secret key is looked for outside the repository" \
	"${src}" 'INKHUB_HOME'

heading "the pipeline's dry run produces a manifest the updater accepts"

# A fake out/ with the four artefacts in the shapes the real ones have, and a
# p1 manifest carrying the build number and commit that build-p1-image.sh
# records. The pipeline refuses if those do not match the checkout, which is
# the staleness gate, so the test has to build them from the checkout too.
fout="${work}/fake-out"
mkdir -p "${fout}/mainline"
dd if=/dev/urandom of="${fout}/p1-mainline.ext4" bs=1048576 count=2 2>/dev/null
dd if=/dev/urandom of="${fout}/mainline/zImage" bs=1024 count=64 2>/dev/null
cp "${fake}/bundle/dtb.bin" "${fout}/mainline/imx6sll-kobo-libra2.dtb"

# git inside the container is looking at a bind mount owned by another uid,
# which it refuses to touch without this.
git config --global --add safe.directory "${REPO}" >/dev/null 2>&1 || true
build_no="$(git -C "${REPO}" rev-list --count HEAD 2>/dev/null || echo 0)"
# A full hash exercises staging across clones with different abbreviations.
commit="$(git -C "${REPO}" rev-parse HEAD 2>/dev/null || echo unknown)"
if [ -n "$(git -C "${REPO}" status --porcelain --untracked-files=no 2>/dev/null)" ]; then
	commit="$(git -C "${REPO}" rev-parse --short HEAD)-dirty"
fi

if [ "${build_no}" = "0" ]; then
	skip "no git history reachable from the container, so the pipeline cannot be driven"
else
	{
		echo "# out/p1-mainline.ext4: content manifest + provenance"
		echo "# sha256 $(sha256sum "${fout}/p1-mainline.ext4" | cut -d' ' -f1)"
		echo "# Version: 0.7.0 (from the repo VERSION file at p1 build time)"
		echo "# Build number: ${build_no}"
		echo "# Commit: ${commit}"
		echo "# Update keys: present (primary reserve)"
		echo "# SSH access: owner keys only"
	} >"${fout}/p1-manifest.txt"

	notes="${work}/notes.md"
	printf 'Software update from Settings.\n\nAnd a second paragraph.\n' >"${notes}"

	rel_work="${work}/staged"
	if MINISIGN="${bin}/minisign" INKHUB_PUB_DIR="${etc_keys}" \
		bash "${release_sh}" release --dry-run --allow-dirty \
		--out "${fout}" --work "${rel_work}" --notes "${notes}" \
		--key "${keys}/primary.key" --min-build 100 \
		>"${work}/rel.out" 2>"${work}/rel.err"; then
		pass "the pipeline staged a release and stopped before gh"
	else
		fail "the pipeline dry run failed: $(tail -n 5 "${work}/rel.err")"
	fi

	assert_file "it wrote a manifest" "${rel_work}/manifest.json"
	assert_file "and signed it" "${rel_work}/manifest.json.minisig"
	assert_contains "and it printed the gh command it did not run" \
		"$(cat "${work}/rel.err")" "release create"
	assert_contains "with --draft in it" "$(cat "${work}/rel.err")" "--draft"
	if python3 - "${rel_work}" <<'PY'
import pathlib, sys, tarfile
bundle, = pathlib.Path(sys.argv[1]).glob("inkhub-*.tar")
with tarfile.open(bundle) as archive:
    members = archive.getmembers()
    assert [m.name for m in members] == sorted(m.name for m in members)
    assert all(m.isfile() and m.uid == m.gid == m.mtime == 0
               and m.mode == 0o644 and not m.uname and not m.gname for m in members)
PY
	then
		pass "bundle metadata is portable and independent of the build host"
	else
		fail "bundle metadata was not normalized"
	fi

	# Every key unique across the whole document. That is what lets the
	# device read it with sed, and the pipeline asserts it too - this is
	# the assertion that the two agree.
	dupes="$(grep -oE '^[[:space:]]*"[a-z0-9_]+"[[:space:]]*:' "${rel_work}/manifest.json" |
		tr -d ' "' | sort | uniq -d || true)"
	if [ -z "${dupes}" ]; then
		pass "every field name in the manifest appears exactly once"
	else
		fail "the manifest repeats these field names, which the device refuses: ${dupes}"
	fi

	# The five assets the web installer reads (docs/web-installer.md 4.1).
	# Same flat scalar shape, same unique keys, same-origin URLs because
	# GitHub sends no CORS headers on a release asset download.
	man="$(cat "${rel_work}/manifest.json")"
	for key in webp1_url webp1_encoding webp1_plain_sha256 webkernel_url webdtb_url; do
		assert_contains "the manifest carries ${key} for the web installer" \
			"${man}" "\"${key}\""
	done
	assert_contains "and the browser's copy of p1 is gzip, which no browser lacks" \
		"${man}" '"webp1_encoding": "gzip"'
	assert_contains "and the web assets are same-origin paths, not GitHub URLs" \
		"${man}" '"webkernel_url": "/dl/zImage"'
	# The one that is easy to get wrong: the fastboot kernel target starts at
	# 2048, so the bare zImage goes over that channel and kernel-slot.img,
	# which carries the header sector at 2047 in front of the body, does not.
	assert_contains "the web kernel is the bare zImage, not the slot image" \
		"${man}" '"webkernel_file": "zImage"'
	assert_not_contains "which is not the bundle's kernel-slot.img" \
		"${man}" '"webkernel_file": "kernel-slot.img"'

	heading "a development SSH policy cannot be released"
	cp "${fout}/p1-manifest.txt" "${work}/p1-owner-keys.keep"
	sed '/^# SSH access:/d' "${work}/p1-owner-keys.keep" >"${fout}/p1-manifest.txt"
	if MINISIGN="${bin}/minisign" INKHUB_PUB_DIR="${etc_keys}" \
		bash "${release_sh}" stage --allow-dirty \
		--out "${fout}" --work "${work}/staged-dev-keys" --notes "${notes}" \
		--key "${keys}/primary.key" >/dev/null 2>"${work}/dev-keys.err"; then
		fail "the pipeline accepted an image without owner-only SSH policy"
	else
		assert_contains "the refusal identifies the SSH policy" \
			"$(cat "${work}/dev-keys.err")" "owner-only SSH access"
	fi
	if MINISIGN="${bin}/minisign" INKHUB_PUB_DIR="${etc_keys}" \
		bash "${release_sh}" release --development --allow-dirty --dry-run \
		--out "${fout}" --work "${work}/staged-development" --notes "${notes}" \
		--key "${keys}/primary.key" >/dev/null 2>"${work}/development.err"; then
		pass "an explicit development build accepts the bench access policy"
		assert_contains "development uploads are prereleases" \
			"$(cat "${work}/development.err")" "--prerelease"
	else
		fail "development staging failed: $(tail -n 5 "${work}/development.err")"
	fi
	if MINISIGN="${bin}/minisign" INKHUB_PUB_DIR="${etc_keys}" \
		bash "${release_sh}" publish --allow-dirty --dry-run \
		--out "${fout}" --work "${work}/staged-development" --notes "${notes}" \
		--key "${keys}/primary.key" >/dev/null 2>"${work}/development-publish.err"; then
		assert_contains "staged development channel survives a later publish without its flag" \
			"$(cat "${work}/development-publish.err")" "--prerelease"
	else
		fail "development publish rehearsal failed"
	fi
	cp "${work}/p1-owner-keys.keep" "${fout}/p1-manifest.txt"

	heading "a p1 image carrying E Ink's waveform is refused for a public release"

	# NOTICE says epdc.fw is not this project's to redistribute: it is the
	# development unit's own panel waveform. A public release of p1 as built
	# today would ship it, so the pipeline refuses unless somebody says out
	# loud that this release is private.
	cp "${fout}/p1-manifest.txt" "${work}/p1-manifest.keep"
	printf './lib/firmware/imx/epdc/epdc.fw\n' >>"${fout}/p1-manifest.txt"
	if MINISIGN="${bin}/minisign" INKHUB_PUB_DIR="${etc_keys}" \
		bash "${release_sh}" stage --allow-dirty \
		--out "${fout}" --work "${work}/staged-wf" --notes "${notes}" \
		--key "${keys}/primary.key" >/dev/null 2>"${work}/wf.err"; then
		fail "a p1 image carrying E Ink's waveform was staged for release"
	else
		pass "a p1 image carrying E Ink's waveform is refused"
	fi
	assert_contains "and the refusal says whose blob it is" \
		"$(cat "${work}/wf.err")" "not redistribute"
	if MINISIGN="${bin}/minisign" INKHUB_PUB_DIR="${etc_keys}" \
		bash "${release_sh}" stage --allow-dirty --waveform-included \
		--out "${fout}" --work "${work}/staged-wf" --notes "${notes}" \
		--key "${keys}/primary.key" >/dev/null 2>"${work}/wf2.err"; then
		pass "and it can still be staged on purpose, for a private bench release"
	else
		fail "--waveform-included did not let a private release through: $(tail -n 3 "${work}/wf2.err")"
	fi
	assert_contains "with a warning that says not to publish it" \
		"$(cat "${work}/wf2.err")" "must NOT be published publicly"
	cp "${work}/p1-manifest.keep" "${fout}/p1-manifest.txt"

	heading "the pipeline's manifest is one the updater accepts"

	# And the point of the whole exercise: the device takes it.
	pipe_fake="${work}/pipeline-release"
	mkdir -p "${pipe_fake}"
	cp "${rel_work}/manifest.json" "${rel_work}/manifest.json.minisig" "${pipe_fake}/"
	cp "${rel_work}"/inkhub-*.tar "${pipe_fake}/" 2>/dev/null || true
	rm -rf "${card:?}"/*
	# Above the pipeline's own --min-build 100 and below its build number,
	# which is the ordinary case: a device a few releases behind.
	write_release_file 150
	if out="$(update check --fake-release "${pipe_fake}" 2>"${work}/err")"; then
		pass "the updater accepts the manifest the pipeline just made"
		assert_contains "and offers it" "${out}" "$(printf 'available\tyes')"
		assert_contains "at the pipeline's build number" "${out}" "$(printf 'build\t%s' "${build_no}")"
	else
		fail "the updater refused the pipeline's own manifest: $(tail -n 3 "${work}/err")"
	fi
	write_release_file 200
fi

# ---------------------------------------------------------------------------
# The pivot, read out of the script rather than argued about
# ---------------------------------------------------------------------------

heading "stage 2 runs nothing that lives on the partition it overwrites"

words="${REPO}/tests/sh-command-words.py"
BUILTINS="
. : break cd command continue eval exec exit export getopts hash local read
readonly return set shift times trap type ulimit umask unset wait
"
in_list() {
	needle="$1"
	shift
	for item in "$@"; do
		[ "${item}" = "${needle}" ] && return 0
	done
	return 1
}

mapfile -t commands < <(python3 "${words}" --root stage2_main --show commands "${script}")
mapfile -t ignored < <(python3 "${words}" --root stage2_main --show ignored "${script}")
mapfile -t absolute < <(python3 "${words}" --root stage2_main --show absolute "${script}")

if [ "${#commands[@]}" -gt 15 ]; then
	pass "found ${#commands[@]} command words in stage 2's reach"
else
	fail "found only ${#commands[@]} command words: the lint is not seeing the script"
fi
if [ "${#ignored[@]}" -eq 0 ]; then
	pass "nothing in command position went unclassified"
else
	fail "the lint could not classify: ${ignored[*]}"
fi

applets="$(sed -n 's/^STAGE2_APPLETS="\(.*\)"$/\1/p' "${script}")"
optional="$(sed -n 's/^STAGE2_APPLETS_OPTIONAL="\(.*\)"$/\1/p' "${script}")"
if [ -n "${applets}" ]; then
	pass "the updater declares STAGE2_APPLETS"
else
	fail "the updater declares no STAGE2_APPLETS list"
fi
# shellcheck disable=SC2206  # deliberate word split of a declared list
staged=(${applets} ${optional} ${BUILTINS})
unstaged=()
for c in "${commands[@]}"; do
	in_list "${c}" "${staged[@]}" || unstaged+=("${c}")
done
if [ "${#unstaged[@]}" -eq 0 ]; then
	pass "all ${#commands[@]} of them are staged applets or shell builtins"
else
	fail "stage 2 would resolve these through PATH onto the overwritten rootfs: ${unstaged[*]}"
fi

# The other direction, so the list cannot fill up with applets nothing uses.
DELIBERATE_EXTRAS=(reboot test)
unused=()
for a in ${applets}; do
	in_list "${a}" "${commands[@]}" && continue
	in_list "${a}" "${DELIBERATE_EXTRAS[@]}" && continue
	unused+=("${a}")
done
if [ "${#unused[@]}" -eq 0 ]; then
	pass "no applet is staged that nothing accounts for"
else
	fail "staged but unused and undeclared as deliberate: ${unused[*]}"
fi

for a in "${absolute[@]}"; do
	# shellcheck disable=SC2016  # matching literal script text, not expanding it
	case "${a}" in
	'"${STAGE_DIR}'/*) pass "runs ${a} out of the staging directory" ;;
	*) fail "stage 2 runs ${a}, which is not under \${STAGE_DIR}" ;;
	esac
done

usrc="$(cat "${script}")"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "PATH is replaced, not narrowed" "${usrc}" 'PATH="${STAGE_DIR}/bin"'
assert_contains "and exported to what it runs" "${usrc}" "export PATH"
assert_contains "stage 2 asserts its own self-containment" "${usrc}" "assert_self_contained"
# shellcheck disable=SC2016
assert_contains "and reboots through the staged busybox by absolute path" \
	"${usrc}" '"${STAGE_DIR}/bin/reboot" -f'

heading "the write order is the runbook's, and the gate goes last"

body="$(sed -n '/^stage2_main()/,/^}/p' "${script}")"
# -F, and the whole call as it is written. The dry run summary a few lines
# above names every one of these sectors in the order they will be used, so a
# loose pattern matches the SUMMARY and certifies an order nothing performs.
line_of() { grep -Fn "$1" <<<"${body}" | head -1 | cut -d: -f1; }
at_p1="$(line_of 'apply_log "Writing the system.')"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
at_kernel="$(line_of 'write_raw "${STAGE_DIR}/${APPLY_KERNEL}" "${APPLY_DISK}"')"
at_zero="$(line_of 'invalidating the device tree header at sector')"
# shellcheck disable=SC2016
at_dtb="$(line_of 'write_raw "${STAGE_DIR}/${APPLY_DTB}" "${APPLY_DISK}"')"
# shellcheck disable=SC2016
at_hdr="$(line_of 'write_raw "${STAGE_DIR}/${APPLY_DTB_HDR}" "${APPLY_DISK}"')"
for pair in "p1 ${at_p1}" "kernel ${at_kernel}" "zero ${at_zero}" \
	"dtb ${at_dtb}" "header ${at_hdr}"; do
	if [ -n "${pair#* }" ]; then
		pass "the ${pair%% *} write is in stage 2 where the lint can see it"
	else
		fail "the ${pair%% *} write was not found in stage2_main"
	fi
done
if [ -n "${at_p1}" ] && [ -n "${at_kernel}" ] && [ "${at_p1}" -lt "${at_kernel}" ]; then
	pass "p1 is written first, while every raw slot is still the old matching pair"
else
	fail "p1 is not written before the kernel slot"
fi
if [ -n "${at_kernel}" ] && [ -n "${at_zero}" ] && [ "${at_kernel}" -lt "${at_zero}" ]; then
	pass "the kernel slot is written and verified before the device tree is touched"
else
	fail "the kernel slot is not written before the device tree"
fi
if [ -n "${at_zero}" ] && [ -n "${at_dtb}" ] && [ "${at_zero}" -lt "${at_dtb}" ]; then
	pass "the device tree gate is invalidated before the body is written"
else
	fail "the device tree gate is not invalidated first"
fi
if [ -n "${at_dtb}" ] && [ -n "${at_hdr}" ] && [ "${at_dtb}" -lt "${at_hdr}" ]; then
	pass "and the header sector, the gate U-Boot checks, is the last write"
else
	fail "the device tree header is not the last write"
fi

heading "stage 2 closes the filesystem it is about to overwrite, first"

# Round 9c-3. The remount has been in this script since round 1 and it never
# ran on the device, because the mountpoint was looked up by the partition's
# device name and this image's root mount answers /dev/root. What is asserted
# here is the ORDER and the SHAPE of the fix, because an unprivileged
# container cannot reach stage 2 at all; tests/92 drives it against a real
# mount on a loop device.
s2="$(sed -n '/^stage2_main()/,/^}/p' "${script}")"
s2_line() { grep -Fn "$1" <<<"${s2}" | head -1 | cut -d: -f1; }
# shellcheck disable=SC2016  # matching literal script text, not expanding it
at_find="$(s2_line 'find_quiesce_target "${APPLY_PART}"')"
# shellcheck disable=SC2016
at_quiesce="$(s2_line 'quiesce_for_write "${QUIESCE_MP}"')"
at_write="$(s2_line 'apply_log "Writing the system.')"
for pair in "lookup ${at_find}" "quiesce ${at_quiesce}" "write ${at_write}"; do
	if [ -n "${pair#* }" ]; then
		pass "the ${pair%% *} step is in stage 2 where the lint can see it"
	else
		fail "the ${pair%% *} step was not found in stage2_main"
	fi
done
if [ -n "${at_find}" ] && [ -n "${at_quiesce}" ] && [ "${at_find}" -lt "${at_quiesce}" ]; then
	pass "the mountpoint is worked out before anything is closed"
else
	fail "stage 2 does not look the mountpoint up before quiescing"
fi
if [ -n "${at_quiesce}" ] && [ -n "${at_write}" ] && [ "${at_quiesce}" -lt "${at_write}" ]; then
	pass "and the filesystem is quiesced before the first byte is written"
else
	fail "stage 2 writes the system before quiescing it"
fi
assert_not_contains "stage 2 no longer asks for the mountpoint by the device's name alone, which is what failed" \
	"${s2}" 'mount_point_of'

# ROUND 9c-5. The copy of the caches reads /var/lib/libra2, which is on the
# partition this install replaces, so it has to be on the near side of the
# remount: after it, the rule the header states - nothing stage 2 touches
# lives on the partition it overwrites - would have its first exception. It is
# also 50 MB onto a vfat card, and the launcher is held still from the remount
# onwards, so a reader watches a live page here rather than a frozen one.
at_preserve="$(s2_line 'preserve_caches')"
if [ -n "${at_preserve}" ]; then
	pass "the copy of the caches is in stage 2 where the lint can see it"
else
	fail "stage 2 never copies the caches off"
fi
if [ -n "${at_preserve}" ] && [ -n "${at_quiesce}" ] && [ "${at_preserve}" -lt "${at_quiesce}" ]; then
	pass "and it is taken before the remount, not after it"
else
	fail "stage 2 copies the caches after the remount, where the rootfs is the one thing it must not need"
fi
if [ -n "${at_preserve}" ] && [ -n "${at_write}" ] && [ "${at_preserve}" -lt "${at_write}" ]; then
	pass "and long before the first byte of the new system goes down"
else
	fail "stage 2 copies the caches after writing over them"
fi

preserve_fn="$(sed -n '/^preserve_caches()/,/^}/p' "${script}")"
assert_contains "the copy carries a manifest of what it copied" \
	"${preserve_fn}" "pres_manifest"
assert_contains "with the build it was kept for on it" \
	"${preserve_fn}" 'printf '"'"'build\t%s\n'"'"''
assert_contains "and a size for every file, because that is what the restore checks" \
	"${preserve_fn}" 'printf '"'"'f\t%s\t%s\t%s\n'"'"''
assert_contains "the card holds no symlink, so where each one pointed is written down" \
	"${preserve_fn}" 'printf '"'"'l\t%s\t%s\n'"'"''
assert_contains "and no ownership either, so the mode is" \
	"${preserve_fn}" "mode_of"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "a copy that could not be finished is removed rather than half kept" \
	"${preserve_fn}" 'rm -rf "${APPLY_PRESERVE_DIR}"'
assert_contains "and the reader is told how much was kept" \
	"${preserve_fn}" "MB of caches on the card."

restore_fn="$(sed -n '/^restore_preserved()/,/^}/p' "${script}")"
assert_contains "the restore refuses a copy this build cannot read" \
	"${restore_fn}" "PRESERVE_FORMAT"
assert_contains "one kept for another build" "${restore_fn}" "INSTALLED_BUILD"
assert_contains "and one the record on the card disagrees with" \
	"${restore_fn}" "state_get build"
# The card is removable, so nothing on it says where this device writes.
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "and it writes into this build's own state directory, never the one the card names" \
	"${restore_fn}" 'STATE_ROOT}/${rp_rel}'
assert_contains "and says how much came back" "${restore_fn}" "MB of caches back."

heading "a parked app is stopped by the install, and only once the launcher is held"

# ROUND 9c-5, AND THE ORDER IS THE WHOLE OF WHY IT IS SAFE. The launcher is
# what starts an app, and hold_respawned has already stopped the launcher with
# a SIGSTOP by the time the first terminate goes out - so nothing starts a
# replacement, and a stopped parent cannot reap, so the app ends as a zombie
# that holds no descriptor and no mapping. The remount cares about the
# descriptors and they are gone with the process.
stop_fn="$(sed -n '/^stop_userspace()/,/^}/p' "${script}")"
at_hold="$(grep -Fn 'hold_respawned' <<<"${stop_fn}" | head -1 | cut -d: -f1)"
at_parked="$(grep -Fn 'stop_parked_apps' <<<"${stop_fn}" | head -1 | cut -d: -f1)"
if [ -n "${at_hold}" ] && [ -n "${at_parked}" ] && [ "${at_hold}" -lt "${at_parked}" ]; then
	pass "the launcher is held still before a parked app is closed"
else
	fail "a parked app is closed before the launcher is held, so the launcher could start another one"
fi
parked_fn="$(sed -n '/^stop_parked_apps()/,/^}/p' "${script}")"
assert_contains "it asks the same scan every other part of this question asks" \
	"${parked_fn}" "scan_writers"
assert_contains "and closes it the way the home screen would, with a terminate" \
	"${parked_fn}" "kill -TERM"
assert_contains "then waits for it to go" "${parked_fn}" "parked_still_here"
assert_contains "and only then takes it the hard way" "${parked_fn}" "kill -9"
zombie_fn="$(sed -n '/^parked_still_here()/,/^}/p' "${script}")"
assert_contains "a process the stopped launcher cannot reap counts as gone" \
	"${zombie_fn}" "Z | X"

parked_pred="$(sed -n '/^app_parked()/,/^}/p' "${script}")"
assert_contains "what says an app is parked is the panel file, and nothing else" \
	"${parked_pred}" "app_panel_file"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "its presence, which is what the contract says it means" \
	"${parked_pred}" '[ -e "${APP_PANEL_FILE}" ]'
env_pred="$(sed -n '/^app_panel_file()/,/^}/p' "${script}")"
assert_contains "and the file is read out of the app's own environment" \
	"${env_pred}" "LIBRA2_PANEL_FILE"
assert_contains "which is where /proc keeps it" "${env_pred}" "/environ"

lookup="$(sed -n '/^find_quiesce_target()/,/^}/p' "${script}")"
assert_contains "the lookup still tries the name first" "${lookup}" "mount_point_of"
assert_contains "then falls back to the root mount's device numbers" \
	"${lookup}" "root_mount_numbers"
assert_contains "against the target's own" "${lookup}" "partition_numbers"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "and when they are the pair, the answer is this system's own root" \
	"${lookup}" 'QUIESCE_MP="${ROOT_MP}"'

quiesce="$(sed -n '/^quiesce_for_write()/,/^}/p' "${script}")"
assert_contains "the quiesce stops our own daemons first" "${quiesce}" "stop_userspace"
assert_contains "then flushes what they had in hand" "${quiesce}" "sync"
# shellcheck disable=SC2016
assert_contains "then remounts it read-only" "${quiesce}" 'mount -o remount,ro "${quiesce_mp}"'
assert_contains "and when that is refused it reads who is holding it" \
	"${quiesce}" "can_quiesce"
assert_contains "and says so, rather than writing anyway" \
	"${quiesce}" "Something else on this device is writing to the system, so nothing has been written."
assert_contains "with the names in the brackets" "${quiesce}" "QUIESCE_BLOCKERS"

# Round 14i-3: one question, one function, and both paths take their answer
# from it. The install path asks the kernel first and reads this list only to
# explain a refusal the kernel has already given; the pre-flight has no kernel
# to ask and reads the list as the whole answer. That is exactly why the list
# has to be the set that would refuse the remount and nothing wider.
preflight_fn="$(sed -n '/^preflight_quiesce()/,/^}/p' "${script}")"
assert_contains "the pre-flight asks the same question with the same function" \
	"${preflight_fn}" "can_quiesce"
assert_contains "and reports what it named" "${preflight_fn}" "QUIESCE_BLOCKERS"
predicate="$(sed -n '/^can_quiesce()/,/^}/p' "${script}")"
assert_contains "which is the holders scan, with ours left out of the verdict" \
	"${predicate}" "WRITERS_OTHER"
scan="$(sed -n '/^scan_writers()/,/^}/p' "${script}")"
assert_contains "and a writable mapping only counts when it is shared" \
	"${scan}" "*w*s) : ;;"
assert_not_contains "not when it is private, which every process on this device has" \
	"${scan}" "*w*) : ;;"
# Round 9c-5: a parked app is neither one of the daemons the install closes by
# name nor a stranger it refuses for, so the scan puts it in a list of its own
# and the verdict is written from the other one.
assert_contains "a parked app has a list of its own" "${scan}" "WRITERS_PARKED"
assert_contains "and the scan asks the panel file, not a list of app names" \
	"${scan}" "app_parked"
assert_not_contains "and it is not in what a refusal is written from" \
	"${predicate}" "WRITERS_PARKED"
assert_contains "and the belt to the braces where the image has it" \
	"${quiesce}" "freeze_quiesced"

applets="$(sed -n 's/^STAGE2_APPLETS="\(.*\)"$/\1/p' "${script}")"
optional="$(sed -n 's/^STAGE2_APPLETS_OPTIONAL="\(.*\)"$/\1/p' "${script}")"
assert_contains "readlink is staged, because the holders cannot be named without it" \
	" ${applets} " " readlink "
assert_not_contains "and fuser is gone, because this image never had the applet" \
	" ${applets} ${optional} " " fuser "

heading "nothing stage 2 touches after the remount lives on the partition it overwrites"

# The whole reason the remount can be taken that early: from there to the
# reboot, every path stage 2 reads or writes is in RAM, on the card, in the
# kernel's own filesystems, or a raw device. The script declares that list in
# its header and this reads the two against each other, following the
# functions stage 2 calls after the remount as well as the body itself.
after_out="${work}/after-remount.txt"
python3 - "${script}" >"${after_out}" 2>&1 <<'PYEOF'
import re
import sys

lines = open(sys.argv[1], encoding="utf-8").read().splitlines()

declared = [m.group(1) for m in
            (re.match(r"^# AFTER-REMOUNT (\S+)", ln) for ln in lines) if m]

bodies = {}
name = None
for ln in lines:
    m = re.match(r"^([a-z_][a-z0-9_]*)\(\) \{$", ln)
    if m:
        name = m.group(1)
        bodies[name] = []
        continue
    if name is not None:
        if ln == "}":
            name = None
        else:
            bodies[name].append(ln)

main = bodies["stage2_main"]
at = [i for i, ln in enumerate(main)
      if re.match(r'^\s*quiesce_for_write\s', ln)]
if len(at) != 1:
    print("the quiesce is not called exactly once in stage2_main")
    sys.exit(1)
region = main[at[0] + 1:]

seen = set()
todo = []


def follow(block):
    for ln in block:
        stripped = ln.strip()
        if stripped.startswith("#"):
            continue
        for word in re.findall(r"[a-z_][a-z0-9_]*", stripped):
            if word in bodies and word not in seen:
                seen.add(word)
                todo.append(word)


follow(region)
collected = list(region)
while todo:
    f = todo.pop()
    collected.extend(bodies[f])
    follow(bodies[f])

# A path is a literal one under a real top level directory, or one rooted at a
# shell variable. A bare variable counts when its NAME says it holds a path;
# ${APPLY_BUILD} is a number and not something anybody opens.
PATH_VAR = re.compile(r"\$\{([A-Z][A-Z0-9_]*)\}((?:/[^\"'\s;)]*)?)")
PATH_LIT = re.compile(
    r"(?<![\w${}./-])(/(?:dev|proc|sys|etc|var|run|tmp|mnt|usr|bin|sbin|lib|opt)"
    r"(?:/[\w.+-]+)*)")
PATH_NAME = re.compile(
    r"(PART|DISK|DIR|FILE|STATE|LOG|MP|PROC|MOUNTS|MOUNTINFO|SYS_BLOCK|PATH)$")
# A path inside a sentence is a path being SAID, not one being opened. What is
# still read out of those lines is any command substitution in them.
SPEAKS = re.compile(r"^(say|die|apply_log|apply_state)\b")
SUBST = re.compile(r"\$\([^)]*\)")

found = {}
for ln in collected:
    stripped = ln.strip()
    if stripped.startswith("#"):
        continue
    if SPEAKS.match(stripped):
        stripped = " ".join(SUBST.findall(stripped))
    for m in PATH_VAR.finditer(stripped):
        var, tail = m.group(1), m.group(2)
        if not tail and not PATH_NAME.search(var):
            continue
        found.setdefault("${%s}%s" % (var, tail), stripped)
    for m in PATH_LIT.finditer(stripped):
        found.setdefault(m.group(1), stripped)

print("followed %d functions" % len(seen))
print("declared %d paths" % len(declared))
print("found %d paths" % len(found))
bad = [(t, w) for t, w in sorted(found.items())
       if not any(t == d or t.startswith(d) for d in declared)]
for t, w in bad:
    print("%s is touched after the remount and is not in the header: %s" % (t, w))
sys.exit(1 if bad else 0)
PYEOF
after_status=$?
after_seen="$(sed -n 's/^followed \([0-9]*\) functions$/\1/p' "${after_out}")"
after_found="$(sed -n 's/^found \([0-9]*\) paths$/\1/p' "${after_out}")"
if [ -n "${after_found}" ] && [ "${after_found}" -ge 8 ]; then
	pass "the lint read ${after_found} paths out of stage 2 and ${after_seen} functions it calls"
else
	fail "the lint found only ${after_found:-0} paths: it is not seeing the script"
fi
if [ "${after_status}" = "0" ]; then
	pass "and every one of them is one the header accounts for"
else
	fail "$(sed -n '4,$p' "${after_out}")"
fi

heading "a read-back is taken off the medium, three times, before it is a failure"

# ROUND 9c-4. Builds 394 and 397 both went onto the development unit perfectly
# and both were called failures, with two DIFFERENT wrong answers on the two
# reads. The launcher was killed, inittab respawned it within the second, and
# the new one read its binary and its faces off the partition being
# overwritten, through the same cache the read-back's own dd reads. So the
# reads come off the medium now, and there are three of them.
verify_fn="$(sed -n '/^verify_system()/,/^}/p' "${script}")"
flush_fn="$(sed -n '/^flush_for_read()/,/^}/p' "${script}")"
if [ -n "${verify_fn}" ] && [ -n "${flush_fn}" ]; then
	pass "the read-back and the flush in front of it are each one function"
else
	fail "the updater has no verify_system or no flush_for_read"
fi
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "the reads are counted, and there are three of them" \
	"${verify_fn}" 'while [ "${verify_try}" -le 3 ]; do'
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "every one of them is preceded by the flush" \
	"${verify_fn}" 'flush_for_read "${APPLY_PART}"'
# shellcheck disable=SC2016
assert_contains "and the third waits first, because a wrong verdict costs a cable" \
	"${verify_fn}" 'sleep "${VERIFY_SETTLE}"'
assert_contains "the pause is five seconds" "${usrc}" "VERIFY_SETTLE=5"
assert_contains "the flush pushes our own writes out" "${flush_fn}" "sync"
assert_contains "throws the block layer's buffers for that device away" \
	"${flush_fn}" "blockdev --flushbufs"
assert_contains "and empties the page cache the read would come through" \
	"${flush_fn}" "drop_caches"
# shellcheck disable=SC2016
assert_contains "and the same flush is what the raw slots are read through" \
	"$(sed -n '/^write_raw()/,/^}/p' "${script}")" 'flush_for_read "${dev}"'
assert_not_contains "the old two-read special case is gone from stage 2" \
	"${s2}" "Reading the system back a second time"

# The belt to those braces, and it is a probe rather than an assumption: a
# busybox built without the option answers by failing, not by saying so.
probe_fn="$(sed -n '/^probe_direct_read()/,/^}/p' "${script}")"
assert_contains "dd is asked whether it can read past the cache altogether" \
	"${probe_fn}" "iflag=direct"
assert_contains "and the answer is said out loud either way" \
	"${probe_fn}" "this dd does not take iflag=direct"
# shellcheck disable=SC2016
assert_contains "the read uses the flag only when the probe found one" \
	"$(sed -n '/^read_back_system()/,/^}/p' "${script}")" '${DIRECT_FLAG}'
fragment="$(cat "${REPO}/br2-external/board/kobo/libra2/busybox.fragment" 2>/dev/null || true)"
assert_contains "and the image is built with the option that carries it" \
	"${fragment}" "CONFIG_FEATURE_DD_IBS_OBS=y"

at_verify="$(s2_line 'if ! verify_system; then')"
at_three="$(s2_line 'three times over')"
at_release="$(s2_line 'release_after_failure')"
for pair in "read-back ${at_verify}" "refusal ${at_three}" "release ${at_release}"; do
	if [ -n "${pair#* }" ]; then
		pass "the ${pair%% *} step is in stage 2 where the lint can see it"
	else
		fail "the ${pair%% *} step was not found in stage2_main"
	fi
done
if [ -n "${at_verify}" ] && [ -n "${at_three}" ] && [ "${at_verify}" -lt "${at_three}" ]; then
	pass "and only after all three is it called a failure"
else
	fail "stage 2 gives up before it has read three times"
fi
assert_contains "the failure names the way back: the rescue image over a cable" \
	"${s2}" "fastboot boot fastboot-live.img"
assert_contains "and the raw copy from the host that goes with it" \
	"${s2}" "dd of=/dev/mmcblk0p1 bs=1M conv=fsync"
assert_contains "and the doc section that holds the whole procedure" \
	"${s2}" "docs/standalone-boot.md section 2.4"
recovery="$(grep -c "docs/standalone-boot.md section 2.4" <<<"${s2}")"
if [ "${recovery}" -ge 4 ]; then
	pass "every refusal that leaves the device needing a cable names it, ${recovery} of them"
else
	fail "only ${recovery} of stage 2's refusals name the restore procedure"
fi

heading "nothing that init would start again is killed while the system is written"

# The other half of the same fault, and the reason those reads were wrong. A
# killed launcher is a reaped launcher, a reaped launcher is a respawned one,
# and the respawned one reads the partition the install is writing. A STOPPED
# process is never reaped, so init has nothing to start again, and it holds no
# file open for writing, which is all the read-only remount cares about.
hold_fn="$(sed -n '/^hold_respawned()/,/^}/p' "${script}")"
resume_fn="$(sed -n '/^resume_held()/,/^}/p' "${script}")"
stop_fn="$(sed -n '/^stop_userspace()/,/^}/p' "${script}")"
if [ -n "${hold_fn}" ] && [ -n "${resume_fn}" ]; then
	pass "the hold and the release are each one function"
else
	fail "the updater has no hold_respawned or no resume_held"
fi
assert_contains "the launcher is stopped where it stands" "$(sed -n '/^hold_process()/,/^}/p' "${script}")" "kill -STOP"
assert_contains "and given back the same way" "${resume_fn}" "kill -CONT"
assert_contains "the hold runs before anything is closed down" "${stop_fn}" "hold_respawned"
# shellcheck disable=SC2016
assert_contains "and the launcher is the one name the killing loop skips" \
	"${stop_fn}" 'if [ "${name}" = "${APPLY_LAUNCHER}" ]; then'
killed="$(grep -c 'killall' <<<"${stop_fn}")"
assert_eq "the other daemons are still closed the way they always were" "2" "${killed}"
assert_contains "the launcher is still ours as far as the holders scan is concerned" \
	"${usrc}" 'APPLY_DAEMONS="libra2-launcher2'
# shellcheck disable=SC2016
assert_contains "the wrapper that would start it again is stopped with it" \
	"${hold_fn}" 'hold_parent_of "${hold_pid}"'
parent_fn="$(sed -n '/^hold_parent_of()/,/^}/p' "${script}")"
# shellcheck disable=SC2016
assert_contains "and only when the parent's own command line names that wrapper" \
	"${parent_fn}" '*"${APPLY_SESSION}"*'
assert_contains "so a bench session that started a launcher by hand is left alone" \
	"${parent_fn}" "cmdline"
assert_contains "the wrapper's name comes from the layout, beside the launcher's" \
	"${usrc}" 'POWER_SESSION_PROCESS:=libra2-session'
assert_contains "and is handed to stage 2 in the file that survives the re-exec" \
	"${usrc}" 'APPLY_SESSION="%s"'

# A held process is never killed to clear a refused remount either: killing it
# is exactly what starts the replacement this round exists to prevent.
assert_contains "a held process is not killed to clear the way" \
	"${quiesce}" "held_pid"
assert_contains "the refusal that leaves says what to do instead" \
	"${quiesce}" "This device has to be restarted before this update can go on"

# And it is let go on every path that leaves the device running.
assert_contains "the release is on the way out of stage 2" \
	"${s2}" "trap 'install_screen_stop; thaw_quiesced; resume_held; release_sleep' EXIT"
assert_contains "and on an interrupt as well" \
	"${s2}" "trap 'install_screen_stop; thaw_quiesced; resume_held; release_sleep; exit 1' INT TERM"

heading "a failure after the write leaves a device that is on, reachable and honest"

# ROUND 9c-4. Both failed installs on the development unit left a device that
# answered nothing: the freeze still on, the home screen killed, ssh reset.
# Every path that stops something now ends by giving all of it back.
release_fn="$(sed -n '/^release_after_failure()/,/^}/p' "${script}")"
assert_contains "the freeze goes back" "${release_fn}" "thaw_quiesced"
assert_contains "the home screen is let go" "${release_fn}" "resume_held"
assert_contains "and the reader is told the device is still theirs" \
	"${release_fn}" "This device is still on, and it can still be reached."
# shellcheck disable=SC2016
assert_contains "the system is opened for writing again when nothing was written to it" \
	"${release_fn}" 'mount -o remount,rw "${QUIESCE_MP}"'
assert_contains "and is not when it was, because what is under it is not what was mounted" \
	"${release_fn}" "The system stays closed to writing until this device is restarted."
failures="$(grep -c 'release_after_failure' <<<"${s2}")"
if [ "${failures}" -ge 5 ]; then
	pass "every failure path after the quiesce ends there, ${failures} of them"
else
	fail "only ${failures} of stage 2's failure paths give the device back"
fi

heading "the release files an install used are taken off the card when it worked"

# Nineteen of them, 1.1 GB, were found on the development unit's card.
prune_fn="$(sed -n '/^prune_bundles()/,/^}/p' "${script}")"
# shellcheck disable=SC2016
assert_contains "the tar this install used goes, and every older one with it" \
	"${prune_fn}" '"${APPLY_UPDATE_DIR}"/*.tar'
# shellcheck disable=SC2016
assert_contains "and the half-finished downloads beside them" \
	"${prune_fn}" '"${APPLY_UPDATE_DIR}"/*.tar.part'
assert_contains "the reader is told how much came back" "${prune_fn}" "Tidied the card up."
at_prune="$(s2_line 'prune_bundles')"
at_restart="$(s2_line 'The device will restart.')"
if [ -n "${at_prune}" ] && [ -n "${at_hdr}" ] && [ "${at_hdr}" -lt "${at_prune}" ]; then
	pass "it happens after the last write, not before"
else
	fail "the card is tidied before the writes are done"
fi
if [ -n "${at_prune}" ] && [ -n "${at_restart}" ] && [ "${at_prune}" -lt "${at_restart}" ]; then
	pass "and before the restart, while there is still something running to do it"
else
	fail "the tidy up is not on the install's own path"
fi

heading "the raw slot numbers are derived from layout.conf, not typed again"

# A second copy of a sector number is a second thing that can drift, and a
# drifted sector number on this device is a brick.
if grep -qE '^(KERNEL_SLOT_SECTOR|DTB_HDR_SECTOR|DTB_BODY_SECTOR)=[0-9]+$' "${script}"; then
	fail "a raw slot sector is written as a literal instead of derived"
else
	pass "no raw slot sector is a literal in the updater"
fi
# shellcheck source=/dev/null
. "${REPO}/layout.conf"
assert_eq "the kernel slot header is sector 2047" "2047" "$(( $((KERNEL_OFFSET)) / 512 - 1 ))"
assert_eq "the device tree body is sector 1286" "1286" "$(( $((DTB_OFFSET)) / 512 ))"
assert_eq "and its header sector is 1285" "1285" "$(( $((DTB_OFFSET)) / 512 - 1 ))"

heading "no line this script can put on the glass talks like an engineer"

# DEVIATIONS 319 and 324: the launcher puts this helper's stderr in front of
# the reader unedited, by contract (docs/apps.md section 13), so the register
# of these sentences is a product decision and not a logging one. The guard is
# round 7e's, moved to a shell script: a list of banned words, and a pass over
# what is left of each message once the detail in brackets is taken out.
#
# Three decisions in it are deliberate. It reads `die` as well as `say` and
# `apply_log`, because a failure's last line is exactly what the page shows as
# its notice. It checks EVERYTHING outside the brackets rather than only the
# first sentence, because a second sentence is on the glass too. And it fails
# on a message that spans more than one line: update::reason takes the LAST
# line of stderr, so a sentence continued on the next line is a sentence the
# reader never sees.
guard_out="${work}/register.txt"
python3 - "${script}" >"${guard_out}" 2>&1 <<'PYEOF'
import re
import sys

# The words docs/plans/round-9c-2-updater-words.md names. Any of them may
# appear inside the brackets, where the detail belongs.
BANNED = [
    "tmpfs", "sha256", "minisign", "sector", "dtb", "p1", "mmcblk",
    "applet", "stage 2", "busybox", "manifest", "URL",
]

lines = open(sys.argv[1], encoding="utf-8").read().splitlines()
bad = []
checked = 0
for n, line in enumerate(lines, 1):
    if line.lstrip().startswith("#"):
        continue
    m = re.search(r'\b(say|die|apply_log) "', line)
    if not m:
        continue
    checked += 1
    stripped = line.rstrip()
    if not (stripped.endswith('"') or stripped.endswith('" ;;')):
        bad.append("%d: this message runs onto the next line, and the page "
                   "shows only the last one: %s" % (n, stripped))
        continue
    msg = line[line.index('"', m.end() - 1) + 1:stripped.rindex('"')]
    # A variable name is not a word the reader sees, and neither is a
    # command substitution. The brackets are where the detail is allowed.
    msg = re.sub(r"\$\{[^}]*\}", " ", msg)
    msg = re.sub(r"\$\([^)]*\)", " ", msg)
    msg = re.sub(r"\([^)]*\)", " ", msg)
    low = msg.lower()
    words = [w for w in re.split(r"[^a-z0-9]+", low) if w]
    for banned in BANNED:
        b = banned.lower()
        hit = b in low if " " in b else b in words
        if hit:
            bad.append("%d: %r outside the brackets in %r" % (n, banned, msg))

print("checked %d" % checked)
for b in bad:
    print(b)
sys.exit(1 if bad else 0)
PYEOF
guard_status=$?
guard_checked="$(sed -n 's/^checked \([0-9]*\)$/\1/p' "${guard_out}")"
# Loud rather than vacuous: a renamed helper would otherwise pass this by
# finding nothing to read.
if [ -n "${guard_checked}" ] && [ "${guard_checked}" -ge 100 ]; then
	pass "the guard read ${guard_checked} lines the reader can be shown"
else
	fail "the guard found only ${guard_checked:-0} messages: it is not seeing the script"
fi
if [ "${guard_status}" = "0" ]; then
	pass "and not one of them uses a developer's word outside the brackets"
else
	fail "these lines reach the glass and talk to a developer:
$(sed -n '2,$p' "${guard_out}")"
fi

finish
